//! Developer tools: `--scenes <dir>` renders test pictures, `--readme <dir>` the readme's pictures,
//! `--bench` prints timings.
use crate::{gfx::*, options::*, output, overlay::{probe::*, *}, settings::Settings};
use std::{path::Path, time::Instant};

pub fn run() -> bool {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) { Some("--scenes") => scenes(Path::new(&a[2])), Some("--bench") => bench(), Some("--heavy") => heavy(), Some("--extras") => extras(), Some("--open") => opening(), Some("--hash") => hashes(), Some("--fetch") => fetch(), Some("--readme") => readme(Path::new(&a[2])), Some("--clip") => clip(), Some("--gifs") => crate::clips::all(Path::new(&a[2])), Some("--big") => bench_big(), _ => return false }
    true
}
fn scenes(dir: &Path) {
    let save = |n: &str, i: &Image| output::save(&dir.join(n).to_string_lossy(), i).unwrap();
    for s in [1.0, 1.5, 2.0] {
        let r = crate::raster::Rect::new;
        let k = |v: i32| (v as f32 * s) as i32;
        let mut o = overlay(k(960), k(560), s);
        round_windows_are(&mut o, &[r(k(130), k(120), k(760), k(470))], 8.0 * s - 1.0);
        o.moved(k(400), k(300)); o.frame(1.0); o.down(k(400), k(300)); o.up(k(400), k(300)); o.frame(1.0);
        save(&format!("n0-taken-{s}.png"), &picture(&o));
        save(&format!("n0-saved-{s}.jpg"), &o.crop());
        let mut o = overlay(k(960), k(560), s);
        round_windows_are(&mut o, &[r(k(130), k(120), k(760), k(470))], 8.0 * s - 1.0);
        o.moved(k(400), k(300)); o.frame(1.0);
        save(&format!("n1-window-{s}.png"), &picture(&o));
        o.down(k(200), k(120));
        for i in 1..9 { o.moved(k(200 + i * 52), k(120 + i * 30)); }
        o.timer(9); o.timer(9); o.timer(9); o.frame(1.0);
        save(&format!("n2-magnifier-{s}.png"), &picture(&o));
        o.up(k(616), k(360)); o.frame(1.0);
        tool(&mut o, Tool::Redact, 0, 4); drag(&mut o, (k(260), k(170)), (k(420), k(200)), 5);
        o.down(k(300), k(250)); o.moved(k(470), k(290)); o.frame(1.0);
        save(&format!("n3-redact-{s}.png"), &picture(&o));
        o.up(k(470), k(290)); o.frame(1.0);
        tool(&mut o, Tool::Arrow, 0, 5); drag(&mut o, (k(560), k(300)), (k(490), k(200)), 5);
        no_tool(&mut o); o.moved(k(500), k(214)); o.frame(1.0);
        save(&format!("n4-move-{s}.png"), &picture(&o));
        hover(&mut o, Btn::Tool(Tool::Redact));
        save(&format!("n5-tip-{s}.png"), &picture(&o));
        no_tool(&mut o); o.moved(5, 5); o.key(0x27, false, true); o.frame(1.0);
        save(&format!("n6-keys-{s}.png"), &picture(&o));
    }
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
    use crate::update::{News::{self, *}, Release};
    let r = || Release::made_up("1.2");
    for (n, s, taken, listen, news) in [("6-options.png", 1.0, false, false, News::Idle), ("7-options-taken-150.png", 1.5, true, false, New(r())), ("8-options-listening.png", 1.0, false, true, Checking),
        ("u1-new.png", 1.0, false, false, New(r())), ("u2-installing.png", 1.0, false, false, Installing(r())), ("u3-failed.png", 1.0, false, false, Stuck(r(), "Download failed. Try again.")), ("u4-pins-150.png", 1.5, false, false, Stuck(r(), "Close pinned screenshots first."))] {
        let mut set = Settings { folder: "C:\\Users\\someone\\Pictures\\Stix".into(), ..Default::default() };
        let mut p = Options::new(0, s, &set, taken, true);
        p.listening = listen;
        p.tell(news);
        if taken { p.key(0x26, &mut set); }
        p.dirty = true;
        p.frame(1.0, &set);
        let d = p.dib.as_ref().unwrap();
        save(n, &Image { w: d.w, h: d.h, px: d.px().to_vec() });
    }
    use crate::setup::{Job::*, *};
    for (n, j, s, had, end, keys) in [("s1-install", Install, 1.0, None, None, false), ("s2-installed", Install, 1.0, None, Some(Ok(())), false), ("s3-update-150", Install, 1.5, Some("0.4.2"), None, true),
        ("s4-blocked", Install, 1.0, None, Some(Err("Windows blocked writing to your Programs folder.".to_string())), false), ("s5-remove", Remove, 1.0, None, None, false), ("s6-removed", Remove, 1.0, None, Some(Ok(())), false)] {
        let mut p = Setup::new(0, s, j, had.map(String::from), [j == Install, false], true);
        if keys { p.key(0x28); }
        if let Some(r) = end { p.finish(r); }
        p.frame(1.0);
        let d = p.dib.as_ref().unwrap();
        save(&format!("{n}.png"), &Image { w: d.w, h: d.h, px: d.px().to_vec() });
    }
}
/// The readme's pictures, drawn by Stix itself at twice their shown size.
/// The app icon's shape without its colors: what differs between it on black and on white.
fn logo(n: i32) -> crate::raster::Mask {
    use crate::win::*;
    let on = |back: u32| unsafe {
        let mut d = Dib::new(n, n).unwrap();
        d.px_mut().fill(back);
        let icon = LoadImageW(inst(), 1, 1, n, n, 0);
        DrawIconEx(d.dc, 0, 0, icon, n, n, 0, 0, 3);
        DestroyIcon(icon);
        GdiFlush();
        d.px().iter().map(|p| (p & 255) as i32).collect::<Vec<_>>()
    };
    crate::raster::Mask { w: n, h: n, a: on(0).iter().zip(on(0xFF_FFFF)).map(|(b, w)| (255 - (w - b)).clamp(0, 255) as u8).collect() }
}
fn readme(dir: &Path) {
    use crate::raster::*;
    let save = |n: &str, i: &Image| output::save(&dir.join(n).to_string_lossy(), i).unwrap();
    let put = |c: &mut Canvas, t: &str, face: Face, px: i32, x: i32, mid: i32, col: u32| { let m = text(t, face, px); c.mask(&m, x, mid - m.h / 2, col, 1.0); };
    // A capture in progress, with the logo and name as the thing being captured.
    let mut o = overlay(1760, 800, 2.0);
    desktop(&mut o, |c| {
        c.px.fill(0xFF00_0000 | PURPLE);
        // Windows leaves the edges of very large letters jagged, so these are drawn larger and shrunk.
        let m = text("Stix", Face::Bold, 1200);
        let (w, h) = (m.w / 4, m.h / 4);
        let a = (0..h * w).map(|i| ((0..16).map(|k| m.a[((i / w * 4 + k / 4) * m.w + i % w * 4 + k % 4) as usize] as u32).sum::<u32>() / 16) as u8).collect();
        c.mask(&logo(220), 156, 201, WHITE, 1.0);
        c.mask(&Mask { w, h, a }, 416, 300 - h / 2, WHITE, 1.0);
        put(c, "Press Print Screen, drag an area, copy it.", Face::Ui, 54, 154, 520, WHITE);
    });
    drag(&mut o, (90, 124), (1550, 616), 6);
    tool(&mut o, Tool::Arrow, 2, 7); drag(&mut o, (1168, 306), (964, 262), 6);
    tool(&mut o, Tool::Text, 2, 7); drag(&mut o, (1080, 376), (1080, 376), 1); for ch in "open in 30 ms".chars() { o.char(ch as u32); }
    drag(&mut o, (1300, 560), (1300, 560), 1);
    tool(&mut o, Tool::Arrow, 2, 7); o.moved(20, 780); o.frame(1.0);
    save("hero.png", &picture(&o));
    // Each time is a selection as long as the wait.
    let (w, h) = (1760, 520);
    let mut px = vec![0xFF00_0000 | PLUM; (w * h) as usize];
    let c = &mut Canvas::new(&mut px, w, h);
    for (i, (name, ms)) in [("Stix", 30), ("Lightshot", 116), ("Snipping Tool", 280)].into_iter().enumerate() {
        let y = 84 + i as i32 * 148;
        put(c, name, if i == 0 { Face::Bold } else { Face::Ui }, 38, 56, y + 32, WHITE);
        let r = Rect::wh(360, y, ms * 1200 / 280, 64);
        c.rrect(r.l as f32, r.t as f32, r.w() as f32, r.h() as f32, 0.0, if i == 0 { PURPLE } else { DEEP }, 1.0);
        if i == 0 { frame(c, r, 2.0, 0.0); }
        let t = text(&format!("{ms} ms"), Face::Bold, 28);
        let tag = Rect::wh(r.r + 24, y + 8, t.w + 32, 48);
        pill(c, &tag, 2.0);
        c.mask(&t, tag.l + 16, tag.t + (48 - t.h) / 2, WHITE, 1.0);
    }
    save("speed.png", &Image { w, h, px });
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
    tool(&mut o, Tool::Text, 0, 6); drag(&mut o, (300, 900), (300, 900), 1);
    show("frame: typing a note", (0..60).map(|i| { let t = Instant::now(); o.char(97 + i % 26); o.frame(0.006); ms(t) }).collect());
    drag(&mut o, (1500, 1200), (1500, 1200), 1); o.down(320, 910);
    show("frame: dragging a note", (0..300).map(|i| { let t = Instant::now(); o.moved(330 + i, 905 - i); o.frame(0.006); ms(t) }).collect());
    o.up(629, 606);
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
        let png = RegisterClipboardFormatW(w("PNG").as_ptr());
        let round = Image { w: 3, h: 2, px: vec![0, 0x80112233, 0xFF112233, 0xFF112233, 0xFF112233, 0xFF112233] };
        assert!(output::copy_round(&round), "round copy failed");
        assert!(OpenClipboard(0) != 0);
        assert_eq!((EnumClipboardFormats(0), EnumClipboardFormats(png)), (png, 8));
        let f = std::slice::from_raw_parts(GlobalLock(GetClipboardData(png)) as *const u8, 26);
        assert_eq!((&f[1..4], f[19], f[23], f[25]), (&b"PNG"[..], 3, 2, 6));
        let px = std::slice::from_raw_parts((GlobalLock(GetClipboardData(8)) as *const u8).add(40) as *const u32, 6);
        assert_eq!((px[3] & 0xFFFFFF, px[5] & 0xFFFFFF), (0, 0x112233));
        CloseClipboard();
        println!("clipboard: a round one is a PNG first, then a picture with black corners");
        // Not by way of a helper: one started from here would use the real clipboard.
        let (n, m) = (2560usize, 1392usize);
        let mut big = Image { w: n as i32, h: m as i32, px: (0..n * m).map(|i| 0xFF000000 | (i as u32 / 7).wrapping_mul(2654435761) >> 12).collect() };
        crate::raster::Shape { r: crate::raster::Rect::new(0, 0, big.w, big.h), round: 7.0 }.cut(&mut big.px, big.w, big.h);
        let t = Instant::now();
        assert!(output::copy_round(&big));
        println!("clipboard: a round one of {n} x {m} takes {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}
/// Downloads the installer of the newest release, whatever this version is, and runs nothing.
fn fetch() {
    let t = Instant::now();
    let r = match crate::update::check() { crate::update::News::New(r) => r, n => { println!("{n:?}"); crate::update::Release::made_up(crate::update::VERSION) } };
    let f = crate::update::fetch(&r);
    println!("{r:?}: {:?} bytes in {:.0} ms", f.as_ref().map(|f| f.len()), t.elapsed().as_secs_f64() * 1e3);
    if let (Some(f), Some(to)) = (f, std::env::args().nth(2)) { std::fs::write(to, f).unwrap(); }
    println!("a release that isn't there: {:?}", crate::update::fetch(&crate::update::Release::made_up("99.9")).map(|f| f.len()));
}
/// What came with 1.3: finding windows, the magnifier, black boxes and moving marks.
fn extras() {
    use crate::raster::Rect;
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let show = |n: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); println!("{n:<34} median {:6.2} ms   p99 {:6.2} ms   worst {:6.2} ms", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]); };
    let start = || { let mut o = overlay(5120, 1440, 1.0); drag(&mut o, (100, 60), (2500, 1400), 4); o };
    show("finding every window", (0..200).map(|_| { let t = Instant::now(); std::hint::black_box(crate::win::windows(0)); ms(t) }).collect());
    let mut o = overlay(5120, 1440, 1.0);
    windows_are(&mut o, &[Rect::new(300, 200, 1700, 1200), Rect::new(0, 0, 2560, 1392)]); o.frame(1.0);
    show("frame: pointing at windows", (0..300).map(|i| { let t = Instant::now(); o.moved(if i / 5 % 2 == 0 { 250 } else { 350 } + i % 5, 600); o.frame(0.006); ms(t) }).collect());
    o.down(300, 300); o.moved(1200, 900); for _ in 0..3 { o.timer(9); } o.frame(1.0);
    show("frame: dragging, magnifier up", (0..1000).map(|i| { let t = Instant::now(); o.moved(1200 + i % 300, 900 + i % 200); o.frame(0.006); ms(t) }).collect());
    o.up(1500, 1000); o.frame(1.0);
    show("frame: resizing, magnifier up", { let r = sel(&o); o.down(r.r, 600); for _ in 0..3 { o.timer(9); } (0..1000).map(|i| { let t = Instant::now(); o.moved(r.r + i % 300, 600); o.frame(0.006); ms(t) }).collect() });
    let mut o = start(); tool(&mut o, Tool::Redact, 0, 4); o.down(300, 300);
    show("frame: drawing a black box", (0..1000).map(|i| { let t = Instant::now(); o.moved(900 + i, 600 + i % 700); o.frame(0.006); ms(t) }).collect());
    o.up(1899, 1000); no_tool(&mut o); o.down(600, 500);
    show("frame: moving a black box", (0..500).map(|i| { let t = Instant::now(); o.moved(610 + i % 200, 510 + i % 90); o.frame(0.006); ms(t) }).collect());
    let mut o = start(); tool(&mut o, Tool::Arrow, 0, 10); drag(&mut o, (400, 400), (1400, 1000), 5); no_tool(&mut o); o.down(900, 700);
    show("frame: moving a long arrow", (0..500).map(|i| { let t = Instant::now(); o.moved(910 + i % 200, 710 + i % 90); o.frame(0.006); ms(t) }).collect());
    let mut o = start(); tool(&mut o, Tool::Pen, 0, 6); o.down(1300, 700);
    for i in 0..3000 { let a = i as f32 * 0.03; o.moved(1300 + (a.cos() * (100.0 + a * 4.0)) as i32, 700 + (a.sin() * (100.0 + a * 4.0)) as i32); }
    o.up(1300, 700); no_tool(&mut o); o.frame(1.0); o.down(1300, 700);
    show("frame: moving a 3000-point stroke", (0..200).map(|i| { let t = Instant::now(); o.moved(1310 + i % 100, 710 + i % 60); o.frame(0.006); ms(t) }).collect());
}
/// The heaviest things anyone could reasonably do.
fn heavy() {
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let show = |n: &str, mut v: Vec<f64>| { v.sort_by(f64::total_cmp); println!("{n:<34} median {:6.2} ms   p99 {:6.2} ms   worst {:6.2} ms", v[v.len() / 2], v[v.len() * 99 / 100], v[v.len() - 1]); };
    let swirl = |i: i32| { let a = i as f32 * 0.03; (1300 + (a.cos() * (100.0 + a * 40.0)) as i32, 700 + (a.sin() * (100.0 + a * 30.0)) as i32) };
    let start = || { let mut o = overlay(5120, 1440, 1.0); drag(&mut o, (100, 60), (2500, 1400), 4); o };
    for (n, t, z) in [("frame: pen, size 30", Tool::Pen, 30), ("frame: thickest pen", Tool::Pen, THICKEST), ("frame: marker, size 10", Tool::Marker, 10), ("frame: thickest marker", Tool::Marker, THICKEST)] {
        let mut o = start(); tool(&mut o, t, 0, z); o.down(1400, 700);
        show(n, (0..300).map(|i| { let p = swirl(i); let t = Instant::now(); o.moved(p.0, p.1); o.frame(0.006); ms(t) }).collect());
    }
    let mut o = start();
    for i in 0..40 { tool(&mut o, [Tool::Pen, Tool::Arrow, Tool::Box, Tool::Marker][i as usize % 4], (i % 7) as u8, 3 + i % 9); drag(&mut o, (200 + i * 40, 150 + i * 11), (900 + i * 30, 1200 - i * 13), 40); }
    no_tool(&mut o);
    show("frame: moving over 40 marks", { o.down(1290, 1390); o.up(1290, 1390); o.down(2400, 90); (0..200).map(|i| { let t = Instant::now(); o.moved(2400 + i % 60, 90 - i % 40); o.frame(0.006); ms(t) }).collect() });
    o.up(2400, 90); o.frame(1.0);
    show("copying out 40 marks", (0..10).map(|_| { let t = Instant::now(); std::hint::black_box(o.crop()); ms(t) }).collect());
    let mut o = start(); tool(&mut o, Tool::Box, 0, 20); drag(&mut o, (300, 200), (2300, 1200), 3);
    show("frame: scrolling a big rectangle", (0..100).map(|i| { let t = Instant::now(); o.wheel(if i / 20 % 2 == 0 { 120 } else { -120 }); o.frame(0.006); ms(t) }).collect());
    let mut o = start(); o.frame(1.0);
    show("frame: pointer over the toolbar", (0..300).map(|i| { let b = [Btn::Copy, Btn::Save, Btn::Undo, Btn::Tool(Tool::Pen)][i % 4]; let t = Instant::now(); hover(&mut o, b); ms(t) }).collect());
}
/// Opening after a rest, step by step, in a window placed far off every screen.
fn opening() {
    unsafe {
        use crate::win::*;
        SetProcessDpiAwarenessContext(-4);
        unsafe extern "system" fn quiet(h: H, m: u32, a: usize, b: isize) -> isize { DefWindowProcW(h, m, a, b) }
        let n = w("StixTiming");
        RegisterClassExW(&WNDCLASSEXW { size: 80, style: 0x20, proc_: Some(quiet), inst: inst(), name: n.as_ptr(), ..Default::default() });
        let h = CreateWindowExW(0x8 | 0x80 | 0x80000 | 0x0800_0000, n.as_ptr(), n.as_ptr(), 0x8000_0000, 0, 0, 1, 1, 0, 0, inst(), core::ptr::null_mut());
        let mut o = Overlay::new(h);
        let mut v: Vec<[f64; 3]> = (0..24).map(|_| {
            o.free(); crate::gfx::forget_text(); o.warm(); crate::gfx::forget_fonts(); crate::sys::tidy_heap();
            std::thread::sleep(std::time::Duration::from_millis(250));
            time_opening(&mut o)
        }).collect();
        for (i, n) in ["copy the screen", "draw and show", "ready after a rest"].iter().enumerate() { v.sort_by(|a, b| a[i].total_cmp(&b[i])); println!("{n:<34} median {:6.2} ms   best {:6.2} ms   worst {:6.2} ms", v[12][i], v[0][i], v[23][i]); }
    }
}
/// A fingerprint of every frame of a long made-up session, to prove that a change altered no pixel.
fn hashes() {
    let mut all = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |n: &str, i: &Image| { for p in &i.px { all = (all ^ *p as u64).wrapping_mul(0x100_0000_01b3); } println!("{n:<26} {all:016x}"); };
    for s in [1.0, 1.25, 1.5, 2.0] {
        let mut o = overlay(1500, 1000, s);
        o.frame(1.0); add("hint", &picture(&o));
        drag(&mut o, (150, 120), (1300, 860), 9); add("selected", &picture(&o));
        for (i, t) in [Tool::Pen, Tool::Line, Tool::Box, Tool::Marker, Tool::Pen, Tool::Marker, Tool::Box, Tool::Line].into_iter().enumerate() {
            let i = i as i32;
            tool(&mut o, t, 1 + (i % 6) as u8, [1, 3, 7, 4, 60, 40, 33, 90][i as usize]);
            o.down(300 + i * 40, 200 + i * 20);
            for k in 0..60 { let a = k as f32 * 0.21 + i as f32; o.moved(700 + (a.cos() * (60.0 + k as f32 * 5.0)) as i32, 480 + (a.sin() * (40.0 + k as f32 * 4.0)) as i32); o.frame(0.004); if k % 15 == 0 { add("drawing", &picture(&o)); } }
            o.up(500 + i * 50, 700 - i * 30); o.frame(1.0); add("drawn", &picture(&o));
        }
        tool(&mut o, Tool::Text, 2, 9); drag(&mut o, (500, 400), (500, 400), 1);
        for c in "Look at\rthis one".chars() { o.char(c as u32); o.frame(0.01); } add("typed", &picture(&o));
        for b in [Btn::Save, Btn::Color, Btn::Undo, Btn::Copy] { hover(&mut o, b); add("hover", &picture(&o)); if b == Btn::Color { click(&mut o, b); add("palette", &picture(&o)); } }
        o.moved(600, 500); for _ in 0..8 { o.wheel(120); o.frame(0.01); } add("scrolled", &picture(&o));
        add("full repaint", &full_repaint(&mut o));
        no_tool(&mut o); add("copied out", &o.crop());
    }
}
