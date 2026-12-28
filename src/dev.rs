//! Developer tools: `--scenes <dir>` renders test pictures, `--bench` prints timings.
use crate::{gfx::*, options::*, output, overlay::{probe::*, *}, settings::Settings};
use std::{path::Path, time::Instant};

pub fn run() -> bool {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) { Some("--scenes") => scenes(Path::new(&a[2])), Some("--bench") => bench(), Some("--clip") => clip(), Some("--big") => bench_big(), _ => return false }
    true
}
fn scenes(dir: &Path) {
    let save = |n: &str, i: &Image| output::save(&dir.join(n).to_string_lossy(), i).unwrap();
    let mut o = overlay(1280, 800, 1.0);
    o.frame(1.0);
    save("1-start.png", &picture(&o));
    drag(&mut o, (420, 180), (718, 459), 6);
    save("2-selected.png", &picture(&o));
    let mut o = overlay(1280, 800, 1.0);
    drag(&mut o, (260, 150), (900, 600), 6);
    tool(&mut o, Tool::Arrow, 0, 6); drag(&mut o, (700, 480), (520, 330), 6);
    tool(&mut o, Tool::Box, 3, 4); drag(&mut o, (300, 190), (520, 300), 6);
    tool(&mut o, Tool::Marker, 2, 6); drag(&mut o, (560, 236), (800, 240), 6);
    tool(&mut o, Tool::Pen, 5, 4); o.down(320, 460); for i in 0..60 { let t = i as f32 / 60.0; o.moved(320 + (t * 160.0) as i32, 460 + ((t * 19.0).sin() * 30.0) as i32); } o.up(480, 460);
    tool(&mut o, Tool::Text, 0, 6); drag(&mut o, (610, 540), (610, 540), 1); for c in "Fix this part".chars() { o.char(c as u32); }
    hover(&mut o, Btn::Tool(Tool::Arrow));
    save("3-marked.png", &picture(&o));
    click(&mut o, Btn::Color);
    save("4-palette.png", &picture(&o));
    let mut o = overlay(960, 560, 1.0);
    drag(&mut o, (110, 90), (780, 470), 6);
    tool(&mut o, Tool::Box, 3, 4); drag(&mut o, (150, 130), (330, 230), 6);
    tool(&mut o, Tool::Arrow, 0, 4); o.down(640, 400); o.moved(360, 250);
    for _ in 0..6 { o.wheel(120); }
    o.frame(1.0);
    save("scroll.png", &picture(&o));
    o.up(360, 250); o.frame(1.0);
    for (n, t, c, z, scroll) in [("brush-small", Tool::Pen, 0, 4, 0), ("brush-big", Tool::Arrow, 0, 20, 1), ("brush-marker", Tool::Marker, 2, 8, 0), ("brush-text", Tool::Text, 0, 6, 1)] {
        tool(&mut o, t, c, z); o.moved(560, 230); for _ in 0..scroll { o.wheel(120); } o.frame(1.0);
        let i = picture(&o);
        let px = (150..310).flat_map(|y| i.px[y * 960 + 430..y * 960 + 690].to_vec()).collect();
        save(&format!("{n}.png"), &Image { w: 260, h: 160, px });
        o.timer(6);
    }
    tool(&mut o, Tool::Arrow, 0, 10);
    let mut n = overlay(960, 560, 1.0);
    drag(&mut n, (110, 90), (780, 470), 6);
    tool(&mut n, Tool::Text, 0, 6); drag(&mut n, (200, 370), (200, 370), 1); for c in "Drag me around".chars() { n.char(c as u32); }
    n.frame(1.0); save("note-typing.png", &picture(&n));
    drag(&mut n, (600, 200), (600, 200), 1); drag(&mut n, (240, 370), (260, 200), 5); for _ in 0..12 { n.wheel(120); } n.frame(1.0);
    save("note-moved.png", &picture(&n));
    o.timer(6); click(&mut o, Btn::Color);
    save("preview.png", &picture(&o));
    let mut o = overlay(1280, 800, 1.5);
    drag(&mut o, (300, 60), (1270, 790), 6);
    hover(&mut o, Btn::Copy);
    save("5-tight-150.png", &picture(&o));
    for (n, s, taken, listen) in [("6-options.png", 1.0, false, false), ("7-options-taken-150.png", 1.5, true, false), ("8-options-listening.png", 1.0, false, true)] {
        let mut set = Settings { folder: "C:\\Users\\someone\\Pictures\\Stix".into(), ..Default::default() };
        let mut p = Options::new(0, s, &set, taken, true);
        p.listening = listen;
        if taken { p.key(0x09, &mut set); p.news = crate::update::News::New("0.5.0".into()); }
        p.dirty = true;
        p.frame(1.0, &set);
        let d = p.dib.as_ref().unwrap();
        save(n, &Image { w: d.w, h: d.h, px: d.px().to_vec() });
    }
}
fn bench() {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let show = |n: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); println!("{n:<34} median {:6.2} ms   p99 {:6.2} ms   worst {:6.2} ms", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]); };
    let mut o = Overlay::new(0);
    show("copy the first screen", (0..30).map(|_| { let t = Instant::now(); o.grab(false); ms(t) }).collect());
    drop(o);
    show("draw both screens once", { let mut o = overlay(5120, 1440, 1.0); (0..30).map(|_| { let t = Instant::now(); o.compose(crate::raster::Rect::new(0, 0, 5120, 1440)); ms(t) }).collect() });
    let path = |i: i32| (300 + i * 4 % 2000, 200 + i * 3 % 1100);
    let mut o = overlay(5120, 1440, 1.0);
    o.down(100, 100);
    show("frame: dragging a selection", (0..1500).map(|i| { let p = path(i); let t = Instant::now(); o.moved(p.0, p.1); o.frame(0.006); ms(t) }).collect());
    o.moved(2300, 1300); o.up(2300, 1300); o.frame(1.0);
    let img = o.crop();
    show("save: PNG of the selection", (0..5).map(|_| { let p = std::env::temp_dir().join("stix-bench.png"); let t = Instant::now(); output::save(&p.to_string_lossy(), &img).unwrap(); let r = ms(t); std::fs::remove_file(p).unwrap(); r }).collect());
    show("crop the selection", (0..20).map(|_| { let t = Instant::now(); std::hint::black_box(o.crop()); ms(t) }).collect());
    show("frame: moving a selection", { o.down(1000, 700); (0..1000).map(|i| { let t = Instant::now(); o.moved(1000 + i % 200, 700 + i % 90); o.frame(0.006); ms(t) }).collect() });
    o.up(1000, 700); o.frame(1.0);
    tool(&mut o, Tool::Arrow, 0, 10); o.down(200, 200);
    show("frame: drawing a long arrow", (0..1000).map(|i| { let t = Instant::now(); o.moved(400 + i, 300 + i % 900); o.frame(0.006); ms(t) }).collect());
    o.up(1500, 900); tool(&mut o, Tool::Pen, 5, 6); o.down(600, 600);
    show("frame: drawing a 3000-point stroke", (0..3000).map(|i| { let a = i as f32 * 0.03; let t = Instant::now(); o.moved(1000 + (a.cos() * (100.0 + a * 4.0)) as i32, 700 + (a.sin() * (100.0 + a * 4.0)) as i32); o.frame(0.006); ms(t) }).collect());
}
/// The heaviest things the wheel can ask for: the thickest line and the largest note.
fn bench_big() {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let show = |n: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); println!("{n:<34} median {:6.2} ms   p99 {:6.2} ms   worst {:6.2} ms", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]); };
    let mut o = overlay(5120, 1440, 1.0);
    drag(&mut o, (100, 100), (2500, 1300), 4);
    tool(&mut o, Tool::Arrow, 0, THICKEST); o.down(200, 200);
    show("frame: thickest arrow", (0..300).map(|i| { let t = Instant::now(); o.moved(900 + i * 4, 500 + i * 2); o.frame(0.006); ms(t) }).collect());
    o.up(2100, 1100); o.key(0x5A, true, false);
    tool(&mut o, Tool::Text, 0, THICKEST); drag(&mut o, (300, 500), (300, 500), 1);
    show("frame: typing the largest text", "Large words".chars().map(|c| { let t = Instant::now(); o.char(c as u32); o.frame(0.006); ms(t) }).collect());
    o.down(400, 500);
    show("frame: dragging the largest text", (0..300).map(|i| { let t = Instant::now(); o.moved(410 + i, 505 + i); o.frame(0.006); ms(t) }).collect());
}
/// Checks copying inside a private window station, which has its own clipboard, so the real
/// clipboard is never touched.
fn clip() {
    use crate::win::*;
    unsafe {
        let ws = CreateWindowStationW(std::ptr::null(), 0, 0x37F, std::ptr::null_mut());
        assert!(ws != 0 && SetProcessWindowStation(ws) != 0, "no private window station, nothing was copied");
        let d = CreateDesktopW(w("StixTest").as_ptr(), std::ptr::null(), std::ptr::null_mut(), 0, 0x1FF, std::ptr::null_mut());
        assert!(d != 0 && SetThreadDesktop(d) != 0, "no private desktop, nothing was copied");
        let h = CreateWindowExW(0, w("STATIC").as_ptr(), w("t").as_ptr(), 0, 0, 0, 1, 1, 0, 0, inst(), std::ptr::null_mut());
        assert!(h != 0);
        let img = Image { w: 3, h: 2, px: (1..7).map(|v| 0xFF000000 | v).collect() };
        assert!(output::copy(h, &img), "copy failed");
        assert!(OpenClipboard(h) != 0);
        let p = GlobalLock(GetClipboardData(8)) as *const u8;
        let bi = &*(p as *const BITMAPINFOHEADER);
        let px = std::slice::from_raw_parts(p.add(40) as *const u32, 6);
        assert_eq!((bi.w, bi.h, bi.bpp), (3, 2, 32));
        assert_eq!(px.iter().map(|v| v & 0xFF).collect::<Vec<_>>(), [4, 5, 6, 1, 2, 3]);
        CloseClipboard();
        println!("clipboard: size, order and colors are right");
    }
}
