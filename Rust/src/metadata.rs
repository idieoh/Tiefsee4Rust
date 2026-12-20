//! Read metadata only on request. No network requests, map tiles, or remote content.
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};
pub type Fields = Vec<(String, String)>;
const LIMIT: u64 = 32 * 1024 * 1024;
const MAX_TEXT: usize = 64 * 1024;

pub fn file(path: &Path) -> Fields {
    let mut fields = vec![("路徑".into(), path.display().to_string())];
    if let Ok(mut f) = File::open(path) {
        if let Ok(m) = f.metadata() {
            fields.push(("檔案大小".into(), format!("{} bytes", m.len())))
        }
        let mut bytes = Vec::new();
        if f.by_ref().take(LIMIT).read_to_end(&mut bytes).is_ok() {
            fields.extend(parse(&bytes));
        }
    }
    fields
}
pub fn parse(bytes: &[u8]) -> Fields {
    let mut fields = Vec::new();
    let mut remaining = MAX_TEXT;
    let mut push = |key: String, text: String| {
        if remaining == 0 || fields.len() >= 256 {
            return;
        }
        let value: String = text.chars().take(remaining.min(8192)).collect();
        remaining = remaining.saturating_sub(value.len());
        if !value.is_empty() {
            fields.push((key, value));
        }
    };
    if let Ok(data) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) {
        for f in data.fields().take(256) {
            if matches!(f.value,exif::Value::Undefined(ref d,_) if d.len()>8192) {
                continue;
            }
            push(
                f.tag.to_string(),
                f.display_value().with_unit(&data).to_string(),
            )
        }
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_limits(png::Limits {
            bytes: 8 * 1024 * 1024,
        });
        if let Ok(mut reader) = decoder.read_info() {
            // finish() also parses metadata stored after the image data.
            let _ = reader.finish();
            let info = reader.info();
            for c in info.uncompressed_latin1_text.iter().take(32) {
                push(c.keyword.clone(), c.text.chars().take(8192).collect());
            }
            for mut c in info.compressed_latin1_text.iter().take(32).cloned() {
                if c.decompress_text_with_limit(MAX_TEXT).is_ok()
                    && let Ok(s) = c.get_text()
                {
                    push(c.keyword, s)
                }
            }
            for mut c in info.utf8_text.iter().take(32).cloned() {
                if c.decompress_text_with_limit(MAX_TEXT).is_ok()
                    && let Ok(s) = c.get_text()
                {
                    push(c.keyword, s)
                }
            }
        }
    }
    fields
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_and_png() {
        let fields = parse(include_bytes!(
            "../../Tests/Tiefsee.Tests/TestData/metadata-exif.jpg"
        ));
        assert!(fields.iter().any(|(_, s)| s.contains("Test Camera")));
        assert!(fields.iter().any(|(k, _)| k.contains("GPSLatitude")));
        let png = parse(include_bytes!(
            "../../Tests/Tiefsee.Tests/TestData/metadata-xmp.png"
        ));
        assert!(png.iter().any(|(_, s)| s.contains("XMP Camera")));
        assert!(parse(b"bad image").is_empty());
    }
}
