//! Windows OLE drop target for Explorer files and browser images.
//! Copy bytes during Drop, then defer opening files and showing dialogs until
//! after OLE has returned to the source. Never request a move or execute HTML.
use std::{cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::{
    Win32::{
        Foundation::{HGLOBAL, HWND, POINTL},
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, TYMED_HGLOBAL},
            DataExchange::RegisterClipboardFormatW,
            Memory::{GlobalLock, GlobalSize, GlobalUnlock},
            Ole::*,
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::Shell::{CFSTR_INETURLW, DragQueryFileW, HDROP},
    },
    core::{Result, implement, w},
};

pub enum Item {
    Files(Vec<PathBuf>),
    Png(Vec<u8>),
    Link(String),
    Unsupported,
}
pub struct Apartment;
impl Apartment {
    pub fn init() -> Result<Self> {
        unsafe { OleInitialize(None)? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}

pub struct Registration(HWND);
impl Registration {
    pub fn new(
        window: &winit::window::Window,
        send: impl Fn(Item) -> bool + 'static,
    ) -> Result<Self> {
        let hwnd = HWND(crate::platform::hwnd(window));
        let target = Target::create(send);
        unsafe { RegisterDragDrop(hwnd, &target)? };
        Ok(Self(hwnd))
    }
}
impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            let _ = RevokeDragDrop(self.0);
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Files,
    Png,
    Html,
    Url,
    Moz,
    Text,
}
fn formats() -> [(Kind, u16); 7] {
    unsafe {
        [
            (Kind::Files, CF_HDROP.0),
            (Kind::Png, RegisterClipboardFormatW(w!("PNG")) as u16),
            (Kind::Png, RegisterClipboardFormatW(w!("image/png")) as u16),
            (
                Kind::Html,
                RegisterClipboardFormatW(w!("HTML Format")) as u16,
            ),
            (Kind::Url, RegisterClipboardFormatW(CFSTR_INETURLW) as u16),
            (
                Kind::Moz,
                RegisterClipboardFormatW(w!("text/x-moz-url")) as u16,
            ),
            (Kind::Text, CF_UNICODETEXT.0),
        ]
    }
}
fn format(id: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: id,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}

struct Medium(STGMEDIUM);
impl Drop for Medium {
    fn drop(&mut self) {
        unsafe { ReleaseStgMedium(&mut self.0) }
    }
}
impl Medium {
    fn handle(&self) -> Option<HGLOBAL> {
        if self.0.tymed != TYMED_HGLOBAL.0 as u32 {
            return None;
        }
        let h = unsafe { self.0.u.hGlobal };
        (!h.0.is_null()).then_some(h)
    }
    fn bytes(&self, limit: usize) -> Option<Vec<u8>> {
        let h = self.handle()?;
        unsafe {
            let len = GlobalSize(h);
            if len == 0 || len > limit {
                return None;
            }
            let ptr = GlobalLock(h);
            if ptr.is_null() {
                return None;
            }
            // Copy while locked. The returned data never borrows the medium.
            let data = std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec();
            let _ = GlobalUnlock(h);
            Some(data)
        }
    }
    fn files(&self) -> Option<Item> {
        let h = HDROP(self.handle()?.0);
        let mut files = Vec::new();
        // OLE owns this HDROP. ReleaseStgMedium is the only cleanup required.
        unsafe {
            let count = DragQueryFileW(h, u32::MAX, None);
            if count == 0 || count > 50000 {
                return None;
            }
            let mut budget = 8 * 1024 * 1024usize;
            for idx in 0..count {
                let len = DragQueryFileW(h, idx, None) as usize;
                if len == 0 || len > 32767 {
                    return None;
                }
                budget = budget.checked_sub(len)?;
                let mut buf = vec![0u16; len + 1];
                if DragQueryFileW(h, idx, Some(&mut buf)) as usize != len {
                    return None;
                }
                let path = PathBuf::from(OsString::from_wide(&buf[..len]));
                if !path.is_absolute() {
                    return None;
                }
                files.push(path);
            }
        }
        Some(Item::Files(files))
    }
}

fn link(text: &str) -> Option<String> {
    let url = text.trim();
    crate::remote::valid_link(url).then(|| url.to_string())
}
fn image_link(bytes: &[u8]) -> Option<String> {
    use quick_xml::{Reader, events::Event};
    let html = std::str::from_utf8(bytes.split(|&n| n == 0).next()?).ok()?;
    let mut parser = Reader::from_str(html);
    parser.config_mut().check_end_names = false;
    // Only examine literal img attributes. Ignore links, base URLs and the
    // SourceURL header, which often point at the containing page instead.
    loop {
        match parser.read_event().ok()? {
            Event::Eof => return None,
            Event::Empty(node) | Event::Start(node)
                if node.name().as_ref().eq_ignore_ascii_case(b"img") =>
            {
                for attr in node.html_attributes().flatten() {
                    if attr.key.as_ref().eq_ignore_ascii_case(b"src") {
                        return link(&attr.unescape_value().ok()?);
                    }
                }
            }
            _ => {}
        }
    }
}
fn wide_link(bytes: &[u8], moz: bool) -> Option<String> {
    let wide: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|a| u16::from_le_bytes([a[0], a[1]]))
        .take_while(|n| *n != 0)
        .collect();
    let text = String::from_utf16(&wide).ok()?;
    link(if moz { text.lines().next()? } else { &text })
}
fn read_item(data: &IDataObject, kind: Kind, id: u16) -> Option<Item> {
    let m = Medium(unsafe { data.GetData(&format(id)).ok()? });
    match kind {
        Kind::Files => m.files(),
        Kind::Png => {
            let bytes = m.bytes(32 * 1024 * 1024)?;
            bytes
                .starts_with(b"\x89PNG\r\n\x1a\n")
                .then_some(Item::Png(bytes))
        }
        Kind::Html => image_link(&m.bytes(1024 * 1024)?).map(Item::Link),
        _ => wide_link(&m.bytes(128 * 1024)?, matches!(kind, Kind::Moz)).map(Item::Link),
    }
}

#[implement(IDropTarget)]
struct Target {
    send: Box<dyn Fn(Item) -> bool>,
    accepted: Cell<bool>,
    formats: [(Kind, u16); 7],
}
impl Target {
    fn create(send: impl Fn(Item) -> bool + 'static) -> IDropTarget {
        Self {
            send: Box::new(send),
            accepted: Cell::new(false),
            formats: formats(),
        }
        .into()
    }
}
fn allow_copy(effect: *mut DROPEFFECT, accept: bool) -> bool {
    // OLE supplies an in/out pointer with the source's allowed effects.
    let Some(value) = (unsafe { effect.as_mut() }) else {
        return false;
    };
    *value = if accept {
        *value & DROPEFFECT_COPY
    } else {
        DROPEFFECT_NONE
    };
    *value == DROPEFFECT_COPY
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let accepted = data.is_some_and(|obj| {
            self.formats
                .iter()
                .any(|&(_, id)| id != 0 && unsafe { obj.QueryGetData(&format(id)).is_ok() })
        });
        self.accepted.set(accepted);
        allow_copy(effect, accepted);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        allow_copy(effect, self.accepted.get());
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.accepted.set(false);
        Ok(())
    }
    fn Drop(
        &self,
        data: Option<&IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        if allow_copy(effect, self.accepted.replace(false)) {
            let item = data.and_then(|obj| {
                self.formats
                    .iter()
                    .filter(|(_, id)| *id != 0 && unsafe { obj.QueryGetData(&format(*id)).is_ok() })
                    .find_map(|&(kind, id)| read_item(obj, kind, id))
            });
            let ok = item.is_some();
            let sent = (self.send)(item.unwrap_or(Item::Unsupported));
            allow_copy(effect, ok && sent);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{System::Memory::*, UI::Shell::SHCreateDataObject};
    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect()
    }
    #[test]
    fn browser_sources_are_inert() {
        assert_eq!(image_link(br#"Version:0.9
SourceURL:https://example.org/page
<html><body><!--StartFragment--><a href="https://example.org"><IMG SRC='https://example.org/a.jpg?x=1&amp;y=2'></a><!--EndFragment--></body></html>"#).as_deref(),Some("https://example.org/a.jpg?x=1&y=2"));
        assert_eq!(
            wide_link(&wide("https://example.org/a.png\r\n標題"), true).as_deref(),
            Some("https://example.org/a.png")
        );
        for invalid in [
            "file:///C:/demo.png",
            "http://host/a",
            "https://user@host/a",
            "https://x\nhttps://y",
            "https://host/\u{202e}jpg",
            "javascript:alert(1)",
            "data:image/png;base64,dGVzdA==",
        ] {
            assert!(wide_link(&wide(invalid), false).is_none());
            assert!(image_link(format!("<img src='{invalid}'>").as_bytes()).is_none());
        }
    }
    fn object(id: u16, bytes: &[u8]) -> IDataObject {
        unsafe {
            let data: IDataObject = SHCreateDataObject(None, None, None).unwrap();
            let handle = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len()).unwrap();
            let ptr = GlobalLock(handle);
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast(), bytes.len());
            let _ = GlobalUnlock(handle);
            let mut medium = Medium(STGMEDIUM::default());
            medium.0.tymed = TYMED_HGLOBAL.0 as u32;
            medium.0.u.hGlobal = handle;
            data.SetData(&format(id), &medium.0, true).unwrap();
            std::mem::forget(medium);
            data
        }
    }
    #[test]
    fn windows_drop_copies_files_and_links_without_moving_or_connecting() {
        let _ole = Apartment::init().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let target = Target::create(move |item| tx.send(item).is_ok());
        let files = [r"C:\例子\a.png", r"C:\例子\two words.jpg"];
        let mut list = vec![0u8; 20];
        list[0] = 20;
        list[16] = 1;
        list.extend(wide(&files.join("\0")));
        list.extend([0, 0]);
        let png = include_bytes!("../../Tests/Tiefsee.Tests/TestData/colors.png");
        let url = "https://example.org/測試.png";
        let key = MODIFIERKEYS_FLAGS(0);
        let pt = POINTL::default();
        for (id, bytes) in [
            (CF_HDROP.0, list),
            (CF_UNICODETEXT.0, wide(url)),
            (formats()[1].1, png.to_vec()),
        ] {
            let data = object(id, &bytes);
            let mut effect = DROPEFFECT_MOVE;
            unsafe {
                target.DragEnter(&data, key, pt, &mut effect).unwrap();
                assert_eq!(effect, DROPEFFECT_NONE);
                target.DragLeave().unwrap();
                effect = DROPEFFECT_MOVE | DROPEFFECT_COPY;
                target.DragEnter(&data, key, pt, &mut effect).unwrap();
                assert_eq!(effect, DROPEFFECT_COPY);
                target.Drop(&data, key, pt, &mut effect).unwrap();
                assert_eq!(effect, DROPEFFECT_COPY);
            }
        }
        assert!(matches!(rx.try_recv(),Ok(Item::Files(v)) if v==files.map(PathBuf::from)));
        assert!(matches!(rx.try_recv(),Ok(Item::Link(s)) if s==url));
        assert!(matches!(rx.try_recv(),Ok(Item::Png(b)) if b.starts_with(png)));
    }
}
