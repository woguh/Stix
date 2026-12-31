//! The software renderer: anti-aliased shapes built from signed distances, drawn into 32-bit
//! pixels and always clipped, so callers can repaint just the parts that changed.

use alloc::{vec, vec::Vec};
use core::{arch::x86_64::*, ops::{Add, Div, Mul, Sub}};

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

/// A window as it is seen: where it is, and how round its corners are. 0 is square.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shape { pub r: Rect, pub round: f32 }
impl Shape {
    /// The squares that hold everything there is to cut.
    pub fn corners(&self) -> [Rect; 4] {
        let (r, n) = (&self.r, self.round.ceil() as i32);
        [Rect::wh(r.l, r.t, n, n), Rect::wh(r.r - n, r.t, n, n), Rect::wh(r.l, r.b - n, n, n), Rect::wh(r.r - n, r.b - n, n, n)]
    }
    /// From the middle of a pixel to the center of the corner it is in.
    fn to_center(&self, x: i32, y: i32) -> (f32, f32) {
        let (r, k, x, y) = (&self.r, self.round, x as f32 + 0.5, y as f32 + 0.5);
        (x.clamp(r.l as f32 + k, r.r as f32 - k) - x, y.clamp(r.t as f32 + k, r.b as f32 - k) - y)
    }
    /// How much of a pixel belongs to the window, of 256.
    pub fn cover(&self, x: i32, y: i32) -> u32 { let (dx, dy) = self.to_center(x, y); ((self.round - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 256.0) as u32 }
    /// Makes what is outside of the corners see-through. Pixels on the curve show what is behind the
    /// window too, so they take their color from just inside.
    pub fn cut(&self, px: &mut [u32], w: i32, h: i32) {
        for q in self.corners() {
            let q = q.and(&Rect::new(0, 0, w, h));
            for y in q.t..q.b { for x in q.l..q.r {
                let a = self.cover(x, y);
                if a >= 256 { continue; }
                let (dx, dy) = self.to_center(x, y);
                let far = dx.hypot(dy);
                let k = (far - self.round + 1.5).min(far) / far;
                let (ix, iy) = ((x as f32 + 0.5 + dx * k).floor() as i32, (y as f32 + 0.5 + dy * k).floor() as i32);
                px[(y * w + x) as usize] = if a == 0 { 0 } else { px[(iy.clamp(0, h - 1) * w + ix.clamp(0, w - 1)) as usize] & 0xFFFFFF | a << 24 };
            } }
        }
    }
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
/// A line with its slope worked out once for all rows.
struct Line { s: [f32; 4], flat: bool, steep: bool, len: f32, uy: f32, lean: f32, spread: f32, back: f32 }
impl Line {
    fn new(s: &[f32; 4]) -> Line {
        let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
        let len = dx.hypot(dy);
        let (ux, uy) = (dx / len, dy / len);
        Line { s: *s, flat: dy.abs() <= 0.01, steep: ux.abs() <= 0.0001, len, uy, lean: ux / uy, spread: 1.0 / uy.abs(), back: 1.0 / ux }
    }
    /// Where a row crosses everything within `q` of the line, from left to right. Empty if it does not.
    #[inline(never)]
    fn chord(&self, y: f32, q: f32) -> (f32, f32) {
        let (mut l, mut r, s) = (f32::MAX, f32::MIN, &self.s);
        if q <= 0.0 { return (l, r); }
        for (cx, cy) in [(s[0], s[1]), (s[2], s[3])] {
            let h = q * q - (y - cy) * (y - cy);
            if h >= 0.0 { let h = h.sqrt(); l = l.min(cx - h); r = r.max(cx + h); }
        }
        // Between the round ends. A level line has nothing there that the ends don't span.
        if !self.flat {
            let v = y - s[1];
            let (m, k, along) = (v * self.lean, q * self.spread, v * self.uy);
            let (mut a, mut b) = (m - k, m + k);
            if !self.steep { let (p, e) = (-along * self.back, (self.len - along) * self.back); a = a.max(p.min(e)); b = b.min(p.max(e)); }
            else if along < 0.0 || along > self.len { b = f32::MIN; }
            if a <= b { l = l.min(s[0] + a); r = r.max(s[0] + b); }
        }
        (l, r)
    }
}
/// The same for a rounded box around `cx`: `q` is how far the row is past where its corners begin,
/// `e` how far out from there to go.
#[inline(never)]
fn slice(cx: f32, hx: f32, q: f32, e: f32) -> (f32, f32) {
    if q > e { return (f32::MAX, f32::MIN); }
    let h = if q <= 0.0 || e <= 0.0 { hx + e } else { hx + (e * e - q * q).sqrt() };
    (cx - h, cx + h)
}

/// Several pixels side by side, as the processor's own instructions work on them: four on any
/// processor, eight on newer ones. Spelled out because the compiler, told to keep Stix small, would
/// go one pixel at a time. For the same reason these loops count for themselves: an iterator would
/// become a call for every step.
trait Lanes: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> {
    const N: usize;
    type Px: Copy;
    fn all(v: f32) -> Self;
    /// `v`, `v + 1`, `v + 2` and so on.
    fn steps(v: f32) -> Self;
    fn min(self, o: Self) -> Self;
    fn max(self, o: Self) -> Self;
    fn sqrt(self) -> Self;
    fn abs(self) -> Self;
    fn whole(self) -> Self::Px;
    fn px(v: u32) -> Self::Px;
    unsafe fn load(p: *const u32) -> Self::Px;
    unsafe fn store(p: *mut u32, v: Self::Px);
    /// Bytes of a mask, each as how much of 256 to cover when a full one covers `k`.
    unsafe fn cover(m: *const u8, k: Self::Px) -> Self::Px;
    /// Raises the bytes at `m` to these values.
    unsafe fn raise(self, m: *mut u8);
    /// `blend` for each pixel.
    fn mix(d: Self::Px, c: Self::Px, a: Self::Px) -> Self::Px;
    #[inline(always)] fn unit(self) -> Self { self.max(Self::all(0.0)).min(Self::all(1.0)) }
}
macro_rules! lanes { ($name:ident, $n:literal, $f:ty, $i:ty, $steps:expr, $raise:ident $widen:ident,
    [$add:ident $sub:ident $mul:ident $div:ident $min:ident $max:ident $sqrt:ident $all:ident $and:ident $trunc:ident $cast:ident],
    [$px:ident $load:ident $store:ident $iand:ident $or:ident $iadd:ident $isub:ident $imul:ident $madd:ident $shr32:ident $shl32:ident $shr16:ident $px16:ident]) => {
    #[derive(Clone, Copy)] struct $name($f);
    impl Add for $name { type Output = Self; #[inline(always)] fn add(self, o: Self) -> Self { unsafe { Self($add(self.0, o.0)) } } }
    impl Sub for $name { type Output = Self; #[inline(always)] fn sub(self, o: Self) -> Self { unsafe { Self($sub(self.0, o.0)) } } }
    impl Mul for $name { type Output = Self; #[inline(always)] fn mul(self, o: Self) -> Self { unsafe { Self($mul(self.0, o.0)) } } }
    impl Div for $name { type Output = Self; #[inline(always)] fn div(self, o: Self) -> Self { unsafe { Self($div(self.0, o.0)) } } }
    impl Lanes for $name {
        const N: usize = $n;
        type Px = $i;
        #[inline(always)] fn all(v: f32) -> Self { unsafe { Self($all(v)) } }
        #[inline(always)] fn steps(v: f32) -> Self { unsafe { Self::all(v) + Self($steps) } }
        #[inline(always)] fn min(self, o: Self) -> Self { unsafe { Self($min(self.0, o.0)) } }
        #[inline(always)] fn max(self, o: Self) -> Self { unsafe { Self($max(self.0, o.0)) } }
        #[inline(always)] fn sqrt(self) -> Self { unsafe { Self($sqrt(self.0)) } }
        #[inline(always)] fn abs(self) -> Self { unsafe { Self($and(self.0, $cast($px(0x7FFF_FFFF)))) } }
        #[inline(always)] fn whole(self) -> $i { unsafe { $trunc(self.0) } }
        #[inline(always)] fn px(v: u32) -> $i { unsafe { $px(v as i32) } }
        #[inline(always)] unsafe fn load(p: *const u32) -> $i { $load(p as _) }
        #[inline(always)] unsafe fn store(p: *mut u32, v: $i) { $store(p as _, v) }
        #[inline(always)] unsafe fn cover(m: *const u8, k: $i) -> $i { let m = $widen(m); $shr32::<8>($madd($iadd(m, $shr32::<7>(m)), k)) }
        #[inline(always)] unsafe fn raise(self, m: *mut u8) { $raise(self.whole(), m) }
        #[inline(always)] fn mix(d: $i, c: $i, a: $i) -> $i { unsafe {
            // Each half of a pixel's 32 bits holds one color, with room above it for the product.
            let low = Self::px(0x00FF_00FF);
            let a = $or(a, $shl32::<16>(a));
            let rest = $isub($px16(256), a);
            let (rb, g) = ($iadd($imul($iand(d, low), rest), $imul($iand(c, low), a)),
                $iadd($imul($iand($shr32::<8>(d), low), rest), $imul($iand($shr32::<8>(c), low), a)));
            $or($or($shr16::<8>(rb), $iand(g, Self::px(0xFF00))), Self::px(0xFF00_0000))
        } }
    }
} }
#[inline(always)] unsafe fn widen4(m: *const u8) -> __m128i { let z = _mm_setzero_si128(); _mm_unpacklo_epi16(_mm_unpacklo_epi8(_mm_cvtsi32_si128((m as *const i32).read_unaligned()), z), z) }
#[inline(always)] unsafe fn widen8(m: *const u8) -> __m256i { _mm256_cvtepu8_epi32(_mm_loadl_epi64(m as _)) }
#[inline(always)] unsafe fn raise4(v: __m128i, m: *mut u8) {
    let (v, m) = (_mm_packs_epi32(v, v), m as *mut i32);
    m.write_unaligned(_mm_cvtsi128_si32(_mm_max_epu8(_mm_packus_epi16(v, v), _mm_cvtsi32_si128(m.read_unaligned()))));
}
#[inline(always)] unsafe fn raise8(v: __m256i, m: *mut u8) {
    let v = _mm_packs_epi32(_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
    _mm_storel_epi64(m as _, _mm_max_epu8(_mm_packus_epi16(v, v), _mm_loadl_epi64(m as _)));
}
lanes!(Four, 4, __m128, __m128i, _mm_setr_ps(0.0, 1.0, 2.0, 3.0), raise4 widen4,
    [_mm_add_ps _mm_sub_ps _mm_mul_ps _mm_div_ps _mm_min_ps _mm_max_ps _mm_sqrt_ps _mm_set1_ps _mm_and_ps _mm_cvttps_epi32 _mm_castsi128_ps],
    [_mm_set1_epi32 _mm_loadu_si128 _mm_storeu_si128 _mm_and_si128 _mm_or_si128 _mm_add_epi16 _mm_sub_epi16 _mm_mullo_epi16 _mm_madd_epi16 _mm_srli_epi32 _mm_slli_epi32 _mm_srli_epi16 _mm_set1_epi16]);
lanes!(Eight, 8, __m256, __m256i, _mm256_setr_ps(0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0), raise8 widen8,
    [_mm256_add_ps _mm256_sub_ps _mm256_mul_ps _mm256_div_ps _mm256_min_ps _mm256_max_ps _mm256_sqrt_ps _mm256_set1_ps _mm256_and_ps _mm256_cvttps_epi32 _mm256_castsi256_ps],
    [_mm256_set1_epi32 _mm256_loadu_si256 _mm256_storeu_si256 _mm256_and_si256 _mm256_or_si256 _mm256_add_epi16 _mm256_sub_epi16 _mm256_mullo_epi16 _mm256_madd_epi16 _mm256_srli_epi32 _mm256_slli_epi32 _mm256_srli_epi16 _mm256_set1_epi16]);

/// Runs `$body` eight pixels at a time if this processor can, and four if not.
macro_rules! fast { ($name:ident, $body:ident, $wide:ident, ($($a:ident: $t:ty),*)) => {
    #[target_feature(enable = "avx2")] #[inline(never)] unsafe fn $wide($($a: $t),*) { $body::<Eight>($($a),*) }
    #[inline(never)] pub fn $name($($a: $t),*) { if unsafe { crate::win::IsProcessorFeaturePresent(40) } != 0 { unsafe { $wide($($a),*) } } else { $body::<Four>($($a),*) } }
} }
/// Covers a row evenly with one color.
#[inline(always)]
fn tint_body<L: Lanes>(row: &mut [u32], c: u32, a: u32) {
    let (full, cc, aa) = (L::px(0xFF00_0000 | c), L::px(c), L::px(a));
    let (n, p, mut i) = (row.len(), row.as_mut_ptr(), 0);
    if a == 256 { while i + L::N <= n { unsafe { L::store(p.add(i), full); } i += L::N; } }
    while i + L::N <= n { unsafe { let p = p.add(i); L::store(p, L::mix(L::load(p), cc, aa)); } i += L::N; }
    for p in &mut row[i..] { *p = blend(*p, c, a); }
}
/// Covers a row with one color, as strongly as the mask says. Most of a mask is often empty.
#[inline(always)]
fn cover_body<L: Lanes>(row: &mut [u32], mask: &[u8], c: u32, k: u32) {
    let (cc, kk) = (L::px(c), L::px(k));
    let (n, mut i) = (row.len().min(mask.len()), 0);
    while i + L::N <= n {
        unsafe {
            let (p, m) = (row.as_mut_ptr().add(i), mask.as_ptr().add(i));
            if (m as *const u32).read_unaligned() | (m.add(L::N - 4) as *const u32).read_unaligned() != 0 { L::store(p, L::mix(L::load(p), cc, L::cover(m, kk))); }
        }
        i += L::N;
    }
    while i < n { let m = mask[i] as u32; row[i] = blend(row[i], c, (m + (m >> 7)) * k >> 8); i += 1; }
}
/// Copies a row, darkened to `k` of 256.
#[inline(always)]
fn darken_body<L: Lanes>(d: &mut [u32], s: &[u32], k: u32) {
    let (zero, a) = (L::px(0), L::px(256 - k));
    let (n, mut i) = (d.len().min(s.len()), 0);
    while i + L::N <= n { unsafe { L::store(d.as_mut_ptr().add(i), L::mix(L::load(s.as_ptr().add(i)), zero, a)); } i += L::N; }
    while i < n { d[i] = blend(s[i], 0, 256 - k); i += 1; }
}
/// How far these pixels of a row are from a line.
#[inline(always)]
fn away<L: Lanes>(x: L, y: f32, s: &[f32; 4]) -> L {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l2 = dx * dx + dy * dy;
    let (qx, qy) = (x - L::all(s[0]), y - s[1]);
    // A line without length is a dot: everything is nearest to its start.
    let t = ((qx * L::all(dx) + L::all(qy * dy)) / L::all(if l2 > 0.0 { l2 } else { 1.0 })).unit();
    let (ex, ey) = (qx - L::all(dx) * t, L::all(qy) - L::all(dy) * t);
    (ex * ex + ey * ey).sqrt()
}
/// Marks in `mask`, which shows `bb`, how much of each pixel lies within `r` of any of these lines.
#[inline(always)]
fn trace_body<L: Lanes>(mask: &mut [u8], bb: Rect, segs: &[[f32; 4]], r: f32) {
    let w = bb.w() as usize;
    // The pieces of a thick stroke lie mostly on top of each other. So this keeps, for each row, the
    // longest full part so far, and the last piece goes first to make that long early on.
    let mut full: Vec<(i32, i32)> = vec![];
    for s in segs.last().into_iter().chain(segs) {
        let q = reach(s, r, &bb);
        if q.empty() { continue; }
        // Finding the ends of a row costs as much as working out a few dozen pixels.
        let wide = if q.w() > 40 { full.resize(bb.h() as usize, (0, 0)); Some(Line::new(s)) } else { None };
        for y in q.t..q.b {
            let yc = y as f32 + 0.5;
            let row = &mut mask[(y - bb.t) as usize * w..][..w];
            let (mut l, mut e, mut ml, mut me, mut had) = (q.l, q.r, q.r, q.r, (0, 0));
            if let Some(line) = &wide {
                let all = line.chord(yc, r + 0.5 + E);
                if all.0 > all.1 { continue; }
                (l, e) = ((all.0.floor() as i32).max(l), (all.1.ceil() as i32).min(e));
                let f = &mut full[(y - bb.t) as usize];
                had = *f;
                if l >= e || had.0 <= l && e <= had.1 { continue; }
                (ml, me) = (e, e);
                let mid = line.chord(yc, r - 0.5 - E);
                if mid.0 <= mid.1 { let (a, b) = ((mid.0.ceil() as i32).clamp(l, e), (mid.1.floor() as i32).clamp(l, e)); if a < b { (ml, me) = (a, b); } }
                if ml < me && !(had.0 <= ml && me <= had.1) {
                    row[(ml - bb.l) as usize..(me - bb.l) as usize].fill(255);
                    if ml <= had.1 && had.0 <= me { *f = (had.0.min(ml), had.1.max(me)); } else if me - ml > had.1 - had.0 { *f = (ml, me); }
                }
            }
            for (from, to) in [(l, ml), (me, e)] {
                if had.0 <= from && to <= had.1 { continue; }
                let (mut x, to) = ((from - bb.l) as usize, (to - bb.l) as usize);
                while x < to {
                    // The last few can overlap ones already done: a second time changes nothing.
                    let n = w.min(L::N);
                    x = x.min(w - n);
                    let v = (L::all(r + 0.5) - away(L::steps((bb.l + x as i32) as f32 + 0.5), yc, s)).unit() * L::all(255.0);
                    let part = &mut row[x..x + n];
                    if n == L::N { unsafe { v.raise(part.as_mut_ptr()); } } else {
                        let mut few = [0; 8];
                        few[..n].copy_from_slice(part);
                        unsafe { v.raise(few.as_mut_ptr()); }
                        part.copy_from_slice(&few[..n]);
                    }
                    x += n;
                }
            }
        }
    }
}
fast!(tint, tint_body, tint_wide, (row: &mut [u32], c: u32, a: u32));
fast!(cover, cover_body, cover_wide, (row: &mut [u32], mask: &[u8], c: u32, k: u32));
fast!(darken, darken_body, darken_wide, (d: &mut [u32], s: &[u32], k: u32));
fast!(trace, trace_body, trace_wide, (mask: &mut [u8], bb: Rect, segs: &[[f32; 4]], r: f32));
/// The pixels within `q` that a line of this thickness can touch.
#[inline(always)]
fn reach(s: &[f32; 4], r: f32, q: &Rect) -> Rect {
    Rect::new((s[0].min(s[2]) - r - 1.0).floor() as i32, (s[1].min(s[3]) - r - 1.0).floor() as i32,
        (s[0].max(s[2]) + r + 1.0).ceil() as i32, (s[1].max(s[3]) + r + 1.0).ceil() as i32).and(q)
}
/// Takes white text off its black canvas, which is left black.
pub fn lift(px: &mut [u32], a: &mut [u8]) {
    let (n, mut i) = (px.len().min(a.len()), 0);
    while i + 8 <= n {
        unsafe {
            let p = px.as_mut_ptr().add(i) as *mut __m128i;
            let (v, w) = (_mm_srli_epi32::<8>(_mm_loadu_si128(p)), _mm_srli_epi32::<8>(_mm_loadu_si128(p.add(1))));
            let v = _mm_packs_epi32(_mm_and_si128(v, _mm_set1_epi32(255)), _mm_and_si128(w, _mm_set1_epi32(255)));
            _mm_storel_epi64(a.as_mut_ptr().add(i) as _, _mm_packus_epi16(v, v));
            _mm_storeu_si128(p, _mm_setzero_si128());
            _mm_storeu_si128(p.add(1), _mm_setzero_si128());
        }
        i += 8;
    }
    while i < n { a[i] = (px[i] >> 8) as u8; px[i] = 0; i += 1; }
}
/// The same picture `fine` times smaller, each pixel the average of what it stands for. Fills
/// `curve` if it is empty.
pub fn shrink(m: &Mask, fine: usize, curve: &mut Vec<u8>) -> Mask {
    let k = fine as i32;
    let (w, h) = ((m.w + k - 1) / k, (m.h + k - 1) / k);
    let mut sum = vec![0u32; (w * h) as usize];
    for y in 0..m.h {
        let out = &mut sum[(y / k * w) as usize..][..w as usize];
        let row = &m.a[(y * m.w) as usize..][..m.w as usize];
        let mut x = 0;
        while fine == 4 && x + 16 <= row.len() {
            // Neighbors are added in twos, and those in twos again.
            unsafe {
                let v = _mm_loadu_si128(row.as_ptr().add(x) as _);
                let twos = _mm_add_epi16(_mm_and_si128(v, _mm_set1_epi16(255)), _mm_srli_epi16::<8>(v));
                let to = out[x / 4..x / 4 + 4].as_mut_ptr() as *mut __m128i;
                _mm_storeu_si128(to, _mm_add_epi32(_mm_loadu_si128(to), _mm_madd_epi16(twos, _mm_set1_epi16(1))));
            }
            x += 16;
        }
        while x < row.len() { out[x / fine] += row[x] as u32; x += 1; }
    }
    // A slight lift keeps thin strokes from looking washed out.
    const FULL: usize = 255 * 16;
    if curve.is_empty() { *curve = (0..=FULL).map(|v| ((v as f32 / FULL as f32).powf(0.82) * 255.0) as u8).collect(); }
    let (mut a, up) = (vec![0; sum.len()], 16 / (fine * fine));
    for i in 0..a.len() { a[i] = curve[sum[i] as usize * up]; }
    Mask { w, h, a }
}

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
    fn sdf(&mut self, bx: (f32, f32, f32, f32), c: u32, a: f32, hollow: bool, part: impl Fn(f32) -> ((f32, f32), (f32, f32)), cov: impl Fn(Four, f32) -> Four) {
        let r = Rect::new(bx.0.floor() as i32, bx.1.floor() as i32, bx.2.ceil() as i32, bx.3.ceil() as i32).and(&self.clip);
        if r.empty() { return; }
        let k = a * self.alpha * 256.0;
        let (cc, kk) = (Four::px(c), Four::all(k));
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
            for (from, to) in [(l, ml), (me, e)] {
                let part = &mut row[from as usize..to as usize];
                let (n, mut i) = (part.len(), 0);
                while i < n {
                    let a = (cov(Four::steps(from as f32 + i as f32 + 0.5), yc).unit() * kk).whole();
                    // Fewer than four are drawn on a copy, so that nothing past the end is touched.
                    let mut few = [0; 4];
                    let last = n - i < 4;
                    if last { for j in i..n { few[j - i] = part[j]; } }
                    unsafe { let p = if last { few.as_mut_ptr() } else { part.as_mut_ptr().add(i) }; Four::store(p, Four::mix(Four::load(p), cc, a)); }
                    if last { for j in i..n { part[j] = few[j - i]; } }
                    i += 4;
                }
            }
        }
    }

    /// Fills whole pixels.
    pub fn fill(&mut self, r: Rect, c: u32, a: f32) {
        let (q, k) = (r.and(&self.clip), (a * self.alpha * 256.0) as u32);
        if !q.empty() { for y in q.t..q.b { tint(&mut self.px[((y - self.top) * self.w + q.l) as usize..][..q.w() as usize], c, k); } }
    }

    #[inline(never)]
    pub fn stick(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, wd: f32, c: u32, a: f32) {
        let (r, s) = (wd / 2.0, [x0, y0, x1, y1]);
        let line = Line::new(&s);
        self.sdf((x0.min(x1) - r - 1.0, y0.min(y1) - r - 1.0, x0.max(x1) + r + 1.0, y0.max(y1) + r + 1.0), c, a, false,
            |y| (line.chord(y, r + 0.5 + E), line.chord(y, r - 0.5 - E)),
            |x, y| Four::all(r + 0.5) - away(x, y, &s));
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
        let (long, solid, edges) = (Line::new(&shaft), Line::new(&body), sides.map(|s| Line::new(&s)));
        self.sdf(bx, c, 1.0, false, |y| {
            let mut all = long.chord(y, r + 0.5 + E);
            for s in &edges { let q = s.chord(y, 2.0); all = (all.0.min(q.0), all.1.max(q.1)); }
            (all, if whole > 0.0 { solid.chord(y, r - 0.5 - E) } else { (1.0, 0.0) })
        }, |x, y| {
            let n = Four::all;
            let (qx, qy) = (x - n(p.0), y - p.1);
            let (u, v) = (n(0.0) - (qx * n(ux) + n(qy * uy)), (qx * n(uy) - n(qy * ux)).abs());
            let point = u * n(sn) - v * n(cs);
            let back = v * n(ex) - (u - n(notch)) * n(ey);
            point.min(back.max(n(r) - away(x, y, &shaft))) + n(0.5)
        });
    }

    #[inline(never)]
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - 1.0, y - 1.0, x + w + 1.0, y + h + 1.0), c, a, false,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + 0.5 + E), slice(cx, hx, q, r - 0.5 - E)) },
            |px, py| Four::all(0.5) - rr(px - Four::all(cx), py - cy, hx, hy, r));
    }

    #[inline(never)]
    pub fn ring(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, t: f32, c: u32, a: f32) {
        let (cx, cy, hx, hy, o) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r, t / 2.0 + 0.5 + E);
        self.sdf((x - t - 1.0, y - t - 1.0, x + w + t + 1.0, y + h + t + 1.0), c, a, true,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + o), slice(cx, hx, q, r - o)) },
            |px, py| Four::all(t / 2.0 + 0.5) - rr(px - Four::all(cx), py - cy, hx, hy, r).abs());
    }

    /// A stick that grows from one thickness to another.
    #[inline(never)]
    pub fn wedge(&mut self, x0: f32, x1: f32, cy: f32, w0: f32, w1: f32, c: u32) {
        self.sdf((x0 - 1.0, cy - w1, x1 + 1.0, cy + w1), c, 1.0, false, |_| ((x0 - 1.0, x1 + 1.0), (1.0, 0.0)), |x, y| {
            let n = Four::all;
            let t = ((x - n(x0)) / n(x1 - x0)).unit();
            ((n(w0) + n(w1 - w0) * t) / n(2.0) + n(0.5) - n((y - cy).abs())).min(x - n(x0) + n(0.5)).min(n(x1) - x + n(0.5))
        });
    }

    #[inline(never)]
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, a: f32) {
        let (cx, cy, hx, hy) = (x + w / 2.0, y + h / 2.0, w / 2.0 - r, h / 2.0 - r);
        self.sdf((x - blur, y - blur, x + w + blur, y + h + blur), 0x0C0412, a, false,
            |py| { let q = (py - cy).abs() - hy; (slice(cx, hx, q, r + blur + E), slice(cx, hx, q, r - E)) }, |px, py| {
            let v = (Four::all(1.0) - (rr(px - Four::all(cx), py - cy, hx, hy, r) / Four::all(blur)).max(Four::all(0.0))).unit();
            v * v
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
        // A long stroke has thousands of pieces, most of them far from here, so those go first and
        // are not looked at again.
        let (cl, ct, cr, cb) = (self.clip.l as f32 - r - 2.0, self.clip.t as f32 - r - 2.0, self.clip.r as f32 + r + 2.0, self.clip.b as f32 + r + 2.0);
        let mut here = Vec::with_capacity(segs.len().min(64));
        for s in segs {
            if (s[0] < cl) & (s[2] < cl) | (s[0] > cr) & (s[2] > cr) | (s[1] < ct) & (s[3] < ct) | (s[1] > cb) & (s[3] > cb) { continue; }
            let q = reach(s, r, &self.clip);
            if q.empty() { continue; }
            here.push(*s);
            l = l.min(q.l as f32); t = t.min(q.t as f32); rr = rr.max(q.r as f32); b = b.max(q.b as f32);
        }
        if l >= rr { return; }
        let bb = Rect::new(l as i32, t as i32, rr as i32, b as i32);
        let w = bb.w();
        scratch.clear();
        scratch.resize((w * bb.h()) as usize, 0);
        trace(scratch, bb, &here, r);
        let k = (a * self.alpha * 256.0) as u32;
        for y in 0..bb.h() {
            let src = &scratch[(y * w) as usize..][..w as usize];
            cover(&mut self.px[((y + bb.t - self.top) * self.w + bb.l) as usize..][..w as usize], src, c, k);
        }
    }
}

/// How far pixels of a row are from the edge of a rounded box: less than zero inside it.
#[inline(always)]
fn rr(x: Four, y: f32, hx: f32, hy: f32, r: f32) -> Four {
    let (n, qy) = (Four::all, y.abs() - hy);
    let qx = x.abs() - n(hx);
    let (ox, oy) = (qx.max(n(0.0)), qy.max(0.0));
    (ox * ox + n(oy * oy)).sqrt() + qx.max(n(qy)).min(n(0.0)) - n(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// One pixel at a time, to check the quicker way against.
    fn rr(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
        let (qx, qy) = (x.abs() - hx, y.abs() - hy);
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }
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
    /// Four pixels at a time, as on older processors, eight, and one must all give the same.
    #[test]
    fn any_processor_draws_the_same() {
        let mut n = 88_172_645_463_325_252u64;
        let mut any = move |to: usize| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; (n >> 20) as usize % to };
        for i in 0..3000 {
            let (len, c, k) = (any(41), any(1 << 24) as u32, [any(257) as u32, 256, 0][i % 3]);
            let row: Vec<u32> = (0..len).map(|_| any(1 << 32) as u32 | 0xFF00_0000).collect();
            let mask: Vec<u8> = (0..len).map(|j| if j / 9 % 2 == i % 2 { 0 } else { [any(256) as u8, 255][any(2)] }).collect();
            let same = |what: &str, four: &dyn Fn(&mut [u32]), best: &dyn Fn(&mut [u32]), one: &dyn Fn(usize) -> u32| {
                let (mut a, mut b) = (row.clone(), row.clone());
                four(&mut a); best(&mut b);
                let c: Vec<u32> = (0..len).map(one).collect();
                assert!(a == c && b == c, "{what} {i}: {a:x?} {b:x?} {c:x?}");
            };
            same("tint", &|r| tint_body::<Four>(r, c, k), &|r| tint(r, c, k), &|j| blend(row[j], c, k));
            same("cover", &|r| cover_body::<Four>(r, &mask, c, k), &|r| cover(r, &mask, c, k), &|j| blend(row[j], c, (mask[j] as u32 + (mask[j] as u32 >> 7)) * k >> 8));
            same("darken", &|r| darken_body::<Four>(r, &row, k), &|r| darken(r, &row, k), &|j| blend(0, row[j], k));
            let bb = Rect::wh(any(60) as i32 - 30, any(60) as i32 - 30, 1 + any(if i % 2 == 0 { 12 } else { 90 }) as i32, 1 + any(20) as i32);
            let mut at = || any(1500) as f32 / 10.0 - 60.0;
            let (p, r) = ([at(), at()], [0.4, 1.5, 6.0, 30.0][i % 4]);
            let segs = [[p[0], p[1], at(), at()], [p[0], p[1], p[0], p[1]]];
            let size = (bb.w() * bb.h()) as usize;
            let (mut a, mut b) = (vec![0; size], vec![0; size]);
            trace_body::<Four>(&mut a, bb, &segs, r); trace(&mut b, bb, &segs, r);
            for j in 0..size {
                let (x, y) = ((bb.l + j as i32 % bb.w()) as f32 + 0.5, (bb.t + j as i32 / bb.w()) as f32 + 0.5);
                let v = segs.iter().map(|s| ((r + 0.5 - seg_dist(x, y, s[0], s[1], s[2], s[3])).clamp(0.0, 1.0) * 255.0) as u8).max().unwrap();
                assert!(a[j] == v && b[j] == v, "line {i} at {x},{y}: {} {} {v}", a[j], b[j]);
            }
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
