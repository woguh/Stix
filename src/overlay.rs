//! The capture overlay: selection, drawing tools and toolbars.
//!
//! Only 32-pixel tiles that changed are recomposed and copied to the screen, so a drag costs the
//! same on one small monitor as on three large ones.
use core::sync::atomic::{AtomicBool, Ordering};
use crate::{gfx::*, raster::*, settings::Settings, sys::*, win::*};

pub const COLORS: [u32; 7] = [0xFF0000, 0xFF8A00, 0xFFD000, 0x1DB954, 0x2F7BFF, PURPLE, 0xFFFFFF];
pub const THICKEST: i32 = 100;
const TILE: i32 = 32;
/// Rows composed at a time. One strip fits in the processor's cache and replaces a full-screen buffer.
const STRIP: i32 = 128;
fn note_px(thick: i32) -> f32 { 8.0 + 3.6 * thick as f32 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Pen, Line, Arrow, Box, Marker, Text, Redact }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Btn { Tool(Tool), Color, Undo, Pin, Search, Print, Copy, Save, Close, Swatch(u8), Thick }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fx { None, Close, Copy, Save, Print, Pin, Search, Menu }

const TOOLS: [Tool; 7] = [Tool::Pen, Tool::Line, Tool::Arrow, Tool::Box, Tool::Marker, Tool::Text, Tool::Redact];
/// Left edge and width of each action. Copy is the usual way out, so it is the large one.
const ACTIONS: [(Btn, f32, f32); 6] = [(Btn::Pin, 5.0, 36.0), (Btn::Search, 41.0, 36.0), (Btn::Print, 77.0, 36.0), (Btn::Save, 113.0, 36.0), (Btn::Copy, 153.0, 80.0), (Btn::Close, 237.0, 36.0)];

fn tip(b: Btn) -> Option<(&'static str, &'static str)> {
    Some(match b {
        Btn::Tool(Tool::Pen) => ("Pen", "P"), Btn::Tool(Tool::Line) => ("Line", "L"), Btn::Tool(Tool::Arrow) => ("Arrow", "A"),
        Btn::Tool(Tool::Box) => ("Rectangle", "R"), Btn::Tool(Tool::Marker) => ("Marker", "M"), Btn::Tool(Tool::Text) => ("Text", "T"), Btn::Tool(Tool::Redact) => ("Redact", "B"),
        Btn::Color => ("Color and thickness", "Scroll"), Btn::Undo => ("Undo", "Ctrl+Z"), Btn::Pin => ("Pin to screen", "Ctrl+T"),
        Btn::Search => ("Copy and open Google image search", ""), Btn::Print => ("Print", "Ctrl+P"), Btn::Copy => ("Copy", "Ctrl+C"),
        Btn::Save => ("Save", "Ctrl+S"), Btn::Close => ("Close", "Esc"), _ => return None,
    })
}

// ---------------------------------------------------------------- marks

#[derive(Clone)]
pub struct Item { kind: Tool, color: u32, thick: i32, wd: f32, pts: Vec<(f32, f32)>, segs: Vec<[f32; 4]>, text: String, fpx: i32,
    /// How far its lines reach, not counting their thickness.
    span: [f32; 4] }
impl Item {
    fn new(kind: Tool, color: u32, thick: i32, s: f32, p: (f32, f32)) -> Self {
        // Covering something up only works in solid black.
        let color = if kind == Tool::Redact { 0 } else { color };
        let mut i = Item { kind, color, thick: 0, wd: 0.0, pts: vec![p], segs: vec![], text: String::new(), fpx: 0, span: [p.0, p.1, p.0, p.1] };
        if matches!(kind, Tool::Pen | Tool::Marker) { i.segs.push([p.0, p.1, p.0, p.1]); }
        i.resize(thick, s);
        i
    }
    /// Changes the thickness. An arrow's head and a note's letters grow with it.
    fn resize(&mut self, thick: i32, s: f32) {
        (self.thick, self.wd, self.fpx) = (thick, thick as f32 * s, (note_px(thick) * s) as i32);
        if self.kind == Tool::Arrow { if let Some(&p) = self.pts.get(1) { self.stretch(p, false); } }
    }
    fn touches(&self, x: i32, y: i32, s: f32) -> bool {
        if matches!(self.kind, Tool::Text | Tool::Redact) { return self.frame(s).has(x, y); }
        // Most marks are nowhere near, and a long stroke has thousands of pieces.
        self.frame(2.0 * s).has(x, y) && self.segs.iter().any(|q| seg_dist(x as f32 + 0.5, y as f32 + 0.5, q[0], q[1], q[2], q[3]) <= self.rad() + 5.0 * s)
    }
    /// What a black box covers, in whole pixels.
    fn area(&self) -> Rect {
        let [l, t, r, b] = self.span;
        Rect::new(l as i32, t as i32, r as i32 + 1, b as i32 + 1)
    }
    /// The dashed box around a mark.
    fn frame(&self, s: f32) -> Rect {
        if self.kind == Tool::Redact { return self.area().grow((3.0 * s).round() as i32); }
        if self.kind != Tool::Text {
            let ([l, t, r, b], k) = (self.span, self.rad() + 4.0 * s);
            return Rect::new((l - k) as i32, (t - k) as i32, (r + k) as i32 + 1, (b + k) as i32 + 1);
        }
        let line = text("Ag", Face::Note, self.fpx).h;
        let (rows, wide) = self.text.split('\n').fold((0, 0), |(n, w), t| (n + 1, w.max(width(t, Face::Note, self.fpx))));
        let (px, py) = ((9.0 * s) as i32, (4.0 * s) as i32);
        Rect::wh(self.pts[0].0 as i32 - px, self.pts[0].1 as i32 - py, wide.max(self.fpx / 4) + 2 * px, rows * line + 2 * py)
    }
    fn reach(&mut self, x: f32, y: f32) { let [l, t, r, b] = self.span; self.span = [l.min(x), t.min(y), r.max(x), b.max(y)]; }
    /// Adds a point to a freehand stroke, smoothed through midpoints. Returns the changed part.
    fn extend(&mut self, p: (f32, f32)) -> Vec<[f32; 4]> {
        let q = *self.pts.last().unwrap();
        if (p.0 - q.0).abs() + (p.1 - q.1).abs() < 1.0 { return vec![]; }
        let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let mut changed = vec![self.segs.pop().unwrap()];
        let m1 = mid(q, p);
        let m0 = if self.pts.len() > 1 { mid(self.pts[self.pts.len() - 2], q) } else { q };
        let len = (m1.0 - m0.0).hypot(m1.1 - m0.1);
        let n = ((len / 4.0).ceil() as i32).clamp(1, 24);
        let mut a = m0;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            let b = (u * u * m0.0 + 2.0 * u * t * q.0 + t * t * m1.0, u * u * m0.1 + 2.0 * u * t * q.1 + t * t * m1.1);
            self.segs.push([a.0, a.1, b.0, b.1]);
            changed.push([a.0, a.1, b.0, b.1]);
            a = b;
        }
        self.segs.push([m1.0, m1.1, p.0, p.1]);
        changed.push([m1.0, m1.1, p.0, p.1]);
        self.pts.push(p);
        // The curve stays between its points.
        self.reach(p.0, p.1);
        changed
    }
    /// Sets the far end of a line, arrow or rectangle.
    fn stretch(&mut self, mut p: (f32, f32), straight: bool) {
        let a = self.pts[0];
        let (mut dx, mut dy) = (p.0 - a.0, p.1 - a.1);
        if straight {
            if matches!(self.kind, Tool::Box | Tool::Redact) {
                let m = dx.abs().max(dy.abs());
                dx = m.copysign(dx); dy = m.copysign(dy);
            } else {
                let step = core::f32::consts::FRAC_PI_4;
                let (ang, len) = ((dy.atan2(dx) / step).round() * step, dx.hypot(dy));
                dx = ang.cos() * len; dy = ang.sin() * len;
            }
            p = (a.0 + dx, a.1 + dy);
        }
        self.pts.truncate(1);
        self.pts.push(p);
        self.segs = match self.kind {
            Tool::Box => vec![[a.0, a.1, p.0, a.1], [p.0, a.1, p.0, p.1], [p.0, p.1, a.0, p.1], [a.0, p.1, a.0, a.1]],
            Tool::Arrow => {
                let (head, ang) = (self.head(), dy.atan2(dx));
                let side = |o: f32| [p.0, p.1, p.0 - head * (ang + o).cos(), p.1 - head * (ang + o).sin()];
                vec![[a.0, a.1, p.0, p.1], side(SPREAD), side(-SPREAD)]
            }
            Tool::Redact => vec![],
            _ => vec![[a.0, a.1, p.0, p.1]],
        };
        self.span = [a.0, a.1, a.0, a.1];
        self.reach(p.0, p.1);
        for i in 0..self.segs.len() { let q = self.segs[i]; self.reach(q[2], q[3]); }
    }
    /// How long the sides of an arrow's head are.
    fn head(&self) -> f32 { let (a, p) = (self.pts[0], self.pts[1]); (self.wd * 3.6 + 12.0).min((p.0 - a.0).hypot(p.1 - a.1) * 0.6) }
    fn paint(&self, c: &mut Canvas, scratch: &mut Vec<u8>) {
        if self.kind == Tool::Redact { c.fill(self.area(), self.color, 1.0) }
        else if self.kind == Tool::Arrow { if self.pts.len() > 1 { c.arrow(self.pts[0], self.pts[1], self.wd, self.head(), self.color); } }
        else if self.kind == Tool::Text {
            c.mask(&text(&self.text, Face::Note, self.fpx), self.pts[0].0 as i32, self.pts[0].1 as i32, self.color, 1.0);
        } else if self.kind == Tool::Marker { c.strokes(&self.segs, self.wd * 4.0, self.color, 0.42, scratch) }
        else { c.strokes(&self.segs, self.wd, self.color, 1.0, scratch) }
    }
    fn rad(&self) -> f32 { (if self.kind == Tool::Marker { self.wd * 4.0 } else { self.wd }) / 2.0 + 2.0 }
    fn shifted(&self, x: f32, y: f32) -> Item {
        let mut i = self.clone();
        i.shift(x, y);
        i
    }
    fn shift(&mut self, x: f32, y: f32) {
        let i = self;
        let [l, t, r, b] = i.span;
        i.span = [l + x, t + y, r + x, b + y];
        for p in &mut i.pts { p.0 += x; p.1 += y; }
        for s in &mut i.segs { s[0] += x; s[1] += y; s[2] += x; s[3] += y; }
    }
}

// ---------------------------------------------------------------- damage

pub struct Tiles { cols: i32, rows: i32, w: i32, h: i32, on: Vec<bool> }
impl Tiles {
    pub fn new(w: i32, h: i32) -> Self {
        let (cols, rows) = ((w + TILE - 1) / TILE, (h + TILE - 1) / TILE);
        Tiles { cols, rows, w, h, on: vec![false; (cols * rows) as usize] }
    }
    fn span(&self, r: &Rect) -> (i32, i32, i32, i32) {
        (r.l.max(0) / TILE, r.t.max(0) / TILE, ((r.r.min(self.w) + TILE - 1) / TILE).min(self.cols), ((r.b.min(self.h) + TILE - 1) / TILE).min(self.rows))
    }
    pub fn rect(&mut self, r: &Rect) {
        if r.empty() || r.r <= 0 || r.b <= 0 { return; }
        let (x0, y0, x1, y1) = self.span(r);
        for y in y0..y1 { for x in x0..x1 { self.on[(y * self.cols + x) as usize] = true; } }
    }
    pub fn seg(&mut self, s: &[f32; 4], rad: f32) {
        let n = (((s[2] - s[0]).hypot(s[3] - s[1])) / 48.0).ceil().max(1.0);
        let at = |t: f32| (s[0] + (s[2] - s[0]) * t, s[1] + (s[3] - s[1]) * t);
        for i in 0..n as i32 {
            let (a, b) = (at(i as f32 / n), at((i + 1) as f32 / n));
            self.rect(&Rect::new((a.0.min(b.0) - rad) as i32 - 1, (a.1.min(b.1) - rad) as i32 - 1, (a.0.max(b.0) + rad) as i32 + 2, (a.1.max(b.1) + rad) as i32 + 2));
        }
    }
    /// Tiles whose inside/outside state differs between two selections.
    pub fn swap(&mut self, a: Rect, b: Rect) {
        if a == b { return; }
        for (r, o) in [(a, b), (b, a)] {
            if r.empty() { continue; }
            let (x0, y0, x1, y1) = self.span(&r);
            // Tiles deep inside both stay as they are, and in a large selection that is most of them.
            let both = r.and(&o);
            let core = Rect::new((both.l + TILE - 1) / TILE, (both.t + TILE - 1) / TILE, both.r / TILE, both.b / TILE);
            for y in y0..y1 {
                let mut x = x0;
                while x < x1 {
                    if core.has(x, y) { x = core.r; continue; }
                    let t = Rect::wh(x * TILE, y * TILE, TILE, TILE).and(&Rect::new(0, 0, self.w, self.h));
                    let (p, q) = (r.and(&t), o.and(&t));
                    if p != q && !(p.empty() && q.empty()) { self.on[(y * self.cols + x) as usize] = true; }
                    x += 1;
                }
            }
        }
    }
    /// Clears the grid and returns what was marked as a few merged rectangles.
    pub fn take(&mut self) -> Vec<Rect> {
        let mut out: Vec<Rect> = vec![];
        let mut open: Vec<usize> = vec![];
        for y in 0..self.rows {
            let mut next = vec![];
            let mut x = 0;
            while x < self.cols {
                if !self.on[(y * self.cols + x) as usize] { x += 1; continue; }
                let x0 = x;
                while x < self.cols && self.on[(y * self.cols + x) as usize] { x += 1; }
                let r = Rect::new(x0 * TILE, y * TILE, (x * TILE).min(self.w), ((y + 1) * TILE).min(self.h));
                match open.iter().find(|&&i| out[i].l == r.l && out[i].r == r.r) {
                    Some(&i) => { out[i].b = r.b; next.push(i); }
                    None => { out.push(r); next.push(out.len() - 1); }
                }
            }
            open = next;
        }
        self.on.fill(false);
        out
    }
}

// ---------------------------------------------------------------- chrome

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Bars { v: Rect, h: Rect }

/// Everything drawn on top of the picture. Two equal values draw the same pixels, so comparing
/// this frame with the last one says exactly what to repaint.
#[derive(Clone, PartialEq, Default)]
struct Chrome {
    s: f32, sel: Rect, label: Option<(Rect, String)>, bars: Option<Bars>, t: f32, hover: Option<Btn>, tool: Option<Tool>,
    color: u8, thick: i32, undo: bool, pal: Option<Rect>, tip: Option<(Rect, Btn)>, hint: Option<Rect>, caret: Option<(Rect, u32)>, gauge: Option<Gauge>, brush: Option<Brush>, boxes: Vec<Rect>,
    /// The window a click would take, and the magnifier.
    aim: Option<Shape>, lens: Option<Lens>,
    /// The window that the selection is, if its corners are rounded.
    cut: Option<Shape>,
}
/// Shows the pixels where an edge is being placed. `at` is the one in the middle, `sel` the selection.
#[derive(Clone, PartialEq)]
struct Lens { r: Rect, at: (i32, i32), sel: Rect, a: f32 }
/// How many pixels the magnifier shows each way, and how many times larger.
const SEEN: i32 = 15;
const ZOOM: f32 = 8.0;
/// The size as a number, by the pointer while scrolling. `dot` adds a sample when there is no brush.
#[derive(Clone, PartialEq)]
struct Gauge { r: Rect, label: String, dot: i32, color: u32, a: f32 }
/// Stands in for the pointer while a tool is in hand: a circle as wide as the mark it will make,
/// or for text a cursor as tall as the letters.
#[derive(Clone, PartialEq)]
struct Brush { r: Rect, d: f32, color: u32, a: f32, note: bool }

pub fn place_bars(sel: Rect, m: Rect, s: f32) -> Bars {
    let d = |v: f32| (v * s).round() as i32;
    let (gap, edge) = (d(15.0), d(8.0));
    let (vw, vh) = (d(46.0), d(5.0 + 36.0 * 7.0 + 9.0 + 36.0 * 2.0 + 5.0));
    let (hw, hh) = (d(278.0), d(46.0));
    let clampx = |x: i32, w: i32| x.min(m.r - edge - w).max(m.l + edge);
    let clampy = |y: i32, h: i32| y.min(m.b - edge - h).max(m.t + edge);
    let hy = if sel.b + gap + hh <= m.b - edge { sel.b + gap } else { sel.b - gap - hh };
    let vx = if sel.r + gap + vw <= m.r - edge { sel.r + gap } else { sel.r - gap - vw };
    let mut h = Rect::wh(clampx(sel.r - hw, hw), clampy(hy, hh), hw, hh);
    let mut v = Rect::wh(clampx(vx, vw), clampy(sel.b - vh, vh), vw, vh);
    if !v.grow(d(6.0)).and(&h).empty() {
        // Stack the tools above the actions if there is room, otherwise put the actions beside them.
        let up = h.t - d(8.0) - vh;
        if up >= m.t + edge { v = Rect::wh(v.l, up, vw, vh); }
        else {
            let left = v.l - d(8.0) - hw;
            h = Rect::wh(if left >= m.l + edge { left } else { v.r + d(8.0) }, h.t, hw, hh);
        }
    }
    Bars { v, h }
}

fn buttons(b: &Bars, s: f32) -> Vec<(Btn, Rect)> {
    let d = |v: f32| (v * s).round() as i32;
    let mut out = Vec::with_capacity(15);
    let cell = |i: usize, extra: f32| Rect::wh(b.v.l + d(5.0), b.v.t + d(5.0 + 36.0 * i as f32 + extra), d(36.0), d(36.0));
    for (i, t) in TOOLS.iter().enumerate() { out.push((Btn::Tool(*t), cell(i, 0.0))); }
    out.push((Btn::Color, cell(7, 9.0)));
    out.push((Btn::Undo, cell(8, 9.0)));
    for (a, x, w) in ACTIONS { out.push((a, Rect::wh(b.h.l + d(x), b.h.t + d(5.0), d(w), d(36.0)))); }
    out
}
fn palette(p: &Rect, s: f32) -> Vec<(Btn, Rect)> {
    let d = |v: f32| (v * s).round() as i32;
    let mut out: Vec<_> = (0..7).map(|i| (Btn::Swatch(i), Rect::wh(p.l + d(8.0 + 26.0 * i as f32), p.t + d(8.0), d(26.0), d(48.0)))).collect();
    out.push((Btn::Thick, Rect::wh(p.l + d(8.0), p.t + d(60.0), d(182.0), d(34.0))));
    out
}
/// Ends of the thickness slider's track inside its button.
fn track(r: &Rect, s: f32) -> (f32, f32) { (r.l as f32 + 6.0 * s, r.r as f32 - 34.0 * s) }

type P = &'static [(f32, f32)];
fn icon(b: Btn) -> &'static [P] {
    match b {
        Btn::Tool(Tool::Pen) => &[&[(3.6, 16.4), (4.7, 12.2), (13.4, 3.5), (16.5, 6.6), (7.8, 15.3), (3.6, 16.4)], &[(11.3, 5.6), (14.4, 8.7)]],
        Btn::Tool(Tool::Line) => &[&[(4.0, 16.0), (16.0, 4.0)]],
        Btn::Tool(Tool::Arrow) => &[&[(4.0, 16.0), (16.0, 4.0)], &[(8.8, 4.0), (16.0, 4.0), (16.0, 11.2)]],
        Btn::Tool(Tool::Box) => &[&[(3.2, 5.0), (16.8, 5.0), (16.8, 15.0), (3.2, 15.0), (3.2, 5.0)]],
        Btn::Tool(Tool::Marker) => &[&[(7.2, 8.6), (12.6, 3.2), (16.8, 7.4), (11.4, 12.8), (7.2, 8.6), (5.6, 12.0), (8.0, 14.4), (11.4, 12.8)], &[(3.4, 17.0), (12.4, 17.0)]],
        Btn::Tool(Tool::Text) => &[&[(4.0, 6.0), (4.0, 3.8), (16.0, 3.8), (16.0, 6.0)], &[(10.0, 3.8), (10.0, 16.2)], &[(7.6, 16.2), (12.4, 16.2)]],
        // A line of writing with its middle blacked out.
        Btn::Tool(Tool::Redact) => &[&[(3.6, 4.0), (12.4, 4.0)], &[(3.6, 8.2), (16.4, 8.2), (16.4, 11.8), (3.6, 11.8), (3.6, 8.2)], &[(3.6, 9.4), (16.4, 9.4)], &[(3.6, 10.6), (16.4, 10.6)], &[(3.6, 16.0), (9.4, 16.0)]],
        Btn::Undo => &[&[(7.4, 3.6), (3.8, 7.2), (7.4, 10.8)], &[(3.8, 7.2), (11.6, 7.2), (13.8, 7.8), (15.5, 9.4), (16.1, 11.6), (15.5, 13.8), (13.8, 15.4), (11.6, 16.0), (7.0, 16.0)]],
        Btn::Pin => &[&[(6.4, 3.2), (13.6, 3.2)], &[(7.8, 3.2), (7.8, 8.4), (5.2, 11.8), (14.8, 11.8), (12.2, 8.4), (12.2, 3.2)], &[(10.0, 11.8), (10.0, 17.2)]],
        Btn::Search => &[&[(13.9, 8.7), (13.5, 10.7), (12.4, 12.4), (10.7, 13.5), (8.7, 13.9), (6.7, 13.5), (5.0, 12.4), (3.9, 10.7), (3.5, 8.7), (3.9, 6.7), (5.0, 5.0), (6.7, 3.9), (8.7, 3.5), (10.7, 3.9), (12.4, 5.0), (13.5, 6.7), (13.9, 8.7)], &[(12.6, 12.6), (16.8, 16.8)]],
        Btn::Print => &[&[(6.0, 7.2), (6.0, 3.2), (14.0, 3.2), (14.0, 7.2)], &[(6.0, 14.0), (3.2, 14.0), (3.2, 7.2), (16.8, 7.2), (16.8, 14.0), (14.0, 14.0)], &[(6.0, 11.4), (14.0, 11.4), (14.0, 16.8), (6.0, 16.8), (6.0, 11.4)]],
        Btn::Copy => &[&[(7.2, 7.2), (16.8, 7.2), (16.8, 16.8), (7.2, 16.8), (7.2, 7.2)], &[(4.4, 12.8), (3.2, 12.8), (3.2, 3.2), (12.8, 3.2), (12.8, 4.4)]],
        Btn::Save => &[&[(10.0, 3.0), (10.0, 12.2)], &[(6.2, 8.6), (10.0, 12.4), (13.8, 8.6)], &[(3.4, 13.2), (3.4, 16.8), (16.6, 16.8), (16.6, 13.2)]],
        Btn::Close => &[&[(4.8, 4.8), (15.2, 15.2)], &[(15.2, 4.8), (4.8, 15.2)]],
        _ => &[],
    }
}

fn panel(c: &mut Canvas, r: Rect, s: f32) {
    let (x, y, w, h) = (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
    let e = s.round().max(1.0);
    c.shadow(x, y + 3.0 * s, w, h, 10.0 * s, 16.0 * s, 0.5);
    c.rrect(x, y, w, h, 10.0 * s, DEEP, 1.0);
    c.rrect(x + e, y + e, w - 2.0 * e, h - 2.0 * e, 10.0 * s - e, PLUM, 1.0);
}

impl Chrome {
    fn bars_now(&self) -> Option<Bars> {
        // Slides out of the frame as it appears.
        let k = ((1.0 - ease(self.t)) * 12.0 * self.s).round() as i32;
        self.bars.map(|b| Bars { v: b.v.shift(-k, 0), h: b.h.shift(0, -k) })
    }
    fn damage(&self, d: &mut Tiles) {
        let pad = (22.0 * self.s) as i32 + 2;
        if let Some((r, _)) = &self.label { d.rect(&r.grow(2)); }
        if let Some(b) = self.bars_now() { d.rect(&b.v.grow(pad)); d.rect(&b.h.grow(pad)); }
        if let Some(p) = &self.pal { d.rect(&p.grow(pad)); }
        if let Some((r, _)) = &self.tip { d.rect(&r.grow(2)); }
        if let Some(r) = &self.hint { d.rect(&r.grow(2)); }
        if let Some((r, _)) = &self.caret { d.rect(&r.grow(3)); }
        let k = (3.0 * self.s) as i32 + 2;
        for r in self.boxes.iter().chain(self.aim.as_ref().map(|a| &a.r)) { for q in [Rect::new(r.l, r.t, r.r, r.t), Rect::new(r.l, r.b, r.r, r.b), Rect::new(r.l, r.t, r.l, r.b), Rect::new(r.r, r.t, r.r, r.b)] { d.rect(&q.grow(k)); } }
    }
    /// The frame around the selection, limited to what a change from `self` to `new` touches. An
    /// edge that stays on its line only changes at its ends and at the grip in its middle.
    fn frame_damage(&self, new: &Chrome, d: &mut Tiles) {
        let (a, b, s) = (self.sel, new.sel, self.s.max(new.s));
        if a == b && self.s == new.s { return; }
        let (j, end, grip) = ((5.0 * s) as i32 + 2, (19.0 * s) as i32 + 2, (12.0 * s) as i32 + 2);
        // Small ones shrink their brackets and drop their grips, so nothing about them is fixed.
        let big = |r: &Rect| r.w().min(r.h()) as f32 > 100.0 * s;
        let part = self.s == new.s && big(&a) && big(&b);
        let mut edge = |at: (i32, i32), p: (i32, i32), q: (i32, i32), gone: (bool, bool), flat: bool| {
            let mut mark = |at: i32, lo: i32, hi: i32| d.rect(&if flat { Rect::new(lo, at - j, hi, at + j) } else { Rect::new(at - j, lo, at + j, hi) });
            if part && at.0 == at.1 {
                if p.0 != q.0 { mark(at.0, p.0.min(q.0) - j, p.0.max(q.0) + end); }
                if p.1 != q.1 { mark(at.0, p.1.min(q.1) - end, p.1.max(q.1) + j); }
                for m in [(p.0 + p.1) / 2, (q.0 + q.1) / 2] { if p != q { mark(at.0, m - grip, m + grip); } }
            } else {
                if !gone.0 { mark(at.0, p.0 - j, p.1 + j); }
                if !gone.1 { mark(at.1, q.0 - j, q.1 + j); }
            }
        };
        let gone = (a.empty(), b.empty());
        edge((a.t, b.t), (a.l, a.r), (b.l, b.r), gone, true);
        edge((a.b, b.b), (a.l, a.r), (b.l, b.r), gone, true);
        edge((a.l, b.l), (a.t, a.b), (b.t, b.b), gone, false);
        edge((a.r, b.r), (a.t, a.b), (b.t, b.b), gone, false);
    }
    fn paint(&self, c: &mut Canvas, scratch: &mut Vec<u8>) {
        let (s, clip) = (self.s, c.clip);
        // Most repaints are small, so whatever lies elsewhere is not even prepared.
        let near = |r: &Rect, n: i32| !r.grow(n).and(&clip).empty();
        let along = |r: &Rect, n: i32| near(r, n) && !r.grow(-n).covers(&clip);
        let pad = (22.0 * s) as i32 + 2;
        if !self.sel.empty() && along(&self.sel, (6.0 * s) as i32 + 3) { frame(c, self.sel, s, self.cut.map_or(0.0, |a| a.round)); }
        for r in self.boxes.iter().filter(|r| along(r, (3.0 * s) as i32 + 3)) { dashes(c, r, s); }
        if let Some(a) = self.aim.as_ref().filter(|a| along(&a.r, (3.0 * s) as i32 + 3 + a.round as i32)) { outline(c, a, s); }
        if let Some(b) = self.brush.as_ref().filter(|b| near(&b.r, 0)) { b.paint(c, s); }
        if let Some((r, t)) = self.label.as_ref().filter(|l| near(&l.0, 2)) {
            pill(c, r, s);
            let y = r.t + (r.h() - text("0", Face::Bold, (13.0 * s) as i32).h) / 2;
            each_digit(t, (13.0 * s) as i32, |m, x| c.mask(m, r.l + (8.0 * s) as i32 + x, y, WHITE, 1.0));
        }
        if let Some((r, col)) = &self.caret { c.rrect(r.l as f32, r.t as f32, r.w() as f32, r.h() as f32, r.w() as f32 / 2.0, *col, 1.0); }
        if let Some(r) = self.hint.as_ref().filter(|r| near(r, 2)) {
            pill(c, r, s);
            let m = text(HINT, Face::Ui, (14.0 * s) as i32);
            c.mask(&m, r.l + (14.0 * s) as i32, r.t + (r.h() - m.h) / 2, WHITE, 1.0);
        }
        if let Some(b) = self.bars_now().filter(|b| near(&b.v, pad) || near(&b.h, pad)) {
            c.alpha = ease(self.t);
            panel(c, b.v, s);
            panel(c, b.h, s);
            let d = |v: f32| v * s;
            c.rrect(b.v.l as f32 + d(11.0), b.v.t as f32 + d(5.0 + 252.0 + 4.0), d(24.0), s.round().max(1.0), 0.0, DEEP, 1.0);
            for (btn, r) in buttons(&b, s) { self.button(c, btn, r, scratch); }
            c.alpha = 1.0;
        }
        if let Some(p) = self.pal.as_ref().filter(|p| near(p, pad)) {
            panel(c, *p, s);
            for (btn, r) in palette(p, s) { self.button(c, btn, r, scratch); }
        }
        if let Some((r, b)) = self.tip.as_ref().filter(|t| near(&t.0, 2)) {
            pill(c, r, s);
            let (name, key) = tip(*b).unwrap();
            let f = (13.0 * s) as i32;
            let m = text(name, Face::Ui, f);
            let y = r.t + (r.h() - m.h) / 2;
            c.mask(&m, r.l + (9.0 * s) as i32, y, WHITE, 1.0);
            if !key.is_empty() { c.mask(&text(key, Face::Ui, f), r.l + (19.0 * s) as i32 + width(name, Face::Ui, f), y, MUTED, 1.0); }
        }
        if let Some(g) = self.gauge.as_ref().filter(|g| near(&g.r, 2)) {
            pill(c, &g.r, s);
            let mid = (g.r.t + g.r.b) as f32 / 2.0;
            let mut x = g.r.l + (10.0 * s) as i32;
            if g.dot > 0 { let cx = (x + g.dot / 2) as f32; c.stick(cx, mid, cx, mid, g.dot as f32, g.color, g.a); x += g.dot + (8.0 * s) as i32; }
            let m = text(&g.label, Face::Bold, (13.0 * s) as i32);
            c.mask(&m, x, g.r.t + (g.r.h() - m.h) / 2, WHITE, 1.0);
        }
    }
    fn button(&self, c: &mut Canvas, b: Btn, r: Rect, scratch: &mut Vec<u8>) {
        if r.grow(2).and(&c.clip).empty() { return; }
        let s = self.s;
        let (x, y, w, h) = (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let on = match b { Btn::Tool(t) => self.tool == Some(t), Btn::Color => self.pal.is_some(), Btn::Swatch(i) => self.color == i, _ => false };
        let (off, hot) = (b == Btn::Undo && !self.undo, self.hover == Some(b));
        // Lilac marks the tool in hand; purple marks the button to press.
        let tool_on = on && matches!(b, Btn::Tool(_));
        let tile = if tool_on { Some(LILAC) } else if b == Btn::Copy { Some(if hot { LIFT } else { PURPLE }) }
            else if matches!(b, Btn::Swatch(_) | Btn::Thick) || off { None } else if hot || on { Some(RAISE) } else { None };
        if let Some(col) = tile { c.rrect(x + s, y + s, w - 2.0 * s, h - 2.0 * s, 7.0 * s, col, 1.0); }
        match b {
            // The current color at the current thickness.
            Btn::Color => { let k = 6.0 * s; c.stick(cx - k, cy + k, cx + k, cy - k, (self.thick as f32).clamp(2.5, 13.0) * s, COLORS[self.color as usize], 1.0) }
            Btn::Swatch(i) => {
                let k = if on { 14.0 } else if hot { 12.0 } else { 9.0 } * s;
                c.stick(cx, y + 24.0 * s - k, cx, y + 24.0 * s + k, 11.0 * s, COLORS[i as usize], 1.0);
                if on { c.stick(cx - 3.0 * s, y + 47.0 * s, cx + 3.0 * s, y + 47.0 * s, 2.5 * s, LILAC, 1.0); }
            }
            Btn::Thick => {
                let (x0, x1) = track(&r, s);
                let t = Math::sqrt((self.thick - 1) as f32 / (THICKEST - 1) as f32);
                let k = x0 + (x1 - x0) * t;
                c.wedge(x0, x1, cy, 2.0 * s, 14.0 * s, DEEP);
                if k - x0 > 1.0 { c.wedge(x0, k, cy, 2.0 * s, (2.0 + 12.0 * t) * s, LIFT); }
                let l = if hot { 11.0 } else { 9.5 } * s;
                c.stick(k, cy - l, k, cy + l, 9.0 * s, PLUM, 1.0);
                c.stick(k, cy - l, k, cy + l, 5.0 * s, LILAC, 1.0);
                let n = format!("{}", self.thick);
                let f = (14.0 * s) as i32;
                let m = text(&n, Face::Bold, f);
                c.mask(&m, r.r - (4.0 * s) as i32 - width(&n, Face::Bold, f), cy as i32 - m.h / 2, WHITE, 1.0);
            }
            _ => {
                let u = s * 0.95;
                let cx = if b == Btn::Copy {
                    let m = text("Copy", Face::Bold, (14.0 * s) as i32);
                    c.mask(&m, (x + 36.0 * s) as i32, cy as i32 - m.h / 2, WHITE, 1.0);
                    x + 20.0 * s
                } else { cx };
                let (ox, oy) = (cx - 10.0 * u, cy - 10.0 * u);
                let segs: Vec<[f32; 4]> = icon(b).iter().flat_map(|p| p.windows(2)).map(|q| [ox + q[0].0 * u, oy + q[0].1 * u, ox + q[1].0 * u, oy + q[1].1 * u]).collect();
                c.strokes(&segs, 1.7 * s, if tool_on { PLUM } else if b == Btn::Copy { WHITE } else { LILAC }, if off { 0.3 } else { 1.0 }, scratch);
            }
        }
    }
}
/// The box around a note: a fine dark line with light dashes on it, so it shows on any picture. It
/// sits on whole pixels, and the dashes count from the top left, so they hold still while you type.
fn dashes(c: &mut Canvas, r: &Rect, s: f32) {
    let (wd, on) = (s.round().max(1.0) as i32, (4.0 * s).round() as i32);
    let clip = c.clip;
    let mut fill = |q: Rect, col: u32| c.fill(q, col, 1.0);
    let flat = [Rect::new(r.l, r.t, r.r, r.t + wd), Rect::new(r.l, r.b - wd, r.r, r.b)];
    let tall = [Rect::new(r.l, r.t, r.l + wd, r.b), Rect::new(r.r - wd, r.t, r.r, r.b)];
    for q in flat.iter().chain(&tall) { fill(*q, PLUM); }
    // Only the dashes that this repaint can show.
    let first = |at: i32, from: i32| at + (from - at).max(0) / (2 * on) * 2 * on;
    for q in &flat { if !q.and(&clip).empty() { for x in (first(q.l, clip.l)..q.r.min(clip.r)).step_by(2 * on as usize) { fill(Rect::new(x, q.t, (x + on).min(q.r), q.b), WHITE); } } }
    for q in &tall { if !q.and(&clip).empty() { for y in (first(q.t, clip.t)..q.b.min(clip.b)).step_by(2 * on as usize) { fill(Rect::new(q.l, y, q.r, (y + on).min(q.b)), WHITE); } } }
}
/// Marks the window a click would take, just inside its edges, so it shows on one that fills the screen.
fn outline(c: &mut Canvas, a: &Shape, s: f32) {
    let (r, d) = (&a.r, |v: f32| (v * s).round().max(1.0) as i32);
    if a.round > 0.0 {
        // Between two depths inside the edge, all along the curve.
        let mut ring = |from: i32, to: i32, col: u32, alpha: f32| { let (m, t) = ((from + to) as f32 / 2.0, (to - from) as f32); c.ring(r.l as f32 + m, r.t as f32 + m, r.w() as f32 - 2.0 * m, r.h() as f32 - 2.0 * m, (a.round - m).max(0.0), t, col, alpha); };
        ring(d(2.0), d(2.0) + d(1.0), PLUM, 0.6);
        return ring(0, d(2.0), LIFT, 1.0);
    }
    let ring = |c: &mut Canvas, r: Rect, k: i32, col: u32, a: f32| for q in [Rect::new(r.l, r.t, r.r, r.t + k), Rect::new(r.l, r.b - k, r.r, r.b), Rect::new(r.l, r.t + k, r.l + k, r.b - k), Rect::new(r.r - k, r.t + k, r.r, r.b - k)] { c.fill(q, col, a); };
    ring(c, *r, d(2.0), LIFT, 1.0);
    ring(c, r.grow(-d(2.0)), d(1.0), PLUM, 0.6);
}
impl Lens {
    fn paint(&self, c: &mut Canvas, src: &[u32], w: i32, h: i32, s: f32, dim: u32) {
        if self.r.grow(2).and(&c.clip).empty() { return; }
        let (k, at) = ((ZOOM * s).round() as i32, self.at);
        c.alpha = self.a;
        pill(c, &self.r, s);
        let edge = (self.r.w() - SEEN * k) / 2;
        let q = self.r.grow(-edge);
        let (x0, y0) = (at.0 - SEEN / 2, at.1 - SEEN / 2);
        let all = Rect::new(0, 0, w, h);
        for j in 0..SEEN {
            let row = Rect::wh(q.l, q.t + j * k, q.w(), k);
            if row.and(&c.clip).empty() { continue; }
            for i in 0..SEEN {
                let (x, y) = (x0 + i, y0 + j);
                let p = if all.has(x, y) { src[(y * w + x) as usize] } else { PLUM };
                // As on the screen, what is left out is darker, so the edge shows by itself too.
                let p = if self.sel.has(x, y) || !all.has(x, y) { p } else { blend(0, p, dim) };
                c.fill(Rect::wh(q.l + i * k, row.t, k, k), p & 0xFF_FFFF, 1.0);
            }
        }
        // The selection's edges run between two pixels, right across the magnifier.
        let (clip, r) = (c.clip, self.sel);
        c.clip = clip.and(&q);
        let half = (s / 2.0).round().max(1.0) as i32;
        for (wide, col, a) in [(2 * half, PLUM, 0.7), (half, LIFT, 1.0)] {
            for x in [r.l, r.r] { let x = q.l + (x - x0) * k; c.fill(Rect::new(x - wide, q.t, x + wide, q.b), col, a); }
            for y in [r.t, r.b] { let y = q.t + (y - y0) * k; c.fill(Rect::new(q.l, y - wide, q.r, y + wide), col, a); }
        }
        c.clip = clip;
        c.alpha = 1.0;
    }
}
impl Brush {
    fn paint(&self, c: &mut Canvas, s: f32) {
        let (cx, cy) = ((self.r.l + self.r.r) as f32 / 2.0, (self.r.t + self.r.b) as f32 / 2.0);
        let edge = |c: &mut Canvas, q: [f32; 4], w: f32, col: u32| c.stick(q[0], q[1], q[2], q[3], w * s, col, if col == PLUM { 0.6 } else { 1.0 });
        if self.note {
            let (h, k) = (self.d / 2.0, 4.0 * s);
            for (w, col) in [(6.0, PLUM), (4.0, WHITE), (2.0, self.color)] { for q in [[cx, cy - h, cx, cy + h], [cx - k, cy - h, cx + k, cy - h], [cx - k, cy + h, cx + k, cy + h]] { edge(c, q, w, col); } }
            return;
        }
        let r = self.d / 2.0;
        if self.a > 0.0 { c.stick(cx, cy, cx, cy, self.d, self.color, self.a); }
        // The rim sits just outside, so the inside is exactly the size of the mark.
        let o = r + 0.8 * s;
        for (w, col, a) in [(3.4, PLUM, 0.6), (1.5, WHITE, 1.0)] {
            c.ring(cx - o, cy - o, 2.0 * o, 2.0 * o, o, w * s, col, a);
            // The logo's crosshair, which keeps even a one-pixel brush easy to find.
            for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] { let (n, f) = (o + 4.0 * s, o + 8.0 * s); edge(c, [cx + x * n, cy + y * n, cx + x * f, cy + y * f], w, col); }
        }
    }
}
/// The selection's frame: thin sticks, the logo's corner brackets, and a grip on each side long
/// enough to pull.
/// With `round`, the brackets follow the curve of a window's corners.
pub fn frame(c: &mut Canvas, r: Rect, s: f32, round: f32) {
    let wd = (1.6 * s).max(1.0).round();
    let (l, t, rr, b) = (r.l as f32 - wd / 2.0, r.t as f32 - wd / 2.0, r.r as f32 + wd / 2.0, r.b as f32 + wd / 2.0);
    let (rw, rh) = (r.w() as f32, r.h() as f32);
    let (gx, gy, g) = ((15.0 * s).min(rw / 3.0), (15.0 * s).min(rh / 3.0), 8.0 * s);
    let k = if round > 0.0 { (round + wd / 2.0).min(gx).min(gy) } else { 0.0 };
    // The brackets cover the ends.
    let sticks = [[l + k, t, rr - k, t], [l + k, b, rr - k, b], [l, t + k, l, b - k], [rr, t + k, rr, b - k]];
    for q in &sticks { c.stick(q[0], q[1], q[2], q[3], wd + 2.0 * s.max(1.0), PLUM, 0.5); }
    for q in &sticks { c.stick(q[0], q[1], q[2], q[3], wd, WHITE, 1.0); }
    let (cx, cy) = ((l + rr) / 2.0, (t + b) / 2.0);
    let mut hold = vec![];
    for (x, dx) in [(l, gx), (rr, -gx)] { for (y, dy) in [(t, gy), (b, -gy)] {
        let (kx, ky) = (k.copysign(dx), k.copysign(dy));
        hold.push([x + kx, y, x + dx, y]); hold.push([x, y + ky, x, y + dy]);
        if k > 0.0 {
            let at = |i: i32| { let a = i as f32 * core::f32::consts::FRAC_PI_8; (x + kx * (1.0 - a.sin()), y + ky * (1.0 - a.cos())) };
            for i in 0..4 { let (p, q) = (at(i), at(i + 1)); hold.push([p.0, p.1, q.0, q.1]); }
        }
    } }
    if rw > 80.0 * s { hold.push([cx - g, t, cx + g, t]); hold.push([cx - g, b, cx + g, b]); }
    if rh > 80.0 * s { hold.push([l, cy - g, l, cy + g]); hold.push([rr, cy - g, rr, cy + g]); }
    for (w, col) in [(7.0, WHITE), (4.0, PURPLE)] { for q in &hold { c.stick(q[0], q[1], q[2], q[3], w * s, col, 1.0); } }
}
/// The small dark label that shows the selection's size.
pub fn pill(c: &mut Canvas, r: &Rect, s: f32) {
    let (x, y, w, h, e) = (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32, s.round().max(1.0));
    c.rrect(x, y, w, h, 6.0 * s, DEEP, 1.0);
    c.rrect(x + e, y + e, w - 2.0 * e, h - 2.0 * e, 6.0 * s - e, PLUM, 1.0);
}
fn ease(t: f32) -> f32 { let u = 1.0 - t; 1.0 - u * u * u }
const HINT: &str = "Drag to select an area, or click a window. Enter takes the whole screen, Esc cancels.";

// ---------------------------------------------------------------- overlay

/// One step of undo: add a mark, take one away, or put back how one looked.
enum Op { Put(usize, Item), Cut(usize), Swap(usize, Item) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Idle, Selecting(i32, i32), Moving(i32, i32, Rect), Resizing(u8, i32, i32, Rect), Drawing, Carrying(i32, i32, bool) }
impl Mode { fn shows_bars(self) -> bool { matches!(self, Mode::Idle | Mode::Drawing | Mode::Carrying(..)) } }

/// Posted when the other screens have been copied too.
pub const COPIED: u32 = 0x8006;
/// True while another thread is at work on the picture.
static COPYING: AtomicBool = AtomicBool::new(false);
/// Tells `prepare` that the copy is done, so there is nothing left to get ready.
static ENOUGH: AtomicBool = AtomicBool::new(false);

/// One window per screen. The first is under the pointer and holds the keyboard focus. Copying the
/// screen is most of the wait, so that one is shown before the others are even copied.
struct View { hwnd: H, dc: H, r: Rect, s: f32, ready: bool }

pub struct Overlay {
    pub hwnd: H, wdc: H, pub open: bool, views: Vec<View>, turn: usize, ox: i32, oy: i32, w: i32, h: i32, shot: Option<Dib>, strip: Option<Dib>,
    sel: Rect, mode: Mode, tool: Option<Tool>, pub color: u8, pub thick: i32, gauge: Option<Tool>, spin: i32, pointer: usize, pub busy: bool,
    /// The note whose box is showing, the one opened for editing, the one being dragged (`None` is
    /// the one being typed), and the mark that scrolling is changing.
    picked: Option<usize>, editing: Option<(usize, Item)>, held: Option<(Option<usize>, Item)>, run: Option<usize>, items: Vec<Item>, undos: Vec<Op>, redos: Vec<Op>, cur: Option<Item>,
    hover: Option<Btn>, pressed: Option<Btn>, pal: bool, tip_on: bool, caret_on: bool, bars_t: f32, motion: bool,
    /// The windows on the frozen picture, and whether a click takes the one under the pointer.
    behind: Vec<Shape>, aiming: bool,
    /// The window that was clicked last. It counts for as long as the selection is still that window.
    took: Shape,
    /// The magnifier: whether it is up, how far it has appeared, for how long the pointer has been
    /// slow, and where that was last looked at.
    lens: bool, lens_t: f32, slow: u8, pace: (i32, i32),
    /// The first half of a character that Windows sends in two, such as an emoji.
    half: u32,
    mouse: (i32, i32), dim: u32, tiles: Tiles, last: Chrome, scratch: Vec<u8>, full: bool,
    /// What reached the screen, for tests and pictures.
    #[cfg(any(test, feature = "dev"))] view: Vec<u32>,
    #[cfg(any(test, feature = "dev"))] pub keys: Vec<i32>,
}

impl Overlay {
    pub fn new(hwnd: H) -> Self {
        Overlay { hwnd, wdc: if hwnd != 0 { unsafe { GetDC(hwnd) } } else { 0 }, open: false, views: vec![], turn: 0, ox: 0, oy: 0, w: 0, h: 0, shot: None, strip: None, sel: Rect::default(), mode: Mode::Idle,
            tool: None, color: 0, thick: 4, gauge: None, spin: 0, pointer: 32512, busy: false, picked: None, editing: None, held: None, run: None, items: vec![], undos: vec![], redos: vec![], cur: None, hover: None, pressed: None, pal: false, tip_on: false, caret_on: true, bars_t: 0.0,
            motion: true, behind: vec![], aiming: false, took: Shape::default(), lens: false, lens_t: 0.0, slow: 0, pace: (0, 0), half: 0,
            mouse: (0, 0), dim: 115, tiles: Tiles::new(1, 1), last: Chrome::default(), scratch: vec![], full: false, #[cfg(any(test, feature = "dev"))] view: vec![], #[cfg(any(test, feature = "dev"))] keys: vec![] }
    }
    /// Gives back everything a capture needed, including the window's own surface.
    pub fn free(&mut self) {
        if self.open { return; }
        settle();
        (self.shot, self.strip, self.scratch, self.items, self.undos, self.redos, self.behind) = (None, None, vec![], vec![], vec![], vec![], vec![]);
        self.tiles = Tiles::new(1, 1);
        unsafe { SetWindowPos(self.hwnd, 0, 0, 0, 1, 1, 0x4 | 0x10); }
    }

    /// Freezes the screen under the pointer into memory. `show` sends for the others.
    pub fn grab(&mut self, pointer: bool) -> bool {
        unsafe {
            let (x, y, w, h) = (GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79));
            settle();
            let fresh = self.shot.is_none();
            if !self.alloc(x, y, w, h) { return false; }
            let at = cursor_pos();
            let mut all = monitors();
            if all.is_empty() { all.push(RECT { l: x, t: y, r: x + w, b: y + h }); }
            if let Some(i) = all.iter().position(|m| Rect::new(m.l, m.t, m.r, m.b).has(at.x, at.y)) { all.swap(0, i); }
            self.views = all.iter().enumerate().map(|(i, m)| View { hwnd: 0, dc: 0, r: Rect::new(m.l - x, m.t - y, m.r - x, m.b - y), s: monitor_at(m.l, m.t).2, ready: i == 0 }).collect();
            let shot = self.shot.as_ref().unwrap();
            if fresh { prepare(shot, self.views[0].r); }
            let ok = copy_screen(shot.dc, self.views[0].r, x, y);
            ENOUGH.store(true, Ordering::Release);
            settle();
            if pointer {
                let mut ci = CURSORINFO { size: 24, ..Default::default() };
                if GetCursorInfo(&mut ci) != 0 && ci.flags == 1 {
                    let mut ii = ICONINFO::default();
                    if GetIconInfo(ci.cursor, &mut ii) != 0 {
                        DrawIconEx(shot.dc, ci.pt.x - x - ii.x as i32, ci.pt.y - y - ii.y as i32, ci.cursor, 0, 0, 0, 0, 3);
                        DeleteObject(ii.mask);
                        if ii.color != 0 { DeleteObject(ii.color); }
                    }
                }
            }
            GdiFlush();
            ok
        }
    }
    /// Copies the remaining screens without holding up the first.
    fn copy_others(&mut self) {
        let rest: Vec<Rect> = self.views[1..].iter().map(|v| v.r).collect();
        let (hwnd, dc, x, y) = (self.hwnd, self.shot.as_ref().map_or(0, |s| s.dc), self.ox, self.oy);
        self.turn += 1;
        if rest.is_empty() { return self.copied(self.turn); }
        let turn = self.turn;
        COPYING.store(true, Ordering::Release);
        let job = move || {
            for r in &rest { copy_screen(dc, *r, x, y); }
            COPYING.store(false, Ordering::Release);
            unsafe { PostMessageW(hwnd, COPIED, turn, 0); }
        };
        if !spawn(Box::new(job.clone())) { job(); }
    }
    /// Every screen is in memory: covers the others, and only now takes the keyboard, so that no
    /// title bar was caught in its inactive color.
    pub fn copied(&mut self, turn: usize) {
        if !self.open || turn != self.turn { return; }
        for i in 1..self.views.len() {
            let r = self.views[i].r;
            unsafe {
                let h = CreateWindowExW(0x8 | 0x80 | 0x80000 | 0x0800_0000, w("StixSide").as_ptr(), w("Stix").as_ptr(), 0x8000_0000, r.l + self.ox, r.t + self.oy, r.w(), r.h(), 0, 0, inst(), core::ptr::null_mut());
                SetLayeredWindowAttributes(h, 0, 0, 2);
                SetWindowPos(h, -1, 0, 0, 0, 0, 0x1 | 0x2 | 0x10 | 0x40);
                (self.views[i].hwnd, self.views[i].dc, self.views[i].ready) = (h, GetDC(h), true);
                self.compose(r);
                ValidateRect(h, core::ptr::null());
                SetLayeredWindowAttributes(h, 0, 255, 2);
            }
        }
        unsafe { SetForegroundWindow(self.hwnd); }
    }
    /// Turns a position inside one of the windows into one on the picture.
    pub fn locate(&self, h: H, x: i32, y: i32) -> (i32, i32) { self.views.iter().find(|v| v.hwnd == h).map_or((x, y), |v| (x + v.r.l, y + v.r.t)) }
    /// Repaints part of one window.
    pub fn repaint(&mut self, h: H, r: Rect) { if self.open { let (x, y) = self.locate(h, 0, 0); self.compose(r.shift(x, y)); } }
    fn alloc(&mut self, x: i32, y: i32, w: i32, h: i32) -> bool {
        (self.ox, self.oy) = (x, y);
        if (self.w, self.h) != (w, h) || self.shot.is_none() {
            self.shot = None;
            self.shot = Dib::new(w, h);
            self.strip = Dib::new(w, STRIP);
            (self.w, self.h) = (w, h);
            #[cfg(any(test, feature = "dev"))] if self.hwnd == 0 { self.view = vec![0; (w * h) as usize]; }
            self.tiles = Tiles::new(w, h);
        }
        self.shot.is_some() && self.strip.is_some()
    }
    fn reset(&mut self, set: &Settings, motion: bool) {
        self.sel = Rect::default();
        self.mode = Mode::Idle;
        (self.tool, self.cur, self.hover, self.pressed) = (None, None, None, None);
        (self.pal, self.tip_on, self.caret_on) = (false, false, true);
        self.items.clear();
        self.undos.clear();
        self.redos.clear();
        (self.picked, self.editing, self.held, self.run) = (None, None, None, None);
        (self.aiming, self.lens, self.lens_t) = (true, false, 0.0);
        (self.behind, self.took) = (vec![], Shape::default());
        (self.color, self.thick, self.gauge, self.spin, self.motion) = (set.color, set.thick, None, 0, motion);
        self.bars_t = 0.0;
        self.dim = 256 - (set.dim as u32 * 256 / 100);
        self.last = Chrome::default();
        self.tiles.on.fill(false);
        self.full = true;
    }
    /// Gets the opening text ready while nothing is happening.
    pub fn warm(&self) { let p = cursor_pos(); let px = 14.0 * monitor_at(p.x, p.y).2; width(HINT, Face::Ui, px.round() as i32); text(HINT, Face::Ui, px as i32); }
    /// Shows the frozen desktop on top of everything.
    pub fn show(&mut self, set: &Settings) {
        self.reset(set, animations());
        let p = cursor_pos();
        self.mouse = (p.x - self.ox, p.y - self.oy);
        self.open = true;
        let r = self.views[0].r;
        (self.views[0].hwnd, self.views[0].dc) = (self.hwnd, self.wdc);
        unsafe {
            SetLayeredWindowAttributes(self.hwnd, 0, 0, 2);
            SetWindowPos(self.hwnd, -1, r.l + self.ox, r.t + self.oy, r.w(), r.h(), 0x40 | 0x10);
            self.frame(0.0);
            // Already painted, so Windows need not ask for it again.
            ValidateRect(self.hwnd, core::ptr::null());
            // No fade: the picture is already there, so it goes dark on the very next refresh.
            SetLayeredWindowAttributes(self.hwnd, 0, 255, 2);
        }
        self.copy_others();
        // Asked for only now, so that the screen goes dark no later for it.
        let all = Rect::new(0, 0, self.w, self.h);
        self.behind = windows(self.hwnd).iter().map(|(r, round)| Shape { r: Rect::new(r.l, r.t, r.r, r.b).shift(-self.ox, -self.oy), round: *round }).filter(|a| !a.r.and(&all).empty()).collect();
    }
    pub fn hide(&mut self) {
        if !self.open { return; }
        self.open = false;
        self.cur = None;
        unsafe { ReleaseCapture(); KillTimer(self.hwnd, 2); KillTimer(self.hwnd, 3); KillTimer(self.hwnd, 6); KillTimer(self.hwnd, 9); ShowWindow(self.hwnd, 0); }
        for v in self.views.drain(..) { if v.hwnd != 0 && v.hwnd != self.hwnd { unsafe { DestroyWindow(v.hwnd); } } }
    }

    fn mon(&self, x: i32, y: i32) -> (Rect, f32) {
        if self.hwnd == 0 { return (Rect::new(0, 0, self.w, self.h), self.last.s.max(1.0)); }
        if let Some(v) = self.views.iter().find(|v| v.r.has(x, y)) { return (v.r, v.s); }
        let (m, _, s) = monitor_at(x + self.ox, y + self.oy);
        (Rect::new(m.l - self.ox, m.t - self.oy, m.r - self.ox, m.b - self.oy), s)
    }
    /// Whether a key is held down.
    fn held_key(&self, vk: i32) -> bool {
        #[cfg(any(test, feature = "dev"))] if self.hwnd == 0 { return self.keys.contains(&vk); }
        key_down(vk)
    }
    /// The part of a window that is on the screens.
    fn seen(&self, a: &Shape) -> Rect { a.r.and(&Rect::new(0, 0, self.w, self.h)) }
    /// The window whose rounded corners the selection has.
    fn cut(&self) -> Option<Shape> { Some(self.took).filter(|a| a.round > 0.0 && !self.sel.empty() && self.seen(a) == self.sel) }
    /// The window that a click would take.
    fn aim(&self) -> Option<Shape> {
        if !self.sel.empty() || !(self.mode == Mode::Idle || self.aiming && matches!(self.mode, Mode::Selecting(..))) { return None; }
        self.behind.iter().find(|a| a.r.has(self.mouse.0, self.mouse.1)).copied()
    }
    /// The pixel whose edges are being placed, and which way is out of the selection from there.
    fn placing(&self) -> ((i32, i32), (i32, i32)) {
        let (r, (x, y)) = (self.sel, self.mouse);
        let side = |lo: i32, hi: i32, high: bool| if high { (hi - 1, 1) } else { (lo, -1) };
        let (a, b) = match self.mode {
            Mode::Selecting(ax, ay) => (side(r.l, r.r, x >= ax), side(r.t, r.b, y >= ay)),
            // The edge across stays put, which tells which one moves, even once they have swapped.
            Mode::Resizing(e, _, _, o) => (
                if e & 5 == 0 { (x.clamp(r.l, r.r - 1), 0) } else { side(r.l, r.r, r.l == if e & 1 != 0 { o.r } else { o.l }) },
                if e & 10 == 0 { (y.clamp(r.t, r.b - 1), 0) } else { side(r.t, r.b, r.t == if e & 2 != 0 { o.b } else { o.t }) }),
            _ => ((r.r - 1, 1), (r.b - 1, 1)),
        };
        ((a.0, b.0), (a.1, b.1))
    }
    /// Puts the magnifier outside the selection, or wherever else there is room beside the pointer.
    fn magnifier(&self, c: &Chrome, m: Rect, s: f32) -> Lens {
        let d = |v: f32| (v * s).round() as i32;
        let (at, out) = self.placing();
        let (size, gap) = (SEEN * d(ZOOM) + 2 * d(5.0), d(22.0));
        let place = |p: i32, way: i32| match way { 1 => p + gap, -1 => p - gap - size, _ => p - size / 2 };
        let mut best = (i32::MIN, Rect::default());
        for x in [out.0, 1, -1, 0] { for y in [out.1, 1, -1, 0] {
            if (x, y) == (0, 0) { continue; }
            let r = Rect::wh(place(at.0, x), place(at.1, y), size, size);
            let clear = |o: Option<Rect>| o.is_none_or(|o| r.grow(d(6.0)).and(&o).empty());
            let free = clear(c.label.as_ref().map(|l| l.0)) && clear(c.bars.map(|b| b.v)) && clear(c.bars.map(|b| b.h)) && clear(c.pal);
            let score = if m.grow(-d(4.0)).covers(&r) { 100 } else { 0 } + if free { 10 } else { 0 } + x * out.0 + y * out.1;
            if score > best.0 { best = (score, r); }
        } }
        Lens { r: best.1, at, sel: self.sel, a: ease(self.lens_t) }
    }
    fn chrome(&self) -> Chrome {
        let sel = self.sel;
        let at = if sel.empty() { self.mouse } else { (sel.r - 1, sel.b - 1) };
        let (m, s) = self.mon(at.0, at.1);
        let d = |v: f32| (v * s).round() as i32;
        let mut c = Chrome { s, sel, tool: self.tool, color: self.color, thick: self.thick, undo: !self.undos.is_empty() || self.cur.is_some(), hover: self.hover, ..Default::default() };
        c.cut = self.cut();
        if sel.empty() {
            // One that reaches off the screen gets a plain outline along the screen's edge.
            c.aim = self.aim().map(|a| { let r = self.seen(&a); Shape { r, round: if r == a.r { a.round } else { 0.0 } } });
            if self.mode == Mode::Idle {
                let w = width(HINT, Face::Ui, d(14.0)) + d(28.0);
                c.hint = Some(Rect::wh((m.l + m.r - w) / 2, m.t + d(48.0), w, d(36.0)));
            }
            return c;
        }
        if let Some(k) = self.gauge {
            let (m, _) = self.mon(self.mouse.0, self.mouse.1);
            let px = match k { Tool::Text => note_px(self.thick) as i32, Tool::Marker => self.thick * 4, _ => self.thick };
            let label = format!("{px} px");
            // Over the toolbars there is no brush to look at, so the number brings a sample along.
            let size = if k == Tool::Text { 0 } else { d(px as f32) };
            let dot = if self.over_ui(self.mouse.0, self.mouse.1) { size.min(d(44.0)) } else { 0 };
            let w = width(&label, Face::Bold, (13.0 * s) as i32) + d(20.0) + if dot > 0 { dot + d(8.0) } else { 0 };
            let h = d(28.0).max(dot + d(14.0));
            let off = d(14.0) + if dot > 0 { d(6.0) } else { (size as f32 * 0.36) as i32 };
            let r = Rect::wh((self.mouse.0 + off).min(m.r - w - d(4.0)), (self.mouse.1 + off).min(m.b - h - d(4.0)), w, h);
            c.gauge = Some(Gauge { r, label, dot, color: COLORS[self.color as usize], a: if k == Tool::Marker { 0.7 } else { 1.0 } });
        }
        c.brush = self.brush(s);
        if self.mode.shows_bars() && self.mode != Mode::Drawing {
            if let Some(i) = self.cur.as_ref().filter(|i| i.kind == Tool::Text) { c.boxes.push(i.frame(s)); }
            let over = self.mark_at().flatten();
            for i in [self.picked, over.filter(|i| self.picked != Some(*i))].into_iter().flatten() { c.boxes.push(self.items[i].frame(s)); }
        }
        // Black on a dark picture shows only by its box.
        if let (Mode::Drawing, Some(i)) = (self.mode, self.cur.as_ref().filter(|i| i.kind == Tool::Redact)) { c.boxes.push(i.frame(s)); }
        let t = format!("{} × {}", sel.w(), sel.h());
        let (lw, lh) = (each_digit(&t, (13.0 * s) as i32, |_, _| {}) + d(16.0), d(24.0));
        let (lx, ly) = if sel.t - lh - d(13.0) >= m.t { (sel.l, sel.t - lh - d(13.0)) } else { (sel.l + d(12.0), sel.t + d(12.0)) };
        c.label = Some((Rect::wh(lx.min(m.r - lw - d(4.0)).max(m.l.min(lx)), ly, lw, lh), t));
        if self.mode.shows_bars() {
            let b = place_bars(sel, m, s);
            c.t = self.bars_t;
            if c.t > 0.0 { c.bars = Some(b); }
            if self.pal {
                let at = buttons(&b, s).into_iter().find(|q| q.0 == Btn::Color).unwrap().1;
                let (w, h) = (d(198.0), d(100.0));
                let x = if b.v.r + d(8.0) + w <= m.r - d(8.0) { b.v.r + d(8.0) } else { b.v.l - d(8.0) - w };
                c.pal = Some(Rect::wh(x, (at.t + at.b - h) / 2, w, h).shift(0, 0));
                if let Some(p) = &mut c.pal { let k = (p.b - (m.b - d(8.0))).max(0); *p = p.shift(0, -k); }
            }
            if let (true, Some(h), false) = (self.tip_on, self.hover, self.mode == Mode::Drawing) {
                if let (Some((name, key)), Some(r)) = (tip(h), buttons(&b, s).into_iter().find(|q| q.0 == h).map(|q| q.1)) {
                    let f = (13.0 * s) as i32;
                    let w = width(name, Face::Ui, f) + d(18.0) + if key.is_empty() { 0 } else { d(10.0) + width(key, Face::Ui, f) };
                    let th = d(26.0);
                    let q = if r.l >= b.v.l && r.r <= b.v.r && r.t >= b.v.t && r.b <= b.v.b {
                        let x = if b.v.r + d(8.0) + w <= m.r - d(4.0) { b.v.r + d(8.0) } else { b.v.l - d(8.0) - w };
                        Rect::wh(x, (r.t + r.b - th) / 2, w, th)
                    } else {
                        let y = if b.h.b + d(8.0) + th <= m.b - d(4.0) { b.h.b + d(8.0) } else { b.h.t - d(8.0) - th };
                        let q = Rect::wh(((r.l + r.r - w) / 2).min(m.r - w - d(4.0)).max(m.l + d(4.0)), y, w, th);
                        // Steps aside for the tools when both share a corner.
                        if q.and(&b.v.grow(d(6.0))).empty() { q } else { Rect::wh(b.v.l - d(8.0) - w, y, w, th) }
                    };
                    if !(self.pal && h == Btn::Color) { c.tip = Some((q, h)); }
                }
            }
        }
        if let (true, Some(i)) = (self.caret_on, self.cur.as_ref().filter(|i| i.kind == Tool::Text)) {
            let lines = i.text.split('\n').count() as i32;
            let lh = text("Ag", Face::Note, i.fpx).h;
            let x = i.pts[0].0 as i32 + width(i.text.rsplit('\n').next().unwrap(), Face::Note, i.fpx);
            c.caret = Some((Rect::wh(x + 1, i.pts[0].1 as i32 + (lines - 1) * lh + lh / 8, d(2.0).max(2), lh * 3 / 4), i.color));
        }
        if self.lens { let (at, _) = self.placing(); let m = self.mon(at.0, at.1).0; c.lens = Some(self.magnifier(&c, m, s)); }
        c
    }

    fn mark(&mut self, i: &Item) {
        if i.kind == Tool::Text {
            let m = text(&i.text, Face::Note, i.fpx);
            self.tiles.rect(&Rect::wh(i.pts[0].0 as i32, i.pts[0].1 as i32, m.w, m.h));
        } else if i.kind == Tool::Redact { self.tiles.rect(&i.area());
        } else {
            for s in &i.segs { self.tiles.seg(s, i.rad()); }
            // An arrow's head is solid between its two sides.
            if let (Tool::Arrow, [_, p, q]) = (i.kind, &i.segs[..]) {
                self.tiles.rect(&Rect::new(p[0].min(p[2]).min(q[2]) as i32 - 3, p[1].min(p[3]).min(q[3]) as i32 - 3, p[0].max(p[2]).max(q[2]) as i32 + 4, p[1].max(p[3]).max(q[3]) as i32 + 4));
            }
        }
    }
    fn mark_cur(&mut self) { if let Some(i) = self.cur.take() { self.mark(&i); self.cur = Some(i); } }

    /// Advances motion, then recomposes and presents whatever changed. True while still moving.
    pub fn frame(&mut self, dt: f32) -> bool {
        if !self.open { return false; }
        let mut busy = false;
        let want = !self.sel.empty() && self.mode.shows_bars();
        if !want { self.bars_t = 0.0; }
        else if self.bars_t < 1.0 { self.bars_t = if self.motion { (self.bars_t + dt.max(0.001) / 0.14).min(1.0) } else { 1.0 }; busy = true; }
        if !self.lens { self.lens_t = 0.0; }
        else if self.lens_t < 1.0 { self.lens_t = if self.motion { (self.lens_t + dt.max(0.001) / 0.1).min(1.0) } else { 1.0 }; busy = true; }
        let mut c = self.chrome();
        // What follows the pointer changes on every move, so it is compared apart from the rest:
        // otherwise each move would repaint the toolbars too.
        let near = (c.brush.take(), c.gauge.take(), c.lens.take());
        let was = (self.last.brush.take(), self.last.gauge.take(), self.last.lens.take());
        if near != was { for (b, g, l) in [&near, &was] { for r in b.iter().map(|b| b.r).chain(g.iter().map(|g| g.r.grow(2))).chain(l.iter().map(|l| l.r.grow(2))) { self.tiles.rect(&r); } } }
        if c != self.last {
            self.tiles.swap(self.last.sel, c.sel);
            if c.cut != self.last.cut { for a in c.cut.iter().chain(&self.last.cut) { for r in a.corners() { self.tiles.rect(&r.grow((5.0 * c.s) as i32 + 2)); } } }
            self.last.frame_damage(&c, &mut self.tiles);
            self.last.damage(&mut self.tiles);
            c.damage(&mut self.tiles);
            self.last = c;
        }
        (self.last.brush, self.last.gauge, self.last.lens) = near;
        // Tools can change from the keyboard, without the mouse move that normally updates the pointer.
        let p = self.cursor();
        if p != self.pointer { self.pointer = p; if self.hwnd != 0 { set_pointer(p); } }
        let mut runs = self.tiles.take();
        if core::mem::take(&mut self.full) { runs = vec![Rect::new(0, 0, self.w, self.h)]; busy = true; }
        for r in &runs { self.compose(*r); }
        busy || !runs.is_empty()
    }
    /// Draws part of the overlay and puts it on screen, a strip at a time.
    pub fn compose(&mut self, r: Rect) {
        let whole = r.and(&Rect::new(0, 0, self.w, self.h));
        // Without a window, as in tests, the picture is one piece.
        for i in 0..if self.hwnd == 0 { 1 } else { self.views.len() } {
            let (r, to) = match self.views.get(i) { Some(v) if self.hwnd != 0 => { if !v.ready { continue; } (whole.and(&v.r), (v.dc, v.r.l, v.r.t)) } _ => (whole, (0, 0, 0)) };
            if r.empty() { continue; }
            let mut y = r.t;
            while y < r.b { let b = (y + STRIP).min(r.b); self.compose_strip(Rect::new(r.l, y, r.r, b), to); y = b; }
        }
    }
    fn compose_strip(&mut self, r: Rect, (wdc, ox, oy): (H, i32, i32)) {
        let (Some(shot), Some(strip)) = (&self.shot, &mut self.strip) else { return };
        let (dc, src, dst, w, dim) = (strip.dc, shot.px(), strip.px_mut(), self.w, self.dim);
        let s = self.sel.and(&r);
        for y in r.t..r.b {
            let (from, to) = (&src[(y * w) as usize..][..w as usize], &mut dst[((y - r.t) * w) as usize..][..w as usize]);
            let mut dark = |a: i32, b: i32| if b > a { darken(&mut to[a as usize..b as usize], &from[a as usize..b as usize], dim) };
            if s.empty() || y < s.t || y >= s.b { dark(r.l, r.r); continue; }
            dark(r.l, s.l);
            dark(s.r, r.r);
            to[s.l as usize..s.r as usize].copy_from_slice(&from[s.l as usize..s.r as usize]);
        }
        let mut c = Canvas { px: dst, w, top: r.t, clip: r, alpha: 1.0 };
        if !s.empty() {
            c.clip = s;
            for i in self.items.iter().chain(&self.cur) { i.paint(&mut c, &mut self.scratch); }
        }
        c.clip = r;
        if let Some(a) = self.last.cut {
            for q in a.corners() {
                let q = q.and(&s);
                for y in q.t..q.b { for x in q.l..q.r {
                    let to = &mut c.px[((y - r.t) * w + x) as usize];
                    *to = blend(blend(0, src[(y * w + x) as usize], dim), *to, a.cover(x, y));
                } }
            }
        }
        self.last.paint(&mut c, &mut self.scratch);
        if let Some(l) = &self.last.lens { l.paint(&mut c, src, w, self.h, self.last.s, dim); }
        // Flushed, because the next strip reuses the same pixels.
        if wdc != 0 { unsafe { BitBlt(wdc, r.l - ox, r.t - oy, r.w(), r.h(), dc, r.l, 0, SRCCOPY); GdiFlush(); } }
        #[cfg(any(test, feature = "dev"))]
        if self.hwnd == 0 { for y in r.t..r.b { self.view[(y * w + r.l) as usize..(y * w + r.r) as usize].copy_from_slice(&c.px[((y - r.t) * w + r.l) as usize..((y - r.t) * w + r.r) as usize]); } }
    }

    /// The finished picture: the selection with its marks, without any interface.
    pub fn crop(&mut self) -> Image {
        self.commit();
        settle();
        let r = self.sel;
        let Some(shot) = &self.shot else { return Image::default() };
        if r.empty() { return Image::default(); }
        let mut px = vec![0; (r.w() * r.h()) as usize];
        for (px, y) in px.chunks_mut(r.w() as usize).zip(r.t..) { darken(px, &shot.px()[(y * self.w + r.l) as usize..][..r.w() as usize], 256); }
        let marks: Vec<Item> = self.items.iter().map(|i| i.shifted(-r.l as f32, -r.t as f32)).collect();
        let mut c = Canvas::new(&mut px, r.w(), r.h());
        // A strip at a time, like the screen, so that marks need little memory.
        for y in (0..r.h()).step_by(STRIP as usize) {
            c.clip = Rect::new(0, y, r.w(), (y + STRIP).min(r.h()));
            for i in &marks { i.paint(&mut c, &mut self.scratch); }
        }
        if let Some(a) = self.cut() { Shape { r: a.r.shift(-r.l, -r.t), ..a }.cut(&mut px, r.w(), r.h()); }
        Image { w: r.w(), h: r.h(), px }
    }
    /// Where the selection sits on the desktop.
    pub fn sel_on_screen(&self) -> Rect { self.sel.shift(self.ox, self.oy) }
    pub fn has_sel(&self) -> bool { !self.sel.empty() }

    // ------------------------------------------------------------ input

    fn hit(&self, x: i32, y: i32) -> Option<Btn> {
        if let Some(p) = &self.last.pal { if p.has(x, y) { return palette(p, self.last.s).into_iter().find(|q| q.1.has(x, y)).map(|q| q.0); } }
        buttons(self.last.bars.as_ref()?, self.last.s).into_iter().find(|q| q.1.has(x, y)).map(|q| q.0)
    }
    fn over_ui(&self, x: i32, y: i32) -> bool {
        self.last.pal.is_some_and(|p| p.has(x, y)) || self.last.bars.is_some_and(|b| b.v.has(x, y) || b.h.has(x, y))
    }
    /// Which edges are under the pointer: 1 left, 2 top, 4 right, 8 bottom.
    fn edges(&self, x: i32, y: i32) -> u8 {
        let r = self.sel;
        let k = ((if self.tool.is_some() { 5.0 } else { 9.0 }) * self.last.s.max(1.0)) as i32;
        if r.empty() || !r.grow(k).has(x, y) { return 0; }
        let (kx, ky) = (k.min(r.w() / 4), k.min(r.h() / 4));
        (if x < r.l + kx { 1 } else if x >= r.r - kx { 4 } else { 0 }) | (if y < r.t + ky { 2 } else if y >= r.b - ky { 8 } else { 0 })
    }
    /// True while the brush replaces the pointer.
    fn brushing(&self) -> bool {
        let (x, y) = self.mouse;
        !self.busy && self.tool != Some(Tool::Redact) && (self.mode == Mode::Drawing || self.mode == Mode::Idle && self.tool.is_some() && self.sel.has(x, y) && !self.over_ui(x, y) && self.edges(x, y) == 0 && self.mark_at().is_none())
    }
    /// The mark under the pointer that a press would pick up: `Some(None)` is the note being typed.
    /// Without a tool, or with Ctrl held, that is any mark. The text tool picks up notes, and the
    /// others draw straight over everything.
    fn mark_at(&self) -> Option<Option<usize>> {
        let (x, y) = self.mouse;
        if self.mode != Mode::Idle || !self.sel.has(x, y) || self.items.is_empty() && self.cur.is_none() { return None; }
        let any = self.tool.is_none() || self.held_key(0x11);
        if !any && self.tool != Some(Tool::Text) || self.over_ui(x, y) || self.edges(x, y) != 0 { return None; }
        let hit = |i: &Item| (any || i.kind == Tool::Text) && i.touches(x, y, self.last.s);
        if self.cur.as_ref().is_some_and(hit) { return Some(None); }
        self.items.iter().rposition(hit).map(Some)
    }
    fn brush(&self, s: f32) -> Option<Brush> {
        let (x, y) = self.mouse;
        if !self.brushing() && (self.gauge.is_none() || self.over_ui(x, y)) { return None; }
        let (thick, drawing) = (self.thick as f32 * s, self.mode == Mode::Drawing);
        // While scrolling over a finished mark, the brush takes on that mark's color.
        let color = if self.gauge.is_some() && !drawing { self.under().map(|i| self.items[i].color) } else { None }.unwrap_or(COLORS[self.color as usize]);
        let kind = self.gauge.or(self.tool)?;
        let around = |d: f32| { let k = (d / 2.0 + 12.0 * s) as i32 + 2; Rect::new(x - k, y - k, x + k + 1, y + k + 1) };
        if kind == Tool::Text {
            if !self.brushing() { return None; }
            let d = note_px(self.thick) * s;
            return Some(Brush { r: around(d), d, color, a: 1.0, note: true });
        }
        let d = if kind == Tool::Marker { thick * 4.0 } else { thick };
        // See-through once it is big enough to hide what it points at; empty while a mark follows it.
        let a = if drawing { 0.0 } else if kind == Tool::Marker { 0.42 } else if d <= 8.0 * s { 1.0 } else { 0.55 };
        Some(Brush { r: around(d), d, color, a, note: false })
    }
    /// While a menu or dialog is up, the ordinary pointer is needed everywhere.
    pub fn set_busy(&mut self, on: bool) { self.busy = on; self.pointer = 32512; }
    /// Which system pointer to show; 0 hides it.
    pub fn cursor(&self) -> usize {
        let (x, y) = self.mouse;
        if self.busy { return 32512; }
        if self.brushing() { return 0; }
        let size = |e: u8| match e { 1 | 4 => 32644, 2 | 8 => 32645, 3 | 12 => 32642, _ => 32643 };
        match self.mode {
            Mode::Moving(..) | Mode::Carrying(..) => 32646,
            Mode::Resizing(e, ..) => size(e),
            Mode::Selecting(..) if self.held_key(0x20) => 32646,
            Mode::Selecting(..) | Mode::Drawing => 32515,
            Mode::Idle if self.over_ui(x, y) => if self.hit(x, y).is_some() { 32649 } else { 32512 },
            Mode::Idle if self.mark_at().is_some() => 32646,
            Mode::Idle => match self.edges(x, y) {
                0 if self.sel.has(x, y) => match self.tool { None => 32646, Some(Tool::Text) => 32513, _ => 32515 },
                0 => if self.items.is_empty() { 32515 } else { 32512 },
                e => size(e),
            },
        }
    }
    pub fn down(&mut self, x: i32, y: i32) {
        self.mouse = (x, y);
        self.run = None;
        if self.over_ui(x, y) {
            self.pressed = self.hit(x, y);
            if self.pressed == Some(Btn::Thick) { unsafe { if self.hwnd != 0 { SetCapture(self.hwnd); } } self.slide(x); }
            return;
        }
        (self.gauge, self.pal, self.lens) = (None, false, false);
        unsafe { if self.hwnd != 0 { SetCapture(self.hwnd); } }
        let mut note = self.mark_at();
        if note == Some(None) { self.held = self.cur.clone().map(|i| (None, i)); self.mode = Mode::Carrying(x, y, false); return; }
        let finished = self.typing() && self.cur.as_ref().is_some_and(|i| !i.text.trim().is_empty());
        self.commit();
        if note.is_some() { note = self.mark_at(); }
        if let Some(Some(i)) = note {
            (self.picked, self.held, self.mode) = (Some(i), Some((Some(i), self.items[i].clone())), Mode::Carrying(x, y, false));
            return;
        }
        let e = self.edges(x, y);
        if e != 0 { self.mode = Mode::Resizing(e, x, y, self.sel); self.watch_pace(); }
        else if self.sel.has(x, y) {
            // Clicking away finishes a note and leaves its box up, ready to drag.
            if finished { return; }
            self.picked = None;
            let Some(t) = self.tool else { self.mode = Mode::Moving(x, y, self.sel); return };
            let s = self.last.s;
            let p = match t { Tool::Text => (x as f32, y as f32 - (note_px(self.thick) * s * 0.7).round()), Tool::Redact => (x as f32, y as f32), _ => (x as f32 + 0.5, y as f32 + 0.5) };
            self.cur = Some(Item::new(t, COLORS[self.color as usize], self.thick, s, p));
            if t == Tool::Text { self.blink(); } else { self.mode = Mode::Drawing; self.mark_cur(); }
        } else if self.items.is_empty() {
            // A click beside a selection only drops it. The next one can take a window.
            self.aiming = self.sel.empty();
            self.sel = Rect::default();
            self.mode = Mode::Selecting(x, y);
            self.watch_pace();
        }
    }
    /// Starts looking at how fast the pointer goes, 80 ms at a time.
    fn watch_pace(&mut self) { (self.slow, self.pace) = (0, self.mouse); unsafe { if self.hwnd != 0 { SetTimer(self.hwnd, 9, 80, 0); } } }
    /// The magnifier comes up once the pointer has slowed down to line something up, and leaves
    /// again when it speeds away.
    fn judge_pace(&mut self) {
        if !matches!(self.mode, Mode::Selecting(..) | Mode::Resizing(..)) { self.lens = false; unsafe { KillTimer(self.hwnd, 9); } return; }
        let far = (self.mouse.0 - self.pace.0).abs().max((self.mouse.1 - self.pace.1).abs()) as f32 / self.last.s.max(1.0);
        self.pace = self.mouse;
        self.slow = if far < 16.0 { self.slow.saturating_add(1) } else { 0 };
        self.lens = !self.sel.empty() && (self.slow >= 2 || self.lens && far < 60.0);
    }
    pub fn moved(&mut self, x: i32, y: i32) {
        let from = core::mem::replace(&mut self.mouse, (x, y));
        if self.pressed == Some(Btn::Thick) { self.slide(x); return; }
        let all = Rect::new(0, 0, self.w, self.h);
        match self.mode {
            Mode::Selecting(mut ax, mut ay) => {
                // Holding Space takes the corner where the drag began along. It may leave the
                // picture, so that coming back finds the selection as large as it was.
                if self.held_key(0x20) { ax += x - from.0; ay += y - from.1; self.mode = Mode::Selecting(ax, ay); }
                if (x - ax).abs().max((y - ay).abs()) < 3 && self.sel.empty() { return; }
                self.sel = Rect::new(ax.min(x), ay.min(y), ax.max(x) + 1, ay.max(y) + 1).and(&all);
            }
            Mode::Moving(ax, ay, r) => {
                let (dx, dy) = ((x - ax).clamp(-r.l, self.w - r.r), (y - ay).clamp(-r.t, self.h - r.b));
                self.sel = r.shift(dx, dy);
            }
            Mode::Resizing(e, ax, ay, r) => {
                let (dx, dy) = (x - ax, y - ay);
                let side = |lo: i32, hi: i32, d: i32, a: bool, b: bool| {
                    let (p, q) = (if a { lo + d } else { lo }, if b { hi + d } else { hi });
                    if p == q { (p, q + 1) } else { (p.min(q), p.max(q)) }
                };
                let (l, rr) = side(r.l, r.r, dx, e & 1 != 0, e & 4 != 0);
                let (t, b) = side(r.t, r.b, dy, e & 2 != 0, e & 8 != 0);
                let n = Rect::new(l, t, rr, b).and(&all);
                if !n.empty() { self.sel = n; }
            }
            Mode::Drawing => {
                let Some(mut i) = self.cur.take() else { return };
                let p = if i.kind == Tool::Redact { (x as f32, y as f32) } else { (x as f32 + 0.5, y as f32 + 0.5) };
                if matches!(i.kind, Tool::Pen | Tool::Marker) {
                    let rad = i.rad();
                    for s in i.extend(p) { self.tiles.seg(&s, rad); }
                } else {
                    self.mark(&i);
                    i.stretch(p, self.hwnd != 0 && key_down(0x10));
                    self.mark(&i);
                }
                self.cur = Some(i);
            }
            Mode::Carrying(ax, ay, gone) => {
                let (dx, dy) = (x - ax, y - ay);
                if !gone && dx.abs().max(dy.abs()) < 3 { return; }
                self.mode = Mode::Carrying(ax, ay, true);
                let Some((at, from)) = &self.held else { return };
                let (at, f, r, k) = (*at, from.frame(self.last.s), self.sel, (24.0 * self.last.s) as i32);
                // Always leaves enough inside the picture to grab again.
                let by = |at: i32, size: i32, lo: i32, hi: i32, d: i32| { let k = k.min(size); ((at + d).clamp((lo - size + k).min(at), (hi - k).max(at)) - at) as f32 };
                let (dx, dy) = (by(f.l, f.w(), r.l, r.r, dx), by(f.t, f.h(), r.t, r.b, dy));
                match at {
                    None => { let to = (from.pts[0].0 + dx, from.pts[0].1 + dy); self.mark_cur(); if let Some(i) = &mut self.cur { i.pts[0] = to; } self.mark_cur(); }
                    Some(n) => { let i = from.shifted(dx, dy); self.mark(&i); let old = core::mem::replace(&mut self.items[n], i); self.mark(&old); }
                }
            }
            Mode::Idle => {
                let h = if self.over_ui(x, y) { self.hit(x, y) } else { None };
                if h != self.hover {
                    self.hover = h;
                    unsafe {
                        KillTimer(self.hwnd, 2);
                        if h.is_none() { self.tip_on = false; } else if !self.tip_on && self.hwnd != 0 { SetTimer(self.hwnd, 2, 380, 0); }
                    }
                }
            }
        }
    }
    /// Ends a drag whose release never arrived, because something else took the pointer meanwhile.
    pub fn let_go(&mut self) {
        if self.mode == Mode::Idle && self.pressed.is_none() { return; }
        self.pressed = None;
        self.up(self.mouse.0, self.mouse.1);
    }
    pub fn up(&mut self, x: i32, y: i32) -> Fx {
        self.moved(x, y);
        let was = self.mode;
        let aim = self.aim();
        (self.mode, self.lens) = (Mode::Idle, false);
        unsafe { ReleaseCapture(); KillTimer(self.hwnd, 9); }
        if let Some(b) = self.pressed.take() { return if self.hit(x, y) == Some(b) { self.act(b) } else { Fx::None }; }
        if let (Mode::Selecting(..), Some(a)) = (was, aim) { (self.took, self.sel) = (a, self.seen(&a)); }
        if was == Mode::Drawing { self.commit(); }
        if let (Mode::Carrying(_, _, moved), Some((Some(i), from))) = (was, self.held.take()) {
            // A drag moves a mark. A plain click opens a note for typing, and picks anything else.
            if moved { self.did(Op::Swap(i, from)); } else if from.kind == Tool::Text { self.edit(i); }
        }
        Fx::None
    }
    fn act(&mut self, b: Btn) -> Fx {
        match b {
            Btn::Tool(t) => { self.commit(); self.tool = if self.tool == Some(t) { None } else { Some(t) }; (self.pal, self.picked, self.gauge) = (false, None, None); }
            Btn::Color => self.pal = !self.pal,
            Btn::Swatch(i) => {
                (self.color, self.pal) = (i, false);
                let col = COLORS[i as usize];
                if let Some(c) = &mut self.cur { c.color = col; self.mark_cur(); } else if let Some(n) = self.styled() { self.alter(n, false, |i| i.color = col); }
            }
            Btn::Thick => {}
            Btn::Undo => self.undo(),
            Btn::Pin => return Fx::Pin, Btn::Search => return Fx::Search, Btn::Print => return Fx::Print,
            Btn::Copy => return Fx::Copy, Btn::Save => return Fx::Save, Btn::Close => return Fx::Close,
        }
        Fx::None
    }
    /// Sets the thickness for new marks, and for the one being made.
    fn set_thick(&mut self, v: i32) {
        self.thick = v;
        if self.cur.is_some() { self.mark_cur(); self.cur.as_mut().unwrap().resize(v, self.last.s); self.mark_cur(); }
        else if let Some(i) = self.styled() { let s = self.last.s; self.alter(i, true, |m| m.resize(v, s)); }
    }
    /// The picked mark, if its color and thickness can change.
    fn styled(&self) -> Option<usize> { self.picked.filter(|i| self.items[*i].kind != Tool::Redact) }
    /// Changes a finished mark. With `join`, a run of changes counts as one step to undo.
    fn alter(&mut self, i: usize, join: bool, f: impl FnOnce(&mut Item)) {
        let old = self.items[i].clone();
        let mut new = old.clone();
        f(&mut new);
        self.mark(&old);
        self.mark(&new);
        self.items[i] = new;
        if !join || self.run != Some(i) { self.did(Op::Swap(i, old)); }
        self.run = if join { Some(i) } else { None };
    }
    /// Opens a finished note for typing.
    fn edit(&mut self, i: usize) {
        let m = self.items.remove(i);
        self.thick = m.thick;
        if let Some(c) = COLORS.iter().position(|c| *c == m.color) { self.color = c as u8; }
        self.picked = None;
        self.editing = Some((i, m.clone()));
        self.cur = Some(m);
        self.blink();
    }
    fn slide(&mut self, x: i32) {
        let (Some(p), s) = (self.last.pal, self.last.s) else { return };
        let (x0, x1) = track(&palette(&p, s)[7].1, s);
        // Half of the track covers the first quarter of the range, where small steps matter most.
        let t = ((x as f32 - x0) / (x1 - x0)).clamp(0.0, 1.0);
        self.gauge = None;
        self.set_thick(1 + (t * t * (THICKEST - 1) as f32).round() as i32);
    }
    /// The finished mark under the pointer, topmost first.
    fn under(&self) -> Option<usize> {
        let (x, y) = self.mouse;
        if self.over_ui(x, y) { return None; }
        self.items.iter().rposition(|i| i.touches(x, y, self.last.s))
    }
    /// Scrolling changes the mark being drawn, or the one under the pointer, or else the next one.
    pub fn wheel(&mut self, delta: i32) {
        if self.sel.empty() || !matches!(self.mode, Mode::Idle | Mode::Drawing) || self.pressed.is_some() { return; }
        let at = if self.cur.is_some() { None } else { self.under().or(self.picked) };
        // A black box has no thickness.
        if self.cur.as_ref().or(at.map(|i| &self.items[i])).map(|i| i.kind).or(self.tool) == Some(Tool::Redact) { return; }
        self.spin += delta;
        let n = self.spin / 120;
        if n == 0 { return; }
        self.spin %= 120;
        let mut v = at.map_or(self.thick, |i| self.items[i].thick);
        // Finer steps while thin.
        for _ in 0..n.abs() { let k = match v + n.signum().min(0) { ..=9 => 1, 10..=29 => 2, 30..=59 => 3, _ => 5 }; v = (v + k * n.signum()).clamp(1, THICKEST); }
        self.gauge = Some(self.cur.as_ref().or(at.map(|i| &self.items[i])).map(|i| i.kind).or(self.tool).unwrap_or(Tool::Pen));
        if let Some(i) = at { self.thick = v; let s = self.last.s; self.alter(i, true, |m| m.resize(v, s)); } else { self.set_thick(v); }
        unsafe { if self.hwnd != 0 { SetTimer(self.hwnd, 6, 900, 0); } }
    }
    /// Finishes the mark being made.
    fn commit(&mut self) {
        let Some(i) = self.cur.take() else { return };
        self.mark(&i);
        unsafe { KillTimer(self.hwnd, 3); }
        if let Some((at, old)) = self.editing.take() {
            if i.text.trim().is_empty() { self.did(Op::Put(at, old)); return; }
            let same = i.text == old.text && i.thick == old.thick && i.color == old.color && i.pts == old.pts;
            self.items.insert(at, i);
            self.picked = Some(at);
            if !same { self.did(Op::Swap(at, old)); }
            return;
        }
        // A click that covers nothing isn't one.
        let keep = match i.kind { Tool::Text => !i.text.trim().is_empty(), Tool::Redact => i.area().w().max(i.area().h()) > 3, Tool::Pen | Tool::Marker => true, _ => i.pts.len() > 1 };
        if keep {
            let n = self.items.len();
            if i.kind == Tool::Text { self.picked = Some(n); }
            self.items.push(i);
            self.did(Op::Cut(n));
        }
    }
    fn undo(&mut self) {
        if matches!(self.mode, Mode::Carrying(..)) { return; }
        (self.picked, self.run) = (None, None);
        if self.cur.is_some() {
            self.mark_cur();
            self.cur = None;
            unsafe { KillTimer(self.hwnd, 3); }
            if let Some((at, old)) = self.editing.take() { self.mark(&old); self.items.insert(at, old); }
            return;
        }
        if let Some(o) = self.undos.pop() { let back = self.apply(o); self.redos.push(back); }
    }
    fn redo(&mut self) {
        if self.cur.is_some() || matches!(self.mode, Mode::Carrying(..)) { return; }
        (self.picked, self.run) = (None, None);
        if let Some(o) = self.redos.pop() { let back = self.apply(o); self.undos.push(back); }
    }
    /// Records how to reverse what just happened, which also ends a run of changes to one mark.
    fn did(&mut self, reverse: Op) { self.undos.push(reverse); self.redos.clear(); self.run = None; }
    /// Carries out a step and returns its opposite.
    fn apply(&mut self, o: Op) -> Op {
        match o {
            Op::Put(n, i) => { self.mark(&i); self.items.insert(n, i); Op::Cut(n) }
            Op::Cut(n) => { let i = self.items.remove(n); self.mark(&i); Op::Put(n, i) }
            Op::Swap(n, i) => { self.mark(&i); let old = core::mem::replace(&mut self.items[n], i); self.mark(&old); Op::Swap(n, old) }
        }
    }
    fn blink(&mut self) { self.caret_on = true; unsafe { if self.hwnd != 0 { SetTimer(self.hwnd, 3, 530, 0); } } }
    pub fn timer(&mut self, id: usize) {
        if id == 2 { unsafe { KillTimer(self.hwnd, 2); } self.tip_on = self.hover.is_some(); }
        if id == 3 { self.caret_on = !self.caret_on; }
        if id == 6 { unsafe { KillTimer(self.hwnd, 6); } (self.gauge, self.run) = (None, None); }
        if id == 9 { self.judge_pace(); }
    }
    fn typing(&self) -> bool { self.cur.as_ref().is_some_and(|i| i.kind == Tool::Text) }
    pub fn char(&mut self, c: u32) {
        if !self.typing() { return; }
        let first = core::mem::take(&mut self.half);
        if c >> 10 == 0x36 { self.half = c; return; }
        let c = if c >> 10 == 0x37 && first != 0 { 0x1_0000 + ((first & 0x3FF) << 10 | c & 0x3FF) } else { c };
        self.mark_cur();
        let i = self.cur.as_mut().unwrap();
        match c { 8 => { i.text.pop(); } 13 => i.text.push('\n'), c if c >= 32 && c != 127 => i.text.extend(char::from_u32(c)), _ => {} }
        self.mark_cur();
        self.blink();
    }
    pub fn key(&mut self, vk: u32, ctrl: bool, shift: bool) -> Fx {
        let has = self.has_sel();
        if vk == 0x1B {
            if self.typing() { self.undo(); return Fx::None; }
            if self.pal { self.pal = false; return Fx::None; }
            if self.picked.take().is_some() { return Fx::None; }
            return Fx::Close;
        }
        if ctrl {
            match vk {
                0x43 if has => return Fx::Copy, 0x53 if has => return Fx::Save, 0x50 if has => return Fx::Print, 0x54 if has => return Fx::Pin,
                0x5A if shift => self.redo(), 0x5A => self.undo(), 0x59 => self.redo(),
                0x41 => self.whole_screen(), _ => {}
            }
            if !(0x25..=0x28).contains(&vk) { return Fx::None; }
        }
        if self.typing() || self.mode != Mode::Idle { return Fx::None; }
        match vk {
            0x0D => { if has { return Fx::Copy; } self.whole_screen(); }
            0x25..=0x28 if has => {
                let n = if ctrl { 10 } else { 1 };
                let (dx, dy) = [(-n, 0), (0, -n), (n, 0), (0, n)][(vk - 0x25) as usize];
                let r = self.sel;
                if let Some(i) = self.picked { self.alter(i, true, |m| m.shift(dx as f32, dy as f32)); return Fx::None; }
                if shift {
                    self.sel = Rect::new(r.l, r.t, (r.r + dx).clamp(r.l + 1, self.w), (r.b + dy).clamp(r.t + 1, self.h));
                    self.lens = true;
                    unsafe { if self.hwnd != 0 { SetTimer(self.hwnd, 9, 900, 0); } }
                }
                else { self.sel = r.shift(dx.clamp(-r.l, self.w - r.r), dy.clamp(-r.t, self.h - r.b)); }
            }
            0x08 | 0x2E if self.picked.is_some() => {
                let i = self.picked.take().unwrap();
                let back = self.apply(Op::Cut(i));
                self.did(back);
            }
            _ if has => {
                let t = match vk { 0x50 => Tool::Pen, 0x4C => Tool::Line, 0x41 => Tool::Arrow, 0x52 => Tool::Box, 0x4D => Tool::Marker, 0x54 => Tool::Text, 0x42 => Tool::Redact, _ => return Fx::None };
                self.act(Btn::Tool(t));
            }
            _ => {}
        }
        Fx::None
    }
    fn whole_screen(&mut self) { if self.items.is_empty() && self.cur.is_none() && self.mode == Mode::Idle { self.sel = self.mon(self.mouse.0, self.mouse.1).0; } }
}

/// Waits for the other thread to finish with the picture. Nearly always done long before.
fn settle() { while COPYING.load(Ordering::Acquire) { unsafe { Sleep(0); } } }
/// Windows only hands out memory when it is first touched, which slows down the first copy. Most of
/// that copy is waiting for the graphics card, so another thread touches the memory meanwhile. It
/// only reads, and `settle` waits for it.
fn prepare(shot: &Dib, r: Rect) {
    let (at, wide) = (shot.px().as_ptr() as usize, shot.w as usize);
    ENOUGH.store(false, Ordering::Release);
    COPYING.store(true, Ordering::Release);
    let touch = move || {
        for y in r.t as usize..r.b as usize {
            if ENOUGH.load(Ordering::Acquire) { break; }
            for x in (r.l as usize..r.r as usize).step_by(1024).chain([r.r as usize - 1]) { unsafe { core::ptr::read_volatile((at as *const u32).add(y * wide + x)); } }
        }
        COPYING.store(false, Ordering::Release);
    };
    if !spawn(Box::new(touch)) { COPYING.store(false, Ordering::Release); }
}
/// Copies one screen into its place in the picture.
fn copy_screen(dc: H, r: Rect, ox: i32, oy: i32) -> bool {
    unsafe {
        let s = GetDC(0);
        let ok = BitBlt(dc, r.l, r.t, r.w(), r.h(), s, r.l + ox, r.t + oy, SRCCOPY);
        GdiFlush();
        ReleaseDC(0, s);
        ok != 0
    }
}

#[cfg(any(test, feature = "dev"))]
pub mod probe {
    //! Drives a windowless overlay over a made-up desktop, for tests, pictures and timings.
    use super::*;
    pub fn overlay(w: i32, h: i32, s: f32) -> Overlay {
        let mut o = Overlay::new(0);
        o.alloc(0, 0, w, h);
        let px = o.shot.as_mut().unwrap().px_mut();
        px.fill(0xFFE9ECF1);
        let mut c = Canvas::new(px, w, h);
        c.rrect(0.0, 0.0, w as f32, h as f32 * 0.55, 0.0, 0x202328, 1.0);
        for i in 0..14 {
            let y = 40.0 + i as f32 * 52.0;
            c.rrect(60.0, y, 240.0 + (i * 97 % 400) as f32, 14.0, 4.0, [0x5B8DEF, 0xE0A458, 0x9AA5B1, 0x57B894][i % 4], 1.0);
            c.rrect(w as f32 * 0.55, y, 300.0 + (i * 53 % 200) as f32, 30.0, 6.0, [0x343A43, 0x4A5160, 0xC4CCD8][i % 3], 1.0);
        }
        o.last.s = s;
        o.reset(&Settings { color: 0, thick: 4, ..Default::default() }, false);
        o.last.s = s;
        o.open = true;
        o
    }
    /// Replaces the made-up desktop with another picture.
    pub fn desktop(o: &mut Overlay, f: impl FnOnce(&mut Canvas)) { let (w, h) = (o.w, o.h); f(&mut Canvas::new(o.shot.as_mut().unwrap().px_mut(), w, h)); }
    pub fn drag(o: &mut Overlay, a: (i32, i32), b: (i32, i32), n: i32) {
        o.down(a.0, a.1);
        for i in 1..=n { o.moved(a.0 + (b.0 - a.0) * i / n, a.1 + (b.1 - a.1) * i / n); o.frame(0.006); }
        o.up(b.0, b.1);
        o.frame(1.0);
    }
    pub fn tool(o: &mut Overlay, t: Tool, color: u8, thick: i32) { o.color = color; o.thick = thick; o.tool = Some(t); }
    pub fn hover(o: &mut Overlay, b: Btn) {
        o.frame(1.0);
        let r = buttons(o.last.bars.as_ref().unwrap(), o.last.s).into_iter().find(|q| q.0 == b).unwrap().1;
        o.moved(r.l + 9, r.t + 9);
        o.tip_on = true;
        o.frame(1.0);
    }
    pub fn click(o: &mut Overlay, b: Btn) -> Fx { hover(o, b); let (x, y) = o.mouse; o.down(x, y); let f = o.up(x, y); o.frame(1.0); f }
    pub fn picture(o: &Overlay) -> Image { Image { w: o.w, h: o.h, px: o.view.clone() } }
    /// Repaints everything from scratch, to compare with the incremental result.
    pub fn full_repaint(o: &mut Overlay) -> Image { o.compose(Rect::new(0, 0, o.w, o.h)); picture(o) }
    pub fn no_tool(o: &mut Overlay) { o.tool = None; }
    /// Lets things move, as they do on screen.
    pub fn smooth(o: &mut Overlay) { o.motion = true; }
    pub fn windows_are(o: &mut Overlay, r: &[Rect]) { round_windows_are(o, r, 0.0); }
    pub fn round_windows_are(o: &mut Overlay, r: &[Rect], round: f32) { o.behind = r.iter().map(|&r| Shape { r, round }).collect(); }
    /// Opens far away from every screen. How long copying, drawing and both took.
    pub fn time_opening(o: &mut Overlay) -> [f64; 3] {
        let t = now();
        o.grab(false);
        let g = now();
        o.ox += 30_000;
        o.show(&Settings::default());
        let e = now();
        settle();
        o.hide();
        [(g - t) * 1e3, (e - g) * 1e3, (e - t) * 1e3]
    }
    pub fn sel(o: &Overlay) -> Rect { o.sel }
    pub fn marks(o: &Overlay) -> usize { o.items.len() }
    pub fn thickness(o: &Overlay) -> Vec<i32> { o.items.iter().map(|i| i.thick).collect() }
}

#[cfg(test)]
mod tests {
    use super::{probe::*, *};

    #[test]
    fn partial_repaints_match_a_full_repaint() {
        for s in [1.0, 1.5] {
            let mut o = overlay(1280, 800, s);
            o.frame(1.0);
            drag(&mut o, (300, 200), (900, 600), 23);
            let check = |o: &mut Overlay, what: &str| { let a = picture(o); assert!(a.px == full_repaint(o).px, "{what} left stale pixels at scale {s}"); };
            check(&mut o, "selecting");
            for (i, t) in TOOLS[..5].iter().enumerate() { tool(&mut o, *t, i as u8, [2, 4, 6, 10, 4][i]); drag(&mut o, (340 + i as i32 * 30, 240), (800, 300 + i as i32 * 60), 9); check(&mut o, "drawing"); }
            // Thicker, thinner, on finished marks and while one is being drawn.
            o.moved(800, 420); for _ in 0..9 { o.wheel(120); o.frame(0.01); } check(&mut o, "scrolling thicker");
            for _ in 0..12 { o.wheel(-120); o.frame(0.01); } check(&mut o, "scrolling thinner");
            tool(&mut o, Tool::Arrow, 1, 4);
            o.down(350, 560); for i in 0..20 { o.moved(350 + i * 20, 560 - i * 9); o.wheel(if i < 14 { 120 } else { -120 }); o.frame(0.01); } o.up(730, 389); o.frame(1.0);
            check(&mut o, "scrolling an arrow while drawing it");
            o.timer(6); o.frame(0.01); check(&mut o, "hiding the gauge");
            for (t, z) in [(Tool::Pen, 1), (Tool::Box, 20), (Tool::Marker, 9), (Tool::Text, 7)] {
                tool(&mut o, t, 3, z);
                for i in 0..6 { o.moved(500 + i * 23, 300 + i * 17); o.frame(0.01); assert_eq!(o.cursor(), 0); }
                check(&mut o, "hovering with a brush");
                o.wheel(120); o.frame(0.01); check(&mut o, "scrolling the brush"); o.timer(6);
            }
            tool(&mut o, Tool::Text, 5, 6);
            drag(&mut o, (400, 480), (400, 480), 1);
            for c in "Look here\rtwice".chars() { o.char(c as u32); o.frame(0.01); }
            check(&mut o, "typing");
            hover(&mut o, Btn::Save); check(&mut o, "tooltip");
            click(&mut o, Btn::Color); check(&mut o, "palette");
            hover(&mut o, Btn::Undo); { let p = palette(&o.last.pal.unwrap(), s)[7].1; drag(&mut o, (p.l + 20, p.t + 9), (p.r - 50, p.t + 9), 7); } check(&mut o, "thickness slider");
            o.key(0x5A, true, false); o.key(0x5A, true, false); o.frame(0.01); check(&mut o, "undo");
            o.tool = None; o.pal = false;
            drag(&mut o, (600, 420), (420, 330), 17); check(&mut o, "moving");
            let r = sel(&o);
            drag(&mut o, (r.r, r.b), (r.l - 90, r.t - 60), 31); check(&mut o, "resizing through itself");
        }
    }
    #[test]
    fn selection_is_exact_in_every_direction() {
        for (a, b) in [((100, 100), (398, 379)), ((398, 379), (100, 100)), ((100, 379), (398, 100))] {
            let mut o = overlay(800, 600, 1.0);
            drag(&mut o, a, b, 5);
            assert_eq!(sel(&o), Rect::new(100, 100, 399, 380));
        }
    }
    #[test]
    fn a_click_does_not_select() {
        let mut o = overlay(800, 600, 1.0);
        drag(&mut o, (100, 100), (101, 101), 2);
        assert!(!o.has_sel());
    }
    #[test]
    fn toolbars_stay_on_screen_and_apart() {
        for s in [1.0, 1.25, 1.5, 2.0] {
            let m = Rect::new(-2560, 0, 0, 1440);
            for x in (0..2560).step_by(160) { for y in (0..1440).step_by(120) { for (w, h) in [(1, 1), (60, 60), (298, 279), (1400, 900), (2560, 1440)] {
                let sel = Rect::wh(m.l + x, m.t + y, w, h).and(&m);
                let b = place_bars(sel, m, s);
                assert!(m.covers(&b.v) && m.covers(&b.h), "off screen: {sel:?} {b:?} at {s}");
                assert!(b.v.and(&b.h).empty(), "overlap: {sel:?} {b:?} at {s}");
            } } }
        }
    }
    #[test]
    fn the_copy_has_marks_but_no_interface() {
        let mut o = overlay(800, 600, 1.0);
        drag(&mut o, (100, 100), (400, 300), 4);
        let plain = o.crop();
        let src: Vec<u32> = (100..301).flat_map(|y| o.shot.as_ref().unwrap().px()[y * 800 + 100..y * 800 + 401].to_vec()).collect();
        assert!(plain.px.iter().zip(&src).all(|(a, b)| a & 0xFFFFFF == b & 0xFFFFFF));
        tool(&mut o, Tool::Line, 0, 10);
        drag(&mut o, (150, 200), (350, 200), 4);
        let marked = o.crop();
        assert_eq!((marked.w, marked.h), (301, 201));
        assert_eq!(marked.px[100 * 301 + 150] & 0xFFFFFF, COLORS[0]);
    }
    #[test]
    fn undo_and_redo() {
        let mut o = overlay(800, 600, 1.0);
        drag(&mut o, (100, 100), (600, 400), 4);
        tool(&mut o, Tool::Pen, 0, 4);
        drag(&mut o, (150, 150), (300, 300), 9);
        drag(&mut o, (200, 150), (350, 300), 9);
        o.key(0x5A, true, false);
        assert_eq!(marks(&o), 1);
        o.key(0x59, true, false);
        assert_eq!(marks(&o), 2);
        assert_eq!(click(&mut o, Btn::Copy), Fx::Copy);
    }
    #[test]
    fn scrolling_changes_the_right_mark() {
        let mut o = overlay(1000, 800, 1.0);
        drag(&mut o, (100, 100), (900, 700), 4);
        // While drawing: the rectangle changes under the hand.
        tool(&mut o, Tool::Box, 0, 4);
        o.down(200, 200); o.moved(400, 300); o.wheel(120); o.wheel(120); o.up(400, 300);
        assert_eq!(thickness(&o), [6]);
        // Just after: the pointer is still on it.
        o.wheel(120);
        assert_eq!(thickness(&o), [7]);
        // An arrow's head grows with its line.
        tool(&mut o, Tool::Arrow, 0, 4);
        drag(&mut o, (500, 600), (800, 400), 5);
        let head = |o: &Overlay| { let q = o.items[1].segs[1]; (q[2] - q[0]).hypot(q[3] - q[1]) };
        let before = head(&o);
        for _ in 0..4 { o.wheel(120); }
        assert_eq!(thickness(&o), [7, 8]);
        assert!(head(&o) > before + 10.0);
        // Away from any mark: only the next one changes.
        o.moved(700, 200); o.wheel(-120);
        assert_eq!((thickness(&o), o.thick), (vec![7, 8], 7));
        // Touchpads send small steps, and the limits hold.
        for _ in 0..3 { o.wheel(30); }
        assert_eq!(o.thick, 7);
        o.wheel(30);
        assert_eq!(o.thick, 8);
        for _ in 0..99 { o.wheel(120); } assert_eq!(o.thick, THICKEST);
        for _ in 0..99 { o.wheel(-120); } assert_eq!(o.thick, 1);
    }
    #[test]
    fn the_brush_is_as_wide_as_the_mark() {
        let mut o = overlay(1000, 800, 1.5);
        drag(&mut o, (100, 100), (900, 700), 4);
        for (t, z, want) in [(Tool::Pen, 4, 6.0), (Tool::Box, 12, 18.0), (Tool::Marker, 4, 24.0)] {
            tool(&mut o, t, 0, z);
            o.moved(500, 400); o.frame(0.01);
            assert_eq!(o.last.brush.as_ref().unwrap().d, want);
        }
        o.wheel(120); o.frame(0.01);
        assert_eq!(o.last.brush.as_ref().unwrap().d, 30.0);
        // The pointer comes back on edges, outside, and with no tool in hand.
        for p in [(100, 400), (50, 50)] { o.moved(p.0, p.1); assert_ne!(o.cursor(), 0); }
        o.moved(500, 400); o.timer(6); o.tool = None; o.frame(0.01);
        assert!(o.last.brush.is_none() && o.cursor() != 0);
    }
    #[test]
    fn notes_can_be_moved_edited_and_undone() {
        let mut o = overlay(1000, 800, 1.0);
        drag(&mut o, (100, 100), (900, 700), 4);
        tool(&mut o, Tool::Text, 0, 6);
        let check = |o: &mut Overlay, what: &str| { o.frame(0.01); let a = picture(o); assert!(a.px == full_repaint(o).px, "{what} left stale pixels"); };
        let click = |o: &mut Overlay, x, y| { o.down(x, y); o.up(x, y); o.frame(0.01); };
        let say = |o: &mut Overlay, t: &str| for c in t.chars() { o.char(c as u32); o.frame(0.01); };
        click(&mut o, 300, 300); say(&mut o, "Move me");
        let p = o.cur.as_ref().unwrap().pts[0];
        // While typing.
        drag(&mut o, (320, 305), (420, 355), 6); check(&mut o, "dragging while typing");
        assert_eq!(o.cur.as_ref().unwrap().pts[0], (p.0 + 100.0, p.1 + 50.0));
        // Clicking away finishes it, keeps the box and starts nothing new.
        click(&mut o, 700, 600);
        assert_eq!((marks(&o), o.picked, o.cur.is_some(), o.last.boxes.len()), (1, Some(0), false, 1)); check(&mut o, "finishing");
        // Afterwards, with the text tool and with none.
        drag(&mut o, (420, 355), (520, 405), 6); check(&mut o, "dragging later");
        assert_eq!(o.items[0].pts[0], (p.0 + 200.0, p.1 + 100.0));
        o.tool = None; let r = sel(&o);
        drag(&mut o, (520, 405), (420, 355), 6);
        assert_eq!((o.items[0].pts[0], sel(&o)), ((p.0 + 100.0, p.1 + 50.0), r));
        // Undo steps back through the moves before removing the note.
        o.key(0x5A, true, false); assert_eq!(o.items[0].pts[0], (p.0 + 200.0, p.1 + 100.0)); check(&mut o, "undoing a move");
        o.key(0x5A, true, false); assert_eq!(marks(&o), 1);
        o.key(0x5A, true, false); assert_eq!(marks(&o), 0);
        o.key(0x59, true, false); assert_eq!(marks(&o), 1); check(&mut o, "redo");
        // A click opens it; Esc puts it back as it was.
        click(&mut o, 430, 355); say(&mut o, "!"); assert_eq!(o.cur.as_ref().unwrap().text, "Move me!");
        o.key(0x1B, false, false); assert_eq!(o.items[0].text, "Move me"); check(&mut o, "giving up an edit");
        click(&mut o, 430, 355); say(&mut o, "!"); click(&mut o, 700, 600); assert_eq!(o.items[0].text, "Move me!");
        // Many notches of the wheel are one step to undo. The largest size still draws and cleans up.
        o.moved(430, 355); for _ in 0..60 { o.wheel(120); } check(&mut o, "the largest note");
        assert_eq!(thickness(&o), [THICKEST]);
        o.key(0x5A, true, false); assert_eq!(thickness(&o), [6]); check(&mut o, "undoing the size");
        // It cannot be dragged out of reach.
        drag(&mut o, (430, 355), (999, 799), 5);
        assert!(!o.items[0].frame(1.0).and(&sel(&o)).empty());
        o.key(0x2E, false, false); assert_eq!(marks(&o), 0); check(&mut o, "deleting");
        o.key(0x5A, true, false); assert_eq!(marks(&o), 1);
        // The box is never part of the picture.
        let with = o.crop(); o.picked = None; assert!(with.px == o.crop().px);
        // Drawing tools go over notes instead of grabbing them.
        tool(&mut o, Tool::Arrow, 0, 4); let f = o.items[0].frame(1.0); o.moved(f.l + 20, f.t + 20);
        assert!(o.mark_at().is_none());
    }
    fn fresh(o: &mut Overlay, what: &str) { o.frame(0.01); let a = picture(o); assert!(a.px == full_repaint(o).px, "{what} left stale pixels"); }
    fn press(o: &mut Overlay, x: i32, y: i32) { o.moved(x, y); o.down(x, y); o.up(x, y); o.frame(0.01); }
    #[test]
    fn a_click_takes_the_window_on_top() {
        let mut o = overlay(1000, 800, 1.0);
        let (top, back) = (Rect::new(200, 150, 600, 500), Rect::new(100, 100, 900, 700));
        windows_are(&mut o, &[top, back]);
        for (p, want) in [((300, 300), Some(top)), ((700, 300), Some(back)), ((950, 750), None)] { o.moved(p.0, p.1); fresh(&mut o, "outlining a window"); assert_eq!(o.last.aim.map(|a| a.r), want); }
        press(&mut o, 300, 300); fresh(&mut o, "taking a window");
        assert_eq!((sel(&o), o.last.aim), (top, None));
        // Clicking beside it only lets go. The click after that takes what is there.
        press(&mut o, 700, 300);
        assert!(!o.has_sel());
        press(&mut o, 700, 300);
        assert_eq!(sel(&o), back);
        // Dragging is as it always was, also from the middle of a window.
        press(&mut o, 950, 750);
        drag(&mut o, (300, 300), (350, 340), 4);
        assert_eq!(sel(&o), Rect::new(300, 300, 351, 341));
    }
    #[test]
    fn space_moves_the_selection_being_drawn() {
        let mut o = overlay(1000, 800, 1.0);
        o.down(100, 100); o.moved(300, 250);
        o.keys = vec![0x20]; o.moved(350, 280); fresh(&mut o, "sliding");
        assert_eq!(sel(&o), Rect::new(150, 130, 351, 281));
        assert_eq!(o.cursor(), 32646);
        // Pushed past the edge and back, it is as large as before.
        o.moved(150, 100); assert_eq!(sel(&o), Rect::new(0, 0, 151, 101));
        o.moved(350, 280); assert_eq!(sel(&o), Rect::new(150, 130, 351, 281));
        // Letting go carries on from there.
        o.keys.clear(); o.moved(400, 400); o.up(400, 400); fresh(&mut o, "finishing");
        assert_eq!(sel(&o), Rect::new(150, 130, 401, 401));
    }
    #[test]
    fn a_black_box_leaves_nothing_behind() {
        for s in [1.0, 1.5] {
            let mut o = overlay(1000, 800, s);
            drag(&mut o, (50, 20), (900, 700), 4);
            let before = o.crop();
            tool(&mut o, Tool::Redact, 0, 4);
            // Any direction, and no color but black.
            drag(&mut o, (400, 200), (100, 60), 7); fresh(&mut o, "blacking out");
            o.act(Btn::Swatch(2));
            let after = o.crop();
            for y in 0..after.h { for x in 0..after.w {
                let i = (y * after.w + x) as usize;
                let inside = Rect::new(100, 60, 401, 201).has(x + 50, y + 20);
                assert_eq!(after.px[i], if inside { 0xFF00_0000 } else { before.px[i] }, "at {x}, {y}");
            } }
            // A click is not a box, and the wheel has nothing to change.
            press(&mut o, 600, 600); assert_eq!(marks(&o), 1);
            o.moved(200, 100); let z = o.thick; o.wheel(120); assert_eq!((o.thick, o.undos.len()), (z, 1));
            o.key(0x5A, true, false); assert!(o.crop().px == before.px);
        }
    }
    #[test]
    fn every_mark_can_be_moved() {
        for t in [Tool::Pen, Tool::Line, Tool::Arrow, Tool::Box, Tool::Marker, Tool::Redact] {
            let mut o = overlay(1000, 800, 1.0);
            drag(&mut o, (50, 50), (950, 750), 4);
            tool(&mut o, t, 1, 6);
            drag(&mut o, (200, 200), (400, 300), 9);
            let was = o.items[0].clone();
            // With the tool in hand a drag draws another, and Ctrl picks up the one there.
            drag(&mut o, (200, 200), (220, 420), 5); assert_eq!(marks(&o), 2); o.key(0x5A, true, false);
            o.keys = vec![0x11]; o.moved(200, 200); fresh(&mut o, "pointing at a mark"); assert_eq!((o.cursor(), o.last.boxes.len()), (32646, 1));
            drag(&mut o, (200, 200), (260, 240), 6); fresh(&mut o, "moving a mark"); o.keys.clear();
            assert_eq!((marks(&o), o.items[0].pts[0]), (1, (was.pts[0].0 + 60.0, was.pts[0].1 + 40.0)), "{t:?}");
            // Without a tool a drag does it too, and the selection stays.
            o.tool = None; let r = sel(&o);
            drag(&mut o, (260, 240), (200, 200), 6); assert_eq!((o.items[0].pts[0], sel(&o)), (was.pts[0], r));
            let i = &o.items[0];
            assert!(i.segs.iter().zip(&was.segs).flat_map(|(a, b)| a.iter().zip(b)).chain(i.span.iter().zip(&was.span)).all(|(a, b)| (a - b).abs() < 0.001), "{t:?} came back changed");
            // Nudging, then stepping back through all of it.
            o.key(0x27, false, false); o.key(0x28, true, false); fresh(&mut o, "nudging");
            assert_eq!(o.items[0].pts[0], (was.pts[0].0 + 1.0, was.pts[0].1 + 10.0));
            for (n, p) in [(1, (0.0, 0.0)), (1, (60.0, 40.0)), (1, (0.0, 0.0))] { o.key(0x5A, true, false); fresh(&mut o, "undoing"); assert_eq!((marks(&o), o.items[0].pts[0]), (n, (was.pts[0].0 + p.0, was.pts[0].1 + p.1))); }
            // A click picks it, for Delete.
            press(&mut o, 200, 200); assert_eq!((o.picked, o.cur.is_some()), (Some(0), false));
            o.key(0x2E, false, false); assert_eq!(marks(&o), 0); fresh(&mut o, "deleting");
            o.key(0x5A, true, false); assert_eq!(marks(&o), 1);
            // Undo in the middle of a drag waits, and a mark never leaves for good.
            o.down(200, 200); o.moved(300, 260); o.key(0x5A, true, false); o.moved(5, 5); o.up(5, 5);
            assert!(!o.items[0].frame(1.0).and(&sel(&o)).empty());
        }
    }
    #[test]
    fn the_magnifier_waits_for_a_slow_hand() {
        for s in [1.0, 1.5] {
            let mut o = overlay(1200, 900, s);
            let all = Rect::new(0, 0, 1200, 900);
            o.down(300, 300);
            for i in 0..6 { o.moved(400 + i * 90, 400 + i * 40); o.timer(9); assert!(!o.lens, "came up during a quick drag"); }
            for _ in 0..2 { o.moved(o.mouse.0 + 2, o.mouse.1 + 1); o.timer(9); }
            fresh(&mut o, "the magnifier");
            let l = o.last.lens.clone().unwrap();
            // It is centered on the corner, and outside of the selection.
            assert_eq!(l.at, (sel(&o).r - 1, sel(&o).b - 1));
            assert!(all.covers(&l.r) && l.r.and(&sel(&o)).empty());
            // The pixel in the middle is the one on the picture.
            let (x, y) = ((l.r.l + l.r.r) / 2, (l.r.t + l.r.b) / 2);
            assert_eq!(picture(&o).px[(y * 1200 + x) as usize] & 0xFF_FFFF, o.shot.as_ref().unwrap().px()[(l.at.1 * 1200 + l.at.0) as usize] & 0xFF_FFFF);
            // In every corner of the screen it finds room.
            for p in [(1199, 899), (0, 0), (1199, 0), (0, 899), (600, 899), (1199, 450)] { o.moved(p.0, p.1); fresh(&mut o, "magnifying at an edge"); assert!(all.covers(&o.last.lens.as_ref().unwrap().r), "off screen at {p:?}"); }
            o.moved(700, 600); o.timer(9); assert!(!o.lens, "stayed during a quick move");
            o.timer(9); o.timer(9); o.up(700, 600); fresh(&mut o, "letting go"); assert!(o.last.lens.is_none());
            // On one edge it follows that edge, wherever it was taken hold of.
            let r = sel(&o); o.down(r.r + 3, 450); o.moved(r.r + 13, 455); o.timer(9); o.timer(9); fresh(&mut o, "one edge");
            let l = o.last.lens.clone().unwrap(); assert_eq!((l.at, l.sel.r), ((r.r + 9, 455), r.r + 10));
            o.up(r.r + 13, 455);
            // Resizing from the keyboard brings it up for a moment, clear of the toolbars.
            o.key(0x27, false, true); fresh(&mut o, "resizing by key");
            let (l, b) = (o.last.lens.clone().unwrap(), o.last.bars.unwrap());
            assert!(l.r.and(&b.v).empty() && l.r.and(&b.h).empty());
            o.timer(9); fresh(&mut o, "leaving"); assert!(o.last.lens.is_none());
            // It is never part of the picture.
            assert_eq!(o.crop().px.len() as i32, sel(&o).w() * sel(&o).h());
        }
    }
    /// A long run of random dragging, resizing, drawing and scrolling, comparing every step with a
    /// full repaint.
    #[test] fn random_use_leaves_no_stale_pixels_1() { random_use(1, 1.0); }
    #[test] fn random_use_leaves_no_stale_pixels_2() { random_use(2, 1.5); }
    #[test] fn random_use_leaves_no_stale_pixels_3() { random_use(3, 1.0); }
    #[test] fn random_use_leaves_no_stale_pixels_4() { random_use(4, 1.25); }
    fn random_use(seed: u64, s: f32) {
        {
            let mut n = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut any = |k: i32| { n ^= n << 13; n ^= n >> 7; n ^= n << 17; (n % k as u64) as i32 };
            let mut o = overlay(640, 420, s);
            for step in 0..320 {
                let r = sel(&o);
                match any(24) {
                    0 | 1 if !r.empty() && !o.typing() => { o.tool = Some(Tool::Text); let (x, y) = (r.l + any(r.w()), r.t + any(r.h())); o.down(x, y); o.up(x, y); }
                    2 | 3 => for _ in 0..any(5) { o.char([0x41, 0x67, 8, 13, 0x20, 0xD83D, 0xDE00, 0x107][any(8) as usize]); },
                    4 => { o.key(0x59, true, false); }
                    5 => { o.key(0x2E, false, false); }
                    6 => { o.act(Btn::Swatch(any(7) as u8)); }
                    7 => o.let_go(),
                    8 => { o.key(0x41, true, false); }
                    9 => { o.act(Btn::Color); }
                    _ => {}
                }
                if any(20) == 0 { round_windows_are(&mut o, &[Rect::new(40, 30, 300, 260), Rect::new(0, 0, 640, 380), Rect::new(-3, 300, 500, 440)], [0.0, 3.0, 7.0, 11.0][any(4) as usize]); }
                o.keys = [vec![], vec![], vec![0x11], vec![0x20]][any(4) as usize].clone();
                if any(5) == 0 { o.moved(o.mouse.0, o.mouse.1); o.timer(9); o.timer(9); }
                match any(9) {
                    0 | 1 if any(3) == 0 => { o.key(0x1B, false, false); }
                    0..=2 => { let (x, y) = (any(640), any(420)); o.down(x, y); }
                    3 if !r.empty() => { let (x, y) = ([r.l, r.r - 1, (r.l + r.r) / 2][any(3) as usize], [r.t, r.b - 1, (r.t + r.b) / 2][any(3) as usize]); o.down(x, y); }
                    4 if !r.empty() => { o.tool = [None, None, Some(Tool::Arrow), Some(Tool::Box), Some(Tool::Marker), Some(Tool::Redact), Some(Tool::Pen)][any(7) as usize]; }
                    5 => o.wheel(if any(2) == 0 { 120 } else { -120 }),
                    6 => { o.key(0x5A, true, false); }
                    _ => {}
                }
                for _ in 0..any(6) {
                    let (x, y) = if any(3) == 0 { (any(640), any(420)) } else { (o.mouse.0 + any(31) - 15, o.mouse.1 + any(31) - 15) };
                    o.moved(x.clamp(0, 639), y.clamp(0, 419));
                    if any(4) == 0 { o.key([0x25, 0x26, 0x27, 0x28][any(4) as usize], any(2) == 0, any(2) == 0); }
                    if any(3) == 0 { o.timer(9); }
                    o.frame(0.03);
                    let a = picture(&o);
                    assert!(a.px == full_repaint(&mut o).px, "seed {seed} step {step}: stale pixels, {:?}", o.mode);
                }
                if any(3) > 0 { let (x, y) = o.mouse; o.up(x, y); }
                // Now and then: undoing everything and doing it again brings back the same picture.
                if step % 16 == 15 && !r.empty() {
                    o.let_go();
                    o.commit();
                    let (want, n) = (o.crop().px, o.undos.len());
                    while !o.undos.is_empty() { o.undo(); }
                    assert!(o.items.is_empty(), "seed {seed} step {step}: {} marks left after undoing all", o.items.len());
                    for _ in 0..n { o.redo(); }
                    assert!(o.crop().px == want, "seed {seed} step {step}: undo and redo changed the picture");
                }
            }
        }
    }
    #[test]
    fn a_round_window_is_cut_along_its_corners() {
        let mut o = overlay(1000, 800, 1.0);
        let win = Rect::new(200, 150, 600, 500);
        round_windows_are(&mut o, &[win, Rect::new(-3, 100, 900, 700)], 7.0);
        o.moved(300, 300); fresh(&mut o, "a round outline");
        press(&mut o, 300, 300); fresh(&mut o, "taking a round window");
        let i = o.crop();
        assert_eq!((i.w, i.h, i.cut()), (400, 350, true));
        let a = |x: i32, y: i32| i.px[(y * i.w + x) as usize] >> 24;
        // The same at all four, clear at the tip, whole from the curve's end on.
        for (x, y) in [(0, 0), (399, 0), (0, 349), (399, 349)] {
            let at = |dx: i32, dy: i32| a(if x == 0 { dx } else { x - dx }, if y == 0 { dy } else { y - dy });
            assert_eq!((0..8).map(|d| at(d, 0)).collect::<Vec<_>>(), (0..8).map(|d| at(0, d)).collect::<Vec<_>>());
            assert_eq!((at(0, 0), at(1, 0), at(7, 0), at(2, 2)), (0, 0, 255, 255));
            assert!((1..255).contains(&at(4, 0)));
        }
        let cut = i.px.iter().filter(|p| *p >> 24 != 255).count();
        assert!((40..80).contains(&cut), "{cut} pixels cut");
        assert!(!i.on(WHITE).cut());
        // On screen the tip is as dark as everything around it.
        assert_eq!(picture(&o).px[(150 * 1000 + 200) as usize] == picture(&o).px[(300 * 1000 + 400) as usize], false);
        // One step larger it is a plain rectangle, and back it is the window again.
        o.key(0x27, false, true); fresh(&mut o, "growing a round window"); assert!(!o.crop().cut());
        o.key(0x25, false, true); fresh(&mut o, "back to a round window"); assert!(o.crop().cut());
        o.key(0x27, false, false); fresh(&mut o, "moving a round window"); assert!(!o.crop().cut());
        // Of a window that reaches off the screen, only the corners that show are cut.
        o.key(0x1B, false, false); o.down(850, 650); o.up(850, 650); if !o.has_sel() { press(&mut o, 850, 650); }
        let i = o.crop();
        assert_eq!((i.w, i.px[0] >> 24 == 255, i.px[899] >> 24), (900, false, 0));
        // Dragged areas and square windows are never cut.
        let mut o = overlay(1000, 800, 1.0);
        drag(&mut o, (200, 150), (599, 499), 4); assert!(!o.crop().cut());
        windows_are(&mut o, &[win]); press(&mut o, 900, 700); press(&mut o, 300, 300); assert_eq!(sel(&o), win); assert!(!o.crop().cut());
    }
    #[test]
    fn nothing_from_behind_shows_on_the_curve() {
        // A white window on red, with a curve that mixes both.
        let (w, a) = (40, Shape { r: Rect::new(0, 0, 40, 30), round: 7.0 });
        let mut px: Vec<u32> = (0..w * 30).map(|i| 0xFF00_0000 | blend(0xFF0000, 0xFFFFFF, a.cover(i % w, i / w))).collect();
        a.cut(&mut px, w, 30);
        assert!(px.iter().all(|p| p >> 24 == 0 && *p == 0 || p & 0xFFFFFF == 0xFFFFFF));
    }
    #[test]
    fn a_lost_release_ends_the_drag() {
        let mut o = overlay(640, 420, 1.0);
        o.down(100, 100); o.moved(300, 250);
        // Another window took the pointer; it comes back with no button held.
        o.let_go(); o.moved(500, 400);
        assert_eq!((o.mode, sel(&o)), (Mode::Idle, Rect::new(100, 100, 301, 251)));
        o.let_go();
        assert_eq!(o.mode, Mode::Idle);
    }
    #[test]
    fn emoji_arrive_in_two_halves() {
        let mut o = overlay(640, 420, 1.0);
        o.down(50, 50); o.moved(500, 350); o.up(500, 350);
        o.act(Btn::Tool(Tool::Text)); o.down(100, 100); o.up(100, 100);
        for c in [0x41, 0xD83D, 0xDE00, 0x107, 0xDE00, 0xD83D, 0x42] { o.char(c); }
        assert_eq!(o.cur.as_ref().unwrap().text, "A\u{1F600}\u{107}B");
        o.char(8); o.char(8); o.char(8);
        assert_eq!(o.cur.as_ref().unwrap().text, "A");
        // While typing, Ctrl+A leaves the selection alone.
        let r = sel(&o); o.key(0x41, true, false); assert_eq!(sel(&o), r);
    }
    #[test]
    fn a_change_after_deleting_is_its_own_step() {
        let mut o = overlay(640, 420, 1.0);
        o.down(50, 50); o.moved(600, 400); o.up(600, 400);
        for y in [100, 200] { o.tool = Some(Tool::Line); o.down(100, y); o.moved(300, y); o.up(300, y); }
        o.tool = None;
        o.moved(200, 100); o.wheel(120); o.picked = Some(0);
        o.key(0x2E, false, false);
        let before = o.items[0].thick;
        o.moved(200, 200); o.wheel(120);
        assert_ne!(o.items[0].thick, before);
        o.undo();
        assert_eq!(o.items[0].thick, before);
        o.undo();
        assert_eq!(o.items.len(), 2);
    }
    #[test]
    fn tiles_merge_and_clear() {
        let mut t = Tiles::new(1000, 500);
        t.rect(&Rect::new(10, 10, 700, 300));
        t.rect(&Rect::new(-50, -50, -1, -1));
        t.rect(&Rect::new(990, 490, 5000, 5000));
        let r = t.take();
        assert_eq!(r, vec![Rect::new(0, 0, 704, 320), Rect::new(960, 480, 1000, 500)]);
        assert!(t.take().is_empty());
    }
}
