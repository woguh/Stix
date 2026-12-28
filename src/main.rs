//! Stix: press a key, drag an area, copy it, save it, or stick it to the screen.
#![cfg_attr(not(any(test, feature = "dev")), no_std, no_main, windows_subsystem = "windows")]
#![cfg_attr(not(feature = "dev"), allow(dead_code))]
extern crate alloc;
mod gfx; mod menu; mod notes; mod options; mod output; mod overlay; mod pin; mod raster; mod settings; mod setup; mod sys; mod update; mod win;
#[cfg(feature = "dev")] mod dev;

use notes::Notes;
use options::{Ask, Options};
use overlay::{Fx, Overlay};
use settings::Settings;
use raster::Rect;
use sys::*;
use update::News;
use win::*;

const TRAY: u32 = 0x8001;
const SAVED: u32 = 0x8002;
const CAPTURE: u32 = 0x8003;
const OPEN_OPTIONS: u32 = 0x8004;
const CHECKED: u32 = 0x8005;
/// Timer 7 looks for updates: soon after starting, then every few hours in case a week has passed.
const FIRST_LOOK: u32 = 30_000;
const NEXT_LOOK: u32 = 6 * 3_600_000;

/// What clicking the notification on screen does.
#[derive(Clone, Copy, PartialEq)]
enum Click { Nothing, Options, Update }

struct App { set: Settings, disk: Settings, ov: Overlay, opt: Option<Options>, notes: Option<Notes>, icon: H, tag: GUID, taken: bool, news: News, click: Click, tray_msg: u32, clock: f64 }
local!(APP: Option<App> = None);

/// Runs `f` on the app, unless Windows called us back in the middle of another call.
fn app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

/// Names the tray icon to Windows. Without a name, Windows goes by the file's place, and keeps showing
/// the first icon it saw there in notifications, however often the file is replaced. A name belongs to
/// one place, so each place gets its own. Raise `LOOK` whenever the small icon changes.
fn tray_tag(path: &str) -> GUID {
    const LOOK: u64 = 2;
    let mix = |seed: u64| path.bytes().fold(seed, |h, b| (h ^ b.to_ascii_lowercase() as u64).wrapping_mul(0x100_0000_01B3));
    let (a, b) = (mix(0xCBF2_9CE4_8422_2325 ^ LOOK), mix(0x9E37_79B9_7F4A_7C15 ^ LOOK));
    GUID { a: a as u32, b: (a >> 32) as u16, c: (a >> 48) as u16, d: b.to_le_bytes() }
}

impl App {
    fn bind(&mut self) {
        unsafe {
            UnregisterHotKey(self.ov.hwnd, 1);
            self.taken = RegisterHotKey(self.ov.hwnd, 1, self.set.mods | 0x4000, self.set.vk) == 0;
        }
        self.tray(1);
        #[cfg(feature = "dev")] println!("shortcut {} taken by another app: {}", self.set.hotkey(), self.taken);
        if let Some(o) = &mut self.opt { (o.taken, o.dirty) = (self.taken, true); }
    }
    fn persist(&mut self) { if self.set != self.disk { self.set.save(); self.disk = self.set.clone(); } }
    fn nid(&self) -> NOTIFYICONDATAW { NOTIFYICONDATAW { size: 976, hwnd: self.ov.hwnd, id: 1, version: 4, flags: 0x20, guid: self.tag, ..Default::default() } }
    /// 0 adds the tray icon, 1 updates it, 2 removes it.
    fn tray(&self, op: u32) {
        let mut d = self.nid();
        (d.flags, d.callback, d.icon) = (0x20 | 0x1 | 0x2 | 0x4 | 0x80, TRAY, self.icon);
        put_w(&mut d.tip, &if self.taken { format!("Stix: {} is taken, click to capture", self.set.hotkey()) } else { format!("Stix: press {}", self.set.hotkey()) });
        unsafe {
            // A copy that crashed can leave its icon behind, which blocks a new one with the same name.
            if Shell_NotifyIconW(op, &d) == 0 && op == 0 { Shell_NotifyIconW(2, &d); Shell_NotifyIconW(0, &d); }
            if op == 0 { Shell_NotifyIconW(4, &d); }
        }
    }
    fn toast(&mut self, title: &str, body: &str) { self.toast_for(Click::Nothing, title, body); }
    fn toast_for(&mut self, click: Click, title: &str, body: &str) {
        self.click = click;
        let mut d = self.nid();
        // Windows already puts the tray icon beside the app's name, so no second, larger copy.
        (d.flags, d.info_flags) = (0x20 | 0x10, 0x10);
        put_w(&mut d.info_title, title);
        put_w(&mut d.info, body);
        unsafe { Shell_NotifyIconW(1, &d); }
    }
    fn tell(&mut self, n: News) {
        if let Some(o) = &mut self.opt { (o.news, o.dirty) = (n.clone(), true); }
        self.news = n;
    }
    fn look_for_update(&mut self) {
        if self.news == News::Checking { return; }
        self.tell(News::Checking);
        let h = self.ov.hwnd;
        spawn(Box::new(move || unsafe { PostMessageW(h, CHECKED, 0, Box::into_raw(Box::new(update::check())) as isize); }));
    }
    fn update_result(&mut self, n: News) {
        // Offline does not count as checked, so Stix tries again in a few hours.
        if n != News::Offline { self.set.checked = unix_time(); self.persist(); }
        if let (News::New(v, notes), None) = (&n, &self.opt) {
            let first = update::headline(notes);
            self.toast_for(Click::Update, &format!("Stix {v} is out"), &format!("{first}{}Click here to see what's new.", if first.is_empty() { "" } else { "\n" }));
        }
        self.tell(n);
        self.rest_soon();
    }
    fn close_overlay(&mut self) {
        (self.set.color, self.set.thick) = (self.ov.color, self.ov.thick);
        self.persist();
        self.ov.hide();
        self.rest_soon();
    }
    /// Holds memory briefly for a quick second shot, then gives it back.
    fn rest_soon(&self) { unsafe { SetTimer(self.ov.hwnd, 4, 1_500, 0); } }
    fn rest(&mut self) {
        if self.ov.open || self.opt.is_some() || self.notes.is_some() { return; }
        self.ov.free();
        self.ov.warm();
        gfx::forget_text();
    }
}

fn capture() {
    app(|a| {
        if a.ov.open { return; }
        #[cfg(feature = "dev")] let t = now();
        unsafe { KillTimer(a.ov.hwnd, 4); }
        if !a.ov.grab(a.set.pointer) { a.toast("No screenshot taken", "Windows would not let Stix read the screen. Try again in a moment."); return; }
        #[cfg(feature = "dev")] let g = now();
        a.ov.show(&a.set);
        #[cfg(feature = "dev")] println!("grab {:.1} ms, ready {:.1} ms", (g - t) * 1e3, (now() - t) * 1e3);
    });
}

/// Carries out what the overlay asked for. Runs outside any borrow, because dialogs call back in.
fn run(fx: Fx) {
    if fx == Fx::None { return; }
    app(|a| a.ov.set_busy(true));
    set_pointer(32512);
    carry_out(fx);
    app(|a| a.ov.set_busy(false));
}
fn carry_out(fx: Fx) {
    let Some((hwnd, set)) = app(|a| (a.ov.hwnd, a.set.clone())) else { return };
    let take = || app(|a| { let i = a.ov.crop(); a.close_overlay(); i }).unwrap_or_default();
    match fx {
        Fx::Close => { app(App::close_overlay); }
        Fx::Copy | Fx::Search => {
            if !output::copy(hwnd, &take()) { app(|a| a.toast("Not copied", "Another app is using the clipboard. Try again.")); }
            else if fx == Fx::Search { output::open_url("https://www.google.com/?olud"); app(|a| a.toast("Picture copied", "Press Ctrl+V on the Google page to search with it.")); }
        }
        Fx::Save => {
            let img = app(|a| a.ov.crop()).unwrap_or_default();
            let path = if set.ask { let Some(p) = output::ask_path(hwnd, &set.folder, set.jpg) else { return }; p } else { output::free_path(&set.folder, &output::file_name(set.jpg)) };
            app(App::close_overlay);
            // Compressing a big picture takes a while, so it never holds up the screen.
            spawn(Box::new(move || {
                let r = output::save(&path, &img).map(|_| if set.ask { String::new() } else { path });
                unsafe { PostMessageW(hwnd, SAVED, 0, Box::into_raw(Box::new(r)) as isize); }
            }));
        }
        Fx::Print => { let img = take(); if let Err(e) = output::print(&img) { app(|a| a.toast("Not printed", &e)); } }
        Fx::Pin => {
            let r = app(|a| a.ov.sel_on_screen()).unwrap_or_default();
            pin::open(take(), r.l, r.t);
        }
        Fx::Menu => {
            let has = app(|a| a.ov.has_sel()).unwrap_or(false);
            match menu::show(hwnd, &[(1, has, "Copy\tCtrl+C"), (2, has, "Save\tCtrl+S"), (3, has, "Pin to screen\tCtrl+T"), (4, has, "Print\tCtrl+P"), (0, false, ""), (5, true, "Options"), (6, true, "Close\tEsc")]) { 1 => run(Fx::Copy), 2 => run(Fx::Save), 3 => run(Fx::Pin), 4 => run(Fx::Print), 5 => { run(Fx::Close); open_options(); } 6 => run(Fx::Close), _ => {} }
        }
        Fx::None => {}
    }
}
fn tray_menu() {
    let Some((hwnd, key)) = app(|a| (a.ov.hwnd, if a.taken { String::new() } else { format!("\t{}", a.set.hotkey()) })) else { return };
    match menu::show(hwnd, &[(1, true, &format!("Take screenshot{key}")), (2, true, "Options"), (0, false, ""), (3, true, "Quit Stix")]) {
        // Lets the menu finish fading, so it is not in the picture.
        1 => unsafe { SetTimer(hwnd, 5, 180, 0); },
        2 => open_options(),
        3 => unsafe { PostQuitMessage(0) },
        _ => {}
    }
    app(|a| a.rest_soon());
}

const STYLE: u32 = 0x00CA_0000; // title bar, close and minimize
/// Makes a window in the middle of the pointer's screen, hidden until `reveal`.
fn window(class: &str, title: &str, wide: i32, tall: i32) -> (H, f32) {
    unsafe {
        let p = cursor_pos();
        let (_, work, s) = monitor_at(p.x, p.y);
        let mut r = RECT { l: 0, t: 0, r: (wide as f32 * s) as i32, b: (tall as f32 * s) as i32 };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, (96.0 * s) as u32);
        let (ww, hh) = (r.r - r.l, r.b - r.t);
        let h = CreateWindowExW(0, w(class).as_ptr(), w(title).as_ptr(), STYLE, (work.l + work.r - ww) / 2, (work.t + work.b - hh) / 2, ww, hh, 0, 0, inst(), core::ptr::null_mut());
        title_bar(h);
        (h, s)
    }
}
/// Shows a window even if Stix was launched hidden.
fn reveal(h: H) { unsafe { SetWindowPos(h, 0, 0, 0, 0, 0, 0x1 | 0x2 | 0x4 | 0x40); SetForegroundWindow(h); } }
fn open_notes() {
    if let Some(h) = app(|a| a.notes.as_ref().map(|o| o.hwnd)).flatten() { unsafe { ShowWindow(h, 9); SetForegroundWindow(h); } return; }
    let Some(News::New(v, text)) = app(|a| a.news.clone()) else { return };
    let (h, s) = window("StixNotes", "What's new in Stix", notes::W, notes::HT);
    app(|a| { let mut n = Notes::new(h, s, &v, &text); n.frame(); a.notes = Some(n); });
    reveal(h);
}
fn open_options() {
    if let Some(h) = app(|a| a.opt.as_ref().map(|o| o.hwnd)).flatten() { unsafe { ShowWindow(h, 9); SetForegroundWindow(h); } return; }
    {
        let (h, s) = window("StixOptions", "Stix options", options::W, options::HT);
        let startup = settings::starts_with_windows();
        app(|a| { let mut o = Options::new(h, s, &a.set, a.taken, startup); o.news = a.news.clone(); o.frame(0.0, &a.set); a.opt = Some(o); });
        reveal(h);
    }
}
fn answer(q: Ask) {
    let Some((main, h)) = app(|a| (a.ov.hwnd, a.opt.as_ref().map_or(0, |o| o.hwnd))) else { return };
    match q {
        Ask::None => {}
        Ask::Changed => { app(App::persist); }
        Ask::Listen => unsafe { UnregisterHotKey(main, 1); },
        Ask::Rebind => { app(|a| { a.persist(); a.bind(); }); }
        Ask::Folder => if let Some(f) = output::pick_folder(h) { app(|a| { a.set.folder = f; a.persist(); if let Some(o) = &mut a.opt { o.dirty = true; } }); },
        Ask::Check => if app(|a| matches!(a.news, News::New(..))).unwrap_or(false) { open_notes(); } else { app(App::look_for_update); },
        Ask::Startup => {
            let on = app(|a| a.opt.as_ref().is_some_and(|o| o.startup)).unwrap_or(false);
            settings::set_starts_with_windows(on.then_some(own_path()).as_deref());
            app(|a| if let Some(o) = &mut a.opt { o.refresh_startup(); });
        }
    }
}

fn xy(lp: isize) -> (i32, i32) { (lp as i16 as i32, (lp >> 16) as i16 as i32) }

/// Runs the tray, and the capture windows on every screen.
unsafe extern "system" fn main_proc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = xy(lp);
    let (x, y) = if matches!(m, 0x200..=0x203) { app(|a| a.ov.locate(h, x, y)).unwrap_or((x, y)) } else { (x, y) };
    let open = app(|a| a.ov.open).unwrap_or(false);
    match m {
        0x0F => {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            app(|a| a.ov.repaint(h, Rect::new(ps.rc.l, ps.rc.t, ps.rc.r, ps.rc.b)));
            return 0;
        }
        0x14 => return 1,
        // A click on another screen leaves the keyboard with the first window.
        0x21 => if let Some(main) = app(|a| a.ov.hwnd).filter(|m| *m != h) { SetForegroundWindow(main); return 3; }
        overlay::COPIED => { app(|a| a.ov.copied(wp)); return 0; }
        0x20 if open => { if let Some(c) = app(|a| a.ov.cursor()) { set_pointer(c); return 1; } }
        0x200 => { app(|a| a.ov.moved(x, y)); return 0; }
        0x201 | 0x203 => { app(|a| a.ov.down(x, y)); return 0; }
        0x202 => { let fx = app(|a| a.ov.up(x, y)); run(fx.unwrap_or(Fx::None)); return 0; }
        0x205 if open => { run(Fx::Menu); return 0; }
        0x20A => { app(|a| a.ov.wheel((wp >> 16) as i16 as i32)); return 0; }
        0x100 | 0x104 if open => {
            let fx = app(|a| a.ov.key(wp as u32, key_down(0x11), key_down(0x10)));
            run(fx.unwrap_or(Fx::None));
            if m == 0x100 { return 0; }
        }
        0x102 => { app(|a| a.ov.char(wp as u32)); return 0; }
        0x113 => {
            match wp {
                4 => { KillTimer(h, 4); app(App::rest); }
                5 => { KillTimer(h, 5); capture(); }
                7 => { SetTimer(h, 7, NEXT_LOOK, 0); app(|a| if a.set.updates && update::due(a.set.checked, unix_time()) { a.look_for_update(); }); }
                id => { app(|a| a.ov.timer(id)); }
            }
            return 0;
        }
        0x312 | CAPTURE => { capture(); return 0; }
        0x7E if open => run(Fx::Close),
        OPEN_OPTIONS => { open_options(); return 0; }
        TRAY => {
            match lp as u32 & 0xFFFF { 0x400 | 0x401 => { PostMessageW(h, CAPTURE, 0, 0); } 0x7B => tray_menu(), 0x405 => match app(|a| a.click) { Some(Click::Options) => open_options(), Some(Click::Update) => open_notes(), _ => {} }, _ => {} }
            return 0;
        }
        CHECKED => { let n = *Box::from_raw(lp as *mut News); app(|a| a.update_result(n)); return 0; }
        SAVED => {
            match *Box::from_raw(lp as *mut Result<String, String>) {
                Ok(p) if p.is_empty() => {}
                Ok(p) => { app(|a| a.toast("Screenshot saved", &p)); }
                Err(e) => { app(|a| a.toast("Screenshot not saved", &e)); }
            }
            return 0;
        }
        0x11 => { app(|a| a.persist()); return 1; }
        _ => { if menu::handle(m, lp) { return 1; } if app(|a| m == a.tray_msg).unwrap_or(false) { app(|a| a.tray(0)); return 0; } }
    }
    DefWindowProcW(h, m, wp, lp)
}

unsafe extern "system" fn options_proc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = xy(lp);
    let on = |f: &mut dyn FnMut(&mut Options, &mut Settings) -> Ask| answer(app(|a| a.opt.as_mut().map(|o| f(o, &mut a.set))).flatten().unwrap_or(Ask::None));
    match m {
        0x0F => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            app(|a| if let Some(d) = a.opt.as_ref().and_then(|o| o.dib.as_ref()) { BitBlt(dc, 0, 0, d.w, d.h, d.dc, 0, 0, SRCCOPY); });
            EndPaint(h, &ps);
        }
        0x14 => return 1,
        0x20 if lp & 0xFFFF == 1 => { let hand = app(|a| a.opt.as_ref().is_some_and(|o| o.over())).unwrap_or(false); SetCursor(LoadCursorW(0, if hand { 32649 } else { 32512 })); return 1; }
        0x200 => on(&mut |o, s| o.moved(x, y, s)),
        0x201 | 0x203 => on(&mut |o, s| o.down(x, y, s)),
        0x202 => on(&mut |o, _| { o.up(); Ask::None }),
        0x100 | 0x104 => {
            let busy = app(|a| a.opt.as_ref().is_some_and(|o| o.listening)).unwrap_or(false);
            if m == 0x104 && !busy { return DefWindowProcW(h, m, wp, lp); }
            on(&mut |o, s| o.key(wp as u32, s));
        }
        // Windows reports Print Screen only when it is released.
        0x101 | 0x105 if wp == 0x2C => on(&mut |o, s| if o.listening { o.key(0x2C, s) } else { Ask::None }),
        // Losing focus while listening keeps the old shortcut.
        0x08 => on(&mut |o, _| if core::mem::take(&mut o.listening) { o.dirty = true; Ask::Rebind } else { Ask::None }),
        0x2E0 => {
            let r = &*(lp as *const RECT);
            app(|a| if let Some(o) = &mut a.opt { o.s = (wp & 0xFFFF) as f32 / 96.0; o.dirty = true; });
            SetWindowPos(h, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14);
        }
        0x02 => { on(&mut |o, _| if o.listening { Ask::Rebind } else { Ask::None }); app(|a| { a.opt = None; a.rest_soon(); }); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

unsafe extern "system" fn notes_proc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = xy(lp);
    let on = |f: &mut dyn FnMut(&mut Notes) -> bool| if app(|a| a.notes.as_mut().is_some_and(f)).unwrap_or(false) { update::open_page(); DestroyWindow(h); };
    match m {
        0x0F => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            app(|a| if let Some(d) = a.notes.as_ref().and_then(|o| o.dib.as_ref()) { BitBlt(dc, 0, 0, d.w, d.h, d.dc, 0, 0, SRCCOPY); });
            EndPaint(h, &ps);
        }
        0x14 => return 1,
        0x20 if lp & 0xFFFF == 1 => { set_pointer(if app(|a| a.notes.as_ref().is_some_and(|n| n.over())) == Some(true) { 32649 } else { 32512 }); return 1; }
        0x200 => on(&mut |n| { n.moved(x, y); false }),
        0x201 | 0x203 => on(&mut |n| n.down(x, y)),
        0x20A => on(&mut |n| { n.wheel((wp >> 16) as i16 as i32); false }),
        0x100 if wp == 0x1B => { DestroyWindow(h); }
        0x100 => on(&mut |n| n.key(wp as u32)),
        0x2E0 => {
            let r = &*(lp as *const RECT);
            on(&mut |n| { n.rescale((wp & 0xFFFF) as f32 / 96.0); false });
            SetWindowPos(h, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14);
        }
        0x02 => { app(|a| { a.notes = None; a.rest_soon(); }); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

#[cfg(any(test, feature = "dev"))]
fn main() { start() }

pub fn start() {
    // Everything loaded from here on comes from System32, never from the folder Stix was downloaded to.
    // build.rs does the same for what Windows loads before this line.
    unsafe { SetDefaultDllDirectories(0x800); }
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        #[cfg(feature = "dev")] if dev::run() { return; }
        if !cfg!(feature = "dev") { let line = setup::command_line(); if let Some(j) = setup::job(&own_path(), &line) { setup::run(j, &line); return; } }
        // A second launch asks the running Stix to capture.
        CreateMutexW(core::ptr::null_mut(), 0, w("Local\\StixScreenshotTool").as_ptr());
        if GetLastError() == 183 && !cfg!(feature = "dev") {
            let h = FindWindowW(w("StixMain").as_ptr(), core::ptr::null());
            if h != 0 { SetForegroundWindow(h); PostMessageW(h, CAPTURE, 0, 0); }
            return;
        }
        let load = |metric: i32| { let n = GetSystemMetrics(metric); LoadImageW(inst(), 1, 1, n, n, 0) };
        let (icon, large) = (load(49), load(11));
        let (a, b, side) = (w("StixMain"), w("StixOptions"), w("StixSide"));
        let big = LoadCursorW(0, 32512);
        RegisterClassExW(&WNDCLASSEXW { size: 80, style: 0x20, proc_: Some(main_proc), inst: inst(), name: a.as_ptr(), icon: large, icon_sm: icon, ..Default::default() });
        RegisterClassExW(&WNDCLASSEXW { size: 80, style: 0x20, proc_: Some(main_proc), inst: inst(), name: side.as_ptr(), icon: large, icon_sm: icon, ..Default::default() });
        RegisterClassExW(&WNDCLASSEXW { size: 80, proc_: Some(options_proc), inst: inst(), cursor: big, name: b.as_ptr(), icon: large, icon_sm: icon, ..Default::default() });
        let n = w("StixNotes");
        RegisterClassExW(&WNDCLASSEXW { size: 80, proc_: Some(notes_proc), inst: inst(), name: n.as_ptr(), icon: large, icon_sm: icon, ..Default::default() });
        pin::register();
        // Made once and kept hidden, so a capture only has to show it.
        let hwnd = CreateWindowExW(0x8 | 0x80 | 0x80000, a.as_ptr(), w("Stix").as_ptr(), 0x8000_0000, 0, 0, 1, 1, 0, 0, inst(), core::ptr::null_mut());
        let set = Settings::load();
        APP.with(|c| *c.borrow_mut() = Some(App { disk: set.clone(), set, ov: Overlay::new(hwnd), opt: None, notes: None, icon, tag: tray_tag(&own_path()), taken: false, news: News::Idle, click: Click::Nothing, tray_msg: RegisterWindowMessageW(w("TaskbarCreated").as_ptr()), clock: now() }));
        app(|a| { a.tray(0); a.bind(); if a.taken { a.toast_for(Click::Options, &format!("{} is taken", a.set.hotkey()), "Another app is using it. Click here to pick other keys for Stix."); } a.rest_soon(); });
        SetTimer(hwnd, 7, FIRST_LOOK, 0);

        let mut m = MSG::default();
        loop {
            // Take in everything that happened, draw once, then wait for the display.
            while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {
                // From the tray menu, or from setup when it replaces or removes this copy.
                if m.msg == 0x12 { app(|a| { a.persist(); a.tray(2); }); return; }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let busy = app(|a| {
                let t = now();
                let dt = ((t - a.clock) as f32).min(0.05);
                a.clock = t;
                if let Some(n) = &mut a.notes { n.frame(); }
                a.ov.frame(dt) | a.opt.as_mut().is_some_and(|o| o.frame(dt, &a.set))
            }).unwrap_or(false);
            if busy { DwmFlush(); } else { WaitMessage(); }
        }
    }
}
