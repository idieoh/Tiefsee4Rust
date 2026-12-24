//! Per-user photo viewer registration. Windows Settings owns the final choices.
use crate::language::tr;
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, S_OK},
        System::Registry::*,
        UI::Shell::{
            ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
            SHChangeNotify,
        },
    },
    core::{HSTRING, PWSTR},
};
use winit::window::Window;

// Keep these identifiers compatible with tools/register-photo-viewer.ps1.
const APP: &str = "Tiefsee4Rust";
const APPS: &str = r"Software\RegisteredApplications";
const CAPS: &str = r"Software\Tiefsee4Rust\Capabilities";
const PROG: &str = r"Software\Classes\Tiefsee4Rust.Image";
const ID: &str = "Tiefsee4Rust.Image";
const OWNER: &str = "Tiefsee4Rust.PhotoViewer.v1";
const EXTENSIONS: [&str; 11] = [
    ".jpg", ".jpeg", ".png", ".gif", ".webp", ".bmp", ".tif", ".tiff", ".apng", ".jpe", ".jfif",
];

// Read only short registration metadata here. Fail closed on mismatched types,
// oversized values or access errors instead of treating them as an absent key.
fn read(root: HKEY, key: &str, name: &str) -> Result<Option<String>> {
    let mut buf = [0u16; 512];
    let mut size = size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    status.ok()?;
    let text = &buf[..size as usize / 2];
    Ok(Some(String::from_utf16(
        text.strip_suffix(&[0]).unwrap_or(text),
    )?))
}

fn check_owner(root: HKEY, key: &str) -> Result<()> {
    let mut handle = HKEY::default();
    let status =
        unsafe { RegOpenKeyExW(root, &HSTRING::from(key), 0, KEY_QUERY_VALUE, &mut handle) };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(());
    }
    status.ok()?;
    unsafe { RegCloseKey(handle).ok()? };
    ensure!(
        read(root, key, "RegistrationOwner")?.as_deref() == Some(OWNER),
        "{}  {key}",
        tr("已有其他程式使用此登錄項目")
    );
    Ok(())
}

fn write(root: HKEY, key: &str, name: &str, value: &str) -> Result<()> {
    let text: Vec<_> = value.encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            size_of_val(&text[..]) as u32,
        )
        .ok()?;
    }
    Ok(())
}

fn register(root: HKEY, exe: &Path) -> Result<()> {
    let path = exe.to_str().context("Invalid executable path")?;
    ensure!(
        exe.is_absolute() && !path.starts_with(r"\\") && !path.contains(['"', '\0']),
        "{}",
        tr("請將程式放在本機資料夾")
    );
    ensure!(
        read(root, APPS, APP)?.is_none_or(|s| s.eq_ignore_ascii_case(CAPS)),
        "{}  {APP}",
        tr("已有其他程式使用此登錄項目")
    );
    check_owner(root, PROG)?;
    check_owner(root, CAPS)?;

    let icon = format!(r#""{path}",0"#);
    let command = format!(r#""{path}" "%1""#);
    write(root, PROG, "RegistrationOwner", OWNER)?;
    write(root, PROG, "", "Tiefsee4Rust Image")?;
    write(root, &format!(r"{PROG}\DefaultIcon"), "", &icon)?;
    write(root, &format!(r"{PROG}\shell\open\command"), "", &command)?;
    write(root, CAPS, "RegistrationOwner", OWNER)?;
    for key in [CAPS, &format!(r"{PROG}\Application")] {
        write(root, key, "ApplicationName", APP)?;
        write(
            root,
            key,
            "ApplicationDescription",
            "Tiefsee4Rust image viewer",
        )?;
        write(root, key, "ApplicationIcon", &icon)?;
    }
    for ext in EXTENSIONS {
        write(root, &format!(r"{CAPS}\FileAssociations"), ext, ID)?;
        let open_with = format!(r"Software\Classes\{ext}\OpenWithProgids");
        unsafe {
            RegSetKeyValueW(
                root,
                &HSTRING::from(open_with),
                &HSTRING::from(ID),
                REG_NONE.0,
                None,
                0,
            )
            .ok()?;
        }
    }
    write(root, APPS, APP, CAPS)
}

// Ask the shell for the effective executable, including 'Open with' choices
// that Windows records under Applications rather than our own ProgID.
fn default_viewer(ext: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            &HSTRING::from(ext),
            None,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    if hr != S_OK || len <= 1 || len as usize > buf.len() {
        return None;
    }
    Some(OsString::from_wide(&buf[..len as usize - 1]).into())
}

#[derive(Default)]
pub struct Status {
    exe: PathBuf,
    targeted: bool,
    defaults: [Option<bool>; EXTENSIONS.len()],
    pub error: Option<String>,
}

impl Status {
    pub fn refresh(&mut self) {
        self.targeted = windows_11();
        let Ok(exe) = std::env::current_exe() else {
            self.defaults.fill(None);
            return;
        };
        self.update(exe, default_viewer);
    }

    fn update(&mut self, exe: PathBuf, query: impl Fn(&str) -> Option<PathBuf>) {
        self.defaults = EXTENSIONS.map(|ext| {
            query(ext).map(|other| other.as_os_str().eq_ignore_ascii_case(exe.as_os_str()))
        });
        self.exe = exe;
    }

    #[cfg(test)]
    pub fn example() -> Self {
        let mut state = Self::default();
        let exe = PathBuf::from(r"C:\Apps\Tiefsee4Rust\TiefseeRust.exe");
        state.update(exe.clone(), |ext| match ext {
            ".png" | ".jpg" | ".jpeg" => Some(exe.clone()),
            ".apng" => None,
            _ => Some(PathBuf::from(r"C:\Other\TiefseeRust.exe")),
        });
        state
    }

    pub fn configure(&mut self, window: &Window) {
        self.error = configure(window).err().map(|e| format!("{e:#}"));
        self.refresh();
    }

    pub fn paint(&self, ui: &mut egui::Ui) -> Option<crate::desk::Command> {
        use crate::{desk::Command, ui::ACCENT};
        use egui::{Color32, RichText, vec2};

        let mut command = None;
        let count = self.defaults.iter().filter(|v| **v == Some(true)).count();
        ui.label(tr(if self.targeted {
            "在 Windows 中選取 Tiefsee4Rust，再指定要關聯的圖片格式。"
        } else {
            "在 Windows「相片檢視器」下點選目前的程式或「＋」，選擇 Tiefsee4Rust。"
        }));
        ui.add_space(4.);
        let label = if count == EXTENSIONS.len() {
            tr("管理預設應用程式")
        } else {
            tr("設為預設相片檢視器")
        };
        let launch = egui::Button::new(
            RichText::new(label)
                .size(15.)
                .color(Color32::from_rgb(17, 20, 25)),
        )
        .fill(ACCENT)
        .corner_radius(6.);
        if ui
            .add_sized(vec2(ui.available_width(), 36.), launch)
            .on_hover_text(tr("登錄目前的程式並開啟 Windows 設定"))
            .clicked()
        {
            command = Some(Command::SetPhotoViewer);
        }
        if let Some(error) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        ui.add_space(5.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("已設為預設")).size(15.));
            ui.colored_label(ACCENT, format!("{count} / {}", EXTENSIONS.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("重新整理")).clicked() {
                    command = Some(Command::RefreshAssociations);
                }
            });
        });
        for (state, label) in [
            (Some(true), "目前的程式"),
            (Some(false), "其他程式"),
            (None, "未指定或無法確認"),
        ] {
            let extensions = EXTENSIONS
                .iter()
                .zip(self.defaults)
                .filter_map(|(ext, value)| (value == state).then_some(*ext))
                .collect::<Vec<_>>();
            if extensions.is_empty() {
                continue;
            }
            let active = state == Some(true);
            let color = if active {
                ACCENT
            } else {
                Color32::from_rgb(176, 190, 201)
            };
            ui.colored_label(color, tr(label));
            ui.horizontal_wrapped(|ui| {
                for ext in extensions {
                    let (rect, _) = ui.allocate_exact_size(vec2(56., 25.), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, 5., color.gamma_multiply(0.12));
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        ext,
                        egui::FontId::proportional(14.),
                        color,
                    );
                }
            });
        }
        ui.add_space(4.);
        ui.separator();
        ui.weak(tr(
            "只登錄目前的使用者。可在 Windows 設定中改回原來的程式。",
        ));
        ui.add(egui::Label::new(RichText::new(self.exe.to_string_lossy()).small().weak()).wrap());
        command
    }
}

fn windows_11() -> bool {
    read(
        HKEY_LOCAL_MACHINE,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .ok()
    .flatten()
    .and_then(|s| s.parse::<u32>().ok())
    .is_some_and(|build| build >= 22000)
}

fn configure(window: &Window) -> Result<()> {
    register(HKEY_CURRENT_USER, &std::env::current_exe()?)
        .with_context(|| tr("無法登錄相片檢視器"))?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    crate::platform::default_apps(window, windows_11())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_this_copy_and_refreshes_when_windows_changes() {
        let mut status = Status::example();
        let state =
            |s: &Status, ext: &str| s.defaults[EXTENSIONS.iter().position(|x| *x == ext).unwrap()];
        assert_eq!(state(&status, ".png"), Some(true));
        assert_eq!(state(&status, ".bmp"), Some(false));
        assert_eq!(state(&status, ".apng"), None);
        let exe = status.exe.clone();
        status.update(exe.clone(), |_| {
            Some(exe.as_os_str().to_ascii_uppercase().into())
        });
        assert!(status.defaults.iter().all(|v| *v == Some(true)));
        status.update(exe, |_| None);
        assert!(status.defaults.iter().all(Option::is_none));
    }

    #[test]
    fn image_types_match_the_standalone_tool() {
        let tool = include_str!("../tools/register-photo-viewer.ps1");
        let list = tool
            .lines()
            .find_map(|l| l.strip_prefix("$extensions = "))
            .unwrap();
        let types: Vec<_> = list.split(',').map(|s| s.trim_matches('\'')).collect();
        assert_eq!(types.len(), EXTENSIONS.len());
        for ext in types {
            assert!(EXTENSIONS.contains(&ext));
            assert!(
                crate::decode::EXT
                    .split_whitespace()
                    .any(|e| e == &ext[1..])
            );
        }
        let expanded = tool.replace("$name", APP).replace("$id", ID);
        for key in [APP, APPS, PROG, CAPS, ID, OWNER] {
            assert!(expanded.contains(key), "{key}");
        }
    }

    // This test writes only below a unique, disposable key. It neither registers
    // the test binary with the shell nor opens Settings during a test run.
    #[test]
    #[ignore = "requires a writable test key in HKCU"]
    fn isolated_registration() -> Result<()> {
        struct Scratch(HKEY, HSTRING);
        impl Drop for Scratch {
            fn drop(&mut self) {
                unsafe {
                    let _ = RegCloseKey(self.0);
                    let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &self.1);
                }
            }
        }
        let uuid = unsafe { windows::Win32::System::Com::CoCreateGuid()? };
        let key = HSTRING::from(format!(r"Software\Tiefsee4Rust-Test-{uuid:?}"));
        let mut root = HKEY::default();
        unsafe { RegCreateKeyW(HKEY_CURRENT_USER, &key, &mut root).ok()? };
        let _cleanup = Scratch(root, key);
        let cmd = format!(r"{PROG}\shell\open\command");
        let exe = Path::new(r"C:\有 空格\TiefseeRust.exe");
        let original =
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.jpg\UserChoice";
        write(root, original, "ProgId", "Previous.Viewer")?;
        assert!(register(root, Path::new(r"\\server\share\TiefseeRust.exe")).is_err());
        assert_eq!(read(root, APPS, APP)?, None);
        register(root, exe)?;
        register(root, exe)?;
        assert_eq!(read(root, APPS, APP)?.as_deref(), Some(CAPS));
        assert_eq!(
            read(root, &cmd, "")?.as_deref(),
            Some(r#""C:\有 空格\TiefseeRust.exe" "%1""#)
        );
        for ext in EXTENSIONS {
            assert_eq!(
                read(root, &format!(r"{CAPS}\FileAssociations"), ext)?.as_deref(),
                Some(ID)
            );
            let k = HSTRING::from(format!(r"Software\Classes\{ext}\OpenWithProgids"));
            let mut size = 1;
            unsafe {
                RegGetValueW(
                    root,
                    &k,
                    &HSTRING::from(ID),
                    RRF_RT_REG_NONE,
                    None,
                    None,
                    Some(&mut size),
                )
                .ok()?;
            }
            assert_eq!(size, 0);
        }
        assert_eq!(
            read(root, original, "ProgId")?.as_deref(),
            Some("Previous.Viewer")
        );
        register(root, Path::new(r"C:\New\TiefseeRust.exe"))?;
        let updated = read(root, &cmd, "")?;
        assert_eq!(updated.as_deref(), Some(r#""C:\New\TiefseeRust.exe" "%1""#));
        write(root, CAPS, "RegistrationOwner", "Other")?;
        assert!(register(root, exe).is_err());
        assert_eq!(read(root, &cmd, "")?, updated);
        Ok(())
    }
}
