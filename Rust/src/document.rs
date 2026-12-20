//! Documents are read locally. No HTML, external references or Office macros run.
use crate::language::tr;
use crate::{decode, ui::Action};
use anyhow::{Context, Result, bail, ensure};
use egui::{RichText, ScrollArea, TextEdit};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
pub const FORMATS: &str =
    "txt md markdown json log csv tsv ini xml yaml yml toml css js ts rs html srt ass docx pptx";
const LIMIT: usize = 4 * 1024 * 1024;
pub fn supported(p: &Path) -> bool {
    let ext = decode::ext(p);
    FORMATS.split_whitespace().any(|s| s == ext)
}

pub struct Document {
    text: String,
    original: Vec<u8>,
    pub dirty: bool,
    edit: bool,
    readonly: bool,
    markdown: bool,
    query: String,
    zoom: f32,
}
fn read_bounded(path: &Path) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)?;
    ensure!(data.len() <= LIMIT, "文字檔超過 4 MiB");
    Ok(data)
}
fn decode_text(data: &[u8]) -> Result<String> {
    let s = if data.starts_with(&[255, 254]) || data.starts_with(&[254, 255]) {
        ensure!(data.len().is_multiple_of(2), "UTF-16 資料不完整");
        let units = data[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| {
                if data[0] == 255 {
                    u16::from_le_bytes([b[0], b[1]])
                } else {
                    u16::from_be_bytes([b[0], b[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&units)?
    } else {
        std::str::from_utf8(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data))
            .context("請使用 UTF-8 或含 BOM 的 UTF-16")?
            .to_owned()
    };
    ensure!(!s.contains('\0'), "無法以文字開啟二進位檔案");
    Ok(s)
}
fn extract(xml: &[u8], out: &mut String) -> Result<()> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_reader(xml);
    let mut inside = false;
    loop {
        match reader.read_event()? {
            Event::Start(t) if t.local_name().as_ref() == b"t" => inside = true,
            Event::End(t) if t.local_name().as_ref() == b"t" => inside = false,
            Event::End(t) if t.local_name().as_ref() == b"p" => out.push('\n'),
            Event::Empty(t) => match t.local_name().as_ref() {
                b"tab" => out.push('\t'),
                b"br" => out.push('\n'),
                _ => {}
            },
            Event::Text(t) if inside => out.push_str(&t.xml_content()?),
            Event::CData(t) if inside => out.push_str(&t.decode()?),
            Event::GeneralRef(t) if inside => {
                out.push_str(&quick_xml::escape::unescape(&format!("&{};", t.decode()?))?)
            }
            Event::DocType(_) => bail!("不支援帶有 DTD 的文件"),
            Event::Eof => break,
            _ => {}
        }
        ensure!(out.len() <= LIMIT, "文件內文超過 4 MiB");
    }
    Ok(())
}
fn office(path: &Path, slides: bool) -> Result<String> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(File::open(path)?))?;
    ensure!(z.len() <= 50_000, "文件項目過多");
    let mut names = if slides {
        z.file_names()
            .flatten()
            .filter(|n| {
                n.strip_prefix("ppt/slides/slide")
                    .and_then(|s| s.strip_suffix(".xml"))
                    .is_some_and(|s| s.parse::<u32>().is_ok())
            })
            .map(String::from)
            .collect::<Vec<_>>()
    } else {
        vec![String::from("word/document.xml")]
    };
    ensure!(
        !names.is_empty() && names.len() <= 2000,
        "找不到可預覽的投影片，或頁數超出上限"
    );
    names.sort_by(|a, b| natord::compare(a, b));
    let mut budget = 32 * 1024 * 1024u64;
    let mut result = String::new();
    for (i, name) in names.iter().enumerate() {
        let entry = z.by_name(name)?;
        ensure!(entry.size() <= budget, "Office 文件超過預覽上限");
        let mut xml = Vec::new();
        entry.take(budget + 1).read_to_end(&mut xml)?;
        budget = budget
            .checked_sub(xml.len() as u64)
            .context("Office 文件過大")?;
        if slides {
            result.push_str(&format!("\n—— {} ——\n\n", i + 1))
        }
        extract(&xml, &mut result)?;
    }
    Ok(result)
}
impl Document {
    pub fn open(path: &Path) -> Result<Self> {
        let ext = decode::ext(path);
        let readonly = matches!(ext.as_str(), "docx" | "pptx");
        let original = if readonly {
            Vec::new()
        } else {
            read_bounded(path)?
        };
        let text = if readonly {
            office(path, ext == "pptx")?
        } else {
            decode_text(&original)?.replace("\r\n", "\n")
        };
        Ok(Self {
            text,
            original,
            dirty: false,
            edit: false,
            readonly,
            markdown: matches!(ext.as_str(), "md" | "markdown"),
            query: String::new(),
            zoom: 16.,
        })
    }
    fn encoded(&self) -> Result<Vec<u8>> {
        let raw = decode_text(&self.original)?;
        let crlf = raw.contains("\r\n");
        ensure!(
            !crlf || !raw.replace("\r\n", "").contains('\n'),
            "換行格式混用，請先統一格式再儲存"
        );
        let s = if crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        };
        let mut bytes = Vec::new();
        if self.original.starts_with(&[255, 254]) || self.original.starts_with(&[254, 255]) {
            bytes.extend(&self.original[..2]);
            for c in s.encode_utf16() {
                bytes.extend(if self.original[0] == 255 {
                    c.to_le_bytes()
                } else {
                    c.to_be_bytes()
                });
            }
        } else {
            if self.original.starts_with(b"\xef\xbb\xbf") {
                bytes.extend(b"\xef\xbb\xbf")
            }
            bytes.extend(s.as_bytes());
        }
        ensure!(bytes.len() <= LIMIT, "儲存內容超過 4 MiB");
        Ok(bytes)
    }
    pub fn save(&mut self, path: &Path) -> Result<()> {
        ensure!(!self.readonly, "唯讀文件");
        if !self.dirty {
            return Ok(());
        }
        ensure!(path.symlink_metadata()?.is_file(), "無法覆寫連結");
        let data = self.encoded()?;
        atomic_write(path, &data, Some(&self.original))?;
        self.original = data;
        self.dirty = false;
        Ok(())
    }
    pub fn paint(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            if !self.readonly {
                if ui.selectable_label(self.edit, tr("編輯")).clicked() {
                    self.edit = true
                }
                if ui.selectable_label(!self.edit, tr("預覽")).clicked() {
                    self.edit = false
                }
                if ui
                    .add_enabled(self.dirty, egui::Button::new(tr("儲存  Ctrl+S")))
                    .clicked()
                {
                    action = Some(Action::Save)
                }
            } else {
                ui.label(tr("文件內文 · 唯讀"));
            }
            ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text(tr("篩選文字"))
                    .desired_width(150.),
            );
            if ui.button(tr("清除")).clicked() {
                self.query.clear()
            }
            if ui.button("−").clicked() {
                self.zoom = (self.zoom - 1.).max(11.)
            }
            if ui.button("＋").clicked() {
                self.zoom = (self.zoom + 1.).min(36.)
            }
            ui.label(format!(
                "{}{}",
                self.text.chars().count(),
                if self.dirty {
                    tr(" · 尚未儲存")
                } else {
                    ""
                }
            ));
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt("text-view")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let font = egui::FontId::proportional(self.zoom);
                if self.edit && self.query.is_empty() {
                    if ui
                        .add(
                            TextEdit::multiline(&mut self.text)
                                .id_salt("editor")
                                .desired_width(f32::INFINITY)
                                .desired_rows(24)
                                .font(font)
                                .char_limit(LIMIT),
                        )
                        .changed()
                    {
                        self.dirty = true
                    }
                } else if !self.query.is_empty() {
                    let q = self.query.to_lowercase();
                    for (i, s) in self
                        .text
                        .lines()
                        .enumerate()
                        .filter(|(_, s)| s.to_lowercase().contains(&q))
                        .take(500)
                    {
                        ui.label(RichText::new(format!("{}   {s}", i + 1)).font(font.clone()));
                    }
                } else if self.markdown && self.text.len() <= 256 * 1024 {
                    markdown(ui, &self.text, self.zoom)
                } else {
                    ui.add(
                        egui::Label::new(RichText::new(&self.text).font(font))
                            .wrap()
                            .selectable(true),
                    );
                }
            });
        action
    }
}
pub fn atomic_write(path: &Path, data: &[u8], expected: Option<&[u8]>) -> Result<()> {
    let tmp = path.with_file_name(format!(
        ".tiefsee-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let mut f = File::create_new(&tmp)?;
    let r = (|| -> Result<()> {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        if let Some(original) = expected {
            ensure!(
                read_bounded(path)? == original,
                "檔案已被其他程式變更，已取消覆寫"
            )
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
fn markdown(ui: &mut egui::Ui, text: &str, size: f32) {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let mut line = String::new();
    let mut heading = false;
    let mut code = false;
    for event in Parser::new(text) {
        match event {
            Event::Start(Tag::Heading { .. }) => heading = true,
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::Start(Tag::Item) => line.push_str("•  "),
            Event::Text(s) | Event::Code(s) | Event::Html(s) | Event::InlineHtml(s) => {
                line.push_str(&s)
            }
            Event::SoftBreak | Event::HardBreak => line.push('\n'),
            Event::Rule => {
                ui.separator();
            }
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock,
            ) => {
                if !line.is_empty() {
                    let label = RichText::new(std::mem::take(&mut line)).size(size);
                    let label = if heading {
                        label.strong().size(size * 1.4).color(crate::ui::ACCENT)
                    } else if code {
                        label.code()
                    } else {
                        label
                    };
                    ui.add(egui::Label::new(label).wrap().selectable(true));
                    ui.add_space(5.);
                }
                heading = false;
                code = false;
            }
            _ => {}
        }
    }
    if !line.is_empty() {
        ui.label(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handles_text_without_overwriting_concurrent_edits() {
        let path = std::env::temp_dir().join(format!("tiefsee-{}-edit.md", std::process::id()));
        File::create_new(&path)
            .unwrap()
            .write_all(b"\xef\xbb\xbf# A\r\n")
            .unwrap();
        let mut d = Document::open(&path).unwrap();
        d.text.push_str("測試\n");
        d.dirty = true;
        d.save(&path).unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            "\u{feff}# A\r\n測試\r\n".as_bytes()
        );
        d.dirty = true;
        std::fs::write(&path, b"external").unwrap();
        assert!(d.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"external");
        std::fs::remove_file(path).unwrap();
        assert_eq!(decode_text(&[255, 254, 65, 0]).unwrap(), "A");
        assert!(decode_text(&[0, 1]).is_err());
    }
    #[test]
    fn office_xml_is_text_only() {
        let mut s = String::new();
        extract(
            br#"<w:p><w:t>A &amp; B</w:t><w:tab/><a:t>12</a:t></w:p>"#,
            &mut s,
        )
        .unwrap();
        assert_eq!(s, "A & B\t12\n");
        assert!(extract(b"<!DOCTYPE foo><foo/>", &mut s).is_err());
    }
}
