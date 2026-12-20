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
        for (name, detail) in ai_fields(&key, &text) {
            if fields.len() >= 255 || remaining < 4 {
                break;
            }
            let value = detail
                .chars()
                .take(remaining.min(2048) / 4)
                .collect::<String>();
            remaining = remaining.saturating_sub(value.len());
            fields.push((name, value));
        }
        let value: String = text.chars().take(remaining.min(8192)).collect();
        remaining = remaining.saturating_sub(value.len());
        if !value.is_empty() {
            fields.push((key, value));
        }
    };
    if let Ok(data) = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)) {
        if let Some((lat, lon)) = gps(&data) {
            push("GPS 座標".into(), format!("{lat:.6}, {lon:.6}"));
        }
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

fn gps(data: &exif::Exif) -> Option<(f64, f64)> {
    use exif::{In, Tag, Value};
    let coord = |tag, source, positive: &[u8], negative: &[u8]| {
        let Value::Rational(values) = &data.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let Value::Ascii(reference) = &data.get_field(source, In::PRIMARY)?.value else {
            return None;
        };
        let sign = if reference.first()? == negative {
            -1.
        } else if reference.first()? == positive {
            1.
        } else {
            return None;
        };
        let [deg, min, sec] = values.as_slice() else {
            return None;
        };
        let result = sign * (deg.to_f64() + min.to_f64() / 60. + sec.to_f64() / 3600.);
        result.is_finite().then_some(result)
    };
    let lat = coord(Tag::GPSLatitude, Tag::GPSLatitudeRef, b"N", b"S")?;
    let lon = coord(Tag::GPSLongitude, Tag::GPSLongitudeRef, b"E", b"W")?;
    (lat.abs() <= 90. && lon.abs() <= 180.).then_some((lat, lon))
}
fn ai_fields(key: &str, text: &str) -> Fields {
    let mut result = vec![];
    if text.len() > MAX_TEXT {
        return result;
    }
    let key = key.to_ascii_lowercase();
    if key == "parameters" {
        let text = text.replace("\r\n", "\n");
        let Some((p, other)) = text.rsplit_once("\nSteps: ") else {
            return result;
        };
        let (prompt, negative) = p.split_once("\nNegative prompt: ").unwrap_or((p, ""));
        result.push(("A1111 · 提示詞".into(), prompt.into()));
        if !negative.is_empty() {
            result.push(("A1111 · 負面提示詞".into(), negative.into()))
        }
        for pair in format!("Steps: {other}").split(", ").take(32) {
            if let Some((k, v)) = pair.split_once(": ")
                && k.len() < 64
            {
                result.push((format!("A1111 · {k}"), v.into()))
            }
        }
    } else if matches!(
        key.as_str(),
        "comment" | "prompt" | "invokeai_metadata" | "invokeai_graph" | "workflow"
    ) {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
            return result;
        };
        let mut stack = vec![(&json, 0)];
        while let Some((node, depth)) = stack.pop() {
            if depth >= 12 || result.len() >= 48 {
                break;
            }
            let name = match key.as_str() {
                "comment" if json.get("prompt").is_some() || json.get("uc").is_some() => "NovelAI",
                "prompt" | "workflow" => "ComfyUI",
                "invokeai_metadata" | "invokeai_graph" => "InvokeAI",
                _ => break,
            };
            if let Some(map) = node.as_object() {
                for (k, v) in map {
                    if v.is_object() || v.is_array() {
                        stack.push((v, depth + 1));
                        continue;
                    }
                    if matches!(
                        k.as_str(),
                        "positive_prompt"
                            | "negative_prompt"
                            | "prompt"
                            | "text"
                            | "uc"
                            | "seed"
                            | "steps"
                            | "cfg"
                            | "cfg_scale"
                            | "sampler"
                            | "sampler_name"
                            | "scheduler"
                            | "ckpt_name"
                            | "model_name"
                            | "scale"
                            | "denoise"
                            | "width"
                            | "height"
                    ) {
                        let label = match k.as_str() {
                            "uc" | "negative_prompt" => "負面提示詞",
                            "positive_prompt" | "prompt" => "提示詞",
                            _ => k,
                        };
                        result.push((
                            format!("{name} · {label}"),
                            v.as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| v.to_string()),
                        ));
                    }
                }
            } else if let Some(list) = node.as_array() {
                stack.extend(list.iter().take(256).map(|item| (item, depth + 1)));
            }
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generation_metadata_is_local_and_bounded() {
        let a = ai_fields(
            "parameters",
            "sky\nNegative prompt: rain\nSteps: 24, Seed: 71",
        );
        assert!(a.contains(&("A1111 · 負面提示詞".into(), "rain".into())));
        for (key, value, expected) in [
            ("prompt", r#"{"8":{"inputs":{"text":"sky"}}}"#, "ComfyUI"),
            ("Comment", r#"{"prompt":"day","uc":"night"}"#, "NovelAI"),
            (
                "invokeai_metadata",
                r#"{"negative_prompt":"hello","steps":20}"#,
                "InvokeAI",
            ),
        ] {
            assert!(
                ai_fields(key, value)
                    .iter()
                    .any(|(k, _)| k.starts_with(expected))
            )
        }
        assert!(ai_fields("prompt", "not JSON").is_empty());
        assert!(ai_fields("prompt", &" ".repeat(MAX_TEXT + 1)).is_empty());
    }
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
