//! Optional full UI built from this checkout. Paths are individual argv entries.
//! No shell, registry lookup, download, or dependency on an installed Tiefsee.
use crate::decode;
#[cfg(feature = "webview-compat")]
use anyhow::Context;
use anyhow::Result;
#[cfg(any(feature = "webview-compat", test))]
use anyhow::ensure;
#[cfg(any(feature = "webview-compat", test))]
use std::ffi::OsString;
#[cfg(feature = "webview-compat")]
use std::process::Command;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Full,
    Bulk,
    Panels,
    Info,
    Favorites,
    Settings,
    Search,
    Files,
    Sort,
    Copy,
    Layout,
    Frames,
    Clipboard,
}

impl Page {
    pub fn argument(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Bulk => "bulk",
            Self::Panels => "panels",
            Self::Info => "info",
            Self::Favorites => "favorites",
            Self::Settings => "settings",
            Self::Search => "search",
            Self::Files => "files",
            Self::Sort => "sort",
            Self::Copy => "copy",
            Self::Layout => "layout",
            Self::Frames => "frames",
            Self::Clipboard => "clipboard",
        }
    }
    pub fn parse(s: &OsStr) -> Option<Self> {
        let flag = s.to_str()?.strip_prefix("--")?;
        [
            Self::Full,
            Self::Bulk,
            Self::Panels,
            Self::Info,
            Self::Favorites,
            Self::Settings,
            Self::Search,
            Self::Files,
            Self::Sort,
            Self::Copy,
            Self::Layout,
            Self::Frames,
            Self::Clipboard,
        ]
        .into_iter()
        .find(|p| p.argument() == flag)
    }
}

pub fn native(path: &Path) -> bool {
    decode::supported(path) || crate::archive::supported(path) || path.is_dir()
}

#[cfg(any(feature = "webview-compat", test))]
pub fn arguments(page: Page, files: &[PathBuf]) -> Result<Vec<OsString>> {
    let mut args = Vec::new();
    match page {
        Page::Frames => {
            ensure!(files.len() == 1, "請先開啟一張多幀圖片");
            args.push("showFrames".into());
        }
        Page::Full => {}
        _ => {
            args.push("--rust-view".into());
            args.push(page.argument().into());
        }
    }
    for f in files {
        args.push(std::path::absolute(f)?.into_os_string());
    }
    Ok(args)
}
#[cfg(not(feature = "webview-compat"))]
pub const fn installed() -> bool {
    false
}
#[cfg(not(feature = "webview-compat"))]
pub fn launch(_: Page, _: &[PathBuf], _: bool) -> Result<()> {
    anyhow::bail!("此功能尚未移植到 Rust 原生版")
}

#[cfg(feature = "webview-compat")]
pub fn installed() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.join("full/Tiefsee.exe")))
        .is_some_and(|p| p.is_file())
}
#[cfg(feature = "webview-compat")]
pub fn launch(page: Page, files: &[PathBuf], cpu: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().context("無法定位程式目錄")?.join("full");
    for file in [
        "Tiefsee.exe",
        "Tiefsee.dll",
        "Www/MainWindow.html",
        "Www/js/MainWindow.js",
        "PortableMode/Start.ini",
    ] {
        ensure!(
            dir.join(file).is_file(),
            "缺少完整模式元件，請執行 build-full.ps1"
        );
    }
    let mut cmd = Command::new(dir.join("Tiefsee.exe"));
    cmd.current_dir(&dir)
        .args(arguments(page, files)?)
        .env("TIEFSEE_RUST_CPU", if cpu { "1" } else { "0" });
    cmd.spawn().context("無法啟動完整介面")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_paths_and_command_boundaries() {
        let paths = [
            PathBuf::from("a & 中文 (2).png"),
            PathBuf::from("--settings"),
        ];
        let args = arguments(Page::Bulk, &paths).unwrap();
        assert_eq!(args.len(), 4);
        assert_eq!(args[0], "--rust-view");
        assert_eq!(args[1], "bulk");
        for (i, p) in paths.iter().enumerate() {
            assert_eq!(Path::new(&args[i + 2]), std::path::absolute(p).unwrap())
        }
        assert!(arguments(Page::Frames, &paths).is_err());
        assert_eq!(
            arguments(Page::Frames, &paths[..1]).unwrap()[0],
            "showFrames"
        );
        assert_eq!(arguments(Page::Full, &paths).unwrap().len(), 2);
        assert!(Page::parse(OsStr::new("--delete")).is_none());
    }
    #[test]
    #[cfg(not(feature = "webview-compat"))]
    fn standalone_never_launches_webview() {
        assert!(!installed());
        assert!(launch(Page::Full, &[], false).is_err());
    }
    #[test]
    fn full_views_match_frontend() {
        let ui = include_str!("../../Www/ts/MainWindow/MainWindow.ts");
        for p in [
            Page::Bulk,
            Page::Info,
            Page::Panels,
            Page::Search,
            Page::Copy,
            Page::Files,
            Page::Layout,
            Page::Settings,
            Page::Favorites,
            Page::Sort,
            Page::Clipboard,
        ] {
            assert!(ui.contains(&format!("case \"{}\":", p.argument())));
            assert_eq!(
                Page::parse(OsStr::new(&format!("--{}", p.argument()))),
                Some(p)
            );
        }
        assert!(native(Path::new("example.WEBP")));
        assert!(native(Path::new("example.PDF")));
        for ext in ["mp4", "webm", "md", "txt", "rar", "pptx", "docx"] {
            assert!(!native(Path::new(&format!("example.{ext}"))))
        }
    }
}
