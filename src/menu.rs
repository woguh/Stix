//! Right-click menus in Stix's own colors. Windows still runs them, so arrow keys, Enter and Esc
//! work as in any other menu.
use crate::{gfx::*, raster::*, sys::*, win::*};

struct Row { name: String, key: String, s: f32 }

/// Shows a menu at the pointer. An empty name is a divider. Returns the chosen id, or 0.
pub fn show(hwnd: H, items: &[(u32, bool, &str)]) -> u32 {
    let p = cursor_pos();
    let s = monitor_at(p.x, p.y).2;
    let rows: Vec<Row> = items.iter().map(|i| { let (a, b) = i.2.split_once('\t').unwrap_or((i.2, "")); Row { name: a.into(), key: b.into(), s } }).collect();
    unsafe {
        let m = CreatePopupMenu();
        let bg = CreateSolidBrush(bgr(PLUM));
        SetMenuInfo(m, &MENUINFO { size: 40, mask: 0x2 | 0x10, style: 0x8000_0000, back: bg, ..Default::default() });
        for (i, (id, on, _)) in items.iter().enumerate() {
            let name = w(&rows[i].name);
            // Owner-drawn, with the name kept for screen readers and first-letter keys.
            let info = MENUITEMINFOW { size: 80, mask: 0x1 | 0x2 | 0x20 | 0x40 | 0x100, ty: 0x100 | if rows[i].name.is_empty() { 0x800 } else { 0 }, state: if *on { 0 } else { 3 }, id: *id, data: &rows[i] as *const Row as usize, text: name.as_ptr(), ..Default::default() };
            InsertMenuItemW(m, i as u32, 1, &info);
        }
        SetForegroundWindow(hwnd);
        let r = TrackPopupMenu(m, 0x100 | 0x2, p.x, p.y, 0, hwnd, core::ptr::null());
        DestroyMenu(m);
        DeleteObject(bg);
        r as u32
    }
}
/// Answers Windows' questions about the menu. True if the message was one.
pub unsafe fn handle(msg: u32, lp: isize) -> bool {
    match msg {
        0x2C => {
            let q = &mut *(lp as *mut MEASUREITEM);
            let r = &*(q.data as *const Row);
            let f = (14.0 * r.s) as i32;
            let keys = if r.key.is_empty() { 0 } else { width(&r.key, Face::Ui, f) + (36.0 * r.s) as i32 };
            q.w = (width(&r.name, Face::Ui, f) + keys + (32.0 * r.s) as i32).max((150.0 * r.s) as i32) as u32;
            q.h = (if r.name.is_empty() { 9.0 } else { 32.0 } * r.s) as u32;
        }
        0x2B => {
            let q = &*(lp as *const DRAWITEM);
            let r = &*(q.data as *const Row);
            let (w, h, s) = (q.rc.r - q.rc.l, q.rc.b - q.rc.t, r.s);
            let Some(mut d) = Dib::new(w, h) else { return true };
            let dc = d.dc;
            let mut c = Canvas::new(d.px_mut(), w, h);
            c.px.fill(0xFF00_0000 | PLUM);
            if r.name.is_empty() { c.rrect(12.0 * s, (h / 2) as f32, w as f32 - 24.0 * s, s.round().max(1.0), 0.0, DEEP, 1.0); }
            else {
                let (hot, off) = (q.state & 1 != 0, q.state & 2 != 0);
                if hot && !off { c.rrect(4.0 * s, s, w as f32 - 8.0 * s, h as f32 - 2.0 * s, 6.0 * s, PURPLE, 1.0); }
                let f = (14.0 * s) as i32;
                let a = if off { 0.4 } else { 1.0 };
                let m = text(&r.name, Face::Ui, f);
                let y = (h - m.h) / 2;
                c.mask(&m, (16.0 * s) as i32, y, WHITE, a);
                if !r.key.is_empty() { c.mask(&text(&r.key, Face::Ui, f), w - (16.0 * s) as i32 - width(&r.key, Face::Ui, f), y, if hot { LILAC } else { MUTED }, a); }
            }
            BitBlt(q.dc, q.rc.l, q.rc.t, w, h, dc, 0, 0, SRCCOPY);
        }
        // The menu's own window has just been made; round and tint its edge.
        0x117 => {
            let h = FindWindowW(32768 as *const u16, core::ptr::null());
            if h != 0 { let (edge, round) = (bgr(DEEP), 3u32); DwmSetWindowAttribute(h, 34, &edge as *const _ as _, 4); DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4); }
        }
        _ => return false,
    }
    true
}
