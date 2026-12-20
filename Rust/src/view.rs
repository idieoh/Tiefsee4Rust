use crate::decode::Region;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub image: [u32; 2],
    pub screen: [u32; 2],
    pub pan: [f32; 2],
    pub zoom: f32,
    pub turns: u8,
    pub flips: [bool; 2],
    pub pinned: bool,
    pub fit: bool,
    pub pixel: bool,
}
impl Default for View {
    fn default() -> Self {
        Self {
            image: [1; 2],
            screen: [1; 2],
            pan: [0.; 2],
            zoom: 1.,
            turns: 0,
            flips: [false; 2],
            pinned: false,
            fit: true,
            pixel: false,
        }
    }
}
impl View {
    pub fn reset(&mut self, image: [u32; 2]) {
        self.image = image;
        self.turns = 0;
        self.flips = [false; 2];
        self.autofit()
    }
    pub fn rotated(&self) -> [u32; 2] {
        let [w, h] = self.image;
        if self.turns.is_multiple_of(2) {
            [w, h]
        } else {
            [h, w]
        }
    }
    pub fn autofit(&mut self) {
        let [w, h] = self.rotated();
        self.pan = [0.; 2];
        self.fit = true;
        self.zoom = (self.screen[0] as f32 / w as f32)
            .min(self.screen[1] as f32 / h as f32)
            .min(1.);
    }
    pub fn resize(&mut self, size: [u32; 2]) {
        self.screen = size;
        if self.fit {
            self.autofit()
        } else {
            self.clamp()
        }
    }
    pub fn actual(&mut self) {
        self.zoom = 1.;
        self.pan = [0.; 2];
        self.fit = false
    }
    pub fn mirror(&mut self, axis: usize) {
        self.flips[axis] = !self.flips[axis];
        self.pan[axis] = -self.pan[axis];
    }
    pub fn rotate(&mut self) {
        self.flips.swap(0, 1);
        self.turns = (self.turns + 1) % 4;
        self.pan = [-self.pan[1], self.pan[0]];
        if self.fit {
            self.autofit()
        } else {
            self.clamp()
        }
    }
    pub fn center(&self) -> [f32; 2] {
        let mut c = self.pan;
        for (i, v) in c.iter_mut().enumerate() {
            *v += self.screen[i] as f32 * 0.5;
            if self.zoom.fract() == 0. {
                let r = self.rotated()[i] as f32 * self.zoom * 0.5;
                *v = (*v - r).round() + r;
            }
        }
        c
    }
    pub fn clamp(&mut self) {
        for (i, n) in self.rotated().iter().enumerate() {
            let l = ((*n as f32 * self.zoom - self.screen[i] as f32) * 0.5).max(0.);
            self.pan[i] = self.pan[i].clamp(-l, l);
        }
    }
    pub fn scale(&mut self, amount: f32, p: [f32; 2]) {
        let floor = (8. / self.image.into_iter().max().unwrap() as f32).min(0.02);
        let next = (self.zoom * amount).clamp(floor, 128.);
        for (i, pt) in p.iter().enumerate() {
            let x = *pt - 0.5 * self.screen[i] as f32;
            self.pan[i] = x - (x - self.pan[i]) * next / self.zoom
        }
        self.zoom = next;
        self.fit = false;
        self.clamp();
    }
    /// 原圖座標中的可見區，包含濾鏡與平移餘量。預覽與原圖共用同一個中心。
    pub fn region(&self) -> Option<Region> {
        let [mut x, mut y] = self.pan;
        if self.flips[0] {
            x = -x
        }
        if self.flips[1] {
            y = -y
        }
        let p = match self.turns {
            1 => [y, -x],
            2 => [-x, -y],
            3 => [-y, x],
            _ => [x, y],
        };
        let mut screen = self.screen;
        if self.turns % 2 == 1 {
            screen.swap(0, 1)
        }
        let mut span = [0; 2];
        let mut origin = [0; 2];
        for i in 0..2 {
            let c = self.image[i] as f32 * 0.5 - p[i] / self.zoom;
            let half = screen[i] as f32 * 0.5 / self.zoom + 96.;
            let a = (c - half).floor().max(0.) as u32;
            let b = ((c + half).ceil() as u32).min(self.image[i]);
            span[i] = b.saturating_sub(a);
            origin[i] = a;
            if span[i] == 0 || span[i] > 8192 {
                return None;
            }
        }
        if u64::from(span[0]) * u64::from(span[1]) > 16_777_216 {
            return None;
        }
        Some(Region {
            x: origin[0],
            y: origin[1],
            w: span[0],
            h: span[1],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchor() {
        let mut v = View::default();
        v.resize([800, 600]);
        v.reset([1600, 1200]);
        v.scale(2., [600., 300.]);
        assert_eq!(v.pan, [-200., 0.]);
        for _ in 0..4 {
            v.rotate()
        }
        assert_eq!(v.pan, [-200., 0.]);
    }
    #[test]
    fn big() {
        let mut v = View::default();
        v.resize([800, 600]);
        v.reset([30000, 10000]);
        assert!(v.region().is_none());
        v.actual();
        v.rotate();
        assert_eq!(
            v.region().unwrap(),
            Region {
                x: 14604,
                y: 4504,
                w: 792,
                h: 992
            }
        )
    }
}
