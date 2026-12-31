//! Pinned shots: small always-on-top pictures you can drag around.
#[allow(unused_imports)]
use crate::{gfx::{Dib, Image}, menu, output, raster::{blend, Math, PURPLE}, sys::*, win::*};

/// `cut` holds the pixels at rounded corners, which are shown in the color of the edge.
struct Pin { dib: Dib, cut: Vec<(usize, u32)>, zoom: f32 }
impl Pin {
    /// A second copy of the pixels exists only while one is needed.
    fn picture(&self) -> Image {
        let mut px = self.dib.px().to_vec();
        for (i, p) in &self.cut { px[*i] = *p; }
        Image { w: self.dib.w, h: self.dib.h, px }
    }
}
const EDGE: i32 = 2;

pub fn register() {
    unsafe {
        let n = w("StixPin");
        RegisterClassExW(&WNDCLASSEXW { size: 80, style: 0x20000 | 8, proc_: Some(wndproc), inst: inst(), cursor: LoadCursorW(0, 32646), name: n.as_ptr(), ..Default::default() });
    }
}
/// Pins a picture exactly where it was captured.
pub fn open(img: Image, x: i32, y: i32) {
    let Some(mut dib) = Dib::new(img.w, img.h) else { return };
    dib.px_mut().copy_from_slice(&img.px);
    let mut cut = vec![];
    if img.cut() { for (i, &p) in img.px.iter().enumerate().filter(|p| p.1 >> 24 != 255) { cut.push((i, p)); dib.px_mut()[i] = blend(PURPLE, p, p >> 24); } }
    let (iw, ih) = (img.w + 2 * EDGE, img.h + 2 * EDGE);
    unsafe {
        let h = CreateWindowExW(0x8 | 0x80, w("StixPin").as_ptr(), w("Pinned screenshot").as_ptr(), 0x8000_0000, x - EDGE, y - EDGE, iw, ih, 0, 0, inst(), core::ptr::null_mut());
        // The edge follows the curve.
        if !cut.is_empty() { DwmSetWindowAttribute(h, 33, &2u32 as *const u32 as _, 4); }
        SetWindowLongPtrW(h, -21, Box::into_raw(Box::new(Pin { dib, cut, zoom: 1.0 })) as isize);
        ShowWindow(h, 5);
        SetForegroundWindow(h);
    }
}
unsafe fn zoom(h: H, p: &mut Pin, z: f32, about: POINT) {
    let z = z.clamp(0.2, 5.0);
    let mut r = RECT::default();
    GetWindowRect(h, &mut r);
    let (nw, nh) = ((p.dib.w as f32 * z) as i32 + 2 * EDGE, (p.dib.h as f32 * z) as i32 + 2 * EDGE);
    if nw < 24 || nh < 24 { return; }
    let k = z / p.zoom;
    p.zoom = z;
    // Keeps the point under the cursor still.
    let at = |c: i32, o: i32| c - ((c - o) as f32 * k).round() as i32;
    SetWindowPos(h, 0, at(about.x, r.l), at(about.y, r.t), nw, nh, 0x4 | 0x10 | 0x100);
    InvalidateRect(h, core::ptr::null(), 0);
}
unsafe fn copy(h: H, p: &Pin) { if !output::copy(h, &p.picture()) { MessageBoxW(h, w("Not copied. Another app is using the clipboard. Try again.").as_ptr(), w("Stix").as_ptr(), 0x30); } }
unsafe extern "system" fn wndproc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    let ptr = GetWindowLongPtrW(h, -21) as *mut Pin;
    if ptr.is_null() { return DefWindowProcW(h, m, wp, lp); }
    match m {
        0x0F => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let brush = CreateSolidBrush(bgr(PURPLE));
            let old = SelectObject(dc, brush);
            for (x, y, w, h) in [(0, 0, r.r, EDGE), (0, r.b - EDGE, r.r, EDGE), (0, 0, EDGE, r.b), (r.r - EDGE, 0, EDGE, r.b)] { PatBlt(dc, x, y, w, h, 0xF00021); }
            SelectObject(dc, old);
            DeleteObject(brush);
            let p = &*ptr;
            if p.zoom == 1.0 { BitBlt(dc, EDGE, EDGE, p.dib.w, p.dib.h, p.dib.dc, 0, 0, SRCCOPY); }
            else { SetStretchBltMode(dc, 4); StretchBlt(dc, EDGE, EDGE, r.r - 2 * EDGE, r.b - 2 * EDGE, p.dib.dc, 0, 0, p.dib.w, p.dib.h, SRCCOPY); }
            EndPaint(h, &ps);
        }
        0x14 => return 1,
        0x201 => { ReleaseCapture(); SendMessageW(h, 0xA1, 2, 0); }
        0x203 | 0xA3 | 0x207 => { DestroyWindow(h); }
        0x20A => zoom(h, &mut *ptr, (*ptr).zoom * if (wp >> 16) as i16 > 0 { 1.1 } else { 1.0 / 1.1 }, POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }),
        0x100 => match wp as u32 {
            0x1B => { DestroyWindow(h); }
            0x43 if key_down(0x11) => copy(h, &*ptr),
            _ => {}
        },
        0x205 => {
            let c = cursor_pos();
            match menu::show(h, &[(1, true, "Copy\tCtrl+C"), (2, true, "Save as"), (3, true, "Actual size"), (0, false, ""), (4, true, "Unpin\tEsc")]) {
                1 => copy(h, &*ptr),
                2 => {
                    let s = crate::settings::Settings::load();
                    if let Some(f) = output::ask_path(h, &s.folder, s.jpg) {
                        if let Err(e) = output::save(&f, &(*ptr).picture()) { MessageBoxW(h, w(&e).as_ptr(), w("Stix").as_ptr(), 0x30); }
                    }
                }
                3 => zoom(h, &mut *ptr, 1.0, c),
                4 => { DestroyWindow(h); }
                _ => {}
            }
        }
        0x82 => { SetWindowLongPtrW(h, -21, 0); drop(Box::from_raw(ptr)); return DefWindowProcW(h, m, wp, lp); }
        _ => if !menu::handle(m, lp) { return DefWindowProcW(h, m, wp, lp) },
    }
    0
}
