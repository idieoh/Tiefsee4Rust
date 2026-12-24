//! A local still can be decoded again. Keep only the fit image when it
//! covers the viewport. Never use this cache for export or pixel mode.
use super::{Picture, ext, has_alpha, read, svg};
use anyhow::{Context, Result, ensure};
use fast_image_resize::{
    FilterType, MulDiv, PixelType, ResizeAlg, ResizeOptions, Resizer, images::Image,
};
use image::RgbaImage;
use std::{path::Path, time::SystemTime};

pub(super) const SIDE: u32 = 1600;
const MIN_PIXELS: u64 = 2_500_000;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp(u64, SystemTime, SystemTime);

fn stamp(path: &Path) -> Result<Stamp> {
    let m = path.metadata()?;
    Ok(Stamp(m.len(), m.created()?, m.modified()?))
}

#[derive(Clone, Copy)]
pub struct Original {
    stamp: Stamp,
    size: [u32; 2],
    decoder: &'static str,
}

impl Original {
    pub fn load(self, path: &Path) -> Result<RgbaImage> {
        ensure!(stamp(path)? == self.stamp, "圖片已變更，請重新開啟");
        let mut pic = std::panic::catch_unwind(|| read(path))
            .map_err(|_| anyhow::anyhow!("無法重新解碼原圖"))??;
        ensure!(
            stamp(path)? == self.stamp
                && pic.size == self.size
                && pic.decoder == self.decoder
                && pic.frames.len() == 1
                && !pic.tiled,
            "無法取得相同原圖，請重新開啟"
        );
        Ok(pic.frames.swap_remove(0).0)
    }
}

pub struct Preview {
    pub original: Original,
    pub full: Option<RgbaImage>,
    pub pending: bool,
}

impl Picture {
    pub fn needs_original(&self, zoom: f32, pixel: bool) -> bool {
        let im = &self.frames[0].0;
        self.preview.is_some()
            && (pixel
                || zoom >= 1.0
                || zoom * self.size[0] as f32 > im.width() as f32
                || zoom * self.size[1] as f32 > im.height() as f32)
    }
    pub fn original(&self) -> Option<&RgbaImage> {
        self.preview.as_ref()?.full.as_ref()
    }
}

pub(super) fn eligible(w: u32, h: u32) -> bool {
    u64::from(w) * u64::from(h) >= MIN_PIXELS && w.max(h) > SIDE
}

pub(super) fn target(w: u32, h: u32, side: u32) -> (u32, u32) {
    let scale = side.min(w.max(h)) as f64 / w.max(h) as f64;
    let scaled = |x: u32| ((x as f64 * scale).round() as u32).max(1);
    (scaled(w), scaled(h))
}

pub(super) fn shrink(img: RgbaImage, side: u32) -> Result<RgbaImage> {
    let (w, h) = img.dimensions();
    let (dw, dh) = target(w, h, side);
    let alpha = has_alpha(&img);
    let mut src = Image::from_vec_u8(w, h, img.into_raw(), PixelType::U8x4)?;
    let mut dst = Image::new(dw, dh, PixelType::U8x4);
    // We own the source. Premultiply in place, avoiding a full RGBA scratch image.
    let mul = MulDiv::new();
    if alpha {
        mul.multiply_alpha_inplace(&mut src)?;
    }
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
        .use_alpha(false);
    // FIR's vertical pass stores source_width * destination_height pixels.
    // Keep its scratch space near 2 MiB. Crop against the same complete
    // source for every band so Lanczos can sample across band boundaries.
    let rows = (512 * 1024 / w).clamp(1, dh);
    let mut resizer = Resizer::new();
    for (i, bytes) in dst
        .buffer_mut()
        .chunks_mut((dw * 4 * rows) as usize)
        .enumerate()
    {
        let y = i as u32 * rows;
        let n = rows.min(dh - y);
        let top = y as f64 * h as f64 / dh as f64;
        let bottom = (y + n) as f64 * h as f64 / dh as f64;
        let mut band = Image::from_slice_u8(dw, n, bytes, PixelType::U8x4)?;
        resizer.resize(&src, &mut band, &opts.crop(0., top, w as f64, bottom - top))?;
    }
    drop(src);
    if alpha {
        mul.divide_alpha_inplace(&mut dst)?;
    }
    RgbaImage::from_raw(dw, dh, dst.into_vec()).context("縮圖尺寸不符")
}

pub fn for_view(path: &Path) -> Result<Picture> {
    let Ok(before) = stamp(path) else {
        return read(path);
    };
    let vector = ext(path) == "svg";
    let mut pic = if vector {
        svg(path, SIDE)?
    } else {
        super::decode_file(path, true)?
    };
    if pic.tiled || pic.frames.len() != 1 || (pic.limited && pic.decoder == "image") {
        return Ok(pic);
    }
    let frame = &mut pic.frames[0].0;
    let (w, h) = frame.dimensions();
    let scaled = pic.decoder == "WIC preview";
    if vector || scaled {
        if w.max(h) < SIDE {
            return Ok(pic);
        }
    } else {
        if !eligible(w, h) {
            return Ok(pic);
        }
        *frame = shrink(std::mem::take(frame), SIDE)?;
    }
    ensure!(stamp(path)? == before, "圖片已變更，請重新開啟");
    pic.preview = Some(Preview {
        original: Original {
            stamp: before,
            size: pic.size,
            decoder: if scaled { "image" } else { pic.decoder },
        },
        full: None,
        pending: false,
    });
    Ok(pic)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba};

    #[test]
    fn fit_zoom_copy_and_replaced_source() {
        let p = std::env::temp_dir().join(format!("tiefsee-fit-{}.png", std::process::id()));
        let mut original = RgbaImage::from_pixel(2048, 1536, Rgba([110, 80, 220, 128]));
        original.put_pixel(1759, 629, Rgba([255, 99, 7, 201]));
        original.save(&p).unwrap();
        let pic = for_view(&p).unwrap();
        assert_eq!(pic.size, [2048, 1536]);
        assert_eq!(pic.frame(0).dimensions(), (1600, 1200));
        let center = pic.frame(0).get_pixel(800, 600);
        for (actual, expected) in center.0.into_iter().zip([110, 80, 220, 128]) {
            assert!(actual.abs_diff(expected) <= 2, "{center:?}");
        }
        assert!(!pic.needs_original(0.5, false));
        assert!(pic.needs_original(0.9, false));
        assert!(pic.needs_original(0.5, true));
        assert!(pic.needs_original(1., false));
        let source = pic.preview.unwrap().original;
        assert_eq!(source.load(&p).unwrap(), original);
        std::fs::write(&p, b"replaced").unwrap();
        assert!(source.load(&p).is_err());
        std::fs::remove_file(&p).unwrap();
        assert!(source.load(&p).is_err());
    }
    #[test]
    fn rgb_expansion_matches_decoder_at_odd_widths() {
        let rgb = RgbImage::from_fn(101, 51, |x, y| Rgb([x as u8, y as u8, (x + y) as u8]));
        let mut data = std::io::Cursor::new(Vec::new());
        rgb.write_to(&mut data, image::ImageFormat::Png).unwrap();
        let pic = crate::decode::in_memory(data.get_ref(), false).unwrap();
        assert_eq!(
            pic.frame(0),
            &image::DynamicImage::ImageRgb8(rgb).into_rgba8()
        );
    }

    #[test]
    fn band_edges_match_one_pass() {
        let image = RgbaImage::from_fn(2048, 1024, |x, y| {
            Rgba([
                (x % 251) as u8,
                (y % 251) as u8,
                ((37 * x + 19 * y) % 251) as u8,
                255,
            ])
        });
        let result = shrink(image.clone(), 1024).unwrap();
        let src = Image::from_vec_u8(2048, 1024, image.into_raw(), PixelType::U8x4).unwrap();
        let mut dst = Image::new(1024, 512, PixelType::U8x4);
        let opts = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
            .use_alpha(false);
        Resizer::new().resize(&src, &mut dst, &opts).unwrap();
        assert!(result.as_raw() == dst.buffer());
    }

    #[test]
    fn resampling_ignores_hidden_colour() {
        let src = RgbaImage::from_fn(3200, 400, |x, _| {
            if x % 2 == 0 {
                Rgba([255, 0, 0, 0])
            } else {
                Rgba([0, 255, 0, 255])
            }
        });
        let result = shrink(src, SIDE).unwrap();
        let c = result.get_pixel(800, 100);
        assert_eq!(c[0], 0);
        assert_eq!(c[1], 255);
        assert!(c[3].abs_diff(128) <= 1);
    }
}
