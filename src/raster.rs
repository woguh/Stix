//! The software renderer: anti-aliased shapes built from signed distances, drawn into 32-bit
//! pixels and always clipped, so callers can repaint just the parts that changed.

use alloc::vec::Vec;

pub const PURPLE: u32 = 0x9922D2;
pub const LIFT: u32 = 0xB24BE2;
pub const LILAC: u32 = 0xEBD3F8;
pub const PLUM: u32 = 0x1F1129;
pub const DEEP: u32 = 0x4B3459;
pub const WHITE: u32 = 0xFFFFFF;
pub const RAISE: u32 = 0x38224A;
pub const MUTED: u32 = 0xBDA6CC;

/// Float maths the core library leaves out. Builds with the standard library use its versions.
#[allow(dead_code)]
pub trait Math { fn sqrt(self) -> f32; fn floor(self) -> f32; fn ceil(self) -> f32; fn round(self) -> f32; fn hypot(self, o: f32) -> f32; fn sin(self) -> f32; fn cos(self) -> f32; fn atan2(self, o: f32) -> f32; fn powf(self, o: f32) -> f32; }
#[link(name = "ucrt")]
extern "C" { fn sinf(x: f32) -> f32; fn cosf(x: f32) -> f32; fn atan2f(y: f32, x: f32) -> f32; fn powf(x: f32, y: f32) -> f32; }
impl Math for f32 {
    #[inline(always)] fn sqrt(self) -> f32 { use core::arch::x86_64::*; unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(self))) } }
    #[inline(always)] fn floor(self) -> f32 { let t = self as i32 as f32; if t > self { t - 1.0 } else { t } }
    #[inline(always)] fn ceil(self) -> f32 { let t = self as i32 as f32; if t < self { t + 1.0 } else { t } }
    #[inline(always)] fn round(self) -> f32 { (self + 0.5f32.copysign(self)) as i32 as f32 }
    #[inline(always)] fn hypot(self, o: f32) -> f32 { Math::sqrt(self * self + o * o) }
    fn sin(self) -> f32 { unsafe { sinf(self) } }
    fn cos(self) -> f32 { unsafe { cosf(self) } }
    fn atan2(self, o: f32) -> f32 { unsafe { atan2f(self, o) } }
    fn powf(self, o: f32) -> f32 { unsafe { powf(self, o) } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
impl Rect {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self { Rect { l, t, r, b } }
    pub fn wh(x: i32, y: i32, w: i32, h: i32) -> Self { Rect::new(x, y, x + w, y + h) }
    pub fn w(&self) -> i32 { self.r - self.l }
    pub fn h(&self) -> i32 { self.b - self.t }
    pub fn empty(&self) -> bool { self.r <= self.l || self.b <= self.t }
    pub fn has(&self, x: i32, y: i32) -> bool { x >= self.l && x < self.r && y >= self.t && y < self.b }
    pub fn and(&self, o: &Rect) -> Rect { Rect::new(self.l.max(o.l), self.t.max(o.t), self.r.min(o.r), self.b.min(o.b)) }
    pub fn grow(&self, n: i32) -> Rect { Rect::new(self.l - n, self.t - n, self.r + n, self.b + n) }
    pub fn shift(&self, x: i32, y: i32) -> Rect { Rect::new(self.l + x, self.t + y, self.r + x, self.b + y) }
    pub fn covers(&self, o: &Rect) -> bool { self.l <= o.l && self.t <= o.t && self.r >= o.r && self.b >= o.b }
}

#[inline(always)]
pub fn blend(d: u32, c: u32, a: u32) -> u32 {
    let ia = 256 - a;
    let rb = ((d & 0xFF00FF) * ia + (c & 0xFF00FF) * a) >> 8 & 0xFF00FF;
    let g = ((d & 0x00FF00) * ia + (c & 0x00FF00) * a) >> 8 & 0x00FF00;
    0xFF000000 | rb | g
}

#[inline(always)]
pub fn seg_dist(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (qx, qy) = (px - x0, py - y0);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (ex, ey) = (qx - dx * t, qy - dy * t);
    (ex * ex + ey * ey).sqrt()
}

/// How far left and right a stroke can be on row `y`, so a long diagonal does not cost its whole
/// bounding box. Never too narrow, sometimes a little wide.
fn reach(s: &[f32; 4], y: f32, r: f32) -> (f32, f32) {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let (a, b) = if dy.abs() < 0.01 { (0.0, 1.0) } else {
        let (p, q) = ((y - r - s[1]) / dy, (y + r - s[1]) / dy);
        (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0))
    };
    let (p, q) = (s[0] + dx * a, s[0] + dx * b);
    (p.min(q) - r, p.max(q) + r)
}

/// A coverage mask, used for text and for strokes that must not darken where they overlap.
#[derive(Clone, Default)]
pub struct Mask { pub w: i32, pub h: i32, pub a: Vec<u8> }

/// `top` is the picture row stored first in `px`, so a canvas can cover just a strip.
pub struct Canvas<'a> { pub px: &'a mut [u32], pub w: i32, pub top: i32, pub clip: Rect, pub alpha: f32 }

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: i32, h: i32) -> Self { Canvas { px, w, top: 0, clip: Rect::new(0, 0, w, h), alpha: 1.0 } }

    #[inline(always)]
    fn sdf(&mut self, bx: (f32, f32, f32, f32), c: u32, a: f32, cov: impl Fn(f32, f32) -> f32) {
        let r = Rect::new(bx.0.floor() as i32, bx.1.floor() as i32, bx.2.ceil() as i32, bx.3.ceil() as i32).and(&self.clip);
        if r.empty() { return; }
        let k = a * self.alpha * 256.0;
        for y in r.t..r.b {
            let row = &mut self.px[((y - self.top) * self.w + r.l) as usize..((y - self.top) * self.w + r.r) as usize];
            for (i, p) in row.iter_mut().enumerate() {
                let v = cov((r.l + i as i32) as f32 + 0.5, y as f32 + 0.5);
                if v > 0.0 { *p = blend(*p, c, (v.min(1.0) * k) as u32); }
            }
        }
    }

    pub fn stick(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, wd: f32, c: u32, a: f32) {
        let r = wd / 2.0;
        self.sdf((x0.min(x1) - r - 1.0, y0.min(y1) - r - 1.0, x0.max(x1) + r + 1.0, y0.max(y1) + r + 1.0), c, a,
            |x, y| r + 0.5 - seg_dist(x, y, x0, y0, x1, y1));
    }

    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0), c, a, |px, py| 0.5 - rr(px - cx, py - cy, hx, hy, r));
    }

    pub fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - t - 1.0, y - t - 1.0, x + w + t + 1.0, y + h + t + 1.0), c, a,
            |px, py| t / 2.0 + 0.5 - (rr(px - cx, py - cy, hx, hy, r)).abs());
    }

    /// A stick that grows from one thickness to another.
    pub fn wedge(&mut self, x0: f32, x1: f32, cy: f32, w0: f32, w1: f32, c: u32) {
        self.sdf((x0 - 1.0, cy - w1, x1 + 1.0, cy + w1), c, 1.0, |x, y| {
            let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            ((w0 + (w1 - w0) * t) / 2.0 + 0.5 - (y - cy).abs()).min(x - x0 + 0.5).min(x1 - x + 0.5).min(1.0)
        });
    }

    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - blur, y - blur, x + w + blur, y + h + blur), 0x0C0412, a, |px, py| {
            let v = 1.0 - (rr(px - cx, py - cy, hx, hy, r) / blur).max(0.0);
            if v > 0.0 { v * v } else { 0.0 }
        });
    }

    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: u32, a: f32) {
        let r = Rect::wh(x, y, m.w, m.h).and(&self.clip);
        if r.empty() { return; }
        let k = (a * self.alpha * 256.0) as u32;
        for yy in r.t..r.b {
            let src = &m.a[((yy - y) * m.w + r.l - x) as usize..][..r.w() as usize];
            let row = &mut self.px[((yy - self.top) * self.w + r.l) as usize..][..r.w() as usize];
            for (p, &s) in row.iter_mut().zip(src) {
                if s > 0 { *p = blend(*p, c, (s as u32 + (s as u32 >> 7)) * k >> 8); }
            }
        }
    }

    /// Strokes many segments as one shape, so overlaps stay even at partial opacity.
    pub fn strokes(&mut self, segs: &[[f32; 4]], wd: f32, c: u32, a: f32, scratch: &mut Vec<u8>) {
        let r = wd / 2.0;
        let (mut l, mut t, mut rr, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let hit = |s: &[f32; 4], q: &Rect| {
            let bx = Rect::new((s[0].min(s[2]) - r - 1.0).floor() as i32, (s[1].min(s[3]) - r - 1.0).floor() as i32,
                (s[0].max(s[2]) + r + 1.0).ceil() as i32, (s[1].max(s[3]) + r + 1.0).ceil() as i32);
            bx.and(q)
        };
        for s in segs {
            let q = hit(s, &self.clip);
            if q.empty() { continue; }
            l = l.min(q.l as f32); t = t.min(q.t as f32); rr = rr.max(q.r as f32); b = b.max(q.b as f32);
        }
        if l >= rr { return; }
        let bb = Rect::new(l as i32, t as i32, rr as i32, b as i32);
        let w = bb.w();
        scratch.clear();
        scratch.resize((w * bb.h()) as usize, 0);
        for s in segs {
            let q = hit(s, &bb);
            if q.empty() { continue; }
            for y in q.t..q.b {
                let (l, rr) = reach(s, y as f32 + 0.5, r + 1.0);
                let (l, rr) = ((l.floor() as i32).max(q.l), (rr.ceil() as i32).min(q.r));
                if l >= rr { continue; }
                let row = &mut scratch[((y - bb.t) * w + l - bb.l) as usize..][..(rr - l) as usize];
                for (i, m) in row.iter_mut().enumerate() {
                    let d = r + 0.5 - seg_dist((l + i as i32) as f32 + 0.5, y as f32 + 0.5, s[0], s[1], s[2], s[3]);
                    let v = (d.clamp(0.0, 1.0) * 255.0) as u8;
                    if v > *m { *m = v; }
                }
            }
        }
        let k = (a * self.alpha * 256.0) as u32;
        for y in 0..bb.h() {
            let src = &scratch[(y * w) as usize..][..w as usize];
            let row = &mut self.px[((y + bb.t - self.top) * self.w + bb.l) as usize..][..w as usize];
            for (p, &s) in row.iter_mut().zip(src) {
                if s > 0 { *p = blend(*p, c, (s as u32 + (s as u32 >> 7)) * k >> 8); }
            }
        }
    }
}

#[inline(always)]
fn rr(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let (qx, qy) = (x.abs() - hx, y.abs() - hy);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blend_is_exact_at_both_ends() {
        assert_eq!(blend(0xFF123456, 0xABCDEF, 0), 0xFF123456);
        assert_eq!(blend(0xFF123456, 0xABCDEF, 256), 0xFFABCDEF);
    }
    #[test]
    fn drawing_never_leaves_the_clip() {
        let mut px = vec![0u32; 100 * 100];
        let mut c = Canvas::new(&mut px, 100, 100);
        c.clip = Rect::new(40, 40, 60, 60);
        c.stick(-50.0, -50.0, 150.0, 150.0, 30.0, WHITE, 1.0);
        c.rrect(-10.0, -10.0, 300.0, 300.0, 4.0, WHITE, 1.0);
        c.shadow(0.0, 0.0, 90.0, 90.0, 4.0, 20.0, 1.0);
        c.strokes(&[[-20.0, 50.0, 400.0, 50.0]], 40.0, WHITE, 0.5, &mut Vec::new());
        for y in 0..100 { for x in 0..100 {
            if !Rect::new(40, 40, 60, 60).has(x, y) { assert_eq!(px[(y * 100 + x) as usize], 0, "{x},{y}"); }
        } }
        assert_ne!(px[50 * 100 + 50], 0);
    }
    #[test]
    fn narrowing_rows_never_trims_a_stroke() {
        for i in 0..400 {
            let v = |k: i32| ((i * 7919 + k * 104_729) % 2400) as f32 / 10.0 - 40.0;
            let (s, r) = ([v(1), v(2), if i % 9 == 0 { v(1) } else { v(3) }, if i % 7 == 0 { v(2) } else { v(4) }], 0.5 + (i % 50) as f32);
            for y in 0..160 { for x in 0..160 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                if r + 0.5 - seg_dist(px, py, s[0], s[1], s[2], s[3]) > 0.0 { let (l, rr) = reach(&s, py, r + 1.0); assert!(l.floor() <= x as f32 && rr.ceil() > x as f32, "{s:?} r {r} at {x},{y}"); }
            } }
        }
    }
    #[test]
    fn overlapping_strokes_do_not_double_up() {
        let mut px = vec![0xFF000000u32; 60 * 60];
        let mut c = Canvas::new(&mut px, 60, 60);
        c.strokes(&[[10.0, 30.0, 50.0, 30.0], [30.0, 10.0, 30.0, 50.0]], 8.0, WHITE, 0.5, &mut Vec::new());
        assert_eq!(px[30 * 60 + 30], px[30 * 60 + 14]);
    }
}
