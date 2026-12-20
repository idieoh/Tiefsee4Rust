//! Fetch a pasted or dropped HTTPS image after user confirmation. No scripts or browser.
use crate::decode::{self, Picture};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::Instant,
};
use windows::{
    Foundation::Uri,
    Win32::{Networking::WinHttp::*, System::WinRT::*},
    core::{HSTRING, w},
};
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(raw: *mut c_void) -> Result<Handle> {
    ensure!(!raw.is_null(), "無法建立 HTTPS 連線");
    Ok(Handle(raw))
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
pub fn valid_link(url: &str) -> bool {
    url.starts_with("https://")
        && url.len() <= 16384
        && !url.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(c,'\\'|'"'|'<'|'>'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        && url[8..]
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|host| !host.is_empty() && host.len() <= 300 && !host.contains('@'))
}
fn address(url: &str) -> Result<(HSTRING, u16, HSTRING)> {
    ensure!(valid_link(url), "網址格式錯誤");
    let uri = Uri::CreateUri(&HSTRING::from(url))?;
    ensure!(
        uri.SchemeName()? == "https" && uri.Password()?.is_empty() && uri.UserName()?.is_empty(),
        "僅支援不含帳密的 HTTPS 圖片網址"
    );
    let host = uri.Host()?;
    ensure!(!host.is_empty(), "找不到主機名稱");
    let port = match uri.Port()? {
        0 | -1 => 443,
        n => u16::try_from(n)?,
    };
    let page = format!("{}{}", uri.Path()?, uri.Query()?);
    Ok((host, port, HSTRING::from(page)))
}
pub fn fetch(url: &str) -> Result<Picture> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
        let _apt = Apartment;
        let (host, port, page) = address(url)?;
        let start = Instant::now();
        let session = handle(WinHttpOpen(
            w!("TiefseeRust"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 10000)?;
        let connection = handle(WinHttpConnect(session.0, &host, port, 0))?;
        let req = handle(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &page,
            None,
            None,
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let flags =
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_REDIRECTS;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&flags.to_ne_bytes()),
        )?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(req.0, null_mut())?;
        let mut status = 0u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&mut status as *mut u32).cast()),
            &mut 4,
            null_mut(),
        )?;
        ensure!(
            status == 200,
            "無法取得圖片，HTTP {status}。請使用圖片的直接網址"
        );
        let mut bytes = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)?;
            if n == 0 {
                break;
            }
            ensure!(
                bytes.len() + n as usize <= 32 * 1024 * 1024,
                "網路圖片超過 32 MiB"
            );
            ensure!(start.elapsed().as_secs() < 30, "下載逾時");
            bytes.extend_from_slice(&buf[..n as usize]);
        }
        let mut pic = decode::in_memory(&bytes, false).context("無法解析網路圖片")?;
        pic.decoder = "HTTPS";
        Ok(pic)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_urls_only() {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        }
        let _apt = Apartment;
        let (host, port, page) = address("https://example.org/art.png?q=42#title").unwrap();
        assert_eq!(host, "example.org");
        assert_eq!(port, 443);
        assert_eq!(page, "/art.png?q=42");
        assert!(address("file:///C:/demo.jpg").is_err());
        assert!(address("https://user:pass@example.org/a.jpg").is_err());
        assert!(address("http://example.org/img.jpg").is_err());
    }
}
