//! Settings are per-user. No modifications to the installed C# application.
use std::path::{Path, PathBuf};
fn file() -> Option<PathBuf> {
    let p = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    Some(p.join("TiefseeRust").join("gpu.txt"))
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
    let p = file().ok_or_else(|| std::io::Error::other("LOCALAPPDATA unavailable"))?;
    write(&p, value)
}
#[cfg(test)]
mod tests {
    use super::*;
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
