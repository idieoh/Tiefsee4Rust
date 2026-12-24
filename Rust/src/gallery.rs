//! Virtualized native contact sheet. At most one thumbnail decode is in flight.
//! After a scroll the next request comes from the new visible range.
use crate::language::tr;
use crate::{Msg, decode, ui::Action};
use egui::{
    Align2, Color32, FontId, Pos2, Rect, ScrollArea, Sense, TextureHandle, Ui, UiBuilder, pos2,
    vec2,
};
use std::{collections::HashMap, path::PathBuf, sync::mpsc, thread};
use winit::event_loop::EventLoopProxy;

// Keep all visible thumbnails, but expire offscreen ones earlier in
// the narrow filmstrip. Each cached 256px square costs up to 256 KiB.
const GRID_CACHE: usize = 48;
const RAIL_CACHE: usize = 16;
const ACCENT: Color32 = Color32::from_rgb(0, 200, 255);
struct Job {
    epoch: u64,
    index: usize,
    path: PathBuf,
    album: Option<std::sync::Arc<crate::archive::Album>>,
}
#[derive(Default)]
pub struct Gallery {
    pub visible: bool,
    pub rail: bool,
    pub list: bool,
    pub columns: usize,
    descending: bool,
    jump: bool,
    epoch: u64,
    cache: HashMap<usize, Option<TextureHandle>>,
    tx: Option<mpsc::Sender<Job>>,
    busy: bool,
    wanted: Option<usize>,
}

impl Gallery {
    pub fn reset(&mut self) {
        self.epoch += 1;
        self.cache.clear();
        self.wanted = None;
        self.jump = true;
    }
    pub fn focus(&mut self) {
        self.jump = true;
    }
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        self.jump = self.visible;
    }
    pub fn layout(&mut self) {
        self.list = !self.list;
        self.jump = true;
    }
    pub fn reverse(&mut self) {
        self.descending = !self.descending;
        self.jump = true;
    }
    pub fn schedule(
        &mut self,
        files: &[PathBuf],
        proxy: &EventLoopProxy<Msg>,
        album: Option<&std::sync::Arc<crate::archive::Album>>,
    ) {
        if (!self.visible && !self.rail) || self.busy {
            return;
        }
        let Some(index) = self.wanted.take() else {
            return;
        };
        let Some(path) = files.get(index) else {
            return;
        };
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel::<Job>();
            let proxy = proxy.clone();
            thread::spawn(move || {
                while let Ok(j) = rx.recv() {
                    let preview = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        if let Some(album) = j.album {
                            album
                                .read(j.index, true)
                                .ok()
                                .map(|mut p| p.frames.swap_remove(0).0)
                        } else {
                            decode::thumbnail(&j.path)
                        }
                    }))
                    .ok()
                    .flatten();
                    if proxy
                        .send_event(Msg::Thumbnail(j.epoch, j.index, preview))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            tx
        });
        self.busy = tx
            .send(Job {
                epoch: self.epoch,
                index,
                path: path.clone(),
                album: album.cloned(),
            })
            .is_ok();
    }
    pub fn accept(
        &mut self,
        ctx: &egui::Context,
        epoch: u64,
        index: usize,
        image: Option<image::RgbaImage>,
    ) {
        self.busy = false;
        if epoch != self.epoch {
            return;
        }
        let texture = image.map(|im| {
            ctx.load_texture(
                format!("thumb-{index}"),
                egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    im.as_raw(),
                ),
                egui::TextureOptions::LINEAR,
            )
        });
        self.cache.insert(index, texture);
    }
    fn index(&self, slot: usize, n: usize) -> usize {
        if self.descending { n - 1 - slot } else { slot }
    }
    pub fn paint(
        &mut self,
        ui: &mut Ui,
        canvas: Rect,
        files: &[PathBuf],
        current: usize,
    ) -> Option<Action> {
        let mut action = None;
        self.wanted = None;
        let n = files.len();
        let rail = self.rail && !self.visible;
        let viewport = if rail {
            let strip = Rect::from_min_max(canvas.min, pos2(crate::ui::STRIP, canvas.bottom()));
            ui.painter().rect_filled(strip, 0., crate::ui::PANEL);
            if files.is_empty() {
                return None;
            }
            strip.shrink2(vec2(3., 2.))
        } else {
            let painter = ui.painter().clone();
            painter.rect_filled(canvas, 0., Color32::from_rgb(17, 20, 25));
            let top = canvas.min;
            painter.text(
                top + vec2(16., 24.),
                Align2::LEFT_CENTER,
                format!("{}    {n}", tr("快速瀏覽")),
                FontId::proportional(16.),
                ACCENT,
            );
            for (offset, text, cmd) in [
                (
                    362.,
                    if self.descending {
                        tr("檔名 ↓")
                    } else {
                        tr("檔名 ↑")
                    },
                    Action::GallerySort,
                ),
                (
                    274.,
                    if self.list {
                        tr("縮圖")
                    } else {
                        tr("清單")
                    },
                    Action::GalleryLayout,
                ),
                (186., tr("開啟檔案"), Action::Open),
                (98., tr("返回"), Action::Gallery),
            ] {
                if ui
                    .put(
                        Rect::from_min_size(
                            pos2(canvas.right() - offset, top.y + 8.),
                            vec2(82., 30.),
                        ),
                        egui::Button::new(text).frame_when_inactive(false),
                    )
                    .clicked()
                {
                    action = Some(cmd)
                }
            }
            let viewport = Rect::from_min_max(top + vec2(12., 48.), canvas.max - vec2(12., 8.));
            if n == 0 {
                painter.text(
                    canvas.center(),
                    Align2::CENTER_CENTER,
                    tr("請先開啟圖片"),
                    FontId::proportional(16.),
                    Color32::LIGHT_GRAY,
                );
                return action;
            }
            viewport
        };
        let list = self.list && !rail;
        let columns = if list || rail {
            1
        } else if self.columns >= 2 {
            self.columns.min((viewport.width() / 84.).max(2.) as usize)
        } else {
            ((viewport.width() / 172.) as usize).clamp(2, 12)
        };
        let stride = if rail {
            121.
        } else if list {
            68.
        } else {
            174.
        };
        let mut scroll = ScrollArea::vertical()
            .id_salt(("gallery-scroll", rail))
            .auto_shrink([false, false]);
        if std::mem::take(&mut self.jump) {
            let row = self.index(current.min(n - 1), n) / columns;
            scroll = scroll.vertical_scroll_offset(
                (row as f32 * stride - (viewport.height() - stride) * 0.5).max(0.),
            );
        }
        ui.scope_builder(UiBuilder::new().max_rect(viewport), |ui| {
            ui.set_clip_rect(viewport);
            ui.spacing_mut().item_spacing = vec2(0., 0.);
            scroll.show_rows(ui, stride, n.div_ceil(columns), |ui, rows| {
                let width = (ui.available_width() - if rail { 0. } else { 12. }) / columns as f32;
                let start = rows.start * columns;
                let end = (rows.end * columns).min(n);
                // Drop far-away entries first. Avoid evicting visible thumbnails on large displays.
                let cap = if rail || list { RAIL_CACHE } else { GRID_CACHE };
                if self.cache.len() >= cap {
                    let descending = self.descending;
                    self.cache.retain(|&i, _| {
                        i < n && (start..end).contains(&(if descending { n - 1 - i } else { i }))
                    });
                }
                for row in rows {
                    let (line, _) = ui
                        .allocate_exact_size(vec2(width * columns as f32, stride), Sense::hover());
                    for col in 0..columns {
                        let slot = row * columns + col;
                        if slot >= n {
                            break;
                        }
                        let i = self.index(slot, n);
                        let file = &files[i];
                        let rect = Rect::from_min_size(
                            line.min + vec2(col as f32 * width, 0.),
                            vec2(width, stride),
                        )
                        .shrink(4.);
                        let response = ui
                            .interact(rect, ui.id().with(i), Sense::click())
                            .on_hover_text(file.display().to_string());
                        if response.clicked() {
                            action = Some(Action::Pick(i))
                        }
                        let bg = if i == current {
                            Color32::from_rgb(12, 75, 99)
                        } else if response.hovered() {
                            Color32::from_rgb(44, 57, 66)
                        } else {
                            Color32::from_rgb(31, 39, 43)
                        };
                        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                        p.rect_filled(rect, 6., bg);
                        if rail && i == current {
                            p.rect_stroke(
                                rect,
                                5.,
                                egui::Stroke::new(2.0_f32, ACCENT),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let photo = if rail {
                            Rect::from_min_max(rect.min + vec2(3., 3.), rect.max - vec2(3., 22.))
                        } else if list {
                            Rect::from_min_size(rect.min + vec2(6., 4.), vec2(74., 52.))
                        } else {
                            Rect::from_min_max(rect.min + vec2(8., 7.), rect.max - vec2(8., 32.))
                        };
                        match self.cache.get(&i) {
                            Some(Some(t)) => {
                                let size = t.size_vec2();
                                let scale = (photo.width() / size.x).min(photo.height() / size.y);
                                p.image(
                                    t.id(),
                                    Rect::from_center_size(photo.center(), size * scale),
                                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                    Color32::WHITE,
                                );
                            }
                            state => {
                                if state.is_none() && self.wanted.is_none() {
                                    self.wanted = Some(i)
                                }
                                p.text(
                                    photo.center(),
                                    Align2::CENTER_CENTER,
                                    if state.is_none() {
                                        "…"
                                    } else {
                                        tr("無預覽")
                                    },
                                    FontId::proportional(13.),
                                    Color32::GRAY,
                                );
                            }
                        }
                        let label = file.file_name().unwrap_or_default().to_string_lossy();
                        if rail {
                            p.text(
                                rect.left_bottom() + vec2(5., -12.),
                                Align2::LEFT_CENTER,
                                format!("{}", i + 1),
                                FontId::proportional(12.),
                                ACCENT,
                            );
                            p.text(
                                rect.left_bottom()
                                    + vec2(12. + 7. * (i + 1).to_string().len() as f32, -12.),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(12.),
                                Color32::WHITE,
                            );
                            continue;
                        }
                        let (at, align) = if list {
                            (rect.left_center() + vec2(92., 0.), Align2::LEFT_CENTER)
                        } else {
                            (rect.center_bottom() - vec2(0., 17.), Align2::CENTER_CENTER)
                        };
                        p.text(
                            at,
                            align,
                            label,
                            FontId::proportional(14.),
                            if i == current { ACCENT } else { Color32::WHITE },
                        );
                    }
                }
            });
        });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_requests_visible_items_and_discards_old_results() {
        let ctx = egui::Context::default();
        let files = (0..1000)
            .map(|i| PathBuf::from(format!("image{i}.png")))
            .collect::<Vec<_>>();
        let mut gallery = Gallery::default();
        gallery.toggle();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 640.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                gallery.paint(ui, ui.max_rect(), &files, 600);
            });
        });
        assert!((570..=600).contains(&gallery.wanted.unwrap()));
        gallery.reverse();
        assert_eq!(gallery.index(0, files.len()), 999);
        gallery.reset();
        gallery.accept(&ctx, 0, 600, None);
        assert!(gallery.cache.is_empty());
    }
}
