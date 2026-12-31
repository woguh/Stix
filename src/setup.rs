//! Installing and removing Stix. The installer is Stix itself under another name: a copy whose file
//! name contains "setup" opens this window instead of going to the tray.
use crate::{gfx::*, options::toggle, overlay::{frame, pill}, raster::*, settings::{self, Settings, NAME}, sys::*, update::{REPO, VERSION}, win::*};
use core::ptr::{null, null_mut};

/// Windows lists what is under here as installed apps.
const LIST: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

/// Opens Options right after starting.
pub const OPTIONS: &str = "/options";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job { Install, Remove }

/// What this launch is for, from the file's own name and the words after it. `None` is a normal start.
pub fn job(exe: &str, line: &str) -> Option<Job> {
    if has(line, "/uninstall") { return Some(Job::Remove); }
    holds(&exe[exe.rfind('\\').map_or(0, |i| i + 1)..], "setup").then_some(Job::Install)
}
fn holds(text: &str, part: &str) -> bool { text.as_bytes().windows(part.len()).any(|p| p.eq_ignore_ascii_case(part.as_bytes())) }
pub fn has(line: &str, word: &str) -> bool { line.split_whitespace().any(|w| w.eq_ignore_ascii_case(word)) }
pub fn command_line() -> String {
    unsafe {
        let p = GetCommandLineW();
        let mut n = 0;
        while *p.add(n) != 0 { n += 1; }
        String::from_utf16_lossy(core::slice::from_raw_parts(p, n))
    }
}

// ---------------------------------------------------------------- the work

struct Places { dir: String, exe: String, menu: String, desk: String, key: String }
/// Everything goes in the user's own folders, so no administrator is needed.
fn places() -> Result<Places, String> {
    let at = |id| known_folder(id).ok_or("Windows didn't say where apps belong.".to_string());
    let dir = format!("{}\\Programs\\{NAME}", at(28)?);
    Ok(Places { exe: format!("{dir}\\{NAME}.exe"), menu: format!("{}\\{NAME}.lnk", at(2)?), desk: format!("{}\\{NAME}.lnk", at(16)?), key: format!("{LIST}\\{NAME}"), dir })
}
impl Places {
    fn version(&self) -> Option<String> { if exists(&self.exe) { settings::reg_text(&self.key, "DisplayVersion") } else { None } }
    /// Only a shortcut that setup made counts, never one the user put there.
    fn made_desktop(&self) -> bool { settings::reg_text(&self.key, "Desktop").as_deref() == Some("1") && exists(&self.desk) }
}
fn delete(path: &str) -> bool { unsafe { DeleteFileW(w(path).as_ptr()) != 0 } }
/// A file can stay locked for a moment after its app closes.
fn patient(mut f: impl FnMut() -> bool) -> bool { (0..30).any(|_| f() || { unsafe { Sleep(100); } false }) }

/// Closes the running Stix, or only the copy at `only`. False if it would not close.
fn stop(only: Option<&str>) -> bool {
    unsafe {
        let h = FindWindowW(w("StixMain").as_ptr(), null());
        if h == 0 { return true; }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(h, &mut pid);
        let p = OpenProcess(0x10_0000 | 0x1000, 0, pid); // wait for it, ask its path
        if p == 0 { return false; }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
        let mut ok = true;
        if only.map_or(true, |o| from_w(&b).eq_ignore_ascii_case(o)) {
            // The same as Quit in the tray menu, and versions without an installer know it too.
            PostThreadMessageW(thread, 0x12, 0, 0);
            ok = WaitForSingleObject(p, 5_000) == 0;
        }
        CloseHandle(p);
        ok
    }
}
fn shortcut(at: &str, p: &Places) -> bool {
    const LINK: GUID = GUID { a: 0x00021401, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    const ILINK: GUID = GUID { a: 0x000214F9, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    const IFILE: GUID = GUID { a: 0x0000010B, b: 0, c: 0, d: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
    unsafe {
        CoInitializeEx(null_mut(), 2);
        let (mut l, mut f): (Obj, Obj) = (null_mut(), null_mut());
        if CoCreateInstance(&LINK, null_mut(), 1, &ILINK, &mut l as *mut _ as *mut PVOID) != 0 { return false; }
        com!(l, 20, (*const u16), w(&p.exe).as_ptr());
        com!(l, 9, (*const u16), w(&p.dir).as_ptr());
        com!(l, 7, (*const u16), w("Take a screenshot").as_ptr());
        let mut ok = false;
        if com!(l, 0, (*const GUID, *mut Obj), &IFILE, &mut f) == 0 {
            ok = com!(f, 6, (*const u16, i32), w(at).as_ptr(), 1) == 0;
            com!(f, 2, (),);
        }
        com!(l, 2, (),);
        ok
    }
}
fn install(startup: bool, desktop: bool, options: bool) -> Result<(), String> {
    let p = places()?;
    let me = read_file(&own_path()).ok_or("Setup can't read its own file. Download it again.")?;
    let new = format!("{}.new", p.exe);
    if !make_dirs(&p.dir) || !write_file(&new, &me) { delete(&new); return Err("Windows blocked writing to your Programs folder.".into()); }
    // The new copy is complete before the old one closes, so a failure leaves a working Stix.
    if !stop(None) { delete(&new); return Err("Stix is still open. Quit it from the tray first.".into()); }
    if !patient(|| unsafe { MoveFileExW(w(&new).as_ptr(), w(&p.exe).as_ptr(), 1 | 8) != 0 }) { delete(&new); start(&p, options); return Err("Windows blocked replacing the old version.".into()); }
    let had = p.made_desktop();
    let listed = shortcut(&p.menu, &p);
    if desktop { shortcut(&p.desk, &p); } else if had { delete(&p.desk); }
    settings::set_starts_with_windows(startup.then_some(&p.exe));
    let owner = REPO.trim_end_matches('/').rsplit('/').nth(1).unwrap_or(NAME);
    for (k, v) in [("DisplayName", NAME), ("DisplayVersion", VERSION), ("Publisher", owner), ("DisplayIcon", &p.exe), ("InstallLocation", &p.dir), ("URLInfoAbout", REPO),
        ("UninstallString", &format!("\"{}\" /uninstall", p.exe)), ("QuietUninstallString", &format!("\"{}\" /uninstall /S", p.exe)), ("Desktop", if desktop { "1" } else { "0" })] { settings::reg_set(&p.key, k, v); }
    for (k, v) in [("EstimatedSize", kb(me.len())), ("NoModify", 1), ("NoRepair", 1)] { settings::reg_set_number(&p.key, k, v); }
    start(&p, options);
    if listed { Ok(()) } else { Err("Stix is installed, but Windows blocked adding it to the Start menu.".into()) }
}
/// Starts the installed Stix, with its Options open if that is where the update began.
fn start(p: &Places, options: bool) { if exists(&p.exe) { unsafe { ShellExecuteW(0, w("open").as_ptr(), w(&p.exe).as_ptr(), w(if options { OPTIONS } else { "" }).as_ptr(), w(&p.dir).as_ptr(), 1); } } }
/// Takes away only what setup put there. Folders go only if nothing else is in them.
fn remove(all: bool) -> Result<(), String> {
    let p = places()?;
    if !stop(Some(&p.exe)) { return Err("Stix is still open. Quit it from the tray first.".into()); }
    if exists(&p.exe) && !patient(|| delete(&p.exe)) { return Err("Windows blocked deleting Stix. Try again.".into()); }
    if p.made_desktop() { delete(&p.desk); }
    delete(&p.menu);
    // A copy kept somewhere else may be the one that starts with Windows. That stays.
    if settings::startup_command().is_some_and(|c| holds(&c, &p.exe)) { settings::set_starts_with_windows(None); }
    unsafe {
        RegDeleteTreeW(HKCU, w(&p.key).as_ptr());
        RemoveDirectoryW(w(&p.dir).as_ptr());
        if let (true, Some(f)) = (all, settings::folder()) { delete(&format!("{f}\\settings.ini")); RemoveDirectoryW(w(&f).as_ptr()); }
    }
    Ok(())
}
/// Starts a program that shares the files this one holds open. 0 if it would not start.
pub unsafe fn launch(exe: &str, line: &str, dir: &str, flags: u32) -> H {
    let (start, mut p) = (STARTUPINFOW { size: 104, ..Default::default() }, PROCESS_INFORMATION::default());
    if CreateProcessW(w(exe).as_ptr(), w(line).as_mut_ptr(), null_mut(), null_mut(), 1, flags, null_mut(), w(dir).as_ptr(), &start, &mut p) == 0 { return 0; }
    CloseHandle(p.thread);
    p.process
}
/// Runs a program from the temporary folder, opened so that Windows deletes it as soon as nothing
/// holds it any more. 0 if it would not start.
fn run_once(what: &str, file: &[u8], words: &str) -> H {
    let mut b = [0u16; 300];
    unsafe {
        if GetTempPathW(300, b.as_mut_ptr()) == 0 { return 0; }
        let dir = from_w(&b);
        let at = format!("{dir}{NAME}-{what}-{}.exe", unix_time());
        if !write_file(&at, file) { delete(&at); return 0; }
        let share = SECURITY_ATTRIBUTES { size: 24, desc: null_mut(), inherit: 1 };
        let held = CreateFileW(w(&at).as_ptr(), 0, 1 | 4, &share as *const _ as PVOID, 3, 0x400_0000, 0);
        if held == -1 { delete(&at); return 0; }
        let p = launch(&at, &format!("\"{at}\" /copy {words}"), &dir, 0);
        CloseHandle(held);
        p
    }
}
/// An app can't delete its own file, so removal runs from a copy.
fn hand_over(silent: bool) -> bool { read_file(&own_path()).is_some_and(|me| run_once("remove", &me, if silent { "/uninstall /S" } else { "/uninstall" }) != 0) }
/// Installs a downloaded version over this one, which closes this one. So coming back means it went
/// wrong, unless this copy was never installed: then setup's own window takes over, and it is true.
pub fn update(file: &[u8], options: bool) -> bool {
    let installed = places().is_ok_and(|p| p.exe.eq_ignore_ascii_case(&own_path()));
    let p = run_once("setup", file, &if !installed { String::new() } else if options { format!("/S {OPTIONS}") } else { "/S".into() });
    if p == 0 { return false; }
    if installed { unsafe { WaitForSingleObject(p, u32::MAX); } }
    unsafe { CloseHandle(p); }
    !installed
}
/// The copy's last act. Its file can only go once it has fully closed, so something else has to hold
/// it until then: Windows' own ping, talking to this PC only, which ends by itself after a second.
fn hold_on() {
    let Some(sys) = known_folder(37) else { return };
    unsafe { launch(&format!("{sys}\\ping.exe"), "ping -n 2 127.0.0.1", &sys, 0x0800_0000); }
}

// ---------------------------------------------------------------- the window

pub const W: i32 = 500;
#[derive(Clone, PartialEq, Debug)]
pub enum Step { Ask, Done, Failed(String) }
pub struct Setup { pub hwnd: H, pub dib: Option<Dib>, pub s: f32, job: Job, pub step: Step, pub on: [bool; 2], knob: [f32; 2], snug: f32, motion: bool, had: Option<String>, hotkey: String, hover: Option<usize>, focus: usize, keys: bool, dirty: bool }

fn kb(n: usize) -> u32 { (n as u32 + 1023) / 1024 }
pub fn height(j: Job) -> i32 { if j == Job::Install { 384 } else { 340 } }
fn rows(j: Job) -> &'static [&'static str] { if j == Job::Install { &["Start with Windows", "Desktop shortcut"] } else { &["Delete my settings too"] } }

impl Setup {
    pub fn new(hwnd: H, s: f32, job: Job, had: Option<String>, on: [bool; 2], motion: bool) -> Self {
        Setup { hwnd, dib: None, s, job, step: Step::Ask, on, knob: [on[0] as u8 as f32, on[1] as u8 as f32], snug: 0.0, motion, had, hotkey: Settings::load().hotkey(), hover: None, focus: rows(job).len(), keys: false, dirty: true }
    }
    /// The switches come first, then the button.
    fn button(&self) -> usize { rows(self.job).len() }
    fn ctl(&self, i: usize) -> (f32, f32, f32, f32) {
        if i == self.button() { (W as f32 - 28.0 - 124.0, height(self.job) as f32 - 58.0, 124.0, 38.0) } else { (W as f32 - 28.0 - 46.0, 198.0 + 44.0 * i as f32, 46.0, 24.0) }
    }
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (x as f32 / self.s, y as f32 / self.s);
        (0..=self.button()).find(|&i| {
            let c = self.ctl(i);
            let l = if i == self.button() { c.0 } else if self.step == Step::Done { return false } else { 20.0 };
            x >= l && x < c.0 + c.2 && y >= c.1 - 6.0 && y < c.1 + c.3 + 6.0
        })
    }
    /// True if the button was pressed.
    fn press(&mut self, i: usize) -> bool {
        self.dirty = true;
        if i < self.button() { self.on[i] = !self.on[i]; return false; }
        true
    }
    pub fn down(&mut self, x: i32, y: i32) -> bool {
        self.keys = false;
        let Some(i) = self.hit(x, y) else { return false };
        self.focus = i;
        self.press(i)
    }
    fn moved(&mut self, x: i32, y: i32) { let h = self.hit(x, y); if h != self.hover { self.hover = h; self.dirty = true; } }
    pub fn key(&mut self, vk: u32) -> bool {
        (self.keys, self.dirty) = (true, true);
        let n = self.button() + 1;
        let to = |f: usize, d: usize| if self.step == Step::Done { n - 1 } else { (f + d) % n };
        match vk {
            0x09 => { self.focus = to(self.focus, if key_down(0x10) { n - 1 } else { 1 }); false }
            0x26 => { self.focus = to(self.focus, n - 1); false }
            0x28 => { self.focus = to(self.focus, 1); false }
            0x20 | 0x0D => self.press(self.focus),
            _ => false,
        }
    }
    pub fn finish(&mut self, r: Result<(), String>) {
        self.step = match r { Ok(()) => Step::Done, Err(e) => Step::Failed(e) };
        (self.focus, self.hover, self.dirty) = (self.button(), None, true);
    }
    /// Redraws if needed. True while something is still moving.
    pub fn frame(&mut self, dt: f32) -> bool {
        let mut busy = false;
        let mut go = |v: &mut f32, to: f32, secs: f32| if *v != to { let k = if self.motion { (dt / secs).max(0.02) } else { 1.0 }; *v = if (to - *v).abs() <= k { to } else { *v + k * (to - *v).signum() }; busy = true; };
        for i in 0..2 { go(&mut self.knob[i], self.on[i] as u8 as f32, 0.13); }
        go(&mut self.snug, (self.step == Step::Done) as u8 as f32, 0.32);
        if !busy && !self.dirty { return false; }
        self.dirty = false;
        let (w, h) = ((W as f32 * self.s) as i32, (height(self.job) as f32 * self.s) as i32);
        if self.dib.as_ref().map_or(true, |d| (d.w, d.h) != (w, h)) { self.dib = Dib::new(w, h); }
        let Some(mut dib) = self.dib.take() else { return false };
        let dc = dib.dc;
        self.paint(&mut Canvas::new(dib.px_mut(), w, h), dc);
        self.dib = Some(dib);
        if self.hwnd != 0 { unsafe { InvalidateRect(self.hwnd, null(), 0); } }
        busy
    }
    fn words(&self) -> (String, String) {
        let same = self.had.as_deref() == Some(VERSION);
        match (self.job, self.step == Step::Done) {
            (Job::Install, false) => (format!("Stix {VERSION}"), match &self.had { None => "A screenshot tool for your tray.".into(), Some(_) if same => "This version is already installed.".into(), Some(v) => format!("You have {v}. Your settings stay.") }),
            (Job::Install, true) => (if self.had.is_none() || same { "Stix is installed" } else { "Stix is updated" }.into(), format!("Press {} to take a screenshot.", self.hotkey)),
            (Job::Remove, false) => ("Remove Stix?".into(), "Your saved screenshots stay.".into()),
            (Job::Remove, true) => ("Stix is removed".into(), if self.on[0] { "Its settings are gone too." } else { "Your settings are kept for next time." }.into()),
        }
    }
    fn paint(&self, c: &mut Canvas, dc: H) {
        let s = self.s;
        let f = |v: f32| (v * s).round() as i32;
        let put = |c: &mut Canvas, t: &str, face: Face, px: f32, x: f32, mid: f32, col: u32| { let m = text(t, face, f(px)); c.mask(&m, f(x), f(mid) - m.h / 2, col, 1.0); };
        c.px.fill(0xFF00_0000 | PLUM);
        // The name sits in Stix's own selection. Once the job is done, the selection closes around it.
        let (head, sub) = self.words();
        let tight = 140.0 + width(&head, Face::Bold, f(32.0)).max(width(&sub, Face::Ui, f(15.0))) as f32 / s + 24.0;
        let k = 1.0 - (1.0 - self.snug) * (1.0 - self.snug) * (1.0 - self.snug);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        let sel = Rect::new(f(28.0), f(mix(52.0, 60.0)), f(mix(W as f32 - 28.0, tight)), f(mix(168.0, 160.0)));
        c.rrect(sel.l as f32, sel.t as f32, sel.w() as f32, sel.h() as f32, 0.0, RAISE, 1.0);
        frame(c, sel, s, 0.0);
        let size = text(&format!("{} KB", kb(self.bytes())), Face::Bold, f(13.0));
        let tag = Rect::wh(sel.l, sel.t - f(33.0), size.w + f(16.0), f(24.0));
        pill(c, &tag, s);
        c.mask(&size, tag.l + f(8.0), tag.t + (tag.h() - size.h) / 2, WHITE, 1.0);
        put(c, &head, Face::Bold, 32.0, 140.0, 97.0, WHITE);
        put(c, &sub, Face::Ui, 15.0, 140.0, 130.0, LILAC);

        let foot = self.ctl(self.button());
        let mid = foot.1 + foot.3 / 2.0;
        c.rrect(28.0 * s, (foot.1 - 20.0) * s, (W as f32 - 56.0) * s, s.round().max(1.0), 0.0, DEEP, 1.0);
        if self.step != Step::Done {
            for (i, label) in rows(self.job).iter().enumerate() {
                let q = self.ctl(i);
                put(c, label, Face::Ui, 16.0, 28.0, q.1 + q.3 / 2.0, WHITE);
                toggle(c, q.0, q.1, self.knob[i], self.hover == Some(i), s);
            }
        } else if self.job == Job::Install {
            put(c, "It lives in the tray, by the clock. Right-click it for Options.", Face::Ui, 15.0, 28.0, 210.0, WHITE);
            put(c, "Not there? Windows may have it behind the small arrow.", Face::Ui, 15.0, 28.0, 236.0, MUTED);
        }
        let max = f(foot.0 - 28.0 - 16.0);
        match (&self.step, self.job) {
            (Step::Failed(e), _) => put(c, &fit(e, Face::Ui, f(13.0), max), Face::Ui, 13.0, 28.0, mid, 0xFF9AA8),
            (Step::Ask, Job::Install) => put(c, "Only for your account. No admin needed.", Face::Ui, 13.0, 28.0, mid, MUTED),
            _ => {}
        }
        let i = self.button();
        c.rrect(foot.0 * s, foot.1 * s, foot.2 * s, foot.3 * s, 7.0 * s, if self.hover == Some(i) { LIFT } else { PURPLE }, 1.0);
        let t = match (&self.step, self.job) {
            (Step::Done, _) => "Close",
            (Step::Failed(_), _) => "Try again",
            (_, Job::Remove) => "Remove",
            _ => match &self.had { None => "Install", Some(v) if v == VERSION => "Reinstall", _ => "Update" },
        };
        put(c, t, Face::Bold, 15.0, foot.0 + (foot.2 - width(t, Face::Bold, f(15.0)) as f32 / s) / 2.0, mid, WHITE);
        if self.keys {
            let q = self.ctl(self.focus);
            c.ring((q.0 - 4.0) * s, (q.1 - 4.0) * s, (q.2 + 8.0) * s, (q.3 + 8.0) * s, if self.focus == i { 10.0 } else { 16.0 } * s, 2.0 * s, LILAC, 1.0);
        }
        unsafe {
            let n = f(64.0);
            let logo = LoadImageW(inst(), 1, 1, n, n, 0);
            DrawIconEx(dc, f(52.0), f(110.0) - n / 2, logo, n, n, 0, 0, 3);
            DestroyIcon(logo);
            GdiFlush();
        }
    }
    fn bytes(&self) -> usize { file_size(&own_path()) }
}

local!(SETUP: Option<Setup> = None);
fn with<R>(f: impl FnOnce(&mut Setup) -> R) -> Option<R> { SETUP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

/// The button. Runs outside any borrow, because Windows calls back in while it works.
fn go(h: H) {
    let Some((job, done, on)) = with(|a| (a.job, a.step == Step::Done, a.on)) else { return };
    if done { unsafe { DestroyWindow(h); } return; }
    set_pointer(32514);
    let r = if job == Job::Install { install(on[0], on[1], false) } else { remove(on[0]) };
    set_pointer(32512);
    with(|a| a.finish(r));
}
unsafe extern "system" fn proc(h: H, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    match m {
        0x0F => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            with(|a| if let Some(d) = &a.dib { BitBlt(dc, 0, 0, d.w, d.h, d.dc, 0, 0, SRCCOPY); });
            EndPaint(h, &ps);
        }
        0x14 => return 1,
        0x20 if lp & 0xFFFF == 1 => { set_pointer(if with(|a| a.hover.is_some()) == Some(true) { 32649 } else { 32512 }); return 1; }
        0x200 => { with(|a| a.moved(x, y)); }
        0x201 | 0x203 => if with(|a| a.down(x, y)) == Some(true) { go(h); },
        0x100 if wp == 0x1B => { DestroyWindow(h); }
        // Holding a key down must not press the button again on the next page.
        0x100 if lp & 1 << 30 == 0 || matches!(wp, 0x09 | 0x26 | 0x28) => if with(|a| a.key(wp as u32)) == Some(true) { go(h); },
        0x2E0 => {
            let r = &*(lp as *const RECT);
            with(|a| (a.s, a.dirty) = ((wp & 0xFFFF) as f32 / 96.0, true));
            SetWindowPos(h, 0, r.l, r.t, r.r - r.l, r.b - r.t, 0x14);
        }
        0x02 => PostQuitMessage(0),
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

pub fn run(job: Job, line: &str) {
    let (silent, copy) = (has(line, "/S"), has(line, "/copy"));
    if job == Job::Remove && !copy && hand_over(silent) { return; }
    let p = places().ok();
    let had = p.as_ref().and_then(|p| p.version());
    // A first install starts with Windows unless switched off. An update keeps what was chosen.
    let on = if job == Job::Remove { [false; 2] } else { [had.is_none() || settings::starts_with_windows(), p.as_ref().is_some_and(|p| p.made_desktop())] };
    if silent {
        let r = if job == Job::Install { install(on[0], on[1], has(line, OPTIONS)) } else { remove(false) };
        if copy { hold_on(); }
        unsafe { ExitProcess(r.is_err() as u32) }
    }
    const STYLE: u32 = 0x00CA_0000;
    unsafe {
        let c = cursor_pos();
        let (_, work, s) = monitor_at(c.x, c.y);
        let class = w("StixSetup");
        let load = |metric: i32| { let n = GetSystemMetrics(metric); LoadImageW(inst(), 1, 1, n, n, 0) };
        RegisterClassExW(&WNDCLASSEXW { size: 80, proc_: Some(proc), inst: inst(), name: class.as_ptr(), icon: load(11), icon_sm: load(49), ..Default::default() });
        let mut r = RECT { l: 0, t: 0, r: (W as f32 * s) as i32, b: (height(job) as f32 * s) as i32 };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, (96.0 * s) as u32);
        let (ww, hh) = (r.r - r.l, r.b - r.t);
        let title = if job == Job::Install { format!("{NAME} setup") } else { format!("Remove {NAME}") };
        let h = CreateWindowExW(0, class.as_ptr(), w(&title).as_ptr(), STYLE, (work.l + work.r - ww) / 2, (work.t + work.b - hh) / 2, ww, hh, 0, 0, inst(), null_mut());
        title_bar(h);
        let mut a = Setup::new(h, s, job, had, on, animations());
        a.frame(0.0);
        SETUP.with(|c| *c.borrow_mut() = Some(a));
        SetWindowPos(h, 0, 0, 0, 0, 0, 0x1 | 0x2 | 0x4 | 0x40);
        SetForegroundWindow(h);
        let (mut m, mut last) = (MSG::default(), now());
        loop {
            while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {
                if m.msg == 0x12 { if copy { hold_on(); } return; }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            let t = now();
            let busy = with(|a| a.frame(((t - last) as f32).min(0.02))).unwrap_or(false);
            last = t;
            if busy { DwmFlush(); } else { WaitMessage(); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_name_decides_what_a_launch_is_for() {
        for n in ["C:\\Users\\a\\Downloads\\Stix-Setup.exe", "D:\\stix-setup (2).exe", "StixSetup.exe"] { assert_eq!(job(n, "\"x\""), Some(Job::Install), "{n}"); }
        // A folder called setup must not turn the app into its installer.
        for n in ["C:\\Setup files\\Stix.exe", "C:\\GAMES\\Git\\Stix\\Stix.exe", "Stix (1).exe"] { assert_eq!(job(n, "\"x\""), None, "{n}"); }
        assert_eq!(job("C:\\Programs\\Stix\\Stix.exe", "\"C:\\Programs\\Stix\\Stix.exe\" /uninstall"), Some(Job::Remove));
        assert!(has("a.exe /uninstall /s", "/S") && !has("C:/S/a.exe", "/S"));
    }
    #[test]
    fn the_window_can_be_used_by_mouse_and_keyboard() {
        for j in [Job::Install, Job::Remove] {
            let mut a = Setup::new(0, 1.0, j, None, [true, false], true);
            let mid = |a: &Setup, i: usize| { let c = a.ctl(i); ((c.0 + c.2 / 2.0) as i32, (c.1 + c.3 / 2.0) as i32) };
            for i in 0..=a.button() { let (x, y) = mid(&a, i); assert_eq!(a.hit(x, y), Some(i)); }
            let (x, y) = mid(&a, 0);
            assert!(!a.down(x, y) && !a.on[0]);
            assert!(!a.key(0x09), "Tab only moves");
            // From the first switch, going back wraps around to the button.
            a.focus = 0; a.key(0x26);
            assert_eq!(a.focus, a.button());
            assert!(a.key(0x0D));
            a.finish(Err("No".into())); assert!(a.key(0x0D), "a failure can be tried again");
            a.finish(Ok(())); let (x, y) = mid(&a, 0); assert_eq!(a.hit(x, y), None, "switches are gone when done");
            let mut n = 0; while a.frame(0.01) { n += 1; assert!(n < 200); }
        }
    }
}
