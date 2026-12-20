//! Native video with audio. Load MFPlay only when opening a video, so a missing
//! Windows media feature pack cannot prevent the image viewer from starting.
use crate::language::tr;
use crate::{decode, ui::Action};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::c_void,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{BOOL, HWND, SIZE},
        Media::MediaFoundation::*,
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::WindowsAndMessaging::*,
    },
    core::{HRESULT, HSTRING, Interface, PCWSTR, PROPVARIANT, s, w},
};
pub const FORMATS: &str = "mp4 m4v mov mkv webm wmv avi mpg mpeg ogv mp3 wav m4a flac aac wma";
pub fn supported(path: &Path) -> bool {
    let ext = decode::ext(path);
    FORMATS.split_whitespace().any(|s| s == ext)
}

type Create =
    unsafe extern "system" fn(PCWSTR, BOOL, u32, *mut c_void, HWND, *mut *mut c_void) -> HRESULT;
fn factory() -> Result<Create> {
    static CREATE: OnceLock<Option<Create>> = OnceLock::new();
    // This system module stays loaded for the lifetime of the function pointer.
    (*CREATE.get_or_init(|| unsafe {
        let lib = LoadLibraryExW(w!("mfplay.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let proc = GetProcAddress(lib, s!("MFPCreateMediaPlayer"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            Create,
        >(proc))
    }))
    .context("此 Windows 沒有安裝媒體播放元件")
}
struct Child(HWND);
impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
pub struct Player {
    engine: IMFPMediaPlayer,
    child: Child,
    rect: Option<[i32; 4]>,
    opened: Instant,
    pub paused: bool,
    pub position: f64,
    pub duration: f64,
    pub size: [i32; 2],
    volume: f32,
    rate: f32,
    looping: bool,
    ready: bool,
    muted: bool,
    failed: bool,
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe {
            let _ = self.engine.Shutdown();
        }
    }
}
fn seconds(value: PROPVARIANT) -> Result<f64> {
    Ok(u64::try_from(&value)? as f64 / 10_000_000.)
}
impl Player {
    pub fn open(wnd: &winit::window::Window, path: &Path, muted: bool) -> Result<Self> {
        ensure!(path.is_file(), "影片不存在");
        let create = factory()?;
        let name = HSTRING::from(path.as_os_str());
        // All calls and the child HWND stay on the winit UI thread. The typed
        // interface takes ownership of the reference returned by MFPlay.
        unsafe {
            let child = Child(CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED,
                0,
                0,
                1,
                1,
                HWND(crate::platform::hwnd(wnd)),
                None,
                None,
                None,
            )?);
            let mut raw = std::ptr::null_mut();
            create(
                PCWSTR(name.as_ptr()),
                BOOL(1),
                0,
                std::ptr::null_mut(),
                child.0,
                &mut raw,
            )
            .ok()
            .context("無法播放這個媒體格式")?;
            ensure!(!raw.is_null(), "無法初始化 Windows 媒體播放器");
            let engine = IMFPMediaPlayer::from_raw(raw);
            let _ = engine.SetMute(muted);
            Ok(Self {
                engine,
                child,
                rect: None,
                opened: Instant::now(),
                paused: false,
                position: 0.,
                duration: 0.,
                size: [0, 0],
                volume: 1.,
                rate: 1.,
                looping: false,
                ready: false,
                muted,
                failed: false,
            })
        }
    }
    pub fn toggle(&mut self) -> Result<()> {
        unsafe {
            if self.paused {
                if self.duration > 0. && self.position >= self.duration - 0.05 {
                    self.seek(0.)?;
                }
                self.engine.Play()?
            } else {
                self.engine.Pause()?
            }
        }
        self.paused = !self.paused;
        Ok(())
    }
    fn seek(&self, t: f64) -> Result<()> {
        unsafe {
            self.engine.SetPosition(
                &MFP_POSITIONTYPE_100NS,
                &PROPVARIANT::from((t.clamp(0., self.duration) * 10_000_000.) as i64),
            )?;
        }
        Ok(())
    }
    pub fn update(&mut self, rect: Option<[i32; 4]>) -> Result<()> {
        unsafe {
            if self.rect != rect {
                self.rect = rect;
                if let Some([x, y, w, h]) = rect {
                    MoveWindow(self.child.0, x, y, w.max(1), h.max(1), true)?;
                    let _ = ShowWindow(self.child.0, SW_SHOWNOACTIVATE);
                    let _ = self.engine.UpdateVideo();
                } else {
                    let _ = ShowWindow(self.child.0, SW_HIDE);
                }
            }
            if let Ok(state) = self.engine.GetState() {
                if state == MFP_MEDIAPLAYER_STATE_PLAYING {
                    if !self.ready {
                        let _ = self.engine.SetMute(self.muted);
                    }
                    self.ready = true;
                    self.paused = false;
                } else if state == MFP_MEDIAPLAYER_STATE_PAUSED
                    || state == MFP_MEDIAPLAYER_STATE_STOPPED && self.ready
                {
                    if self.looping && !self.paused && state == MFP_MEDIAPLAYER_STATE_STOPPED {
                        self.seek(0.)?;
                        self.engine.Play()?;
                    }
                    self.paused = true;
                }
            }
            if self.duration <= 0.
                && let Ok(t) = self.engine.GetDuration(&MFP_POSITIONTYPE_100NS)
            {
                self.duration = seconds(t).unwrap_or_default()
            }
            if let Ok(t) = self.engine.GetPosition(&MFP_POSITIONTYPE_100NS) {
                self.position = seconds(t).unwrap_or_default()
            }
            if self.size[0] == 0 {
                let mut s = SIZE::default();
                if self.engine.GetNativeVideoSize(Some(&mut s), None).is_ok() {
                    self.size = [s.cx, s.cy];
                }
            }
            self.failed = !self.ready && self.opened.elapsed() > Duration::from_secs(8);
        }
        Ok(())
    }
    pub fn paint(&mut self, ui: &mut egui::Ui, notice: &mut String) -> Option<Action> {
        let mut a = None;
        let check = |r: windows::core::Result<()>, notice: &mut String| {
            if let Err(e) = r {
                *notice = format!("播放控制失敗。{e}")
            }
        };
        ui.horizontal_centered(|ui| {
            if self.failed {
                ui.label(tr("無法播放，請確認 Windows 已支援此編碼"));
                return;
            }
            if ui
                .button(if self.paused {
                    tr("播放")
                } else {
                    tr("暫停")
                })
                .clicked()
            {
                a = Some(Action::Pause)
            }
            let clock = |t: f64| format!("{:02}:{:02}", t as u64 / 60, t as u64 % 60);
            ui.label(format!(
                "{} / {}",
                clock(self.position),
                clock(self.duration)
            ));
            let mut t = self.position;
            ui.spacing_mut().slider_width = (ui.available_width() - 296.).max(60.);
            if ui
                .add(egui::Slider::new(&mut t, 0.0..=self.duration.max(0.01)).show_value(false))
                .changed()
                && let Err(e) = self.seek(t)
            {
                *notice = format!("無法跳轉。{e}")
            }
            if ui.selectable_label(self.muted, tr("靜音")).clicked() {
                self.muted = !self.muted;
                check(unsafe { self.engine.SetMute(self.muted) }, notice);
            }
            ui.spacing_mut().slider_width = 70.;
            if ui
                .add(egui::Slider::new(&mut self.volume, 0.0..=1.).show_value(false))
                .changed()
            {
                check(unsafe { self.engine.SetVolume(self.volume) }, notice)
            }
            if ui.button(format!("{} ×", self.rate)).clicked() {
                let rate = if self.rate >= 2. {
                    0.5
                } else {
                    self.rate + 0.5
                };
                let result = unsafe { self.engine.SetRate(rate) };
                if result.is_ok() {
                    self.rate = rate
                }
                check(result, notice);
            }
            ui.toggle_value(&mut self.looping, tr("循環"));
        });
        a
    }
}
