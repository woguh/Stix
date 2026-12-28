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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face { Ui, Bold, Note }

struct Engine { dc: H, fonts: Vec<(Face, i32, H)>, dib: Option<Dib>, masks: Vec<(String, Face, i32, Rc<Mask>)> }
local!(ENGINE: Engine = Engine { dc: 0, fonts: Vec::new(), dib: None, masks: Vec::new() });

/// Drops cached text while Stix sits idle, except the smallest pieces, such as the digits of a size.
pub fn forget_text() { ENGINE.with(|e| {
    let e = &mut *e.borrow_mut();
    e.masks.retain(|m| m.0.len() <= 8 && m.2 <= 24);
    let extra = e.masks.len().saturating_sub(24);
    e.masks.drain(..extra);
    e.masks.shrink_to_fit();
}) }
/// Drops what is only needed to draw new text.
pub fn forget_fonts() { ENGINE.with(|e| {
    let e = &mut *e.borrow_mut();
    e.dib = None;
    unsafe { if e.dc != 0 { DeleteDC(e.dc); e.dc = 0; } for f in core::mem::take(&mut e.fonts) { DeleteObject(f.2); } }
}) }

/// Anti-aliased text as a coverage mask. Handles line breaks. `px` is the font height.
pub fn text(s: &str, face: Face, px: i32) -> Rc<Mask> {
    ENGINE.with(|e| {
        let e = &mut *e.borrow_mut();
        if let Some(m) = e.masks.iter().find(|m| m.2 == px && m.1 == face && m.0 == s) { return m.3.clone(); }
        // Big notes make big masks, so the oldest go once they add up.
        while e.masks.len() > 96 || (e.masks.len() > 8 && e.masks.iter().map(|m| m.3.a.len()).sum::<usize>() > 6 << 20) { e.masks.remove(0); }
        let fine = if px <= 48 { 4 } else if px <= 110 { 2 } else { 1 };
        let m = unsafe { e.draw(s, face, px * fine) };
        let m = Rc::new(if fine == 1 { m } else { shrink(m, fine as usize) });
        e.masks.push((s.to_string(), face, px, m.clone()));
        m
    })
}
/// Advance width, counting trailing spaces.
pub fn width(s: &str, face: Face, px: i32) -> i32 { text(&format!("{s}."), face, px).w - text(".", face, px).w }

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

/// Small text is drawn several times larger, then averaged down, so it stays smooth.
fn shrink(m: Mask, fine: usize) -> Mask {
    let k = fine as i32;
    let (w, h) = ((m.w + k - 1) / k, (m.h + k - 1) / k);
    let mut sum = vec![0u32; (w * h) as usize];
    for y in 0..m.h {
        let out = &mut sum[(y / k * w) as usize..][..w as usize];
        for (x, v) in m.a[(y * m.w) as usize..][..m.w as usize].iter().enumerate() { out[x / fine] += *v as u32; }
    }
    // A slight lift keeps thin strokes from looking washed out.
    let a = sum.iter().map(|&v| { let v = v as f32 / (255 * k * k) as f32; (v.powf(0.82) * 255.0) as u8 }).collect();
    Mask { w, h, a }
}

impl Engine {
    unsafe fn draw(&mut self, s: &str, face: Face, px: i32) -> Mask {
        // DrawTextW reads the pointer even when told the length is zero.
        if s.is_empty() { return Mask { w: 1, h: 1, a: vec![0] }; }
        if self.dc == 0 { self.dc = CreateCompatibleDC(0); }
        let font = match self.fonts.iter().find(|f| f.0 == face && f.1 == px) { Some(f) => f.2, None => {
            let (n, wt) = match face { Face::Ui => ("Bahnschrift", 400), Face::Bold => ("Bahnschrift", 600), Face::Note => ("Segoe UI", 600) };
            let f = CreateFontW(-px, 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 4, 0, w(n).as_ptr());
            self.fonts.push((face, px, f));
            f
        } };
        let t: Vec<u16> = s.encode_utf16().collect();
        const FLAGS: u32 = 0x800 | 0x40; // DT_NOPREFIX | DT_EXPANDTABS
        let mut r = RECT::default();
        SelectObject(self.dc, font);
        DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut r, FLAGS | 0x400);
        let (tw, th) = ((r.r + px / 4).max(1), r.b.max(1));
        if self.dib.as_ref().map_or(true, |d| d.w < tw || d.h < th) {
            let (ow, oh) = self.dib.as_ref().map_or((512, 64), |d| (d.w, d.h));
            self.dib = Dib::new(ow.max(tw), oh.max(th));
        }
        let Some(d) = self.dib.as_mut() else { return Mask::default() };
        let dw = d.w;
        for y in 0..th { d.px_mut()[(y * dw) as usize..][..tw as usize].fill(0); }
        let old = SelectObject(d.dc, font);
        SetTextColor(d.dc, 0xFFFFFF);
        SetBkMode(d.dc, 1);
        let mut r = RECT { l: 0, t: 0, r: tw, b: th };
        DrawTextW(d.dc, t.as_ptr(), t.len() as i32, &mut r, FLAGS);
        GdiFlush();
        SelectObject(d.dc, old);
        let mut a = Vec::with_capacity((tw * th) as usize);
        for y in 0..th { a.extend(d.px()[(y * dw) as usize..][..tw as usize].iter().map(|p| (p >> 8) as u8)); }
        Mask { w: tw, h: th, a }
    }
}
