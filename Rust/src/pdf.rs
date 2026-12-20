//! Windows.Data.Pdf is activated only for PDF files. Keep the WinRT apartment
//! and its document on one worker until the viewer drops its last page request.
use crate::decode;
use anyhow::{Context, Result, ensure};
use std::{path::Path, sync::mpsc, thread};
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::{
        StorageFile,
        Streams::{DataReader, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // Only created after a successful RoInitialize on this worker.
        unsafe { RoUninitialize() }
    }
}

struct Request {
    index: u32,
    preview: bool,
    reply: mpsc::Sender<Result<Vec<u8>>>,
}
pub struct Document {
    pages: usize,
    requests: mpsc::Sender<Request>,
}

impl Document {
    pub fn open(path: &Path) -> Result<Self> {
        let path = std::path::absolute(path)?;
        let (init, ready) = mpsc::channel();
        let (requests, work) = mpsc::channel::<Request>();
        thread::Builder::new().name("pdf".into()).spawn(move || {
            let open = || -> Result<_> {
                // This new thread has no other COM apartment.
                unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
                let apartment = Apartment;
                let file =
                    StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.get()?;
                let document = PdfDocument::LoadFromFileAsync(&file)?
                    .get()
                    .context("無法讀取 PDF，請確認檔案未加密且格式正確")?;
                let pages = document.PageCount()? as usize;
                ensure!((1..=10_000).contains(&pages), "PDF 頁數超出預覽範圍");
                Ok((apartment, document, pages))
            };
            let (_apartment, document, pages) = match open() {
                Ok(value) => value,
                Err(error) => {
                    let _ = init.send(Err(error));
                    return;
                }
            };
            if init.send(Ok(pages)).is_err() {
                return;
            }
            for job in work {
                let _ = job.reply.send(render(&document, job.index, job.preview));
            }
        })?;
        let pages = ready.recv().context("無法啟動 Windows PDF 預覽")??;
        Ok(Self { pages, requests })
    }
    pub fn pages(&self) -> usize {
        self.pages
    }

    pub fn read(&self, index: usize, preview: bool) -> Result<decode::Picture> {
        ensure!(index < self.pages, "PDF 頁碼超出範圍");
        let (reply, result) = mpsc::channel();
        self.requests
            .send(Request {
                index: index as u32,
                preview,
                reply,
            })
            .map_err(|_| anyhow::anyhow!("PDF 預覽已結束"))?;
        let bytes = result.recv().context("PDF 預覽中斷")??;
        let mut picture = decode::in_memory(&bytes, preview)?;
        picture.decoder = "Windows PDF";
        picture.limited = true;
        Ok(picture)
    }
}

fn render(document: &PdfDocument, index: u32, preview: bool) -> Result<Vec<u8>> {
    let page = document.GetPage(index)?;
    let stream = InMemoryRandomAccessStream::new()?;
    let result = (|| -> Result<()> {
        let s = page.Size()?;
        ensure!(
            s.Width.is_finite() && s.Height.is_finite() && s.Width > 0.0 && s.Height > 0.0,
            "PDF 頁面尺寸無效"
        );
        let side = if preview { 256.0 } else { 2400.0 };
        let dimension = |value: f32| (value / s.Width.max(s.Height) * side).round().max(1.0) as u32;
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(dimension(s.Width))?;
        opts.SetDestinationHeight(dimension(s.Height))?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)?.get()?;
        Ok(())
    })();
    page.Close()?;
    result?;
    let len = stream.Size()?;
    ensure!(
        (1..=64 * 1024 * 1024).contains(&len),
        "PDF 頁面大小超出上限"
    );
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    ensure!(
        reader.LoadAsync(len as u32)?.get()? == len as u32,
        "PDF 頁面資料不完整"
    );
    let mut bytes = vec![0; len as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}
