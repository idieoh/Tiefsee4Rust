//! Optional Explorer preview. No hook, service, or startup registration.
//! Only inspect the selection after a Space hold in the foreground shell window.
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::HWND,
        System::Com::*,
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SPACE},
            Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{Interface, VARIANT},
};
#[derive(Default)]
pub struct Preview {
    pub child: bool,
    owner: Option<std::fs::File>,
    since: Option<Instant>,
    sent: bool,
    pub poll: Option<Instant>,
}
fn shell_kind(name: &str) -> Option<bool> {
    match name {
        "Progman" | "WorkerW" => Some(true),
        "CabinetWClass" | "ExploreWClass" => Some(false),
        _ => None,
    }
}
fn active() -> Option<(HWND, bool)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut buf);
        Some((
            hwnd,
            shell_kind(&String::from_utf16_lossy(&buf[..len as usize]))?,
        ))
    }
}
fn selection(hwnd: HWND, desktop: bool) -> Option<PathBuf> {
    unsafe {
        let shell: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
        let count = if desktop {
            1
        } else {
            shell.Count().ok()?.min(256)
        };
        for i in 0..count {
            let disp = if desktop {
                shell.FindWindowSW(
                    &VARIANT::default(),
                    &VARIANT::default(),
                    SWC_DESKTOP,
                    &mut 0,
                    SWFO_NEEDDISPATCH,
                )
            } else {
                shell.Item(&VARIANT::from(i))
            };
            let Ok(disp) = disp else { continue };
            let Ok(service) = disp.cast::<IServiceProvider>() else {
                continue;
            };
            let Ok(browser): windows::core::Result<IShellBrowser> =
                service.QueryService(&SID_STopLevelBrowser)
            else {
                continue;
            };
            let Ok(view) = browser.QueryActiveShellView() else {
                continue;
            };
            if !desktop {
                let Ok(child) = view.GetWindow() else {
                    continue;
                };
                if GetAncestor(child, GA_ROOT) != hwnd || !IsWindowVisible(child).as_bool() {
                    continue;
                }
            }
            let folder = view.cast::<IFolderView2>().ok()?;
            let item = folder.GetSelection(false).ok()?.GetItemAt(0).ok()?;
            let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let path = PathBuf::from(OsString::from_wide(name.as_wide()));
            CoTaskMemFree(Some(name.0.cast()));
            if path.is_file() && crate::supported(&path) {
                return Some(path);
            }
        }
    }
    None
}
impl Preview {
    pub fn update(&mut self, enabled: bool, now: Instant) -> bool {
        if !self.child && !enabled {
            self.owner = None;
            self.poll = None;
            self.sent = false;
            self.since = None;
            return false;
        }
        if self.poll.is_some_and(|p| p > now) {
            return false;
        }
        self.poll = Some(now + Duration::from_millis(if self.child { 40 } else { 80 }));
        if self.child {
            return unsafe { GetAsyncKeyState(VK_SPACE.0 as i32) >= 0 };
        }
        // One open viewer handles Explorer preview per user. The OS releases
        // the file lock when the owner window closes, including after a crash.
        if self.owner.is_none() {
            self.owner = std::env::var_os("LOCALAPPDATA").and_then(|dir| {
                let path = PathBuf::from(dir).join("TiefseeRust").join("preview.lock");
                let f = std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(path)
                    .ok()?;
                f.try_lock().ok()?;
                Some(f)
            });
            if self.owner.is_none() {
                self.poll = Some(now + Duration::from_secs(1));
                return false;
            }
        }
        if let Some((hwnd, desktop)) = active()
            && unsafe { GetAsyncKeyState(VK_SPACE.0 as i32) < 0 }
        {
            let start = *self.since.get_or_insert(now);
            if !self.sent && now.duration_since(start) >= Duration::from_millis(150) {
                self.sent = true;
                if let Some(path) = selection(hwnd, desktop)
                    && let Ok(exe) = std::env::current_exe()
                {
                    let _ = std::process::Command::new(exe)
                        .arg("--quick-look")
                        .arg(path)
                        .spawn();
                }
            }
        } else {
            self.since = None;
            self.sent = false
        }
        false
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn scope_is_explorer_and_desktop() {
        assert_eq!(super::shell_kind("CabinetWClass"), Some(false));
        assert_eq!(super::shell_kind("WorkerW"), Some(true));
        assert_eq!(super::shell_kind("Notepad"), None);
        let mut p = super::Preview::default();
        assert!(!p.update(false, std::time::Instant::now()));
        assert!(p.poll.is_none());
    }
}
