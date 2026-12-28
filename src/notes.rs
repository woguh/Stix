//! What's new: shows the changelog of a newer version, and where to get it.
use crate::{gfx::*, overlay::{frame, pill}, raster::*, sys::*, update::VERSION, win::*};

pub const W: i32 = 500;
pub const HT: i32 = 500;
/// The scrolling part, from top to bottom.
const TOP: f32 = 156.0;
const END: f32 = HT as f32 - 86.0;
const BTN: (f32, f32, f32, f32) = (W as f32 - 152.0, HT as f32 - 58.0, 124.0, 38.0);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Version, Part, First, More, Plain }
pub struct Notes { pub hwnd: H, pub dib: Option<Dib>, pub s: f32, version: String, text: String, rows: Vec<(Kind, String, f32)>, laid: f32, tall: f32, at: f32, hot: bool, keys: bool, dirty: bool }

/// Breaks `t` where it no longer fits, as `wide` measures it.
fn wrap(t: &str, max: i32, wide: impl Fn(&str) -> i32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in t.split_whitespace() {
        let line = out.last_mut().unwrap();
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if line.is_empty() || wide(&longer) <= max { *line = longer; } else { out.push(word.to_string()); }
    }
    out
}

impl Notes {
    pub fn new(hwnd: H, s: f32, version: &str, text: &str) -> Self {
        let text = if text.trim().is_empty() { "The release page says what changed." } else { text };
        Notes { hwnd, dib: None, s, version: version.into(), text: text.into(), rows: vec![], laid: 0.0, tall: 0.0, at: 0.0, hot: false, keys: false, dirty: true }
    }
    fn lay(&mut self) {
        let (s, mut y) = (self.s, 0.0);
        self.rows.clear();
        let many = self.text.lines().filter(|l| l.starts_with("## ")).count() > 1;
        for l in self.text.lines() {
            let l = l.trim().replace("**", "").replace('`', "");
            let (kind, t, gap) = if let Some(t) = l.strip_prefix("### ") { (Kind::Part, t, 10.0) }
                // The window's title already names a single version.
                else if let Some(t) = l.strip_prefix("## ") { if !many { continue; } (Kind::Version, t, 16.0) }
                else if let Some(t) = l.strip_prefix("- ") { (Kind::First, t, 4.0) }
                else if l.is_empty() { continue } else { (Kind::Plain, l.as_str(), 4.0) };
            if y > 0.0 { y += gap; }
            let (face, px) = Self::face(kind);
            let max = ((W as f32 - 56.0 - 34.0) * s) as i32;
            for (i, t) in wrap(t, max, |t| width(t, face, (px * s).round() as i32)).into_iter().enumerate() {
                self.rows.push((if i > 0 && kind == Kind::First { Kind::More } else { kind }, t, y));
                y += px + 6.0;
            }
        }
        (self.tall, self.laid) = (y, s);
        self.scroll(0.0);
    }
    fn face(k: Kind) -> (Face, f32) { match k { Kind::Version => (Face::Bold, 19.0), Kind::Part => (Face::Bold, 15.0), _ => (Face::Ui, 15.0) } }
    fn scroll(&mut self, by: f32) {
        let to = (self.at + by).clamp(0.0, (self.tall - (END - TOP)).max(0.0));
        if to != self.at { self.at = to; self.dirty = true; }
    }
    pub fn wheel(&mut self, d: i32) { self.scroll(d as f32 * -0.5); }
    fn on_button(&self, x: i32, y: i32) -> bool { let (x, y) = (x as f32 / self.s - BTN.0, y as f32 / self.s - BTN.1); x >= 0.0 && x < BTN.2 && y >= -4.0 && y < BTN.3 + 4.0 }
    pub fn moved(&mut self, x: i32, y: i32) { let h = self.on_button(x, y); if h != self.hot { self.hot = h; self.dirty = true; } }
    pub fn over(&self) -> bool { self.hot }
    /// True if Download was pressed.
    pub fn down(&mut self, x: i32, y: i32) -> bool { self.keys = false; self.dirty = true; self.on_button(x, y) }
    pub fn key(&mut self, vk: u32) -> bool {
        match vk { 0x26 => self.scroll(-42.0), 0x28 => self.scroll(42.0), 0x21 => self.scroll(TOP - END), 0x22 => self.scroll(END - TOP), 0x24 => self.scroll(-1e6), 0x23 => self.scroll(1e6), 0x09 => { self.keys = true; self.dirty = true; } 0x0D | 0x20 => return true, _ => {} }
        false
    }
    pub fn rescale(&mut self, s: f32) { self.s = s; self.dirty = true; }
    pub fn frame(&mut self) {
        if !self.dirty { return; }
        if self.laid != self.s { self.lay(); }
        self.dirty = false;
        let (w, h) = ((W as f32 * self.s) as i32, (HT as f32 * self.s) as i32);
        if self.dib.as_ref().map_or(true, |d| (d.w, d.h) != (w, h)) { self.dib = Dib::new(w, h); }
        let Some(mut dib) = self.dib.take() else { return };
        self.paint(&mut Canvas::new(dib.px_mut(), w, h));
        self.dib = Some(dib);
        if self.hwnd != 0 { unsafe { InvalidateRect(self.hwnd, core::ptr::null(), 0); } }
    }
    fn paint(&self, c: &mut Canvas) {
        let s = self.s;
        let f = |v: f32| (v * s).round() as i32;
        let put = |c: &mut Canvas, t: &str, face: Face, px: f32, x: f32, mid: f32, col: u32| { let m = text(t, face, f(px)); c.mask(&m, f(x), f(mid) - m.h / 2, col, 1.0); };
        c.px.fill(0xFF00_0000 | PLUM);
        let head = format!("Stix {} is out", self.version);
        let sel = Rect::new(f(28.0), f(52.0), f(28.0 + 48.0) + width(&head, Face::Bold, f(32.0)), f(124.0));
        c.rrect(sel.l as f32, sel.t as f32, sel.w() as f32, sel.h() as f32, 0.0, RAISE, 1.0);
        frame(c, sel, s);
        let have = text(&format!("You have {VERSION}"), Face::Bold, f(13.0));
        let tag = Rect::wh(sel.l, sel.t - f(33.0), have.w + f(16.0), f(24.0));
        pill(c, &tag, s);
        c.mask(&have, tag.l + f(8.0), tag.t + (tag.h() - have.h) / 2, WHITE, 1.0);
        put(c, &head, Face::Bold, 32.0, 52.0, 87.0, WHITE);

        let whole = c.clip;
        c.clip = Rect::new(0, f(TOP), whole.r, f(END));
        for (kind, t, y) in &self.rows {
            let (face, px) = Self::face(*kind);
            let mid = TOP + y - self.at + px / 2.0 + 3.0;
            if mid < TOP - 20.0 || mid > END + 20.0 { continue; }
            if *kind == Kind::First { c.stick(32.0 * s, mid * s, 38.0 * s, mid * s, 3.0 * s, LIFT, 1.0); }
            put(c, t, face, px, if matches!(kind, Kind::First | Kind::More) { 50.0 } else { 28.0 }, mid, if *kind == Kind::Part { LILAC } else { WHITE });
        }
        let room = END - TOP;
        if self.tall > room {
            let (x, len) = (W as f32 - 14.0, (room * room / self.tall).max(28.0));
            let y = TOP + (room - len) * self.at / (self.tall - room);
            c.stick(x * s, (y + 2.0) * s, x * s, (y + len - 2.0) * s, 4.0 * s, DEEP, 1.0);
        }
        c.clip = whole;

        let mid = BTN.1 + BTN.3 / 2.0;
        c.rrect(28.0 * s, (BTN.1 - 20.0) * s, (W as f32 - 56.0) * s, s.round().max(1.0), 0.0, DEEP, 1.0);
        put(c, "Opens the release page in your browser.", Face::Ui, 13.0, 28.0, mid, MUTED);
        c.rrect(BTN.0 * s, BTN.1 * s, BTN.2 * s, BTN.3 * s, 7.0 * s, if self.hot { LIFT } else { PURPLE }, 1.0);
        put(c, "Download", Face::Bold, 15.0, BTN.0 + (BTN.2 - width("Download", Face::Bold, f(15.0)) as f32 / s) / 2.0, mid, WHITE);
        if self.keys { c.ring((BTN.0 - 4.0) * s, (BTN.1 - 4.0) * s, (BTN.2 + 8.0) * s, (BTN.3 + 8.0) * s, 10.0 * s, 2.0 * s, LILAC, 1.0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_lines_wrap_between_words() {
        assert_eq!(wrap("one two three", 7, |t| t.len() as i32), ["one two", "three"]);
        assert_eq!(wrap("unbreakable x", 4, |t| t.len() as i32), ["unbreakable", "x"]);
    }
    #[test]
    fn notes_scroll_within_their_bounds() {
        let mut n = Notes::new(0, 1.0, "2.0", &"## 2.0 (x)\n- Something **bold** changed in `this`\n".repeat(40));
        n.frame();
        assert!(n.rows.iter().all(|r| !r.1.contains(['*', '`'])));
        n.wheel(120); assert_eq!(n.at, 0.0);
        n.key(0x23); assert_eq!(n.at, n.tall - (END - TOP));
        assert!(!n.down(10, 10) && n.key(0x0D) && n.down(BTN.0 as i32 + 9, BTN.1 as i32 + 9));
        let mut short = Notes::new(0, 1.5, "2.0", "");
        short.frame(); short.wheel(-120); assert_eq!(short.at, 0.0);
    }
}
