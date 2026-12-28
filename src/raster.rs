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

/// Half the angle of an arrow's point.
pub const SPREAD: f32 = 0.46;
/// Slack for rounding, in pixels: what is skipped or filled whole stays this far from a shape's edge.
const E: f32 = 0.05;
/// Where a row crosses everything within `q` of a line, from left to right. Empty if it does not.
#[inline(never)]
fn chord(s: &[f32; 4], y: f32, q: f32) -> (f32, f32) {
    let (mut l, mut r) = (f32::MAX, f32::MIN);
    if q <= 0.0 { return (l, r); }
    for (cx, cy) in [(s[0], s[1]), (s[2], s[3])] {
        let h = q * q - (y - cy) * (y - cy);
        if h >= 0.0 { let h = h.sqrt(); l = l.min(cx - h); r = r.max(cx + h); }
    }
    let (dx, dy, v) = (s[2] - s[0], s[3] - s[1], y - s[1]);
    // Between the round ends. A level line has nothing there that the ends don't span.
    if dy.abs() > 0.01 {
        let len = dx.hypot(dy);
        let (ux, uy) = (dx / len, dy / len);
        let (m, k) = (v * ux / uy, q / uy.abs());
        let (mut a, mut b) = (m - k, m + k);
        if ux.abs() > 0.0001 { let (p, e) = (-v * uy / ux, (len - v * uy) / ux); a = a.max(p.min(e)); b = b.min(p.max(e)); }
        else if v * uy < 0.0 || v * uy > len { b = f32::MIN; }
        if a <= b { l = l.min(s[0] + a); r = r.max(s[0] + b); }
    }
    (l, r)
}
/// The same for a rounded box around `cx`: `q` is how far the row is past where its corners begin,
/// `e` how far out from there to go.
#[inline(never)]
fn slice(cx: f32, hx: f32, q: f32, e: f32) -> (f32, f32) {
    if q > e { return (f32::MAX, f32::MIN); }
    let h = if q <= 0.0 || e <= 0.0 { hx + e } else { hx + (e * e - q * q).sqrt() };
    (cx - h, cx + h)
}

/// Runs `$body` compiled for newer processors if this is one.
macro_rules! fast { ($name:ident, $body:ident, $wide:ident, ($($a:ident: $t:ty),*)) => {
    #[target_feature(enable = "avx2")] #[inline(never)] unsafe fn $wide($($a: $t),*) { $body($($a),*) }
    #[inline(never)] pub fn $name($($a: $t),*) { if unsafe { crate::win::IsProcessorFeaturePresent(40) } != 0 { unsafe { $wide($($a),*) } } else { $body($($a),*) } }
} }
/// Covers a row evenly with one color.
#[inline(always)]
fn tint_body(row: &mut [u32], c: u32, a: u32) {
    if a == 256 { row.fill(0xFF00_0000 | c); } else { for p in row { *p = blend(*p, c, a); } }
}
/// Covers a row with one color, as strongly as the mask says. Most of a mask is often empty.
#[inline(always)]
fn cover_body(row: &mut [u32], mask: &[u8], c: u32, k: u32) {
    for (row, mask) in row.chunks_mut(32).zip(mask.chunks(32)) {
        if mask.iter().fold(0, |a, m| a | m) == 0 { continue; }
        for (p, &m) in row.iter_mut().zip(mask) {
            let v = blend(*p, c, (m as u32 + (m as u32 >> 7)) * k >> 8);
            *p = if m > 0 { v } else { *p };
        }
    }
}
fast!(tint, tint_body, tint_wide, (row: &mut [u32], c: u32, a: u32));
fast!(cover, cover_body, cover_wide, (row: &mut [u32], mask: &[u8], c: u32, k: u32));

/// A coverage mask, used for text and for strokes that must not darken where they overlap.
#[derive(Clone, Default)]
pub struct Mask { pub w: i32, pub h: i32, pub a: Vec<u8> }

/// `top` is the picture row stored first in `px`, so a canvas can cover just a strip.
pub struct Canvas<'a> { pub px: &'a mut [u32], pub w: i32, pub top: i32, pub clip: Rect, pub alpha: f32 }

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: i32, h: i32) -> Self { Canvas { px, w, top: 0, clip: Rect::new(0, 0, w, h), alpha: 1.0 } }

    /// Draws a shape from its coverage. `part` gives, for a row, how far the shape reaches and which
    /// piece in the middle needs no working out: fully covered, or with `hollow` not at all.
    #[inline(always)]
    fn sdf(&mut self, bx: (f32, f32, f32, f32), c: u32, a: f32, hollow: bool, part: impl Fn(f32) -> ((f32, f32), (f32, f32)), cov: impl Fn(f32, f32) -> f32) {
        let r = Rect::new(bx.0.floor() as i32, bx.1.floor() as i32, bx.2.ceil() as i32, bx.3.ceil() as i32).and(&self.clip);
        if r.empty() { return; }
        let k = a * self.alpha * 256.0;
        for y in r.t..r.b {
            let yc = y as f32 + 0.5;
            let (all, mid) = part(yc);
            if all.0 > all.1 { continue; }
            let (l, e) = ((all.0.floor() as i32).max(r.l), (all.1.ceil() as i32).min(r.r));
            if l >= e { continue; }
            let (ml, me) = if mid.0 > mid.1 { (e, e) } else { ((mid.0.ceil() as i32).clamp(l, e), (mid.1.floor() as i32).clamp(l, e)) };
            let (ml, me) = if ml >= me { (e, e) } else { (ml, me) };
            let row = &mut self.px[((y - self.top) * self.w) as usize..][..self.w as usize];
            if !hollow && ml < me { tint(&mut row[ml as usize..me as usize], c, k as u32); }
            let mut x = l;
            while x < e {
                if x == ml { x = me; continue; }
                let v = cov(x as f32 + 0.5, yc);
                if v > 0.0 { let p = &mut row[x as usize]; *p = blend(*p, c, (v.min(1.0) * k) as u32); }
                x += 1;
            }
        }
    }

    #[inline(never)]
    pub fn stick(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, wd: f32, c: u32, a: f32) {
        let (r, s) = (wd / 2.0, [x0, y0, x1, y1]);
        self.sdf((x0.min(x1) - r - 1.0, y0.min(y1) - r - 1.0, x0.max(x1) + r + 1.0, y0.max(y1) + r + 1.0), c, a, false,
            |y| (chord(&s, y, r + 0.5 + E), chord(&s, y, r - 0.5 - E)),
            |x, y| r + 0.5 - seg_dist(x, y, x0, y0, x1, y1));
    }

    /// An arrow from `a` to exactly `p`, with a solid pointed head whose sides are `head` long.
    #[inline(never)]
    pub fn arrow(&mut self, a: (f32, f32), p: (f32, f32), wd: f32, head: f32, c: u32) {
        let len = (p.0 - a.0).hypot(p.1 - a.1);
        if len == 0.0 { return; }
        let (ux, uy, r) = ((p.0 - a.0) / len, (p.1 - a.1) / len, wd / 2.0);
        let (sn, cs) = (SPREAD.sin(), SPREAD.cos());
        // Seen from the tip: `u` runs back along the shaft and `v` to either side. The back of the
        // head runs from each barb to a notch on the shaft.
        let (bu, bv) = (head * cs, head * sn);
        let notch = bu * 0.72;
        let (ex, ey) = { let l = (bu - notch).hypot(bv); ((bu - notch) / l, bv / l) };
        let barb = |k: f32| (p.0 - ux * bu - uy * bv * k, p.1 - uy * bu + ux * bv * k);
        let (b, d) = (barb(1.0), barb(-1.0));
        let (shaft, sides) = ([a.0, a.1, p.0, p.1], [[p.0, p.1, b.0, b.1], [p.0, p.1, d.0, d.1], [b.0, b.1, d.0, d.1]]);
        // The shaft is whole up to where the point starts to narrow it.
        let whole = len - r / sn;
        let body = [a.0, a.1, a.0 + ux * whole, a.1 + uy * whole];
        let m = r + 1.0;
        let bx = ((a.0 - m).min(p.0 - 2.0).min(b.0 - 2.0).min(d.0 - 2.0), (a.1 - m).min(p.1 - 2.0).min(b.1 - 2.0).min(d.1 - 2.0),
            (a.0 + m).max(p.0 + 2.0).max(b.0 + 2.0).max(d.0 + 2.0), (a.1 + m).max(p.1 + 2.0).max(b.1 + 2.0).max(d.1 + 2.0));
        self.sdf(bx, c, 1.0, false, |y| {
            let all = sides.iter().fold(chord(&shaft, y, r + 0.5 + E), |all, s| { let q = chord(s, y, 2.0); (all.0.min(q.0), all.1.max(q.1)) });
            (all, if whole > 0.0 { chord(&body, y, r - 0.5 - E) } else { (1.0, 0.0) })
        }, |x, y| {
            let (qx, qy) = (x - p.0, y - p.1);
            let (u, v) = (-(qx * ux + qy * uy), (qx * uy - qy * ux).abs());
            let point = u * sn - v * cs;
            let back = v * ex - (u - notch) * ey;
            point.min(back.max(r - seg_dist(x, y, a.0, a.1, p.0, p.1))) + 0.5
        });
    }

    #[inline(never)]
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0), c, a, false,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + 0.5 + E), slice(cx, hx, q, r - 0.5 - E)) },
            |px, py| 0.5 - rr(px - cx, py - cy, hx, hy, r));
    }

    #[inline(never)]
    pub fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy, o) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r, t / 2.0 + 0.5 + E);
        self.sdf((x - t - 1.0, y - t - 1.0, x + w + t + 1.0, y + h + t + 1.0), c, a, true,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + o), slice(cx, hx, q, r - o)) },
            |px, py| t / 2.0 + 0.5 - (rr(px - cx, py - cy, hx, hy, r)).abs());
    }

    /// A stick that grows from one thickness to another.
    #[inline(never)]
    pub fn wedge(&mut self, x0: f32, x1: f32, cy: f32, w0: f32, w1: f32, c: u32) {
        self.sdf((x0 - 1.0, cy - w1, x1 + 1.0, cy + w1), c, 1.0, false, |_| ((x0 - 1.0, x1 + 1.0), (1.0, 0.0)), |x, y| {
            let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            ((w0 + (w1 - w0) * t) / 2.0 + 0.5 - (y - cy).abs()).min(x - x0 + 0.5).min(x1 - x + 0.5).min(1.0)
        });
    }

    #[inline(never)]
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - blur, y - blur, x + w + blur, y + h + blur), 0x0C0412, a, false,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + blur + E), slice(cx, hx, q, r - E)) }, |px, py| {
            let v = 1.0 - (rr(px - cx, py - cy, hx, hy, r) / blur).max(0.0);
            if v > 0.0 { v * v } else { 0.0 }
        });
    }

    #[inline(never)]
    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: u32, a: f32) {
        let r = Rect::wh(x, y, m.w, m.h).and(&self.clip);
        if r.empty() { return; }
        let k = (a * self.alpha * 256.0) as u32;
        for yy in r.t..r.b {
            let src = &m.a[((yy - y) * m.w + r.l - x) as usize..][..r.w() as usize];
            cover(&mut self.px[((yy - self.top) * self.w + r.l) as usize..][..r.w() as usize], src, c, k);
        }
    }

    /// Strokes many segments as one shape, so overlaps stay even at partial opacity.
    #[inline(never)]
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
            // Finding the ends of a row costs as much as working out a dozen pixels.
            let wide = q.w() > 24;
            for y in q.t..q.b {
                let yc = y as f32 + 0.5;
                let row = &mut scratch[((y - bb.t) * w) as usize..][..w as usize];
                let (mut l, mut e, mut ml, mut me) = (q.l, q.r, q.r, q.r);
                if wide {
                    let (all, mid) = (chord(s, yc, r + 0.5 + E), chord(s, yc, r - 0.5 - E));
                    if all.0 > all.1 { continue; }
                    (l, e) = ((all.0.floor() as i32).max(l), (all.1.ceil() as i32).min(e));
                    if l >= e { continue; }
                    (ml, me) = (e, e);
                    if mid.0 <= mid.1 { let (a, b) = ((mid.0.ceil() as i32).clamp(l, e), (mid.1.floor() as i32).clamp(l, e)); if a < b { (ml, me) = (a, b); } }
                }
                row[(ml - bb.l) as usize..(me - bb.l) as usize].fill(255);
                let mut x = l;
                while x < e {
                    if x == ml && ml < me { x = me; continue; }
                    let d = r + 0.5 - seg_dist(x as f32 + 0.5, yc, s[0], s[1], s[2], s[3]);
                    let (v, m) = ((d.clamp(0.0, 1.0) * 255.0) as u8, &mut row[(x - bb.l) as usize]);
                    if v > *m { *m = v; }
                    x += 1;
                }
            }
        }
        let k = (a * self.alpha * 256.0) as u32;
        for y in 0..bb.h() {
            let src = &scratch[(y * w) as usize..][..w as usize];
            cover(&mut self.px[((y + bb.t - self.top) * self.w + bb.l) as usize..][..w as usize], src, c, k);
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
    /// Skipping and filling whole pieces of a row must give exactly what working out every pixel does.
    #[test]
    fn shortcuts_change_no_pixel() {
        const N: i32 = 130;
        let plain = |px: &mut [u32], c: u32, a: f32, cov: &dyn Fn(f32, f32) -> f32| for (i, p) in px.iter_mut().enumerate() {
            let v = cov((i as i32 % N) as f32 + 0.5, (i as i32 / N) as f32 + 0.5);
            if v > 0.0 { *p = blend(*p, c, (v.min(1.0) * a * 256.0) as u32); }
        };
        let start: Vec<u32> = (0..N * N).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect();
        for i in 0..900 {
            let v = |k: i32| ((i * 7919 + k * 104_729) % 2400) as f32 / 13.0 - 30.0;
            let (x, y, w, h) = (v(1), v(2), 4.0 + v(5).abs(), 4.0 + v(6).abs());
            let (wd, a) = ([0.4, 1.7, 4.0, 11.5, 38.0, 90.0][i as usize % 6], [1.0, 0.5, 0.42][i as usize % 3]);
            let s = [x, y, if i % 9 == 0 { x } else { v(3) }, match i % 7 { 0 => y, 1 => y + 0.3, _ => v(4) }];
            let r = (w.min(h) / 2.0) * [0.0, 0.3, 1.0][i as usize % 3];
            let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
            let line = |px: f32, py: f32| wd / 2.0 + 0.5 - seg_dist(px, py, s[0], s[1], s[2], s[3]);
            let test = |what: &str, draw: &dyn Fn(&mut Canvas), cov: &dyn Fn(f32, f32) -> f32, c: u32| {
                let (mut p, mut q) = (start.clone(), start.clone());
                draw(&mut Canvas::new(&mut p, N, N));
                plain(&mut q, c, a, cov);
                if let Some(at) = p.iter().zip(&q).position(|(a, b)| a != b) { panic!("{what} {i}: {},{} is {:08x}, not {:08x}; {s:?} wide {wd}, box {x} {y} {w} {h} {r}", at as i32 % N, at as i32 / N, p[at], q[at]); }
            };
            test("stick", &|c| c.stick(s[0], s[1], s[2], s[3], wd, LIFT, a), &line, LIFT);
            test("box", &|c| c.rrect(x, y, w, h, r, LIFT, a), &|px, py| 0.5 - rr(px - cx, py - cy, hx, hy, r), LIFT);
            test("ring", &|c| c.ring(x, y, w, h, r, wd.min(12.0), LIFT, a), &|px, py| wd.min(12.0) / 2.0 + 0.5 - rr(px - cx, py - cy, hx, hy, r).abs(), LIFT);
            test("shadow", &|c| c.shadow(x, y, w, h, r, 16.0, a), &|px, py| { let v = 1.0 - rr(px - cx, py - cy, hx, hy, r).max(0.0) / 16.0; if v > 0.0 { v * v } else { 0.0 } }, 0x0C0412);
            let head = (wd * 3.6 + 12.0).min((s[2] - s[0]).hypot(s[3] - s[1]) * 0.6);
            if a == 1.0 && head > 0.0 { test("arrow", &|c| c.arrow((s[0], s[1]), (s[2], s[3]), wd, head, LIFT), &|px, py| {
                let len = (s[2] - s[0]).hypot(s[3] - s[1]);
                let (ux, uy) = ((s[2] - s[0]) / len, (s[3] - s[1]) / len);
                let (sn, cs) = (SPREAD.sin(), SPREAD.cos());
                let (u, v) = (-((px - s[2]) * ux + (py - s[3]) * uy), ((px - s[2]) * uy - (py - s[3]) * ux).abs());
                let (n, l) = (head * cs * 0.72, (head * cs - head * cs * 0.72).hypot(head * sn));
                (u * sn - v * cs).min((v * ((head * cs - n) / l) - (u - n) * (head * sn / l)).max(line(px, py) - 0.5)) + 0.5
            }, LIFT); }
            // Strokes round their coverage to a byte first.
            let (mut p, mut q) = (start.clone(), start.clone());
            let two = [s, [v(4), v(3), x, y]];
            Canvas::new(&mut p, N, N).strokes(&two, wd, LILAC, a, &mut Vec::new());
            for (j, q) in q.iter_mut().enumerate() {
                let m = two.iter().map(|s| ((wd / 2.0 + 0.5 - seg_dist((j as i32 % N) as f32 + 0.5, (j as i32 / N) as f32 + 0.5, s[0], s[1], s[2], s[3])).clamp(0.0, 1.0) * 255.0) as u8 as u32).max().unwrap();
                if m > 0 { *q = blend(*q, LILAC, (m + (m >> 7)) * ((a * 256.0) as u32) >> 8); }
            }
            assert!(p == q, "strokes {i}: {two:?} wide {wd}");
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
