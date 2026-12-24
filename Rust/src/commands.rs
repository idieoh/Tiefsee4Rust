use crate::{App, decode::Picture, desk::Command, platform, view::View};
use anyhow::{Context, Result, ensure};
use image::{RgbaImage, imageops};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn transformed(image: std::borrow::Cow<'_, RgbaImage>, v: View) -> RgbaImage {
    let mut im = match v.turns % 4 {
        1 => imageops::rotate90(&*image),
        2 => imageops::rotate180(&*image),
        3 => imageops::rotate270(&*image),
        _ => image.into_owned(),
    };
    if v.flips[0] {
        imageops::flip_horizontal_in_place(&mut im)
    }
    if v.flips[1] {
        imageops::flip_vertical_in_place(&mut im)
    }
    im
}
fn rename(source: &Path, to: &Path) -> Result<()> {
    ensure!(source.is_file() && !source.is_symlink(), "請選擇一般檔案");
    ensure!(
        source.parent() == to.parent() && !to.try_exists()?,
        "目標檔名已存在或目錄不同"
    );
    // MoveFileW is non-replacing, including a collision after try_exists.
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileW(from: *const u16, to: *const u16) -> i32;
    }
    if unsafe { MoveFileW(wide(source).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
fn destination(source: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    ensure!(
        !name.is_empty()
            && !name.ends_with('.')
            && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0'])
            && !name.chars().any(char::is_control),
        "檔名不能為空白或包含路徑及特殊字元"
    );
    let dest = source.with_file_name(name);
    ensure!(
        crate::decode::ext(source) == crate::decode::ext(&dest),
        "請保留副檔名"
    );
    Ok(dest)
}
impl App {
    fn current_path(&self) -> Result<PathBuf> {
        self.path
            .as_ref()
            .filter(|p| p.is_file())
            .cloned()
            .context("請先開啟檔案")
    }
    fn current_frame(&self) -> Result<RgbaImage> {
        let pic = self.picture.as_ref().context("請先開啟圖片")?;
        use std::borrow::Cow;
        let source = if let Some(im) = pic.original() {
            Cow::Borrowed(im)
        } else if let Some(cache) = &pic.preview {
            Cow::Owned(cache.original.load(&self.current_path()?)?)
        } else {
            Cow::Borrowed(pic.frame(self.frame))
        };
        Ok(transformed(source, self.view))
    }
    fn paste(&mut self) -> Result<()> {
        let mut cb = arboard::Clipboard::new()?;
        if let Ok(files) = cb.get().file_list()
            && !files.is_empty()
        {
            drop(cb);
            self.selection(files);
            return Ok(());
        }
        if let Ok(data) = cb.get_image() {
            ensure!(
                data.width.saturating_mul(data.height) <= 64 * 1024 * 1024
                    && data.width > 0
                    && data.height > 0,
                "剪貼簿圖片過大"
            );
            let im = RgbaImage::from_raw(
                data.width as u32,
                data.height as u32,
                data.bytes.into_owned(),
            )
            .context("剪貼簿影像大小錯誤")?;
            drop(cb);
            if !self.may_leave() {
                return Ok(());
            }
            self.clear_content();
            self.view.reset([im.width(), im.height()]);
            self.picture = Some(Picture::single(im, "剪貼簿"));
            self.upload = true;
            self.changed();
            return Ok(());
        }
        let text = cb.get_text().context("剪貼簿沒有圖片、路徑或 HTTPS 網址")?;
        drop(cb);
        let text = text.trim().trim_matches('"');
        if text.starts_with("https://") {
            return self.receive(crate::incoming::Item::Link(text.to_owned()));
        }
        let path = PathBuf::from(text);
        ensure!(
            path.is_absolute() && path.exists(),
            "剪貼簿沒有可開啟的本機路徑"
        );
        self.open(path, true);
        Ok(())
    }
    pub fn receive(&mut self, item: crate::incoming::Item) -> Result<()> {
        use crate::incoming::Item;
        match item {
            Item::Files(files) => {
                self.selection(files);
                return Ok(());
            }
            Item::Link(ref url) => {
                ensure!(crate::remote::valid_link(url), "網址格式錯誤");
                let w = self.window.as_ref().context("找不到視窗")?;
                let mut shown = url.chars().take(340).collect::<String>();
                if shown.len() < url.len() {
                    shown.push('…');
                }
                if !platform::confirm(w, &format!("要連線讀取這張網路圖片嗎？\n{shown}"))
                {
                    return Ok(());
                }
            }
            Item::Png(_) => {}
            Item::Unsupported => anyhow::bail!("拖放內容沒有可讀取的檔案、PNG 或 HTTPS 圖片網址"),
        }
        if !self.may_leave() {
            return Ok(());
        }
        self.clear_content();
        self.notice = if matches!(item, Item::Link(_)) {
            "正在下載圖片…"
        } else {
            "正在載入…"
        }
        .into();
        let generation = self.generation;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| match item {
                Item::Link(url) => crate::remote::fetch(&url),
                Item::Png(bytes) => crate::decode::in_memory(&bytes, false),
                _ => unreachable!(),
            })
            .map_err(|_| "圖片解析失敗".to_owned())
            .and_then(|r| r.map_err(|e| e.to_string()));
            let _ = proxy.send_event(crate::Msg::Remote(generation, result));
        });
        Ok(())
    }
    fn clear_content(&mut self) {
        self.generation += 1;
        self.files.clear();
        self.gallery.reset();
        self.gallery.visible = false;
        self.pos = 0;
        self.paused = false;
        self.round = 0;
        self.menu = false;
        self.help = false;
        self.settings = false;
        self.path = None;
        self.album = None;
        self.picture = None;
        self.detail = None;
        self.next = None;
        self.frame = 0;
        self.meta = None;
        self.message.clear();
        self.desk.doc = None;
        self.desk.video = None;
        self.desk.slide = None;
        self.desk.tool = None;
        self.software.invalidate();
        if let Some(gpu) = &mut self.gpu {
            gpu.clear()
        }
        self.title()
    }
    pub fn command(&mut self, cmd: Command) -> Result<()> {
        use Command::*;
        let w = self.window.as_ref().unwrap().clone();
        match cmd {
            SetPhotoViewer => self.desk.associations.configure(&w),
            RefreshAssociations => self.desk.associations.refresh(),
            Language(i) => {
                crate::language::set(i);
                self.desk.prefs.language = i;
                self.desk.prefs.save()?;
            }
            Paste => self.paste()?,
            DragFile => {
                self.drag = false;
                platform::drag_file(&w, &self.current_path()?)?;
            }
            CopyPath | CopyName | CopyFile => {
                let p = self.current_path()?;
                let mut cb = arboard::Clipboard::new()?;
                match cmd {
                    CopyFile => cb.set().file_list(&[p])?,
                    CopyName => cb.set_text(p.file_name().unwrap_or_default().to_string_lossy())?,
                    _ => cb.set_text(p.to_string_lossy())?,
                }
                self.notice = "已複製到剪貼簿".into()
            }
            CopyImage => {
                let im = self.current_frame()?;
                arboard::Clipboard::new()?.set_image(arboard::ImageData {
                    width: im.width() as usize,
                    height: im.height() as usize,
                    bytes: im.into_raw().into(),
                })?;
                self.notice = "已複製目前影格".into();
            }
            Export => {
                let im = self.current_frame()?;
                if let Some(path) = platform::save_png(&w) {
                    ensure!(crate::decode::ext(&path) == "png", "請使用 .png 副檔名");
                    let mut buf = std::io::Cursor::new(Vec::new());
                    im.write_to(&mut buf, image::ImageFormat::Png)?;
                    crate::document::atomic_write(&path, &buf.into_inner(), None)?;
                    self.notice = "已儲存目前顯示的影格".into();
                }
            }
            Reveal => platform::reveal(&self.current_path()?)?,
            Refresh => self.open(self.current_path()?, true),
            Duplicate => {
                std::process::Command::new(std::env::current_exe()?)
                    .arg(self.current_path()?)
                    .spawn()?;
            }
            Rename | Undo => {
                ensure!(
                    !self.desk.doc.as_ref().is_some_and(|d| d.dirty),
                    "請先儲存文件"
                );
                let source = self.current_path()?;
                let to = if cmd == Rename {
                    destination(&source, &self.desk.rename)?
                } else {
                    let (current, old) = self.desk.undo.as_ref().context("沒有可復原的新檔名")?;
                    ensure!(current == &source, "請先開啟剛重新命名的檔案");
                    old.clone()
                };
                rename(&source, &to)?;
                self.desk.undo = (cmd == Rename).then(|| (to.clone(), source));
                self.open(to, true);
            }
            Recycle => {
                let p = self.current_path()?;
                ensure!(
                    !self.desk.doc.as_ref().is_some_and(|d| d.dirty),
                    "請先儲存文件"
                );
                if platform::confirm(
                    &w,
                    &format!("要將下列檔案移到資源回收筒嗎？\n{}", p.display()),
                ) {
                    platform::recycle(&w, &p)?;
                    let next = if self.album.is_none() {
                        self.files
                            .get(self.pos + 1)
                            .or_else(|| self.files.get(self.pos.wrapping_sub(1)))
                            .cloned()
                    } else {
                        None
                    };
                    self.clear_content();
                    if let Some(next) = next {
                        self.open(next, true);
                    } else if self.gpu_started {
                        self.start_renderer();
                    }
                }
            }
            Bookmark(folder) => {
                let mut p = self.current_path()?;
                if folder {
                    p.pop();
                }
                self.desk.bookmark(p)?;
                self.notice = "已加入收藏".into()
            }
            Visit(i) | Folder(i) => {
                let p = if matches!(cmd, Visit(_)) {
                    self.desk.favorite(i)
                } else {
                    self.desk.folders.get(i).cloned()
                }
                .context("找不到選取項目")?;
                ensure!(p.exists(), "原始路徑不存在");
                self.open(p, true);
            }
            Remove(i) => self.desk.remove(i)?,
            Search(i) => platform::search(&w, i)?,
            Map(i) => {
                let (_, coords) = self
                    .meta
                    .as_ref()
                    .and_then(|f| f.get(i))
                    .filter(|(name, _)| name == "GPS 座標")
                    .context("找不到座標")?;
                platform::map(&w, coords)?;
            }
            Sort(_) | Reverse => {
                ensure!(self.album.is_none(), "文件或壓縮檔使用固定順序");
                let p = &mut self.desk.prefs;
                if let Sort(o) = cmd {
                    p.order = o
                } else {
                    p.reverse = !p.reverse
                }
                p.sort(&mut self.files);
                self.pos = self
                    .files
                    .iter()
                    .position(|p| Some(p) == self.path.as_ref())
                    .unwrap_or(0);
                self.gallery.reset();
                p.save()?;
            }
            Slide => {
                if self.desk.slide.take().is_none() {
                    ensure!(self.files.len() >= 2, "投影片需要兩張以上的圖片");
                    self.desk.slide =
                        Some(Instant::now() + Duration::from_secs(self.desk.prefs.interval));
                    self.desk.tool = None;
                    self.notice = "已開始投影片，按 F5 或 Esc 停止".into();
                }
            }
            Step(by) => {
                let pic = self.picture.as_mut().context("請先開啟動圖")?;
                self.frame = (self.frame as i32 + by).rem_euclid(pic.frames.len() as i32) as usize;
                pic.select_frame(self.frame);
                self.paused = true;
                self.next = None;
                self.upload = true;
            }
            SavePrefs => {
                self.view.pixel = self.desk.prefs.pixel;
                self.light = self.desk.prefs.light;
                self.gallery.columns = self.desk.prefs.columns;
                self.gallery.list = self.desk.prefs.list;
                self.software.invalidate();
                self.desk.prefs.save()?;
                self.notice = "已儲存檢視設定".into();
                self.changed()
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename_cannot_move_or_overwrite() {
        let dir = std::env::temp_dir().join(format!("tiefsee-{}-rename", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let a = dir.join("old.png");
        let b = dir.join("new.png");
        for n in ["../new.png", "..", "x.exe", "x.png:x.png", "a\\b.png"] {
            assert!(destination(&a, n).is_err())
        }
        std::fs::write(&a, b"old").unwrap();
        std::fs::write(&b, b"new").unwrap();
        assert!(rename(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap(), b"new");
        std::fs::remove_file(&b).unwrap();
        rename(&a, &b).unwrap();
        rename(&b, &a).unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"old");
        std::fs::remove_file(&a).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn rendered_frame_applies_orientation() {
        let mut im = RgbaImage::new(2, 1);
        im.put_pixel(0, 0, image::Rgba([10, 20, 30, 255]));
        let mut v = View::default();
        v.rotate();
        v.mirror(1);
        let result = transformed(std::borrow::Cow::Borrowed(&im), v);
        assert_eq!(result.dimensions(), (1, 2));
        assert_eq!(result.get_pixel(0, 1).0, [10, 20, 30, 255]);
    }
}
