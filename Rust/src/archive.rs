//! Read-only PDF and comic/archive sessions. Entry names are display labels only.
//! Extraction is by index (unique name for 7z), into bounded memory, never a path.
use crate::decode;
use anyhow::{Context, Result, ensure};
use sevenz_rust2::{ArchiveReader, Password};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::Mutex,
};

const ENTRY_LIMIT: u64 = 64 * 1024 * 1024;
const MAX_COUNT: usize = 50_000;
type Source = BufReader<File>;
enum Reader {
    Zip(zip::ZipArchive<Source>),
    Seven(Box<ArchiveReader<Source>>),
}
struct Entry {
    name: String,
    index: usize,
    size: u64,
}
pub struct Archive {
    entries: Vec<Entry>,
    reader: Mutex<Reader>,
}
pub enum Album {
    Pdf(crate::pdf::Document),
    Archive(Box<Archive>),
}
pub fn supported(p: &Path) -> bool {
    matches!(
        decode::ext(p).as_str(),
        "zip" | "cbz" | "7z" | "cb7" | "pdf"
    )
}
fn allow(name: &str, size: u64) -> bool {
    (1..=ENTRY_LIMIT).contains(&size)
        && name.len() <= 4096
        && !name.contains([':', '\0'])
        && !name
            .split(['/', '\\'])
            .any(|s| s.is_empty() || s == ".." || s == ".")
        && matches!(
            decode::ext(Path::new(name)).as_str(),
            "jpg"
                | "jpeg"
                | "jfif"
                | "jpe"
                | "png"
                | "apng"
                | "gif"
                | "webp"
                | "bmp"
                | "tiff"
                | "tif"
                | "qoi"
                | "ico"
                | "tga"
                | "dds"
                | "ppm"
                | "pgm"
                | "pbm"
                | "hdr"
                | "exr"
        )
}
impl Album {
    pub fn open(p: &Path) -> Result<Self> {
        if decode::ext(p) == "pdf" {
            return crate::pdf::Document::open(p).map(Self::Pdf);
        }
        let file = BufReader::new(File::open(p)?);
        let mut entries = Vec::new();
        let reader = if matches!(decode::ext(p).as_str(), "7z" | "cb7") {
            let mut archive =
                ArchiveReader::new_with_memory_limit(file, Password::empty(), 128 * 1024)?;
            archive.set_thread_count(1);
            let files = &archive.archive().files;
            ensure!(files.len() <= MAX_COUNT, "壓縮檔項目過多");
            let mut names = HashSet::new();
            let mut total = 0u64;
            for (index, f) in files.iter().enumerate() {
                total = total.saturating_add(f.size());
                ensure!(total <= 2 * 1024 * 1024 * 1024, "7z 內容超過預覽上限");
                ensure!(names.insert(f.name()), "7z 檔有重複項目");
                if !f.is_directory()
                    && !f.is_anti_item()
                    && f.has_stream()
                    && allow(f.name(), f.size())
                {
                    entries.push(Entry {
                        name: f.name().to_owned(),
                        index,
                        size: f.size(),
                    });
                }
            }
            Reader::Seven(Box::new(archive))
        } else {
            let zip = zip::ZipArchive::new(file)?;
            ensure!(zip.len() <= MAX_COUNT, "壓縮檔項目過多");
            for index in 0..zip.len() {
                let f = zip.by_index_data(index)?;
                if !f.is_file() || f.is_symlink() || f.encrypted() {
                    continue;
                }
                let Ok(name) = f.name() else { continue };
                if allow(&name, f.size()) {
                    entries.push(Entry {
                        name: name.into_owned(),
                        index,
                        size: f.size(),
                    });
                }
            }
            Reader::Zip(zip)
        };
        ensure!(!entries.is_empty(), "無可預覽圖片或壓縮檔受密碼保護");
        entries.sort_by(|a, b| natord::compare(&a.name, &b.name));
        Ok(Self::Archive(Box::new(Archive {
            entries,
            reader: Mutex::new(reader),
        })))
    }
    pub fn names(&self) -> Vec<PathBuf> {
        match self {
            Self::Pdf(doc) => (1..=doc.pages())
                .map(|i| PathBuf::from(format!("第 {i} 頁.pdf")))
                .collect(),
            Self::Archive(a) => a.entries.iter().map(|e| PathBuf::from(&e.name)).collect(),
        }
    }
    pub fn read(&self, i: usize, preview: bool) -> Result<decode::Picture> {
        match self {
            Self::Pdf(doc) => doc.read(i, preview),
            Self::Archive(a) => decode::in_memory(&a.bytes(i)?, preview),
        }
    }
}
impl Archive {
    pub fn bytes(&self, i: usize) -> Result<Vec<u8>> {
        let e = self.entries.get(i).context("項目不存在")?;
        let mut guard = self
            .reader
            .lock()
            .map_err(|_| anyhow::anyhow!("壓縮檔無法繼續讀取"))?;
        let data = match &mut *guard {
            Reader::Zip(archive) => {
                let f = archive.by_index(e.index)?;
                let mut bytes = Vec::new();
                f.take(e.size + 1).read_to_end(&mut bytes)?;
                bytes
            }
            Reader::Seven(archive) => archive.read_file(&e.name)?,
        };
        ensure!(data.len() as u64 == e.size, "解壓縮長度不符");
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn pdf_renders_distinct_pages_and_thumbnails() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pages.pdf");
        let doc = Album::open(&path).unwrap();
        assert_eq!(doc.names().len(), 2);
        for (index, preview, size, color) in [
            (0, false, [2400, 1600], [0, 255, 0, 255]),
            (1, true, [171, 256], [255, 0, 0, 255]),
            (1, false, [1600, 2400], [255, 0, 0, 255]),
            (0, true, [256, 171], [0, 255, 0, 255]),
        ] {
            let pic = doc.read(index, preview).unwrap();
            assert_eq!(pic.size, size);
            assert_eq!(pic.frames[0].0.get_pixel(size[0] / 2, size[1] / 2).0, color);
        }
        assert!(doc.read(2, false).is_err());
    }
    #[test]
    fn only_valid_images_enter_the_list() {
        for s in [
            "../bad.png",
            "folder/../bad.jpg",
            r"C:\bad.jpg",
            r"\abs.png",
            "data.jpg:unsafe",
            "a.jpg.exe",
            "word.txt",
        ] {
            assert!(!allow(s, 64));
        }
        assert!(!allow("big.jpg", ENTRY_LIMIT + 1));
        assert!(allow("圖/第2頁.JPG", 256));
    }
    #[test]
    fn zip_navigation_uses_indices_and_never_writes_entries() {
        let p = std::env::temp_dir().join(format!("Tiefsee-test-{}.cbz", std::process::id()));
        let mut w = zip::ZipWriter::new(File::create_new(&p).unwrap());
        for name in ["page10.png", "page2.png", "skip.cmd"] {
            w.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(include_bytes!(
                "../../Tests/Tiefsee.Tests/TestData/colors.png"
            ))
            .unwrap();
        }
        w.finish().unwrap();
        let a = Album::open(&p).unwrap();
        assert_eq!(
            a.names(),
            [PathBuf::from("page2.png"), PathBuf::from("page10.png")]
        );
        let Album::Archive(ref archive) = a else {
            panic!("expected ZIP")
        };
        assert_eq!(archive.entries[0].index, 1);
        assert_eq!(a.read(0, false).unwrap().size, [96, 64]);
        assert!(archive.bytes(2).is_err());
        drop(a);
        std::fs::remove_file(p).unwrap();
    }
}
