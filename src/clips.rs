//! The readme's moving pictures: Stix used by a script on a made-up desktop, and written as GIFs.
//! Only in the `dev` build.
use crate::{gfx::*, overlay::{probe::*, *}, raster::*};
use std::{collections::HashMap, path::Path};

const W: i32 = 720;
const H: i32 = 450;
const INK: u32 = 0x23303A;
const PALE: u32 = 0x8A97A0;

fn put(c: &mut Canvas, t: &str, face: Face, px: i32, x: i32, y: i32, col: u32) { c.mask(&text(t, face, px), x, y, col, 1.0); }
fn window(c: &mut Canvas, r: Rect, title: &str, bar: u32) {
    c.shadow(r.l as f32, r.t as f32 + 4.0, r.w() as f32, r.h() as f32, 2.0, 18.0, 0.35);
    c.fill(r, 0xFFFFFF, 1.0);
    c.fill(Rect::new(r.l, r.t, r.r, r.t + 32), bar, 1.0);
    put(c, title, Face::Bold, 15, r.l + 14, r.t + 7, WHITE);
    let (x, y) = (r.r as f32 - 18.0, r.t as f32 + 16.0);
    for q in [[x - 4.0, y - 4.0, x + 4.0, y + 4.0], [x - 4.0, y + 4.0, x + 4.0, y - 4.0], [x - 34.0, y + 3.0, x - 26.0, y + 3.0]] { c.stick(q[0], q[1], q[2], q[3], 1.6, WHITE, 1.0); }
}
fn order(c: &mut Canvas, r: Rect) {
    window(c, r, "Your order", 0x2B6CB0);
    for (i, (a, b)) in [("Name", "Sam Rivers"), ("Address", "14 Elm Street"), ("Card", "4929 1180 3375 0042"), ("Total", "$38.50")].iter().enumerate() {
        let y = r.t + 52 + i as i32 * 46;
        put(c, a, Face::Ui, 16, r.l + 22, y, PALE);
        put(c, b, Face::Bold, 18, r.l + 112, y - 1, INK);
        c.fill(Rect::new(r.l + 22, y + 32, r.r - 22, y + 33), 0xE3E8EC, 1.0);
    }
}
fn chart(c: &mut Canvas, r: Rect) {
    window(c, r, "Visitors this week", 0x2F855A);
    for (i, v) in [52, 88, 70, 120, 96, 150, 132].into_iter().enumerate() {
        let x = r.l + 28 + i as i32 * 42;
        c.fill(Rect::new(x, r.b - 34 - v, x + 26, r.b - 34), if i == 5 { 0xDD6B20 } else { 0x68B395 }, 1.0);
        put(c, ["M", "T", "W", "T", "F", "S", "S"][i], Face::Ui, 14, x + 8, r.b - 28, PALE);
    }
}

/// A made-up desktop, a script's hand on the mouse, and every frame so far.
struct Film { o: Overlay, at: (i32, i32), pressed: bool, key: Option<(&'static str, bool)>, shots: Vec<Vec<u32>>, n: u32 }
/// One frame lasts this long, in hundredths of a second.
const BEAT: u16 = 4;
impl Film {
    fn new(at: (i32, i32), draw: impl FnOnce(&mut Canvas)) -> Film {
        let mut o = overlay(W, H, 1.0);
        smooth(&mut o);
        desktop(&mut o, |c| { c.fill(Rect::new(0, 0, W, H), 0x3E7C86, 1.0); draw(c); });
        o.moved(at.0, at.1);
        Film { o, at, pressed: false, key: None, shots: vec![], n: 0 }
    }
    fn shoot(&mut self) {
        // The pointer's speed is looked at every 80 ms, like in the app.
        self.n += 1;
        if self.n % 2 == 0 && self.pressed { self.o.timer(9); }
        self.o.frame(BEAT as f32 / 100.0);
        let mut i = picture(&self.o);
        let c = &mut Canvas::new(&mut i.px, W, H);
        if let Some((name, on)) = self.key {
            let m = text(name, Face::Bold, 22);
            let (w, y) = ((width(name, Face::Bold, 22) + 44).max(52), if on { 2 } else { 0 });
            let r = Rect::wh(24, H - 70 + y, w, 46);
            if !on { c.rrect(r.l as f32, r.t as f32 + 4.0, w as f32, 46.0, 9.0, DEEP, 1.0); }
            c.rrect(r.l as f32, r.t as f32, w as f32, 46.0, 9.0, if on { PURPLE } else { LILAC }, 1.0);
            c.mask(&m, r.l + (w - width(name, Face::Bold, 22)) / 2, r.t + (46 - m.h) / 2, if on { WHITE } else { PLUM }, 1.0);
        }
        hand(c, self.o.cursor(), self.at, self.pressed);
        self.shots.push(i.px);
    }
    fn wait(&mut self, n: i32) { for _ in 0..n { self.shoot(); } }
    /// Moves the hand there in `n` frames, starting and stopping gently.
    fn go(&mut self, x: i32, y: i32, n: i32) {
        let a = self.at;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let t = t * t * (3.0 - 2.0 * t);
            self.at = (a.0 + ((x - a.0) as f32 * t).round() as i32, a.1 + ((y - a.1) as f32 * t).round() as i32);
            self.o.moved(self.at.0, self.at.1);
            self.shoot();
        }
    }
    fn down(&mut self) { self.pressed = true; self.o.down(self.at.0, self.at.1); self.shoot(); }
    fn up(&mut self) { self.pressed = false; self.o.up(self.at.0, self.at.1); self.shoot(); }
    fn drag(&mut self, x: i32, y: i32, n: i32) { self.down(); self.go(x, y, n); self.up(); }
    /// Without filming, for what a clip starts out with.
    fn quick(&mut self, a: (i32, i32), b: (i32, i32)) { drag(&mut self.o, a, b, 6); self.o.moved(self.at.0, self.at.1); self.o.frame(1.0); }
}
/// The pointer, since the real one is Windows' to draw.
fn hand(c: &mut Canvas, id: usize, (x, y): (i32, i32), pressed: bool) {
    let (x, y) = (x as f32, y as f32);
    if pressed { c.ring(x - 17.0, y - 17.0, 35.0, 35.0, 17.5, 2.5, WHITE, 0.9); }
    let lines: &[[f32; 4]] = match id {
        0 => return,
        32512 | 32649 => return arrow(c, x, y),
        32515 => &[[-11.0, 0.0, 11.0, 0.0], [0.0, -11.0, 0.0, 11.0]],
        _ => &[[-11.0, 0.0, 11.0, 0.0], [0.0, -11.0, 0.0, 11.0], [-11.0, 0.0, -7.5, -3.5], [-11.0, 0.0, -7.5, 3.5], [11.0, 0.0, 7.5, -3.5], [11.0, 0.0, 7.5, 3.5], [0.0, -11.0, -3.5, -7.5], [0.0, -11.0, 3.5, -7.5], [0.0, 11.0, -3.5, 7.5], [0.0, 11.0, 3.5, 7.5]],
    };
    let at: Vec<[f32; 4]> = lines.iter().map(|q| [q[0] + x + 0.5, q[1] + y + 0.5, q[2] + x + 0.5, q[3] + y + 0.5]).collect();
    for (w, col) in [(4.6, PLUM), (2.0, WHITE)] { c.strokes(&at, w, col, 1.0, &mut vec![]); }
}
fn arrow(c: &mut Canvas, x: f32, y: f32) {
    let p: Vec<(f32, f32)> = [(0.0, 0.0), (0.0, 17.0), (4.0, 13.2), (6.8, 19.6), (9.6, 18.4), (6.9, 12.2), (12.2, 12.0)].iter().map(|p| (x + p.0 * 1.2, y + p.1 * 1.2)).collect();
    let edge: Vec<[f32; 4]> = (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); [a.0, a.1, b.0, b.1] }).collect();
    c.strokes(&edge, 3.4, PLUM, 1.0, &mut vec![]);
    let mut m = Mask { w: 20, h: 28, a: vec![0; 560] };
    for (i, a) in m.a.iter_mut().enumerate() {
        let hits = (0..16).filter(|k| {
            let (px, py) = (x.floor() + (i % 20) as f32 - 1.0 + (k % 4) as f32 / 4.0 + 0.125, y.floor() + (i / 20) as f32 - 1.0 + (k / 4) as f32 / 4.0 + 0.125);
            edge.iter().filter(|q| (q[1] > py) != (q[3] > py) && px < q[0] + (py - q[1]) / (q[3] - q[1]) * (q[2] - q[0])).count() % 2 == 1
        }).count();
        *a = (hits * 255 / 16) as u8;
    }
    c.mask(&m, x.floor() as i32 - 1, y.floor() as i32 - 1, WHITE, 1.0);
}

pub fn all(dir: &Path) {
    let save = |n: &str, f: Film| { let b = gif(&f.shots); println!("{n:<10} {:>3} frames, {:>4.1} s, {:>4} KB", f.shots.len(), f.shots.len() as f32 * BEAT as f32 / 100.0, b.len() / 1024); std::fs::write(dir.join(format!("{n}.gif")), b).unwrap(); };
    let (left, right) = (Rect::new(56, 100, 392, 344), Rect::new(306, 132, 646, 378));

    let mut f = Film::new((30, 400), |c| { order(c, left); chart(c, right); });
    windows_are(&mut f.o, &[right, left]);
    f.wait(10); f.go(180, 230, 16); f.wait(12); f.go(480, 260, 16); f.wait(12); f.down(); f.wait(2); f.up(); f.wait(34);
    save("window", f);

    let r = Rect::new(150, 60, 510, 304);
    let mut f = Film::new((330, 410), |c| order(c, r));
    f.quick((r.l, r.t), (r.r - 1, r.b - 1));
    f.key = Some(("B", false)); f.wait(12);
    f.key = Some(("B", true)); f.o.key(0x42, false, false); f.wait(6); f.key = Some(("B", false)); f.wait(4);
    f.go(256, 200, 14); f.drag(450, 228, 16); f.wait(5); f.go(256, 154, 12); f.drag(386, 182, 14); f.wait(3); f.go(420, 330, 14); f.wait(26);
    save("redact", f);

    // Leaves room for the magnifier beside the corner.
    let near = Rect::new(200, 56, 540, 292);
    let mut f = Film::new((90, 200), |c| chart(c, near));
    f.wait(8); f.go(200, 56, 16); f.wait(3); f.down(); f.go(524, 276, 16); f.wait(5); f.go(530, 282, 10); f.wait(5); f.go(535, 287, 10); f.wait(4); f.go(539, 291, 8); f.wait(18); f.up(); f.wait(6); f.go(470, 330, 12); f.wait(22);
    save("magnifier", f);

    let mut f = Film::new((250, 330), |c| chart(c, right));
    f.quick((right.l, right.t), (right.r - 1, right.b - 1));
    tool(&mut f.o, Tool::Arrow, 0, 6); f.quick((390, 188), (470, 223)); no_tool(&mut f.o);
    f.wait(10); f.go(420, 201, 16); f.wait(10); f.drag(472, 194, 18); f.wait(6); f.go(570, 412, 12); f.wait(24);
    save("move", f);

    let r = Rect::new(200, 52, 540, 292);
    let mut f = Film::new((60, 210), |c| order(c, r));
    f.key = Some(("Space", false));
    f.wait(8); f.go(120, 96, 12); f.wait(3); f.down(); f.go(360, 252, 18); f.wait(8);
    f.key = Some(("Space", true)); f.o.keys = vec![0x20]; f.wait(6); f.go(440, 208, 18); f.wait(8);
    f.key = Some(("Space", false)); f.o.keys.clear(); f.wait(5); f.go(539, 291, 16); f.wait(8); f.up(); f.wait(6); f.go(470, 330, 12); f.wait(22);
    save("space", f);
}

/// An endless GIF. Each frame holds only what changed since the one before.
fn gif(shots: &[Vec<u32>]) -> Vec<u8> {
    let mut count: HashMap<u32, f32> = HashMap::new();
    for p in shots.iter().flatten() { *count.entry(p & 0xFF_FFFF).or_default() += 1.0; }
    // Always adds the color that is seen most and matched worst. The last place means "unchanged".
    let apart = |a: u32, b: u32| (0..3).map(|i| { let d = (a >> (i * 8) & 255) as f32 - (b >> (i * 8) & 255) as f32; d * d * [1.0, 3.0, 2.0][i] }).sum::<f32>();
    let mut seen: Vec<(u32, f32, f32)> = count.iter().map(|(c, n)| (*c, n.sqrt(), f32::MAX)).collect();
    seen.sort_by_key(|c| c.0);
    let mut pal = vec![];
    while pal.len() < 255 {
        let Some(best) = seen.iter().max_by(|a, b| (a.1 * a.2).total_cmp(&(b.1 * b.2))).filter(|c| c.2 > 0.0).map(|c| c.0) else { break };
        pal.push(best);
        for c in &mut seen { c.2 = c.2.min(apart(c.0, best)); }
    }
    let near: HashMap<u32, u8> = seen.iter().map(|c| (c.0, (0..pal.len()).min_by(|a, b| apart(pal[*a], c.0).total_cmp(&apart(pal[*b], c.0))).unwrap() as u8)).collect();
    let mut out = b"GIF89a".to_vec();
    out.extend((W as u16).to_le_bytes()); out.extend((H as u16).to_le_bytes());
    out.extend([0xF7, 0, 0]);
    for i in 0..256 { let c = pal.get(i).copied().unwrap_or(0); out.extend([(c >> 16) as u8, (c >> 8) as u8, c as u8]); }
    out.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\0\0\0");
    let pics: Vec<Vec<u8>> = shots.iter().map(|s| s.iter().map(|p| near[&(p & 0xFF_FFFF)]).collect()).collect();
    let mut i = 0;
    while i < pics.len() {
        // A picture that stays is one long frame.
        let n = pics[i..].iter().take_while(|p| **p == pics[i]).count();
        let mut r = Rect::new(W, H, 0, 0);
        let same = |k: usize| i > 0 && pics[i][k] == pics[i - 1][k];
        for k in (0..pics[i].len()).filter(|k| !same(*k)) { let (x, y) = (k as i32 % W, k as i32 / W); r = Rect::new(r.l.min(x), r.t.min(y), r.r.max(x + 1), r.b.max(y + 1)); }
        out.extend([0x21, 0xF9, 4, 5]); out.extend((n as u16 * BEAT).to_le_bytes()); out.extend([255, 0, 0x2C]);
        for v in [r.l, r.t, r.w(), r.h()] { out.extend((v as u16).to_le_bytes()); }
        out.push(0);
        let px: Vec<u8> = (r.t..r.b).flat_map(|y| (r.l..r.r).map(move |x| (y * W + x) as usize)).map(|k| if same(k) { 255 } else { pics[i][k] }).collect();
        squeeze(&px, &mut out);
        i += n;
    }
    out.push(0x3B);
    out
}
/// GIF's own compression: ever longer runs seen before are written as one number.
fn squeeze(px: &[u8], out: &mut Vec<u8>) {
    let (mut bits, mut held, mut body) = (0u32, 0, vec![]);
    let mut write = |v: u16, size: u32| { bits |= (v as u32) << held; held += size; while held >= 8 { body.push(bits as u8); bits >>= 8; held -= 8; } };
    let (mut known, mut next, mut size): (HashMap<(u16, u8), u16>, u16, u32) = (HashMap::new(), 258, 9);
    write(256, size);
    let mut run = px[0] as u16;
    for &p in &px[1..] {
        if let Some(&r) = known.get(&(run, p)) { run = r; continue; }
        write(run, size);
        if next == 4096 { write(256, size); known.clear(); (next, size) = (258, 9); }
        else { known.insert((run, p), next); if next == 1 << size { size += 1; } next += 1; }
        run = p as u16;
    }
    write(run, size);
    write(257, size);
    write(0, 7);
    out.push(8);
    for b in body.chunks(255) { out.push(b.len() as u8); out.extend(b); }
    out.push(0);
}
