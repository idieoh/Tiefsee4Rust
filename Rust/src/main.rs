#![windows_subsystem = "windows"]
mod decode;
mod gpu;
mod platform;
mod settings;
mod software;
mod ui;
mod view;

use decode::{Picture, Region};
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
    Device(u64, wgpu::Instance),
    Ready(u64, Result<Box<Gpu>, String>),
    Loaded(u64, Result<Picture, String>),
    Files(u64, Vec<PathBuf>),
    Detail(u64, Region, Option<image::RgbaImage>),
}
enum Work {
    Open(u64, PathBuf, bool),
    Crop(u64, PathBuf, Region),
}
fn worker(proxy: EventLoopProxy<Msg>) -> mpsc::Sender<Work> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(mut job) = rx.recv() {
            for newer in rx.try_iter() {
                job = newer
            }
            match job {
                Work::Open(n, path, scan) => {
                    let result = std::panic::catch_unwind(|| decode::read(&path))
                        .map_err(|_| "圖片解碼失敗".to_owned())
                        .and_then(|r| r.map_err(|e| e.to_string()));
                    if proxy.send_event(Msg::Loaded(n, result)).is_err() {
                        break;
                    }
                    if scan {
                        let _ = proxy.send_event(Msg::Files(n, decode::siblings(&path)));
                    }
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
    window: Option<Arc<Window>>,
    software: software::Software,
    settings: bool,
    note: &'static str,
    ctx: egui::Context,
    ui: Option<egui_winit::State>,
    epoch: u64,
    gpu: Option<Box<Gpu>>,
    cpu_only: bool,
    path: Option<PathBuf>,
    files: Vec<PathBuf>,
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
        Self {
            software: Default::default(),
            settings: false,
            note: "設定會自動儲存，下次開啟時沿用",
            worker: worker(proxy.clone()),
            proxy,
            window: None,
            ctx: Default::default(),
            ui: None,
            epoch: 0,
            gpu: None,
            cpu_only: std::env::var_os("TIEFSEE_CPU").is_some()
                || (!settings::gpu() && std::env::var_os("TIEFSEE_BENCH").is_none()),
            path: None,
            files: vec![],
            pos: 0,
            generation: 0,
            picture: None,
            message: String::new(),
            view: View::default(),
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
            light: false,
            full: false,
            started,
            benchmark: std::env::var_os("TIEFSEE_BENCH").is_some(),
            shown: false,
            finished: false,
        }
    }
    fn reset_ui(&mut self) {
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
        let epoch = self.epoch;
        self.gpu = None;
        self.reset_ui();
        if !self.cpu_only {
            let proxy = self.proxy.clone();
            thread::spawn(move || {
                let result = std::panic::catch_unwind(Gpu::instance);
                let _ = proxy.send_event(match result {
                    Ok(i) => Msg::Device(epoch, i),
                    Err(_) => Msg::Ready(epoch, Err("GPU initialization failed".into())),
                });
            });
        }
        self.title();
        self.changed();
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
            w.set_title(&format!(
                "{title}Tiefsee Rust{}",
                if self.cpu_only { "    ·    CPU" } else { "" }
            ));
        }
    }
    fn open(&mut self, p: PathBuf, scan: bool) {
        let p = std::path::absolute(&p).unwrap_or(p);
        self.generation += 1;
        self.message = "正在載入圖片…".into();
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
        let _ = self.worker.send(Work::Open(self.generation, p, scan));
        self.redraw()
    }
    fn go(&mut self, i: usize) {
        if let Some(p) = self.files.get(i).cloned() {
            self.pos = i;
            self.open(p, false)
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
        let screen = [s.width.max(1), s.height.saturating_sub(bars).max(1)];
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
        if let Some(p) = &self.picture {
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
            self.upload = true;
            self.play();
            self.redraw()
        }
    }
    fn action(&mut self, a: Action) {
        use Action::*;
        let w = self.window.as_ref().unwrap();
        match a {
            Open => {
                if let Some(p) = platform::choose(w) {
                    self.open(p, true)
                }
                return;
            }
            Prev | Next => {
                let n = self.files.len();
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
                self.help = !self.help;
                self.settings = false
            }
            Settings => {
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
        use Action::*;
        use Action::{Help, Open, Pause};
        use KeyCode::*;
        let a = match k {
            KeyS => Settings,
            Escape if self.settings => Settings,
            Escape if self.help => Help,
            Escape if self.full => Full,
            Escape => {
                el.exit();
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
        let pic = self.picture.as_ref();
        let img = pic.map(|p| &p.frames[self.frame].0);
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
        let info = if let Some(p) = pic {
            let ext = decode::ext(self.path.as_ref().unwrap()).to_uppercase();
            let badge = if p.limited {
                "  ·  預覽"
            } else if self.detail.is_some() {
                "  ·  局部原圖"
            } else if p.tiled {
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
        let panel = ui::Panel {
            texture,
            v: self.view,
            empty: self.path.is_none(),
            message: &self.message,
            info,
            index,
            backend,
            settings: self.settings,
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
        let mut out = self
            .ctx
            .run(state.take_egui_input(&w), |ctx| action = panel.paint(ctx));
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
            let frame = self.software.paint(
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
            );
            platform::blit(&w, frame, size);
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
                    self.log(&format!(
                        "CPU readback {:?}",
                        self.software.sample(size, top + self.view.screen[1] / 2)
                    ));
                }
                el.exit()
            }
        }
        if let Some(a) = action {
            self.action(a)
        }
    }
}
impl ApplicationHandler<Msg> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attr = Window::default_attributes()
            .with_theme(Some(Theme::Dark))
            .with_title("Tiefsee Rust")
            .with_inner_size(LogicalSize::new(1120., 760.))
            .with_min_inner_size(LogicalSize::new(690., 400.));
        let w = Arc::new(el.create_window(attr).unwrap());
        self.window = Some(w.clone());
        self.title();
        self.layout();
        self.log("window");
        self.start_renderer();
        w.request_redraw();
    }
    fn user_event(&mut self, _: &ActiveEventLoop, msg: Msg) {
        match msg {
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
            Msg::Ready(epoch, Err(e)) if epoch == self.epoch => self.fail_gpu(&e),
            Msg::Loaded(n, r) if n == self.generation => match r {
                Ok(pic) => {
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
            Msg::Files(n, v) if n == self.generation => {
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
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::DroppedFile(p) => self.open(p, true),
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
                let p = [position.x as f32, position.y as f32 - top];
                if self.drag {
                    self.view.pan[0] += p[0] - self.mouse[0];
                    self.view.pan[1] += p[1] - self.mouse[1];
                    self.view.clamp();
                    self.changed()
                }
                self.mouse = p;
            }
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. } => self.drag = false,
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.drag = state.is_pressed()
                    && !self.settings
                    && !self.help
                    && self.picture.is_some()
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
                if !self.settings && !self.help && self.picture.is_some() =>
            {
                let by = match delta {
                    MouseScrollDelta::LineDelta(_, d) => d,
                    MouseScrollDelta::PixelDelta(d) => d.y as f32 / 100.,
                };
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
        let time = [self.idle, self.next, self.repaint, deadline]
            .into_iter()
            .flatten()
            .min();
        el.set_control_flow(time.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
fn inspect(path: &Path) {
    match decode::read(path) {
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
    let event_loop = EventLoop::<Msg>::with_user_event().build()?;
    let mut app = App::new(event_loop.create_proxy(), start);
    if let Some(p) = arg {
        app.open(p.into(), !app.benchmark)
    }
    event_loop.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests;
