//! The Options window. Changes apply right away, so there is no Save button.
use crate::{gfx::*, raster::*, settings::{self, Settings}, sys::*, update::News, win::*};

pub const W: i32 = 500;
pub const HT: i32 = 602;
/// Every control. The last is there only while a newer version is out.
const N: usize = 10;
const ROWS: [&str; N - 1] = ["Shortcut", "Save folder", "Ask where to save each time", "File type", "Include the mouse pointer", "Darken the screen", "Start with Windows", "Check for updates every week", concat!("Version ", env!("STIX_VERSION"))];
const TOPS: [i32; N] = [20, 112, 172, 222, 298, 348, 424, 474, 534, 534];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { None, Changed, Folder, Startup, Listen, Rebind, Check, Page, Install }

/// A switch, 46 by 24, sliding from off to on as `k` goes from 0 to 1.
pub fn toggle(c: &mut Canvas, x: f32, y: f32, k: f32, hot: bool, s: f32) {
    let (w, h) = (46.0, 24.0);
    c.rrect(x * s, y * s, w * s, h * s, 12.0 * s, if hot { 0x634778 } else { DEEP }, 1.0);
    if k > 0.0 { c.rrect(x * s, y * s, w * s, h * s, 12.0 * s, PURPLE, k); }
    c.rrect((x + 3.0 + k * (w - h)) * s, (y + 3.0) * s, (h - 6.0) * s, (h - 6.0) * s, 9.0 * s, WHITE, 1.0);
}

pub struct Options { pub hwnd: H, pub dib: Option<Dib>, pub s: f32, pub listening: bool, pub taken: bool, pub startup: bool, pub news: News, knob: [f32; N], hover: Option<usize>, at: (i32, i32), focus: usize, keys: bool, slide: bool, pub dirty: bool }

impl Options {
    pub fn new(hwnd: H, s: f32, set: &Settings, taken: bool, startup: bool) -> Self {
        let mut o = Options { hwnd, dib: None, s, listening: false, taken, startup, news: News::Idle, knob: [0.0; N], hover: None, at: (-1, -1), focus: 0, keys: false, slide: false, dirty: true };
        for i in 0..N { o.knob[i] = o.target(i, set); }
        o
    }
    fn target(&self, i: usize, set: &Settings) -> f32 { match i { 2 => set.ask as u8 as f32, 3 => set.jpg as u8 as f32, 4 => set.pointer as u8 as f32, 6 => self.startup as u8 as f32, 7 => set.updates as u8 as f32, _ => 0.0 } }
    pub fn tell(&mut self, n: News) {
        self.news = n;
        self.focus = self.focus.min(self.count() - 1);
        // The buttons may have changed under a pointer that did not move.
        self.hover = self.hit(self.at.0, self.at.1);
        self.dirty = true;
    }
    fn count(&self) -> usize { if self.news.release().is_some() { N } else { N - 1 } }
    /// Control bounds, in unscaled units.
    fn ctl(&self, i: usize) -> (f32, f32, f32, f32) {
        let t = TOPS[i] as f32;
        let r = W as f32 - 28.0;
        match i { 0 => (r - 190.0, t + 2.0, 190.0, 36.0), 1 => (r - 92.0, t + 3.0, 92.0, 34.0), 8 if self.count() == N => (r - 204.0, t + 3.0, 104.0, 34.0), 8 => (r - 112.0, t + 3.0, 112.0, 34.0), 9 => (r - 92.0, t + 3.0, 92.0, 34.0), 3 => (r - 132.0, t + 2.0, 132.0, 34.0), 5 => (r - 190.0, t + 6.0, 190.0, 28.0), _ => (r - 46.0, t + 7.0, 46.0, 24.0) }
    }
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.s, y as f32 / self.s);
        (0..self.count()).find(|&i| {
            let c = self.ctl(i);
            // A toggle's whole row works, as people expect.
            let l = if matches!(i, 2 | 4 | 6 | 7) { 20.0 } else { c.0 };
            x >= l && x < c.0 + c.2 && y >= c.1 - 4.0 && y < c.1 + c.3 + 4.0
        })
    }
    fn slide_to(&self, x: i32, set: &mut Settings) -> Ask {
        let c = self.ctl(5);
        let v = 20 + (((x as f32 / self.s - c.0 - 6.0) / (c.2 - 58.0)).clamp(0.0, 1.0) * 12.0).round() as i32 * 5;
        if v == set.dim { return Ask::None; }
        set.dim = v;
        Ask::Changed
    }
    pub fn down(&mut self, x: i32, y: i32, set: &mut Settings) -> Ask {
        self.dirty = true;
        self.keys = false;
        let was = core::mem::take(&mut self.listening);
        let Some(i) = self.hit(x, y) else { return if was { Ask::Rebind } else { Ask::None } };
        self.focus = i;
        if i == 5 { self.slide = true; unsafe { SetCapture(self.hwnd); } let a = self.slide_to(x, set); return if was { Ask::Rebind } else { a }; }
        if i == 3 {
            let c = self.ctl(3);
            let jpg = x as f32 / self.s > c.0 + c.2 / 2.0;
            if jpg == set.jpg { return if was { Ask::Rebind } else { Ask::None }; }
        }
        if i == 0 && was { return Ask::Rebind; }
        let a = self.press(i, set);
        if was { Ask::Rebind } else { a }
    }
    fn press(&mut self, i: usize, set: &mut Settings) -> Ask {
        self.dirty = true;
        match i {
            0 => { self.listening = true; return Ask::Listen; }
            1 => return Ask::Folder,
            2 => set.ask = !set.ask,
            3 => set.jpg = !set.jpg,
            4 => set.pointer = !set.pointer,
            6 => { self.startup = !self.startup; return Ask::Startup; }
            7 => set.updates = !set.updates,
            8 if self.count() == N => return Ask::Page,
            8 | 9 => return if self.news.busy() { Ask::None } else if i == 9 { Ask::Install } else { Ask::Check },
            _ => return Ask::None,
        }
        Ask::Changed
    }
    pub fn moved(&mut self, x: i32, y: i32, set: &mut Settings) -> Ask {
        self.at = (x, y);
        if self.slide { self.dirty = true; return self.slide_to(x, set); }
        let h = self.hit(x, y);
        if h != self.hover { self.hover = h; self.dirty = true; }
        Ask::None
    }
    pub fn up(&mut self) { if core::mem::take(&mut self.slide) { unsafe { ReleaseCapture(); } } }
    pub fn over(&self) -> bool { self.hover.is_some() }
    pub fn key(&mut self, vk: u32, set: &mut Settings) -> Ask {
        self.dirty = true;
        if self.listening {
            if matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) { return Ask::None; }
            let mods = key_down(0x12) as u32 | (key_down(0x11) as u32) << 1 | (key_down(0x10) as u32) << 2 | (key_down(0x5B) || key_down(0x5C)) as u32 * 8;
            if vk == 0x1B && mods == 0 { self.listening = false; return Ask::Rebind; }
            // A plain letter would swallow normal typing, so it needs Ctrl, Alt or Win.
            if mods & 11 == 0 && !matches!(vk, 0x2C | 0x13 | 0x91 | 0x70..=0x87) { return Ask::None; }
            (set.mods, set.vk, self.listening) = (mods, vk, false);
            return Ask::Rebind;
        }
        self.keys = true;
        let n = self.count();
        match vk {
            0x09 => { self.focus = (self.focus + if key_down(0x10) { n - 1 } else { 1 }) % n; Ask::None }
            0x26 => { self.focus = (self.focus + n - 1) % n; Ask::None }
            0x28 => { self.focus = (self.focus + 1) % n; Ask::None }
            0x25 | 0x27 if self.focus == 5 => { let v = (set.dim + if vk == 0x27 { 5 } else { -5 }).clamp(20, 80); if v == set.dim { return Ask::None; } set.dim = v; Ask::Changed }
            0x25 | 0x27 if self.focus == 3 => { if set.jpg == (vk == 0x27) { return Ask::None; } set.jpg = !set.jpg; Ask::Changed }
            0x20 | 0x0D => self.press(self.focus, set),
            0x1B => { unsafe { PostMessageW(self.hwnd, 0x10, 0, 0); } Ask::None }
            _ => Ask::None,
        }
    }

    /// Redraws if needed. True while something is still moving.
    pub fn frame(&mut self, dt: f32, set: &Settings) -> bool {
        let mut busy = false;
        for i in 0..N {
            let t = self.target(i, set);
            let d = t - self.knob[i];
            if d != 0.0 { let k = (dt / 0.13).max(0.02); self.knob[i] = if d.abs() <= k { t } else { self.knob[i] + k * d.signum() }; busy = true; }
        }
        if !busy && !self.dirty { return false; }
        self.dirty = false;
        let (w, h) = ((W as f32 * self.s) as i32, (HT as f32 * self.s) as i32);
        if self.dib.as_ref().map_or(true, |d| (d.w, d.h) != (w, h)) { self.dib = Dib::new(w, h); }
        let Some(mut dib) = self.dib.take() else { return false };
        self.paint(&mut Canvas::new(dib.px_mut(), w, h), set);
        self.dib = Some(dib);
        if self.hwnd != 0 { unsafe { InvalidateRect(self.hwnd, core::ptr::null(), 0); } }
        busy
    }
    fn paint(&self, c: &mut Canvas, set: &Settings) {
        let s = self.s;
        c.px.fill(0xFF00_0000 | PLUM);
        let f = |v: f32| (v * s).round() as i32;
        let put = |c: &mut Canvas, t: &str, face: Face, px: f32, x: f32, mid: f32, col: u32| { let m = text(t, face, f(px)); c.mask(&m, f(x), f(mid) - m.h / 2, col, 1.0); };
        let center = |c: &mut Canvas, t: &str, face: Face, px: f32, x: f32, w: f32, mid: f32, col: u32| { let m = text(t, face, f(px)); c.mask(&m, f(x + w / 2.0) - width(t, face, f(px)) / 2, f(mid) - m.h / 2, col, 1.0); };
        for y in [100.0, 282.0, 408.0] { c.rrect(28.0 * s, y * s, (W as f32 - 56.0) * s, s.round().max(1.0), 0.0, DEEP, 1.0); }
        for (i, label) in ROWS.iter().enumerate() {
            let q = self.ctl(i);
            let mid = if matches!(i, 1 | 8) { TOPS[i] as f32 + 10.0 } else { q.1 + q.3 / 2.0 };
            put(c, label, Face::Ui, 16.0, 28.0, mid, WHITE);
        }
        let (note, col) = if self.listening { ("Press the keys you want, or Esc to keep the old ones.".to_string(), MUTED) }
            else if self.taken { (format!("Another app is using {}. Close it or pick other keys.", set.hotkey()), 0xFF9AA8) }
            else { ("Click the button, then press the keys you want.".to_string(), MUTED) };
        put(c, &note, Face::Ui, 13.0, 28.0, 73.0, col);
        let max = f(self.ctl(1).0 - 28.0 - 16.0);
        put(c, &fit(&set.folder, Face::Ui, f(13.0), max), Face::Ui, 13.0, 28.0, TOPS[1] as f32 + 33.0, MUTED);
        let status = match &self.news {
            News::Checking => "Checking…".to_string(),
            News::Latest => "You have the newest version.".to_string(),
            News::New(r) => format!("Stix {} is out.", r.version),
            News::Installing(_) => "Stix restarts when it's done.".to_string(),
            News::Stuck(_, why) => why.to_string(),
            News::NoRelease => "No public release on GitHub yet.".to_string(),
            News::Offline => "Can't reach GitHub. Check your connection.".to_string(),
            News::Idle if set.checked == 0 => "Not checked yet.".to_string(),
            News::Idle => match (unix_time() - set.checked).max(0) / 86_400 { 0 => "Checked in the last day.".to_string(), 1 => "Checked 1 day ago.".to_string(), n => format!("Checked {n} days ago.") },
        };
        put(c, &fit(&status, Face::Ui, f(13.0), f(self.ctl(8).0 - 28.0 - 16.0)), Face::Ui, 13.0, 28.0, TOPS[8] as f32 + 33.0, match self.news { News::New(_) => LILAC, News::Offline | News::Stuck(..) => 0xFF9AA8, _ => MUTED });
        for i in 0..self.count() {
            let (x, y, w, h) = self.ctl(i);
            let hot = self.hover == Some(i);
            let r = |c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, rad: f32, col: u32| c.rrect(x * s, y * s, w * s, h * s, rad * s, col, 1.0);
            match i {
                0 | 1 => {
                    let live = i == 0 && self.listening;
                    r(c, x, y, w, h, 7.0, if live { PURPLE } else if hot { DEEP } else { RAISE });
                    let t = if live { "Press keys…".to_string() } else if i == 0 { set.hotkey() } else { "Change".to_string() };
                    center(c, &t, Face::Bold, 14.0, x, w, y + h / 2.0, if live { WHITE } else { LILAC });
                }
                8 => {
                    let (new, live) = (self.count() == N, self.news != News::Checking);
                    r(c, x, y, w, h, 7.0, if hot && live { DEEP } else { RAISE });
                    center(c, if new { "What's new" } else { "Check now" }, Face::Bold, 14.0, x, w, y + h / 2.0, if live { LILAC } else { MUTED });
                }
                9 => {
                    let live = !self.news.busy();
                    r(c, x, y, w, h, 7.0, if !live { RAISE } else if hot { LIFT } else { PURPLE });
                    center(c, if live { "Install" } else { "Installing…" }, Face::Bold, 14.0, x, w, y + h / 2.0, if live { WHITE } else { MUTED });
                }
                3 => {
                    r(c, x, y, w, h, 7.0, RAISE);
                    r(c, x + 3.0 + self.knob[3] * (w / 2.0 - 3.0), y + 3.0, w / 2.0 - 3.0, h - 6.0, 5.0, PURPLE);
                    for (j, t) in ["PNG", "JPG"].iter().enumerate() { center(c, t, Face::Bold, 14.0, x + j as f32 * w / 2.0, w / 2.0, y + h / 2.0, if set.jpg as usize == j { WHITE } else { MUTED }); }
                }
                5 => {
                    let (x0, x1, cy) = (x + 6.0, x + w - 52.0, y + h / 2.0);
                    let k = x0 + (x1 - x0) * (set.dim - 20) as f32 / 60.0;
                    c.stick(x0 * s, cy * s, x1 * s, cy * s, 5.0 * s, DEEP, 1.0);
                    c.stick(x0 * s, cy * s, k * s, cy * s, 5.0 * s, LIFT, 1.0);
                    let l = if hot || self.slide { 11.0 } else { 9.5 };
                    c.stick(k * s, (cy - l) * s, k * s, (cy + l) * s, 9.0 * s, PLUM, 1.0);
                    c.stick(k * s, (cy - l) * s, k * s, (cy + l) * s, 5.0 * s, LILAC, 1.0);
                    let t = format!("{}%", set.dim);
                    let tw = width(&t, Face::Bold, f(14.0)) as f32 / s;
                    put(c, &t, Face::Bold, 14.0, x + w - tw, cy, WHITE);
                }
                _ => {
                    toggle(c, x, y, self.knob[i], hot, s);
                }
            }
            if self.keys && self.focus == i { c.ring((x - 4.0) * s, (y - 4.0) * s, (w + 8.0) * s, (h + 8.0) * s, if matches!(i, 2 | 4 | 6 | 7) { 16.0 } else { 10.0 } * s, 2.0 * s, LILAC, 1.0); }
        }
    }
    pub fn refresh_startup(&mut self) { self.startup = settings::starts_with_windows(); self.dirty = true; }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mid(i: usize) -> (i32, i32) { at(&Options::new(0, 1.0, &Settings::default(), false, false), i) }
    fn at(o: &Options, i: usize) -> (i32, i32) { let c = o.ctl(i); ((c.0 + c.2 * 0.8) as i32, (c.1 + c.3 / 2.0) as i32) }
    #[test]
    fn every_control_can_be_clicked() {
        let mut set = Settings::default();
        let mut o = Options::new(0, 1.0, &set, false, false);
        for i in 0..N - 1 { let (x, y) = mid(i); assert_eq!(o.hit(x, y), Some(i)); }
        let (x, y) = mid(2); assert_eq!(o.down(x, y, &mut set), Ask::Changed); assert!(!set.ask);
        let (x, y) = mid(3); assert_eq!(o.down(x, y, &mut set), Ask::Changed); assert!(set.jpg);
        assert_eq!(o.down(x, y, &mut set), Ask::None); assert!(set.jpg);
        let (x, y) = mid(6); assert_eq!(o.down(x, y, &mut set), Ask::Startup);
        let (x, y) = mid(1); assert_eq!(o.down(x, y, &mut set), Ask::Folder);
        let (x, y) = mid(7); assert_eq!(o.down(x, y, &mut set), Ask::Changed); assert!(!set.updates);
        let (x, y) = mid(8); assert_eq!(o.down(x, y, &mut set), Ask::Check);
        o.news = News::Checking; assert_eq!(o.down(x, y, &mut set), Ask::None);
    }
    #[test]
    fn a_new_version_brings_two_buttons() {
        let mut set = Settings::default();
        let mut o = Options::new(0, 1.0, &set, false, false);
        let r = crate::update::Release::made_up("9.0");
        for (n, install) in [(News::New(r.clone()), Ask::Install), (News::Stuck(r.clone(), "x"), Ask::Install), (News::Installing(r), Ask::None)] {
            o.tell(n);
            let ((ax, ay), (bx, by)) = (at(&o, 8), at(&o, 9));
            assert_eq!((o.hit(ax, ay), o.hit(bx, by)), (Some(8), Some(9)));
            assert_eq!((o.down(ax, ay, &mut set), o.down(bx, by, &mut set)), (Ask::Page, install));
        }
        // Back to one button: the pointer and the keyboard follow.
        let (x, y) = at(&o, 9);
        o.moved(x, y, &mut set);
        o.tell(News::Latest);
        assert_eq!((o.hover, o.focus), (Some(8), 8));
    }
    #[test]
    fn a_plain_letter_is_not_accepted_as_a_shortcut() {
        let mut set = Settings::default();
        let mut o = Options::new(0, 1.0, &set, false, false);
        let (x, y) = mid(0);
        assert_eq!(o.down(x, y, &mut set), Ask::Listen);
        assert_eq!(o.key(0x41, &mut set), Ask::None);
        assert!(o.listening);
        assert_eq!(o.key(0x78, &mut set), Ask::Rebind);
        assert_eq!((set.mods, set.vk, o.listening), (0, 0x78, false));
    }
}
