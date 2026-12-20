//! The optional PortableMode directory belongs to the Rust executable.
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

fn resolve(exe: Option<&Path>, user: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(base) = exe.and_then(Path::parent) {
        let portable = base.join("PortableMode");
        if portable.is_dir() {
            return Some(portable);
        }
    }
    user.filter(|p| p.is_absolute())
        .map(|p| p.join("TiefseeRust"))
}

pub fn directory() -> Option<&'static Path> {
    // Do not switch profiles during a session if a directory is created later.
    static DIRECTORY: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIRECTORY
        .get_or_init(|| {
            resolve(
                std::env::current_exe().ok().as_deref(),
                std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            )
        })
        .as_deref()
}
fn file() -> Option<PathBuf> {
    Some(directory()?.join("gpu.txt"))
}
fn read(p: &Path) -> bool {
    std::fs::read_to_string(p)
        .ok()
        .is_none_or(|s| s.trim() != "off")
}
pub fn gpu() -> bool {
    file().is_none_or(|p| read(&p))
}
fn write(p: &Path, value: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, if value { "on\n" } else { "off\n" })
}
pub fn save_gpu(value: bool) -> std::io::Result<()> {
    let p = file().ok_or_else(|| std::io::Error::other("找不到設定目錄"))?;
    write(&p, value)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_profile_is_opt_in_and_independent() {
        let root = std::env::temp_dir().join(format!("tiefsee-portable-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let exe = root.join("TiefseeRust.exe");
        let portable = root.join("PortableMode");
        let user = root.join("user");
        let locate = || resolve(Some(&exe), Some(user.clone())).unwrap();
        assert_eq!(locate(), user.join("TiefseeRust"));
        assert!(!portable.exists());
        std::fs::create_dir(&portable).unwrap();
        assert_eq!(locate(), portable);
        assert_eq!(resolve(Some(&exe), None), Some(portable.clone()));
        write(&locate().join("gpu.txt"), false).unwrap();
        assert!(!read(&portable.join("gpu.txt")));
        assert!(!user.exists());
        std::fs::remove_file(portable.join("gpu.txt")).unwrap();
        std::fs::remove_dir(portable).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn preference_persists() {
        let dir = std::env::temp_dir().join(format!(
            "tiefsee-rust-settings-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let p = dir.join("gpu.txt");
        assert!(read(&p));
        write(&p, false).unwrap();
        assert!(!read(&p));
        write(&p, true).unwrap();
        assert!(read(&p));
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
