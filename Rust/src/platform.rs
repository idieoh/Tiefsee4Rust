use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::Controls::Dialogs::*};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

fn hwnd(window: &Window) -> HWND {
    match window.window_handle().unwrap().as_raw() {
        RawWindowHandle::Win32(w) => w.hwnd.get() as HWND,
        _ => null_mut(),
    }
}
pub fn choose(w: &Window, native_only: bool) -> Option<PathBuf> {
    let mut file = [0u16; 32768];
    let patterns = crate::decode::EXT
        .split_whitespace()
        .map(|s| format!("*.{s}"))
        .collect::<Vec<_>>()
        .join(";");
    let patterns = format!("{patterns};*.zip;*.cbz;*.7z;*.cb7;*.pdf");
    let extra = if native_only {
        ""
    } else {
        ";*.mp4;*.webm;*.ogv;*.mkv;*.ai;*.doc;*.docx;*.ppt;*.pptx;*.rar;*.cbr;*.txt;*.md;*.markdown;*.json;*.log;*.csv"
    };
    let filter =
        format!("支援的檔案\0{patterns}{extra}\0圖片、PDF 與壓縮檔\0{patterns}\0所有檔案\0*.*\0\0")
            .encode_utf16()
            .collect::<Vec<_>>();
    // Both UTF-16 buffers remain live while the system dialog owns the pointer.
    unsafe {
        let mut d: OPENFILENAMEW = std::mem::zeroed();
        d.lStructSize = std::mem::size_of_val(&d) as u32;
        d.hwndOwner = hwnd(w);
        d.lpstrFilter = filter.as_ptr();
        d.nFilterIndex = 1;
        d.lpstrFile = file.as_mut_ptr();
        d.nMaxFile = file.len() as u32;
        d.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER | OFN_PATHMUSTEXIST;
        if GetOpenFileNameW(&mut d) == 0 {
            return None;
        }
    }
    let end = file.iter().position(|c| *c == 0)?;
    Some(PathBuf::from(OsString::from_wide(&file[..end])))
}
pub fn blit(window: &Window, screen: &[u32], size: [u32; 2]) {
    let [w, h] = size;
    if w as usize * h as usize != screen.len() {
        return;
    }
    let win = hwnd(window);
    // Top-down, tightly packed BGRA. The buffer stays borrowed until the blit returns.
    unsafe {
        let dc = GetDC(win);
        if dc.is_null() {
            return;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w as i32;
        info.bmiHeader.biHeight = -(h as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        SetDIBitsToDevice(
            dc,
            0,
            0,
            w,
            h,
            0,
            0,
            0,
            h,
            screen.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
        GdiFlush();
        ReleaseDC(win, dc);
    }
}
