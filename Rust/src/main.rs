#![windows_subsystem = "windows"]
mod archive;
mod associations;
mod commands;
mod controls;
mod decode;
mod desk;
mod document;
mod gallery;
mod gpu;
mod icons;
mod incoming;
mod language;
mod metadata;
mod pdf;
mod platform;
mod quicklook;
mod remote;
mod settings;
mod software;
mod ui;
mod video;
mod view;

use decode::{Picture, Region};
use desk::{Desk, Workspace};
use gpu::Gpu;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use ui::Action;
use view::View;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, Theme, Window, WindowId},
};

enum Msg {
    Drop(incoming::Item),
    Document(u64, Result<document::Document, String>),
    Video(u64),
    Remote(u64, Result<Picture, String>),
    Folder(u64, Vec<PathBuf>),
    Meta(u64, metadata::Fields),
    Album(u64, Result<Arc<archive::Album>, String>),
    Thumbnail(u64, usize, Option<image::RgbaImage>),
    Device(u64, wgpu::Instance),
    Ready(u64, Result<Box<Gpu>, String>),
    Loaded(u64, Result<Picture, String>),
    Original(u64, Result<image::RgbaImage, String>),
    Files(u64, Vec<PathBuf>),
    Detail(u64, Region, Option<image::RgbaImage>),
}
enum Work {
    Open(u64, PathBuf, bool),
    Entry(u64, Arc<archive::Album>, usize),
    Crop(u64, PathBuf, Region),
    Original(u64, PathBuf, decode::Original),
}
fn worker(proxy: EventLoopProxy<Msg>) -> mpsc::Sender<Work> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            for newer in rx.try_iter() {
                job = newer
            }
            match job {
                Work::Open(n, path, _) if path.is_dir() => {
                    let _ = proxy.send_event(Msg::Folder(n, decode::siblings(&path)));
                }
                Work::Open(n, path, _) if document::supported(&path) => {
                    let doc = std::panic::catch_unwind(|| document::Document::open(&path))
                        .map_err(|_| "文件讀取失敗".to_owned())
                        .and_then(|r| r.map_err(|e| e.to_string()));
                    let _ = proxy.send_event(Msg::Document(n, doc));
                }
                Work::Open(n, path, _) if video::supported(&path) => {
                    let _ = proxy.send_event(Msg::Video(n));
                }
                Work::Open(n, path, _) if archive::supported(&path) => {
                    let album = std::panic::catch_unwind(|| archive::Album::open(&path))
                        .map_err(|_| "文件或壓縮檔無法讀取".to_owned())
                        .and_then(|r| r.map(Arc::new).map_err(|e| e.to_string()));
                    let _ = proxy.send_event(Msg::Album(n, album));
                }
                Work::Entry(n, album, i) => {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        album.read(i, false)
                    }))
                    .map_err(|_| "圖片解碼失敗".to_owned())
                    .and_then(|r| r.map_err(|e| e.to_string()));
                    let _ = proxy.send_event(Msg::Loaded(n, result));
                }
                Work::Open(n, path, scan) => {
                    let result = std::panic::catch_unwind(|| decode::for_view(&path))
                        .map_err(|_| "圖片解碼失敗".to_owned())
                        .and_then(|r| r.map_err(|e| e.to_string()));
                    if proxy.send_event(Msg::Loaded(n, result)).is_err() {
                        break;
                    }
                    if scan {
                        let _ = proxy.send_event(Msg::Files(n, decode::siblings(&path)));
                    }
                }
                Work::Original(n, path, source) => {
                    let result = source.load(&path).map_err(|e| e.to_string());
                    let _ = proxy.send_event(Msg::Original(n, result));
                }
                Work::Crop(n, path, r) => {
                    let _ = proxy.send_event(Msg::Detail(n, r, decode::crop(&path, r).ok()));
                }
            }
        }
    });
    tx
}
struct App {
    proxy: EventLoopProxy<Msg>,
    worker: mpsc::Sender<Work>,
    drop_target: Option<incoming::Registration>,
    window: Option<Arc<Window>>,
    software: software::Software,
    settings: bool,
    menu: bool,
    desk: Desk,
    quick: quicklook::Preview,
    meta: Option<metadata::Fields>,
    gallery: gallery::Gallery,
    ctrl: bool,
    notice: String,
    note: &'static str,
    ctx: egui::Context,
    ui: Option<egui_winit::State>,
    epoch: u64,
    gpu: Option<Box<Gpu>>,
    cpu_only: bool,
    gpu_started: bool,
    backend: wgpu::Backends,
    path: Option<PathBuf>,
    files: Vec<PathBuf>,
    album: Option<Arc<archive::Album>>,
    pos: usize,
    generation: u64,
    picture: Option<Picture>,
    message: String,
    view: View,
    mouse: [f32; 2],
    drag: bool,
    last_click: Option<(Instant, [f32; 2])>,
    paused: bool,
    frame: usize,
    round: u32,
    next: Option<Instant>,
    idle: Option<Instant>,
    repaint: Option<Instant>,
    detail: Option<(Region, image::RgbaImage)>,
    requested: Option<Region>,
    upload: bool,
    help: bool,
    light: bool,
    full: bool,
    started: Instant,
    benchmark: bool,
    shown: bool,
    finished: bool,
}
impl App {
    fn new(proxy: EventLoopProxy<Msg>, started: Instant) -> Self {
        let desk = Desk::default();
        language::set(desk.prefs.language);
        let light = desk.prefs.light;
        let view = View {
            pixel: desk.prefs.pixel,
            ..Default::default()
        };
        let mut gallery = gallery::Gallery::default();
        gallery.list = desk.prefs.list;
        gallery.columns = desk.prefs.columns;
        Self {
            software: Default::default(),
            settings: false,
            menu: false,
            desk,
            quick: Default::default(),
            meta: None,
            gallery,
            ctrl: false,
            notice: String::new(),
            drop_target: None,
            note: "設定會自動儲存，下次開啟時沿用",
            worker: worker(proxy.clone()),
            proxy,
            window: None,
            ctx: Default::default(),
            ui: None,
            epoch: 0,
            gpu: None,
            gpu_started: false,
            backend: wgpu::Backends::DX12,
            cpu_only: std::env::var_os("TIEFSEE_CPU").is_some()
                || (std::env::var_os("TIEFSEE_BENCH").is_none() && !settings::gpu()),
            path: None,
            files: vec![],
            album: None,
            pos: 0,
            generation: 0,
            picture: None,
            message: String::new(),
            view,
            mouse: [0.; 2],
            drag: false,
            last_click: None,
            paused: false,
            frame: 0,
            round: 0,
            next: None,
            idle: None,
            repaint: None,
            detail: None,
            requested: None,
            upload: false,
            help: false,
            light,
            full: false,
            started,
            benchmark: std::env::var_os("TIEFSEE_BENCH").is_some(),
            shown: false,
            finished: false,
        }
    }
    fn reset_ui(&mut self) {
        self.gallery.reset();
        self.upload = true;
        self.software = Default::default();
        self.ctx = Default::default();
        let w = self.window.as_ref().unwrap();
        self.ui = Some(egui_winit::State::new(
            self.ctx.clone(),
            egui::ViewportId::ROOT,
            w.as_ref(),
            Some(w.scale_factor() as f32),
            Some(Theme::Dark),
            None,
        ));
        ui::fonts(&self.ctx);
    }
    fn start_renderer(&mut self) {
        self.epoch += 1;
        self.gpu = None;
        self.gpu_started = false;
        self.backend = wgpu::Backends::DX12;
        self.reset_ui();
        self.title();
        self.changed();
    }
    fn start_gpu_for_image(&mut self) {
        if self.picture.is_some() && !self.cpu_only && !self.gpu_started {
            self.gpu_started = true;
            let epoch = self.epoch;
            let proxy = self.proxy.clone();
            // Do not load two sets of drivers to select one adapter.
            let backend = self.backend;
            thread::spawn(move || {
                let result = std::panic::catch_unwind(|| Gpu::instance(backend));
                let _ = proxy.send_event(match result {
                    Ok(i) => Msg::Device(epoch, i),
                    Err(_) => Msg::Ready(epoch, Err("GPU initialization failed".into())),
                });
            });
        }
    }
    fn fail_gpu(&mut self, err: &str) {
        self.log(err);
        self.cpu_only = true;
        self.note = "無法使用 GPU，已切換到 CPU";
        self.start_renderer();
    }
    fn log(&self, s: &str) {
        if self.benchmark {
            println!("{:.2}\t{}", self.started.elapsed().as_secs_f64() * 1000., s);
        }
    }
    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw()
        }
    }
    fn title(&self) {
        if let Some(w) = &self.window {
            let title = self
                .path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| format!("{}    —    ", n.to_string_lossy()))
                .unwrap_or_default();
            let title = if self.album.is_some()
                && let Some(label) = self.files.get(self.pos)
            {
                format!("{}    —    {title}", label.display())
            } else {
                title
            };
            w.set_title(&format!(
                "{title}Tiefsee Rust{}",
                if self.cpu_only { "    ·    CPU" } else { "" }
            ));
        }
    }
    fn selection(&mut self, files: Vec<PathBuf>) {
        if files.len() == 1 {
            self.open(files.into_iter().next().unwrap(), !self.benchmark);
            return;
        }
        if files.is_empty() {
            return;
        }
        if files.iter().all(|f| decode::supported(f) && !f.is_dir()) {
            if !self.may_leave() {
                return;
            }
            self.desk.doc = None;
            self.desk.slide = None;
            self.album = None;
            self.gallery.reset();
            self.files = files;
            self.go(0);
            self.gallery.toggle();
        } else {
            self.notice = "多選瀏覽僅支援圖片，請單獨開啟文件或影片".into();
            self.redraw();
        }
    }
    fn may_leave(&self) -> bool {
        !self.desk.doc.as_ref().is_some_and(|d| d.dirty)
            || self
                .window
                .as_ref()
                .is_some_and(|w| platform::confirm(w, "文件尚未儲存，確定要捨棄變更嗎？"))
    }
    fn open(&mut self, p: PathBuf, scan: bool) {
        if scan && !supported(&p) {
            self.notice = "無法開啟此格式，請選擇支援的檔案".into();
            self.redraw();
            return;
        }
        if !self.may_leave() {
            return;
        }
        self.desk.doc = None;
        self.desk.video = None;
        self.desk.tool = None;
        self.desk.problem.clear();
        if scan {
            self.desk.slide = None;
        }
        self.menu = false;
        self.notice.clear();
        self.meta = None;
        self.settings = false;
        self.gallery.visible = false;
        if scan {
            self.album = None;
            self.gallery.reset()
        }
        let p = std::path::absolute(&p).unwrap_or(p);
        self.generation += 1;
        self.message = "正在載入…".into();
        self.software.invalidate();
        self.picture = None;
        self.detail = None;
        self.requested = None;
        self.next = None;
        self.frame = 0;
        self.paused = false;
        self.round = 0;
        self.drag = false;
        self.idle = None;
        self.help = false;
        if scan {
            self.files.clear();
            self.pos = 0
        }
        self.path = Some(p.clone());
        self.title();
        if let Some(g) = self.gpu.as_mut() {
            g.clear()
        }
        let job = if let Some(album) = &self.album {
            Work::Entry(self.generation, album.clone(), self.pos)
        } else {
            Work::Open(self.generation, p, scan)
        };
        let _ = self.worker.send(job);
        self.redraw()
    }
    fn go(&mut self, i: usize) {
        if let Some(p) = self.files.get(i).cloned() {
            self.pos = i;
            self.gallery.focus();
            let source = if self.album.is_some() {
                self.path.clone().unwrap()
            } else {
                p
            };
            self.open(source, false)
        }
    }
    fn changed(&mut self) {
        self.idle = Some(Instant::now() + Duration::from_millis(100));
        if self.detail.take().is_some() {
            self.upload = true
        }
        self.requested = None;
        self.redraw()
    }
    fn refine(&mut self) {
        self.idle = None;
        if let (Some(pic), Some(path)) = (&mut self.picture, &self.path) {
            let need = pic.needs_original(self.view.zoom, self.view.pixel);
            if let Some(cache) = &mut pic.preview {
                if need && cache.full.is_none() && !cache.pending {
                    cache.pending = self
                        .worker
                        .send(Work::Original(
                            self.generation,
                            path.clone(),
                            cache.original,
                        ))
                        .is_ok();
                } else if !need && cache.full.take().is_some() {
                    self.upload = true;
                }
            }
        }
        if let (Some(pic), Some(path)) = (&self.picture, &self.path)
            && pic.tiled
            && self.view.zoom * pic.size[0] as f32 > pic.frames[0].0.width() as f32
            && let Some(r) = self.view.region()
            && self.requested != Some(r)
        {
            self.requested = Some(r);
            let _ = self
                .worker
                .send(Work::Crop(self.generation, path.clone(), r));
        }
        self.redraw()
    }
    fn layout(&mut self) -> u32 {
        let w = self.window.as_ref().unwrap();
        let s = w.inner_size();
        let dpi = w.scale_factor();
        let top = if self.full {
            0
        } else {
            (ui::TOP as f64 * dpi).round() as u32
        };
        let bars = if self.full {
            0
        } else {
            top + (ui::BOTTOM as f64 * dpi).round() as u32
        };
        let rail =
            !self.full && self.files.len() > 1 && !self.gallery.visible && self.desk.prefs.strip;
        if self.gallery.rail != rail {
            self.gallery.focus();
            self.gallery.rail = rail;
        }
        let left = if rail {
            (ui::STRIP as f64 * dpi).round() as u32
        } else {
            0
        };
        let screen = [
            s.width.saturating_sub(left).max(1),
            s.height.saturating_sub(bars).max(1),
        ];
        if screen != self.view.screen {
            self.view.resize(screen);
            self.changed()
        }
        top
    }
    fn play(&mut self) {
        self.next = None;
        if let Some(p) = &self.picture
            && p.frames.len() > 1
            && !self.paused
        {
            self.next = Some(Instant::now() + p.frames[self.frame].1)
        }
    }
    fn tick(&mut self) {
        if let Some(p) = &mut self.picture {
            self.frame += 1;
            if self.frame == p.frames.len() {
                self.round += 1;
                if p.loops.is_some_and(|n| self.round >= n) {
                    self.frame -= 1;
                    self.paused = true
                } else {
                    self.frame = 0
                }
            }
            p.select_frame(self.frame);
            self.upload = true;
            self.play();
            self.redraw()
        }
    }
    fn action(&mut self, a: Action) {
        use Action::*;
        let w = self.window.as_ref().unwrap().clone();
        if !matches!(a, Run(_) | Tool(_) | Pause | Dismiss | Save | Pick(_)) {
            self.desk.tool = None;
        }
        if !matches!(a, Gallery | GallerySort | GalleryLayout | Dismiss) {
            self.gallery.visible = false;
        }
        if !matches!(a, Details | Run(desk::Command::Map(_))) {
            self.meta = None;
        }
        match a {
            Details => {
                self.menu = false;
                self.settings = false;
                self.help = false;
                self.drag = false;
                if self.meta.take().is_none()
                    && let Some(path) = self.path.clone()
                {
                    self.meta = Some(Vec::new());
                    let source = self.album.clone();
                    let i = self.pos;
                    let proxy = self.proxy.clone();
                    let generation = self.generation;
                    thread::spawn(move || {
                        let fields =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match source
                                .as_deref()
                            {
                                Some(archive::Album::Pdf(doc)) => vec![
                                    ("PDF 文件".into(), path.display().to_string()),
                                    ("頁碼".into(), format!("{} / {}", i + 1, doc.pages())),
                                ],
                                Some(archive::Album::Archive(a)) => {
                                    let mut result =
                                        vec![("壓縮檔".into(), path.display().to_string())];
                                    if let Ok(bytes) = a.bytes(i) {
                                        result.extend(metadata::parse(&bytes));
                                    }
                                    result
                                }
                                None => metadata::file(&path),
                            }))
                            .unwrap_or_else(|_| vec![("錯誤".into(), "讀取中繼資料失敗".into())]);
                        let _ = proxy.send_event(Msg::Meta(generation, fields));
                    });
                }
                self.redraw();
                return;
            }
            Gallery | GallerySort | GalleryLayout => {
                self.menu = false;
                self.settings = false;
                self.help = false;
                self.drag = false;
                match a {
                    GallerySort => self.gallery.reverse(),
                    GalleryLayout => self.gallery.layout(),
                    _ => self.gallery.toggle(),
                }
                self.redraw();
                return;
            }
            Pick(i) => {
                self.go(i);
                return;
            }
            Tools => {
                self.menu = !self.menu;
                self.settings = false;
                self.help = false;
                self.drag = false;
                self.redraw();
                return;
            }
            Dismiss => {
                self.notice.clear();
                self.redraw();
                return;
            }
            Tool(t) => {
                self.menu = false;
                self.help = false;
                self.settings = false;
                self.drag = false;
                self.desk.show(t, self.path.as_deref());
                self.redraw();
                return;
            }
            Run(cmd) => {
                self.menu = false;
                self.notice.clear();
                if let Err(e) = self.command(cmd) {
                    self.notice = format!("{e}");
                }
                self.redraw();
                return;
            }
            Save => {
                if let (Some(doc), Some(path)) = (&mut self.desk.doc, &self.path) {
                    self.notice = match doc.save(path) {
                        Ok(()) => "檔案已儲存".into(),
                        Err(e) => format!("{e}"),
                    };
                    self.redraw();
                } else if self.picture.is_some() {
                    self.action(Run(desk::Command::Export))
                }
                return;
            }
            MirrorX | MirrorY => {
                self.view.mirror(usize::from(a == MirrorY));
                self.menu = false;
            }
            CounterClockwise => {
                for _ in 0..3 {
                    self.view.rotate()
                }
                self.menu = false;
            }
            ResetView => {
                self.view.reset(self.view.image);
                self.menu = false;
            }
            Pin => {
                self.view.pinned = !self.view.pinned;
                w.set_window_level(if self.view.pinned {
                    winit::window::WindowLevel::AlwaysOnTop
                } else {
                    winit::window::WindowLevel::Normal
                });
                self.menu = false;
            }
            Open => {
                self.menu = false;
                if let Some(p) = platform::choose(&w) {
                    self.open(p, true)
                }
                return;
            }
            Prev | Next => {
                let n = self.files.len();
                if !self.desk.prefs.wrap
                    && (a == Next && self.pos + 1 >= n || a == Prev && self.pos == 0)
                {
                    self.desk.slide = None;
                    return;
                }
                if n > 1 {
                    self.go((self.pos + if a == Next { 1 } else { n - 1 }) % n)
                }
                return;
            }
            Fit => self.view.autofit(),
            Actual => self.view.actual(),
            Rotate => self.view.rotate(),
            ZoomIn | ZoomOut => self.view.scale(
                if a == ZoomIn { 1.25 } else { 0.8 },
                self.view.screen.map(|s| s as f32 * 0.5),
            ),
            Pixel => self.view.pixel = !self.view.pixel,
            Full => {
                self.full = !self.full;
                w.set_fullscreen(self.full.then_some(Fullscreen::Borderless(None)));
                self.layout();
            }
            Background => self.light = !self.light,
            Help => {
                self.menu = false;
                self.help = !self.help;
                self.settings = false
            }
            Settings => {
                self.menu = false;
                self.settings = !self.settings;
                self.help = false;
                self.redraw();
                return;
            }
            ToggleGpu => {
                self.cpu_only = !self.cpu_only;
                self.note = if settings::save_gpu(!self.cpu_only).is_ok() {
                    "設定已儲存"
                } else {
                    "無法儲存設定，僅本次生效"
                };
                self.start_renderer();
                return;
            }
            Pause => {
                if let Some(v) = &mut self.desk.video {
                    if let Err(e) = v.toggle() {
                        self.notice = e.to_string()
                    }
                    self.redraw();
                    return;
                }
                self.paused = !self.paused;
                if !self.paused {
                    self.round = 0
                }
                self.play()
            }
        }
        self.changed()
    }
    fn key(&mut self, k: KeyCode, el: &ActiveEventLoop) {
        use crate::desk::{Command as C, Tool as T};
        use Action::*;
        use Action::{Help, Open, Pause};
        use KeyCode::*;
        if self.quick.child {
            if k == Escape {
                el.exit()
            }
            return;
        }
        if self.ctrl && k == KeyS && self.desk.doc.is_some() {
            self.action(Save);
            return;
        }
        if self.ctx.wants_keyboard_input() && k != Escape {
            return;
        }
        if !self.ctrl
            && let Some(a) = self.desk.prefs.controls.key(k)
        {
            self.action(a);
            return;
        }
        let a = match k {
            KeyV if self.ctrl => Run(C::Paste),
            KeyC if self.ctrl && self.picture.is_some() && self.meta.is_none() => Run(C::CopyImage),
            KeyS if self.ctrl => Save,
            KeyD if self.ctrl => Tool(T::Favorites),
            KeyZ if self.ctrl => Run(C::Undo),
            F5 => Run(C::Slide),
            Delete if self.desk.doc.is_none() => Run(C::Recycle),
            KeyO if self.ctrl => Open,
            KeyS => Settings,
            KeyM => Tools,
            KeyH => MirrorX,
            KeyV => MirrorY,
            KeyL => CounterClockwise,
            KeyI => Details,
            KeyG => Gallery,
            F2 => Tool(T::Files),
            F4 => Tool(T::Panels),
            Escape if self.desk.slide.is_some() => Run(C::Slide),
            Escape if !self.notice.is_empty() => Dismiss,
            Escape if self.menu => Tools,
            Escape if self.desk.tool.is_some() => Tool(self.desk.tool.unwrap()),
            Escape if self.meta.is_some() => Details,
            Escape if self.gallery.visible => Gallery,
            Escape if self.settings => Settings,
            Escape if self.help => Help,
            Escape if self.full => Full,
            Escape => {
                if self.may_leave() {
                    el.exit();
                }
                return;
            }
            KeyO => Open,
            ArrowLeft | PageUp => Prev,
            ArrowRight | PageDown => Next,
            Home => {
                self.go(0);
                return;
            }
            End => {
                self.go(self.files.len().saturating_sub(1));
                return;
            }
            Digit1 | Numpad1 => Actual,
            Digit0 | Numpad0 | KeyF => Fit,
            KeyR => Rotate,
            KeyP => Pixel,
            KeyB => Background,
            Equal | NumpadAdd => ZoomIn,
            Minus | NumpadSubtract => ZoomOut,
            Space => Pause,
            F11 => Full,
            F1 => Help,
            _ => return,
        };
        self.action(a)
    }
    fn draw(&mut self, el: &ActiveEventLoop) {
        let top = self.layout();
        let w = self.window.as_ref().unwrap().clone();
        let s = w.inner_size();
        if s.width == 0 || s.height == 0 {
            return;
        }
        self.start_gpu_for_image();
        let pic = self.picture.as_ref();
        let img = pic.map(|p| p.original().unwrap_or_else(|| p.frame(self.frame)));
        let animated = pic.is_some_and(|p| p.frames.len() > 1);
        let hq = self.idle.is_none() && (!animated || self.paused);
        let src = self.detail.as_ref().map(|(_, i)| i).or(img);
        let region = self.detail.as_ref().map(|d| d.0);
        if self.upload {
            self.software.invalidate();
            if let (Some(g), Some(im)) = (&mut self.gpu, src)
                && let Err(e) = g.upload(im)
            {
                self.fail_gpu(&e.to_string());
                return;
            }
            self.upload = false;
        }
        let texture = if let Some(g) = self.gpu.as_mut() {
            g.filter(self.view, hq, region)
        } else {
            src.map(|_| software::PHOTO)
        };
        let backend = self.gpu.as_ref().map_or("CPU", |g| g.name.as_str());
        let info = if let Some(v) = &self.desk.video {
            format!(
                "{} × {}    ·    Windows Media Foundation",
                v.size[0], v.size[1]
            )
        } else if self.desk.doc.is_some() {
            self.path
                .as_deref()
                .map(|p| decode::ext(p).to_uppercase())
                .unwrap_or_default()
        } else if let Some(p) = pic {
            let display_path = if self.album.is_some() {
                &self.files[self.pos]
            } else {
                self.path.as_deref().unwrap_or(Path::new("剪貼簿.png"))
            };
            let ext = decode::ext(display_path).to_uppercase();
            let badge = if p.limited {
                "  ·  預覽"
            } else if self.detail.is_some() {
                "  ·  局部原圖"
            } else if p.tiled || (p.preview.is_some() && p.original().is_none()) {
                "  ·  大圖預覽"
            } else if animated {
                "  ·  動畫"
            } else {
                ""
            };
            format!(
                "{} × {}    ·    {}    ·    {}{}",
                p.size[0], p.size[1], ext, p.decoder, badge
            )
        } else {
            String::new()
        };
        let index = if self.files.is_empty() {
            String::new()
        } else {
            format!("{} / {}", self.pos + 1, self.files.len())
        };
        let occupied = self.settings
            || self.menu
            || self.meta.is_some()
            || self.help
            || self.desk.tool.is_some()
            || self.gallery.visible;
        if !self.desk.problem.is_empty() {
            self.notice = std::mem::take(&mut self.desk.problem);
        }
        if let Some(video) = &mut self.desk.video {
            let height = self.view.screen[1] as i32 - (48. * w.scale_factor()) as i32;
            if let Err(e) =
                video.update((!occupied).then_some([0, top as i32, s.width as i32, height]))
            {
                self.notice = e.to_string()
            }
        }
        let panel = ui::Panel {
            texture,
            v: self.view,
            empty: self.path.is_none() && self.picture.is_none(),
            message: &self.message,
            info,
            index,
            backend,
            settings: self.settings,
            menu: self.menu,
            meta: self.meta.as_deref(),
            notice: &self.notice,
            note: self.note,
            cpu: self.cpu_only,
            software: self.gpu.is_none(),
            animated,
            paused: self.paused,
            full: self.full,
            light: self.light,
            help: self.help,
            hq,
        };
        let state = self.ui.as_mut().unwrap();
        let mut action = None;
        let mut out = self.ctx.run(state.take_egui_input(&w), |ctx| {
            action = panel.paint(
                ctx,
                Some(Workspace {
                    gallery: &mut self.gallery,
                    files: &self.files,
                    pos: self.pos,
                    desk: &mut self.desk,
                    path: self.path.as_deref(),
                    frame: self.frame,
                    count: pic.map_or(0, |p| p.frames.len()),
                    album: self.album.is_some(),
                }),
            )
        });
        self.gallery
            .schedule(&self.files, &self.proxy, self.album.as_ref());
        state.handle_platform_output(&w, std::mem::take(&mut out.platform_output));
        self.repaint = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .and_then(|vp| Instant::now().checked_add(vp.repaint_delay))
            .filter(|d| d.duration_since(Instant::now()) < Duration::from_secs(30));
        let size = [s.width, s.height];
        if let Some(g) = self.gpu.as_mut() {
            if let Err(e) = g.present(&self.ctx, out, size) {
                self.fail_gpu(&format!("present error {e}"));
                return;
            }
        } else {
            self.software.render(
                &self.ctx,
                out,
                software::Scene {
                    source: src,
                    region,
                    view: self.view,
                    hq,
                    light: self.light,
                    top,
                    size,
                },
                |y, frame| platform::blit(&w, frame, s.width, y),
            );
        }
        if self.benchmark
            && let Some(v) = &self.desk.video
            && v.position > 0.
            && v.size[0] > 0
        {
            self.log(&format!(
                "media {}x{} {:.3}/{:.3}",
                v.size[0], v.size[1], v.position, v.duration
            ));
            el.exit();
        }
        if self.benchmark && self.desk.doc.is_some() {
            self.log("document paint");
            el.exit();
        }
        if texture.is_some() && !self.shown {
            self.log(if self.gpu.is_none() {
                "CPU paint"
            } else {
                "GPU present"
            });
            self.shown = true;
        }
        if texture.is_some() && hq && !self.finished && (self.cpu_only || self.gpu.is_some()) {
            self.finished = true;
            self.log(if self.cpu_only {
                "CPU high quality"
            } else {
                "GPU high quality submitted"
            });
            if self.benchmark {
                if let Some(gpu) = &self.gpu {
                    self.log(&format!("GPU readback {:?}", gpu.sample()));
                } else {
                    self.log(&format!("CPU readback {:?}", self.software.sample()));
                }
                el.exit()
            }
        }
        if !self.quick.child
            && let Some(a) = action
        {
            self.action(a)
        }
    }
}
impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        use winit::platform::windows::WindowAttributesExtWindows;
        let attr = Window::default_attributes()
            .with_drag_and_drop(false)
            .with_active(!self.quick.child && !self.benchmark)
            .with_window_level(if self.quick.child {
                winit::window::WindowLevel::AlwaysOnTop
            } else {
                winit::window::WindowLevel::Normal
            })
            .with_theme(Some(Theme::Dark))
            .with_window_icon(icons::window_icon())
            .with_title("Tiefsee Rust")
            .with_inner_size(LogicalSize::new(1120., 760.))
            .with_min_inner_size(LogicalSize::new(690., 400.));
        let w = Arc::new(el.create_window(attr).unwrap());
        if !self.quick.child && !self.benchmark {
            let proxy = self.proxy.clone();
            match incoming::Registration::new(&w, move |item| {
                proxy.send_event(Msg::Drop(item)).is_ok()
            }) {
                Ok(target) => self.drop_target = Some(target),
                Err(e) => self.notice = format!("無法啟用拖放。{e}"),
            }
        }
        self.window = Some(w.clone());
        self.title();
        self.layout();
        self.log("window");
        self.start_renderer();
        w.request_redraw();
    }
    fn user_event(&mut self, _: &ActiveEventLoop, msg: Msg) {
        match msg {
            Msg::Drop(item) if !self.quick.child => {
                if let Err(e) = self.receive(item) {
                    self.notice = e.to_string();
                }
            }
            Msg::Remote(n, r) if n == self.generation => {
                self.notice.clear();
                match r {
                    Ok(pic) => {
                        self.view.reset(pic.size);
                        self.picture = Some(pic);
                        self.upload = true;
                        self.changed();
                        self.play();
                    }
                    Err(err) => self.notice = err,
                }
            }
            Msg::Document(n, result) if n == self.generation => match result {
                Ok(doc) => self.desk.doc = Some(doc),
                Err(e) => self.message = e,
            },
            Msg::Video(n) if n == self.generation => {
                if let (Some(w), Some(p)) = (&self.window, &self.path) {
                    match video::Player::open(w, p, self.benchmark || self.quick.child) {
                        Ok(player) => self.desk.video = Some(player),
                        Err(e) => self.message = e.to_string(),
                    }
                }
            }
            Msg::Meta(n, fields) if n == self.generation && self.meta.is_some() => {
                self.meta = Some(fields)
            }
            Msg::Folder(n, files) if n == self.generation => {
                if files.is_empty() {
                    self.message = "資料夾中沒有支援的圖片".into()
                } else {
                    self.files = files;
                    self.desk.prefs.sort(&mut self.files);
                    self.go(0);
                    self.gallery.toggle();
                }
            }
            Msg::Album(n, result) if n == self.generation => match result {
                Ok(album) => {
                    self.files = album.names();
                    self.album = Some(album);
                    self.go(0);
                }
                Err(e) => self.message = format!("無法預覽。{e}"),
            },
            Msg::Thumbnail(epoch, index, image) => {
                self.gallery.accept(&self.ctx, epoch, index, image)
            }
            Msg::Device(epoch, instance) if epoch == self.epoch => {
                // winit only exposes the Win32 window handle on the event loop thread.
                let surface = instance.create_surface(self.window.as_ref().unwrap().clone());
                let proxy = self.proxy.clone();
                thread::spawn(move || {
                    let gpu = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let surface = surface.map_err(|e| e.to_string())?;
                        pollster::block_on(Gpu::new(instance, surface))
                            .map(Box::new)
                            .map_err(|e| format!("{e:#}"))
                    }))
                    .unwrap_or_else(|_| Err("GPU device failed".into()));
                    let _ = proxy.send_event(Msg::Ready(epoch, gpu));
                });
            }
            Msg::Ready(epoch, Ok(g)) if epoch == self.epoch => {
                self.log(&format!("GPU {}", g.name));
                let proxy = self.proxy.clone();
                g.watch(move |error| {
                    let _ = proxy.send_event(Msg::Ready(epoch, Err(error)));
                });
                self.gpu = Some(g);
                self.reset_ui();
                self.redraw()
            }
            Msg::Ready(epoch, Err(e)) if epoch == self.epoch => {
                if self.gpu.is_none()
                    && self.backend == wgpu::Backends::DX12
                    && std::env::var_os("TIEFSEE_DX12").is_none()
                {
                    self.log(&e);
                    self.backend = wgpu::Backends::VULKAN;
                    self.gpu_started = false;
                    self.start_gpu_for_image();
                } else {
                    self.fail_gpu(&e)
                }
            }
            Msg::Loaded(n, r) if n == self.generation => match r {
                Ok(pic) => {
                    if self.benchmark && self.album.is_some() {
                        self.log(&format!(
                            "page {} {}x{}",
                            self.pos + 1,
                            pic.size[0],
                            pic.size[1]
                        ));
                    }
                    self.log("decode");
                    self.view.reset(pic.size);
                    self.picture = Some(pic);
                    self.upload = true;
                    self.changed();
                    self.play()
                }
                Err(e) => {
                    self.log(&e);
                    self.message = e
                }
            },
            Msg::Original(n, result) if n == self.generation => {
                if let Some(pic) = &mut self.picture {
                    let need = pic.needs_original(self.view.zoom, self.view.pixel);
                    if let Some(cache) = &mut pic.preview {
                        cache.pending = false;
                        if need {
                            match result {
                                Ok(img) => {
                                    cache.full = Some(img);
                                    self.upload = true;
                                }
                                Err(e) => self.notice = format!("只能顯示預覽 · {e}"),
                            }
                        }
                    }
                }
            }
            Msg::Files(n, mut v) if n == self.generation => {
                self.desk.prefs.sort(&mut v);
                self.pos = v
                    .iter()
                    .position(|p| Some(p) == self.path.as_ref())
                    .unwrap_or(0);
                self.files = v
            }
            Msg::Detail(n, r, Some(im)) if n == self.generation && self.requested == Some(r) => {
                self.detail = Some((r, im));
                self.upload = true
            }
            _ => return,
        }
        self.redraw()
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // Sample the requested frame without taking keyboard focus or letting
        // incidental desktop input change the page, open dialogs or edit data.
        if self.benchmark
            && !matches!(
                event,
                WindowEvent::CloseRequested
                    | WindowEvent::RedrawRequested
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
            )
        {
            return;
        }
        let w = self.window.as_ref().unwrap();
        let top = if self.full {
            0.
        } else {
            ui::TOP * w.scale_factor() as f32
        };
        if let Some(state) = &mut self.ui
            && state.on_window_event(w, &event).repaint
        {
            w.request_redraw()
        }
        match event {
            WindowEvent::CloseRequested => {
                if self.may_leave() {
                    el.exit()
                }
            }
            WindowEvent::ModifiersChanged(m) => self.ctrl = m.state().control_key(),
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state: ElementState::Pressed,
                ..
            } => self.action(Action::Tools),
            WindowEvent::MouseInput {
                button: button @ (MouseButton::Back | MouseButton::Forward | MouseButton::Middle),
                state: ElementState::Pressed,
                ..
            } => {
                let index = match button {
                    MouseButton::Back => 6,
                    MouseButton::Forward => 7,
                    _ => 8,
                };
                if let Some(a) = self.desk.prefs.controls.action(index) {
                    self.action(a)
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.layout();
                self.redraw()
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if let PhysicalKey::Code(code) = event.physical_key
                    && (!event.repeat
                        || matches!(
                            code,
                            KeyCode::ArrowRight
                                | KeyCode::ArrowLeft
                                | KeyCode::Minus
                                | KeyCode::Equal
                        ))
                {
                    self.key(code, el)
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let left = if self.gallery.rail {
                    ui::STRIP * w.scale_factor() as f32
                } else {
                    0.
                };
                let p = [position.x as f32 - left, position.y as f32 - top];
                if self.drag {
                    self.view.pan[0] += p[0] - self.mouse[0];
                    self.view.pan[1] += p[1] - self.mouse[1];
                    self.view.clamp();
                    self.changed()
                }
                self.mouse = p;
            }
            WindowEvent::Focused(true) if self.desk.tool == Some(desk::Tool::Associations) => {
                self.desk.associations.refresh();
                self.redraw();
            }
            WindowEvent::Focused(false) => {
                self.drag = false;
                self.ctrl = false;
            }
            WindowEvent::CursorLeft { .. } => self.drag = false,
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.drag = state.is_pressed()
                    && !self.settings
                    && !self.menu
                    && !self.gallery.visible
                    && self.desk.tool.is_none()
                    && self.meta.is_none()
                    && !self.help
                    && self.picture.is_some()
                    && self.mouse[0] >= 0.
                    && self.mouse[1] >= 0.
                    && self.mouse[1] < self.view.screen[1] as f32;
                if self.drag {
                    let now = Instant::now();
                    if self.last_click.is_some_and(|(t, p)| {
                        now.duration_since(t).as_millis() < 330
                            && (p[0] - self.mouse[0]).hypot(p[1] - self.mouse[1]) < 5.
                    }) {
                        self.action(if self.view.fit {
                            Action::Actual
                        } else {
                            Action::Fit
                        });
                        self.last_click = None;
                    } else {
                        self.last_click = Some((now, self.mouse))
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if !self.settings
                    && !self.menu
                    && !self.gallery.visible
                    && self.desk.tool.is_none()
                    && self.meta.is_none()
                    && !self.help
                    && self.mouse[0] >= 0.
                    && self.picture.is_some() =>
            {
                let by = match delta {
                    MouseScrollDelta::LineDelta(_, d) => d,
                    MouseScrollDelta::PixelDelta(d) => d.y as f32 / 100.,
                };
                if self.desk.prefs.controls.wheel_browse && !self.ctrl {
                    if by != 0. {
                        self.action(if by > 0. { Action::Prev } else { Action::Next })
                    }
                    return;
                }
                self.view.scale(1.2_f32.powf(by.clamp(-8., 8.)), self.mouse);
                self.changed()
            }
            WindowEvent::RedrawRequested => self.draw(el),
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if self.idle.is_some_and(|t| now >= t) {
            self.refine()
        }
        if self.next.is_some_and(|t| now >= t) {
            self.tick()
        }
        if self.repaint.is_some_and(|t| now >= t) {
            self.repaint = None;
            self.redraw()
        }
        let deadline = self
            .benchmark
            .then_some(self.started + Duration::from_secs(12));
        if deadline.is_some_and(|t| now >= t) {
            el.exit();
            return;
        }
        if self.desk.slide.is_some_and(|at| now >= at) {
            self.desk.slide = Some(now + Duration::from_secs(self.desk.prefs.interval));
            if !self.menu
                && !self.settings
                && !self.help
                && self.desk.tool.is_none()
                && !self.gallery.visible
            {
                self.action(Action::Next)
            }
        }
        if self
            .quick
            .update(self.desk.prefs.quicklook && !self.benchmark, now)
        {
            el.exit();
            return;
        }
        let time = [
            self.quick.poll,
            self.idle,
            self.next,
            self.repaint,
            deadline,
            self.desk.slide,
        ]
        .into_iter()
        .flatten()
        .min();
        el.set_control_flow(time.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
fn supported(path: &Path) -> bool {
    decode::supported(path)
        || archive::supported(path)
        || document::supported(path)
        || video::supported(path)
        || path.is_dir()
}
fn inspect(path: &Path) {
    let result = if archive::supported(path) {
        archive::Album::open(path).and_then(|a| a.read(0, false))
    } else {
        decode::read(path)
    };
    match result {
        Ok(i) => {
            let im = &i.frames[0].0;
            let c = im.get_pixel(im.width() / 2, im.height() / 2);
            println!(
                "{}\t{}x{}\t{}\t{}\t{}\t{:?}",
                path.file_name().unwrap().to_string_lossy(),
                i.size[0],
                i.size[1],
                i.frames.len(),
                i.decoder,
                i.limited,
                c.0
            )
        }
        Err(e) => println!("{}\tERROR\t{e}", path.display()),
    }
}
fn main() -> anyhow::Result<()> {
    let start = Instant::now();
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    if arg.as_deref() == Some(std::ffi::OsStr::new("--inspect")) {
        for file in args {
            inspect(&std::path::absolute(&file)?)
        }
        return Ok(());
    }
    let quick = arg.as_deref() == Some(std::ffi::OsStr::new("--quick-look"));
    let files = arg
        .filter(|a| a != "--native" && !quick)
        .into_iter()
        .chain(args)
        .map(PathBuf::from)
        .collect();
    let _ole = incoming::Apartment::init()?;
    let event_loop = EventLoop::<Msg>::with_user_event().build()?;
    let mut app = App::new(event_loop.create_proxy(), start);
    app.quick.child = quick;
    app.selection(files);
    event_loop.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests;
