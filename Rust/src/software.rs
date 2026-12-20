//! CPU-only compositor. The same egui meshes are used for both renderers.
//! Image sampling is limited to the visible rectangle, even at 128x.
use crate::{decode::Region, view::View};
use egui::{
    Color32, ColorImage, TextureId,
    epaint::{Primitive, Vertex},
};
use fast_image_resize::{
    FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer,
    images::{Image, ImageRef},
};
use image::RgbaImage;
use std::collections::HashMap;

pub const PHOTO: TextureId = TextureId::User(u64::MAX);
type SceneKey = (View, bool, bool, Option<Region>, u32, [u32; 2]);
#[derive(Default)]
pub struct Software {
    atlas: HashMap<TextureId, ColorImage>,
    backing: Vec<u32>,
    screen: Vec<u32>,
    cached: Option<SceneKey>,
}
pub struct Scene<'a> {
    pub view: View,
    pub top: u32,
    pub size: [u32; 2],
    pub light: bool,
    pub hq: bool,
    pub source: Option<&'a RgbaImage>,
    pub region: Option<Region>,
}
impl Software {
    pub fn sample(&self, [width, _]: [u32; 2], x: u32, y: u32) -> Option<[u8; 4]> {
        self.screen.get((y * width + x) as usize).map(|v| {
            let [_, r, g, b] = v.to_be_bytes();
            [r, g, b, 255]
        })
    }
    pub fn invalidate(&mut self) {
        self.cached = None
    }
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        out: egui::FullOutput,
        scene: Scene<'_>,
    ) -> &[u32] {
        let [w, h] = scene.size;
        let key = (
            scene.view,
            scene.hq,
            scene.light,
            scene.region,
            scene.top,
            scene.size,
        );
        if self.cached != Some(key) {
            self.backing.resize(w as usize * h as usize, 0);
            self.backing.fill(if scene.light && scene.source.is_some() {
                0xe2e7ed
            } else {
                0x111419
            });
            if let Some(img) = scene.source {
                paint_image(&mut self.backing, &scene, img)
            }
            self.cached = Some(key);
        }
        self.screen.clone_from(&self.backing);
        for (id, delta) in out.textures_delta.set {
            let egui::ImageData::Color(img) = delta.image;
            if let Some([left, top]) = delta.pos {
                if let Some(dst) = self.atlas.get_mut(&id) {
                    for (j, row) in img.pixels.chunks_exact(img.width()).enumerate() {
                        let start = left + (top + j) * dst.width();
                        if let Some(span) = dst.pixels.get_mut(start..start + row.len()) {
                            span.copy_from_slice(row)
                        }
                    }
                }
            } else {
                self.atlas.insert(id, (*img).clone());
            }
        }
        let dpi = out.pixels_per_point;
        for job in ctx.tessellate(out.shapes, dpi) {
            let Primitive::Mesh(mesh) = job.primitive else {
                continue;
            };
            let Some(atlas) = self.atlas.get(&mesh.texture_id) else {
                continue;
            };
            let clip = job.clip_rect;
            let bounds = [
                (clip.left() * dpi).round() as usize,
                (clip.top() * dpi).round() as usize,
                ((clip.right() * dpi).round() as usize).min(w as usize),
                ((clip.bottom() * dpi).round() as usize).min(h as usize),
            ];
            for t in mesh.indices.as_chunks::<3>().0 {
                let tri = [t[0], t[1], t[2]].map(|i| {
                    let mut v = mesh.vertices[i as usize];
                    v.pos = egui::pos2(v.pos.x * dpi, v.pos.y * dpi);
                    v
                });
                triangle(&mut self.screen, w as usize, atlas, bounds, tri);
            }
        }
        for id in out.textures_delta.free {
            self.atlas.remove(&id);
        }
        &self.screen
    }
}
fn paint_image(buf: &mut [u32], s: &Scene<'_>, im: &RgbaImage) {
    let v = s.view;
    let [w, h] = v.image;
    let r = s.region.unwrap_or(Region { x: 0, y: 0, w, h });
    let (ox, oy, rw, rh) = match v.turns {
        1 => (h - r.y - r.h, r.x, r.h, r.w),
        2 => (w - r.x - r.w, h - r.y - r.h, r.w, r.h),
        3 => (r.y, w - r.x - r.w, r.h, r.w),
        _ => (r.x, r.y, r.w, r.h),
    };
    let [cx, cy] = v.center();
    let [flip_x, flip_y] = v.flips;
    let cx = if flip_x { v.screen[0] as f32 - cx } else { cx };
    let cy = if flip_y { v.screen[1] as f32 - cy } else { cy };
    let [iw, ih] = v.rotated();
    let z = v.zoom as f64;
    let left = cx as f64 + (ox as f64 - iw as f64 * 0.5) * z;
    let top = cy as f64 + (oy as f64 - ih as f64 * 0.5) * z;
    let x0 = left.round().max(0.) as u32;
    let y0 = top.round().max(0.) as u32;
    let x1 = ((left + rw as f64 * z).round() as u32).min(v.screen[0]);
    let y1 = ((top + rh as f64 * z).round() as u32).min(v.screen[1]);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let mut a = ((x0 as f64 - left) / (rw as f64 * z)).max(0.);
    let mut b = ((y0 as f64 - top) / (rh as f64 * z)).max(0.);
    let mut c = ((x1 as f64 - left) / (rw as f64 * z)).min(1.);
    let mut d = ((y1 as f64 - top) / (rh as f64 * z)).min(1.);
    let mut dw = x1 - x0;
    let mut dh = y1 - y0;
    for _ in 0..v.turns {
        (a, b, c, d) = (b, 1. - c, d, 1. - a);
        std::mem::swap(&mut dw, &mut dh)
    }
    let alg = if v.pixel {
        ResizeAlg::Nearest
    } else if s.hq {
        ResizeAlg::Convolution(FilterType::Lanczos3)
    } else {
        ResizeAlg::Interpolation(FilterType::Bilinear)
    };
    let (sw, sh) = (im.width() as f64, im.height() as f64);
    let opts = ResizeOptions::new()
        .crop(
            a * sw,
            b * sh,
            (c * sw - a * sw).max(0.),
            (d * sh - b * sh).max(0.),
        )
        .resize_alg(alg);
    let Ok(src) = ImageRef::new(im.width(), im.height(), im.as_raw(), PixelType::U8x4) else {
        return;
    };
    let mut dst = Image::new(dw, dh, PixelType::U8x4);
    if Resizer::new().resize(&src, &mut dst, &opts).is_err() {
        return;
    }
    for (i, p) in dst.buffer().as_chunks::<4>().0.iter().enumerate() {
        let x = i as u32 % dw;
        let y = i as u32 / dw;
        let (u, t) = match v.turns {
            1 => (dh - 1 - y, x),
            2 => (dw - 1 - x, dh - 1 - y),
            3 => (y, dw - 1 - x),
            _ => (x, y),
        };
        let x = if flip_x {
            v.screen[0] - 1 - u - x0
        } else {
            u + x0
        };
        let y = if flip_y {
            v.screen[1] - 1 - t - y0
        } else {
            t + y0
        };
        let idx = (y + s.top) as usize * s.size[0] as usize
            + (x + s.size[0].saturating_sub(v.screen[0])) as usize;
        if let Some(bg) = buf.get_mut(idx) {
            let a = p[3] as u32;
            let mix = |c: u8, shift: u32| {
                ((c as u32 * a + ((*bg >> shift) & 255) * (255 - a) + 127) / 255) << shift
            };
            *bg = mix(p[0], 16) | mix(p[1], 8) | mix(p[2], 0);
        }
    }
}
fn triangle(
    buf: &mut [u32],
    stride: usize,
    tex: &ColorImage,
    clip: [usize; 4],
    [a, b, c]: [Vertex; 3],
) {
    let ab = b.pos - a.pos;
    let ac = c.pos - a.pos;
    let det = ab.x * ac.y - ab.y * ac.x;
    if det.abs() < 1e-6 {
        return;
    }
    let x0 = clip[0].max(a.pos.x.min(b.pos.x).min(c.pos.x).floor() as usize);
    let y0 = clip[1].max(a.pos.y.min(b.pos.y).min(c.pos.y).floor() as usize);
    let x1 = clip[2].min(a.pos.x.max(b.pos.x).max(c.pos.x).ceil() as usize);
    let y1 = clip[3].min(a.pos.y.max(b.pos.y).max(c.pos.y).ceil() as usize);
    let solid = a.uv == b.uv
        && a.uv == c.uv
        && a.color == b.color
        && a.color.a() == 255
        && a.uv == egui::epaint::WHITE_UV;
    let rgb = |col: Color32| u32::from_be_bytes([0, col.r(), col.g(), col.b()]);
    for y in y0..y1 {
        let dy = y as f32 + 0.5 - a.pos.y;
        for x in x0..x1 {
            let dx = x as f32 + 0.5 - a.pos.x;
            let u = (dx * ac.y - dy * ac.x) / det;
            let v = (ab.x * dy - ab.y * dx) / det;
            let w = 1. - u - v;
            if u < -1e-5 || v < -1e-5 || w < -1e-5 {
                continue;
            }
            let px = &mut buf[y * stride + x];
            if solid {
                *px = rgb(a.color);
                continue;
            }
            let tx = ((a.uv.x * w + b.uv.x * u + c.uv.x * v) * tex.width() as f32) as usize;
            let ty = ((a.uv.y * w + b.uv.y * u + c.uv.y * v) * tex.height() as f32) as usize;
            let color = tex[(tx.min(tex.width() - 1), ty.min(tex.height() - 1))];
            let ch = |i: usize| {
                ((a.color[i] as f32 * w + b.color[i] as f32 * u + c.color[i] as f32 * v)
                    * color[i] as f32
                    / 255.)
                    .round() as u32
            };
            let inv = 255 - ch(3).min(255);
            let mix = |i, offset: u32| {
                (ch(i) + (((*px >> offset) & 255) * inv + 127) / 255).min(255) << offset
            };
            *px = mix(0, 16) | mix(1, 8) | mix(2, 0);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_rotation() {
        let im = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        let mut v = View::default();
        v.resize([2, 2]);
        v.reset([2, 1]);
        v.rotate();
        let mut b = [0u32; 4];
        paint_image(
            &mut b,
            &Scene {
                view: v,
                top: 0,
                size: [2, 2],
                light: false,
                hq: true,
                region: None,
                source: Some(&im),
            },
            &im,
        );
        assert!(b[..2].contains(&0xff0000) && b[2..].contains(&0xff));
    }
}
