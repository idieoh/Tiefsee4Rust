//! Store small changes against an earlier full frame. Every patch is a
//! replacement (including transparent pixels), never an alpha blend. Seeking
//! backwards takes one base copy and one patch, regardless of frame count.
use super::{ANIM_BYTES, Picture};

use anyhow::{Result, ensure};
use image::{AnimationDecoder, RgbaImage, imageops, metadata::LoopCount};
use std::time::Duration;

#[derive(Clone, Copy)]
struct Patch {
    base: usize,
    x: u32,
    y: u32,
}

#[derive(Default)]
pub(super) struct Playback {
    patches: Vec<Option<Patch>>,
    canvas: RgbaImage,
}

fn difference(base: &RgbaImage, frame: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = base.dimensions();
    let row_bytes = w as usize * 4;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (y, (a, b)) in base
        .as_raw()
        .chunks_exact(row_bytes)
        .zip(frame.as_raw().chunks_exact(row_bytes))
        .enumerate()
    {
        if a == b {
            continue;
        }
        let mut pixels = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0);
        let first = pixels.clone().position(|(l, r)| l != r)?;
        let last = pixels.rposition(|(l, r)| l != r)?;
        x0 = x0.min(first as u32);
        x1 = x1.max(last as u32 + 1);
        y0 = y0.min(y as u32);
        y1 = y as u32 + 1;
        if u64::from(x1 - x0) * u64::from(y1 - y0) * 2 >= u64::from(w) * u64::from(h) {
            return None;
        }
    }
    if y1 == 0 {
        Some((0, 0, 1, 1))
    } else {
        Some((x0, y0, x1 - x0, y1 - y0))
    }
}

impl Picture {
    pub fn select_frame(&mut self, index: usize) {
        if let Some(Some(patch)) = self.playback.patches.get(index) {
            let dst = &mut self.playback.canvas;
            dst.as_mut()
                .copy_from_slice(self.frames[patch.base].0.as_raw());
            imageops::replace(dst, &self.frames[index].0, patch.x.into(), patch.y.into());
        }
    }
    pub fn frame(&self, index: usize) -> &RgbaImage {
        if self
            .playback
            .patches
            .get(index)
            .is_some_and(Option::is_some)
        {
            &self.playback.canvas
        } else {
            &self.frames[index].0
        }
    }
}

pub(super) fn animation<'a>(d: impl AnimationDecoder<'a>) -> Result<Picture> {
    let loops = match d.loop_count() {
        LoopCount::Finite(n) => Some(n.get()),
        _ => None,
    };
    let mut frames: Vec<(RgbaImage, Duration)> = Vec::new();
    let mut held = 0;
    let mut limited = false;
    let mut playback = Playback::default();
    let mut base = 0;
    for frame in d.into_frames() {
        let f = frame?;
        if frames.len() >= 600 {
            limited = true;
            break;
        }
        let delay = Duration::from(f.delay()).max(Duration::from_millis(10));
        let im = f.into_buffer();
        let (w, h) = im.dimensions();
        if let Some((key, _)) = frames.get(base) {
            ensure!(im.dimensions() == key.dimensions(), "動畫畫布尺寸不符");
            if let Some((x, y, pw, ph)) = difference(key, &im) {
                let patch_size = pw as usize * ph as usize * 4;
                if held + patch_size + im.len() <= ANIM_BYTES {
                    if playback.canvas.is_empty() {
                        playback.canvas = RgbaImage::new(w, h);
                    }
                    frames.push((imageops::crop_imm(&im, x, y, pw, ph).to_image(), delay));
                    playback.patches.push(Some(Patch { base, x, y }));
                    held += patch_size;
                    continue;
                }
            }
        }
        held += im.len();
        if held + playback.canvas.len() > ANIM_BYTES {
            limited = true;
            break;
        }
        base = frames.len();
        frames.push((im, delay));
        playback.patches.push(None);
    }
    ensure!(!frames.is_empty(), "動畫沒有可用影格");
    let size = [frames[0].0.width(), frames[0].0.height()];
    if limited {
        frames.truncate(1);
        playback = Playback::default();
    }
    Ok(Picture {
        preview: None,
        playback,
        size,
        frames,
        decoder: "image",
        loops,
        tiled: false,
        limited,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, Frames, Rgba};
    struct Sequence(Vec<RgbaImage>);
    impl AnimationDecoder<'static> for Sequence {
        fn into_frames(self) -> Frames<'static> {
            Frames::new(Box::new(self.0.into_iter().map(|img| Ok(Frame::new(img)))))
        }
    }

    #[test]
    fn patches_are_lossless_in_any_order() {
        let a = RgbaImage::from_pixel(40, 32, Rgba([30, 50, 40, 255]));
        let mut b = a.clone();
        b.put_pixel(39, 31, Rgba([23, 0, 0, 0]));
        let c = RgbaImage::new(40, 32);
        let mut d = c.clone();
        d.put_pixel(0, 0, Rgba([12, 13, 40, 127]));
        d.put_pixel(5, 9, Rgba([250, 0, 0, 255]));
        let src = vec![a.clone(), b, a, c, d];
        let mut pic = animation(Sequence(src.clone())).unwrap();
        assert!(
            pic.frames.iter().map(|f| f.0.len()).sum::<usize>() + pic.playback.canvas.len()
                < src[0].len() * 4
        );
        for i in [0, 1, 2, 3, 4, 3, 1, 0, 4, 2] {
            pic.select_frame(i);
            assert_eq!(pic.frame(i), &src[i]);
        }
    }
    #[test]
    fn animation_limit_remains_a_single_full_frame() {
        let mut pic = animation(Sequence(vec![RgbaImage::new(3, 3); 601])).unwrap();
        assert!(pic.limited);
        assert_eq!(pic.frames.len(), 1);
        pic.select_frame(0);
        assert_eq!(pic.frame(0).dimensions(), (3, 3));
        assert!(pic.playback.canvas.is_empty());
    }
}
