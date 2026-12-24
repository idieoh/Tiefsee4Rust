use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::*, UI::Controls::Dialogs::*};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub fn hwnd(window: &Window) -> HWND {
    match window.window_handle().unwrap().as_raw() {
        RawWindowHandle::Win32(w) => w.hwnd.get() as HWND,
        _ => null_mut(),
    }
}
pub fn choose(w: &Window) -> Option<PathBuf> {
    let mut file = [0u16; 32768];
    let patterns = crate::decode::EXT
        .split_whitespace()
        .map(|s| format!("*.{s}"))
        .collect::<Vec<_>>()
        .join(";");
    let patterns = format!("{patterns};*.zip;*.cbz;*.7z;*.cb7;*.pdf");
    let patterns_for = |ext: &str| {
        ext.split_whitespace()
            .map(|s| format!("*.{s}"))
            .collect::<Vec<_>>()
            .join(";")
    };
    let media = patterns_for(crate::video::FORMATS);
    let text = patterns_for(crate::document::FORMATS);
    let filter =
        format!("支援的檔案\0{patterns};{media};{text}\0圖片、PDF 與壓縮檔\0{patterns}\0媒體\0{media}\0文字與文件\0{text}\0所有檔案\0*.*\0\0")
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
pub fn blit(window: &Window, screen: &[u32], w: u32, y: u32) {
    let h = (screen.len() / w as usize) as u32;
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
            y as i32,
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

pub fn save_png(w: &Window) -> Option<PathBuf> {
    let mut file = [0u16; 32768];
    let filter = "PNG 圖片\0*.png\0\0".encode_utf16().collect::<Vec<_>>();
    let ext = "png\0".encode_utf16().collect::<Vec<_>>();
    unsafe {
        let mut d: OPENFILENAMEW = std::mem::zeroed();
        d.lStructSize = std::mem::size_of_val(&d) as u32;
        d.hwndOwner = hwnd(w);
        d.lpstrFilter = filter.as_ptr();
        d.lpstrDefExt = ext.as_ptr();
        d.lpstrFile = file.as_mut_ptr();
        d.nMaxFile = file.len() as u32;
        d.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_EXPLORER | OFN_PATHMUSTEXIST;
        if GetSaveFileNameW(&mut d) == 0 {
            return None;
        }
    }
    Some(PathBuf::from(OsString::from_wide(
        &file[..file.iter().position(|c| *c == 0)?],
    )))
}
pub fn confirm(w: &Window, prompt: &str) -> bool {
    use windows::{
        Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
        core::{HSTRING, w},
    };
    unsafe {
        MessageBoxW(
            HWND(hwnd(w)),
            &HSTRING::from(prompt),
            w!("Tiefsee Rust"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn recycle(w: &Window, path: &std::path::Path) -> anyhow::Result<()> {
    use windows::{
        Win32::{Foundation::HWND, System::Com::*, UI::Shell::*},
        core::HSTRING,
    };
    anyhow::ensure!(path.is_file() && !path.is_symlink(), "請選擇一般檔案");
    unsafe {
        // The drop target shares the UI thread's OLE apartment.
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        op.SetOwnerWindow(HWND(hwnd(w)))?;
        op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOF_ALLOWUNDO)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        op.DeleteItem(&item, None)?;
        op.PerformOperations()?;
        anyhow::ensure!(
            !op.GetAnyOperationsAborted()?.as_bool() && !path.exists(),
            "檔案操作已取消"
        );
    }
    Ok(())
}
pub fn reveal(path: &std::path::Path) -> anyhow::Result<()> {
    use windows::{
        Win32::{System::Com::CoTaskMemFree, UI::Shell::*},
        core::HSTRING,
    };
    unsafe {
        let pidl = ILCreateFromPathW(&HSTRING::from(path.as_os_str()));
        anyhow::ensure!(!pidl.is_null(), "找不到檔案");
        let result = SHOpenFolderAndSelectItems(pidl, None, 0);
        CoTaskMemFree(Some(pidl.cast()));
        result?;
    }
    Ok(())
}
pub const SEARCH: [(&str, &str); 5] = [
    ("Google Lens", "https://lens.google.com/"),
    ("Bing", "https://www.bing.com/visualsearch"),
    ("SauceNAO", "https://saucenao.com/"),
    ("Yandex", "https://yandex.com/images/"),
    ("ascii2d", "https://ascii2d.net/"),
];
pub fn search(w: &Window, index: usize) -> anyhow::Result<()> {
    open_https(w, SEARCH[index].1)
}
pub fn map(w: &Window, coords: &str) -> anyhow::Result<()> {
    let url = map_url(coords)?;
    if confirm(
        w,
        &format!("要在預設瀏覽器將這組拍攝座標傳送給 OpenStreetMap 嗎？\n{coords}"),
    ) {
        open_https(w, &url)?;
    }
    Ok(())
}
fn map_url(coords: &str) -> anyhow::Result<String> {
    let (lat, lon) = coords
        .split_once(',')
        .ok_or_else(|| anyhow::anyhow!("座標格式錯誤"))?;
    let lat = lat.trim().parse::<f64>()?;
    let lon = lon.trim().parse::<f64>()?;
    anyhow::ensure!(lat.abs() <= 90. && lon.abs() <= 180., "座標超出範圍");
    Ok(format!(
        "https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=15/{lat:.6}/{lon:.6}"
    ))
}
pub fn default_apps(w: &Window, targeted: bool) -> anyhow::Result<()> {
    if targeted && open_uri(w, "ms-settings:defaultapps?registeredAppUser=Tiefsee4Rust") {
        return Ok(());
    }
    anyhow::ensure!(
        open_uri(w, "ms-settings:defaultapps"),
        "{}",
        crate::language::tr("請手動開啟 Windows 設定中的預設應用程式")
    );
    Ok(())
}

fn open_https(w: &Window, url: &str) -> anyhow::Result<()> {
    anyhow::ensure!(open_uri(w, url), "無法啟動預設瀏覽器");
    Ok(())
}

fn open_uri(w: &Window, url: &str) -> bool {
    use windows::{
        Win32::{
            Foundation::HWND,
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        },
        core::{HSTRING, w},
    };
    let result = unsafe {
        ShellExecuteW(
            HWND(hwnd(w)),
            w!("open"),
            &HSTRING::from(url),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    result.0 as isize > 32
}

pub fn drag_file(w: &Window, path: &std::path::Path) -> anyhow::Result<()> {
    use windows::{
        Win32::{
            Foundation::HWND,
            System::{
                Com::{CoTaskMemFree, IDataObject},
                Ole::DROPEFFECT_COPY,
            },
            UI::Shell::*,
        },
        core::HSTRING,
    };
    unsafe {
        let pidl = ILCreateFromPathW(&HSTRING::from(path.as_os_str()));
        anyhow::ensure!(!pidl.is_null(), "找不到檔案");
        let data = (|| -> windows::core::Result<IDataObject> {
            let mut child = std::ptr::null_mut();
            let folder: IShellFolder = SHBindToParent(pidl, Some(&mut child))?;
            folder.GetUIObjectOf(HWND(hwnd(w)), &[child], None)
        })();
        CoTaskMemFree(Some(pidl.cast()));
        // Only offer copy. Dragging from the viewer must never move the original.
        SHDoDragDrop(HWND(hwnd(w)), &data?, None, DROPEFFECT_COPY)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn maps_accept_only_coordinates() {
        let url = super::map_url("25.033, 121.5654").unwrap();
        assert!(url.contains("mlat=25.033000&mlon=121.565400"));
        for s in ["NaN, 7", "-91, 1", "1, 1&url=foo", "1000, 1", "a.jpg"] {
            assert!(super::map_url(s).is_err());
        }
    }
}
