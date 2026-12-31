//! Bitmaps GDI can copy from, and cached text masks.
use crate::{raster::*, sys::*, win::*};

pub struct Dib { pub dc: H, bmp: H, old: H, bits: *mut u32, pub w: i32, pub h: i32 }
impl Dib {
    pub fn new(w: i32, h: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(0);
            let mut bits: PVOID = core::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bmi(w, -h), 0, &mut bits, 0, 0);
            if bmp == 0 || bits.is_null() { DeleteDC(dc); return None; }
            let old = SelectObject(dc, bmp);
            Some(Dib { dc, bmp, old, bits: bits as *mut u32, w, h })
        }
    }
    pub fn px(&self) -> &[u32] { unsafe { core::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) } }
    pub fn px_mut(&mut self) -> &mut [u32] { unsafe { core::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) } }
}
impl Drop for Dib { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); DeleteObject(self.bmp); DeleteDC(self.dc); } } }

#[derive(Clone, Default)]
pub struct Image { pub w: i32, pub h: i32, pub px: Vec<u32> }
impl Image {
    /// Whether rounded corners were cut out of it. That always reaches a pixel in a corner.
    pub fn cut(&self) -> bool { let (w, n) = (self.w as usize, self.px.len()); n > 0 && [0, w - 1, n - w, n - 1].iter().any(|&i| self.px[i] >> 24 != 255) }
    /// For places that can't show see-through pixels.
    pub fn on(&self, back: u32) -> Image { Image { px: self.px.iter().map(|&p| if p >> 24 == 255 { p } else { blend(back, p, p >> 24) }).collect(), ..*self } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face { Ui, Bold, Note }

/// The canvas for new text is black between uses. `curve` is what `shrink` looks brightness up in.
struct Engine { dc: H, fonts: Vec<(Face, i32, H)>, dib: Option<Dib>, curve: Vec<u8>, masks: Vec<(String, Face, i32, Rc<Mask>)>, widths: Vec<(String, Face, i32, i32)> }
local!(ENGINE: Engine = Engine { dc: 0, fonts: Vec::new(), dib: None, curve: Vec::new(), masks: Vec::new(), widths: Vec::new() });
/// How many times larger text of this height is drawn first, so that small text comes out smooth.
fn fineness(px: i32) -> i32 { if px <= 48 { 4 } else if px <= 110 { 2 } else { 1 } }

/// Drops cached text while Stix sits idle, except the smallest pieces, such as the digits of a size.
pub fn forget_text() { ENGINE.with(|e| {
    let e = &mut *e.borrow_mut();
    fn few<T>(v: &mut Vec<(String, Face, i32, T)>) {
        v.retain(|m| m.0.len() <= 8 && m.2 <= 24);
        let extra = v.len().saturating_sub(24);
        v.drain(..extra);
        v.shrink_to_fit();
    }
    few(&mut e.masks);
    few(&mut e.widths);
}) }
/// Drops what is only needed to draw new text.
pub fn forget_fonts() { ENGINE.with(|e| {
    let e = &mut *e.borrow_mut();
    (e.dib, e.curve) = (None, Vec::new());
    unsafe { if e.dc != 0 { DeleteDC(e.dc); e.dc = 0; } for f in core::mem::take(&mut e.fonts) { DeleteObject(f.2); } }
}) }

/// Anti-aliased text as a coverage mask. Handles line breaks. `px` is the font height.
pub fn text(s: &str, face: Face, px: i32) -> Rc<Mask> {
    ENGINE.with(|e| {
        let e = &mut *e.borrow_mut();
        if let Some(m) = e.masks.iter().find(|m| m.2 == px && m.1 == face && m.0 == s) { return m.3.clone(); }
        // Big notes make big masks, so the oldest go once they add up.
        while e.masks.len() > 96 || (e.masks.len() > 8 && e.masks.iter().map(|m| m.3.a.len()).sum::<usize>() > 6 << 20) { e.masks.remove(0); }
        let fine = fineness(px);
        let m = unsafe { e.draw(s, face, px * fine) };
        let m = Rc::new(if fine == 1 { m } else { shrink(&m, fine as usize, &mut e.curve) });
        e.masks.push((s.to_string(), face, px, m.clone()));
        m
    })
}
/// Advance width, counting trailing spaces. Only measured, which is far quicker than drawing it.
pub fn width(s: &str, face: Face, px: i32) -> i32 {
    ENGINE.with(|e| {
        let e = &mut *e.borrow_mut();
        if let Some(m) = e.widths.iter().find(|m| m.2 == px && m.1 == face && m.0 == s) { return m.3; }
        if e.widths.len() > 96 { e.widths.remove(0); }
        let k = fineness(px);
        let mut wide = |s: &str| (unsafe { e.measure(&s.encode_utf16().collect::<Vec<_>>(), face, px * k) }.1 + k - 1) / k;
        let w = wide(&format!("{s}.")) - wide(".");
        e.widths.push((s.to_string(), face, px, w));
        w
    })
}

/// Lays out bold digits from ready-made pieces, because a size changes on every move and drawing
/// each one afresh would cost more than the rest of the text on screen. Returns the width.
pub fn each_digit(s: &str, px: i32, mut f: impl FnMut(&Mask, i32)) -> i32 {
    let mut x = 0.0;
    for c in s.chars() {
        let mut b = [0u8; 4];
        let c = c.encode_utf8(&mut b);
        f(&text(c, Face::Bold, px), x as i32);
        // Measured over a row of eight, for a width finer than a pixel.
        x += width(&c.repeat(8), Face::Bold, px) as f32 / 8.0;
    }
    x as i32 + 1
}

/// Shortens a path in the middle until it fits.
pub fn fit(s: &str, face: Face, px: i32, max: i32) -> String {
    if width(s, face, px) <= max { return s.into(); }
    let c: Vec<char> = s.chars().collect();
    for keep in (2..c.len()).rev() {
        let (a, b) = (keep / 3, keep - keep / 3);
        let t: String = c[..a].iter().chain(&['…']).chain(&c[c.len() - b..]).collect();
        if width(&t, face, px) <= max { return t; }
    }
    "…".into()
}

const FLAGS: u32 = 0x800 | 0x40; // DT_NOPREFIX | DT_EXPANDTABS
impl Engine {
    /// The font, and how much room this text takes in it.
    unsafe fn measure(&mut self, t: &[u16], face: Face, px: i32) -> (H, i32, i32) {
        if self.dc == 0 { self.dc = CreateCompatibleDC(0); }
        let font = match self.fonts.iter().find(|f| f.0 == face && f.1 == px) { Some(f) => f.2, None => {
            let (n, wt) = match face { Face::Ui => ("Bahnschrift", 400), Face::Bold => ("Bahnschrift", 600), Face::Note => ("Segoe UI", 600) };
            let f = CreateFontW(-px, 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 4, 0, w(n).as_ptr());
            self.fonts.push((face, px, f));
            f
        } };
        let mut r = RECT::default();
        SelectObject(self.dc, font);
        DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut r, FLAGS | 0x400);
        (font, (r.r + px / 4).max(1), r.b.max(1))
    }
    unsafe fn draw(&mut self, s: &str, face: Face, px: i32) -> Mask {
        // DrawTextW reads the pointer even when told the length is zero.
        if s.is_empty() { return Mask { w: 1, h: 1, a: vec![0] }; }
        let t: Vec<u16> = s.encode_utf16().collect();
        let (font, tw, th) = self.measure(&t, face, px);
        if self.dib.as_ref().map_or(true, |d| d.w < tw || d.h < th) {
            let (ow, oh) = self.dib.as_ref().map_or((512, 64), |d| (d.w, d.h));
            self.dib = Dib::new(ow.max(tw), oh.max(th));
        }
        let Some(d) = self.dib.as_mut() else { return Mask::default() };
        let old = SelectObject(d.dc, font);
        SetTextColor(d.dc, 0xFFFFFF);
        SetBkMode(d.dc, 1);
        let mut r = RECT { l: 0, t: 0, r: tw, b: th };
        DrawTextW(d.dc, t.as_ptr(), t.len() as i32, &mut r, FLAGS);
        GdiFlush();
        SelectObject(d.dc, old);
        let (dw, mut a) = (d.w as usize, vec![0; (tw * th) as usize]);
        for (px, a) in d.px_mut().chunks_mut(dw).zip(a.chunks_mut(tw as usize)) { lift(&mut px[..tw as usize], a); }
        Mask { w: tw, h: th, a }
    }
}
