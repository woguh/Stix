//! Where pictures go: clipboard, files, the printer.
use crate::{gfx::Image, helper, raster::WHITE, sys::*, win::*};
use core::ptr::null;

/// Opens the clipboard, which another program can hold for a moment.
unsafe fn clipboard(hwnd: H) -> bool { (0..100).any(|i| OpenClipboard(hwnd) != 0 || { Sleep(if i < 20 { 5 } else { 10 }); false }) }
/// Whether Print Screen was just pressed over an app that Windows keeps Stix away from. Keys pressed
/// in an app with administrator rights, such as Task Manager, are hidden from ordinary ones, so the
/// shortcut never arrives. Windows then takes its own picture: all screens, belonging to no app.
pub fn windows_took_it(hwnd: H) -> bool {
    unsafe {
        if GetClipboardOwner() != 0 || !out_of_reach(GetForegroundWindow()) || !clipboard(hwnd) { return false; }
        // The start of a BITMAP: type and width, then height.
        let mut b = [0i64; 4];
        let all = EnumClipboardFormats(0) == 2 && GetObjectW(GetClipboardData(2), 32, b.as_mut_ptr() as PVOID) != 0
            && ((b[0] >> 32) as i32, b[1] as i32) == (GetSystemMetrics(78), GetSystemMetrics(79));
        CloseClipboard();
        all
    }
}
/// Whether a window belongs to an app with more rights than Stix has.
unsafe fn out_of_reach(h: H) -> bool {
    let mut pid = 0;
    if h == 0 || GetWindowThreadProcessId(h, &mut pid) == 0 { return false; }
    let p = OpenProcess(0x10, 0, pid);
    if p != 0 { CloseHandle(p); }
    p == 0
}

/// Puts a picture on the clipboard. False if another program would not let go of it. One with
/// rounded corners takes a moment longer, so that is best left to another thread.
pub fn copy(hwnd: H, img: &Image) -> bool {
    if !img.cut() { return copy_with(hwnd, img, 0); }
    match helper::ask("copy", 0, &[&img.w.to_le_bytes(), &img.h.to_le_bytes(), bytes(img)], false) { Ok(Some(a)) => !a.is_empty(), _ => copy_with(hwnd, &img.on(0), 0) }
}
/// Offers the picture twice: as a PNG, which keeps the corners see-through, and with black ones for
/// apps that don't take that.
#[inline(never)]
pub fn copy_round(img: &Image) -> bool {
    unsafe {
        // The clipboard wants to belong to a window.
        let h = CreateWindowExW(0, w("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, -3, 0, inst(), core::ptr::null_mut());
        copy_with(h, &img.on(0), encode(img).unwrap_or(0))
    }
}
/// A picture as a PNG file in memory.
unsafe fn encode(img: &Image) -> Option<H> {
    let (mut s, mut g): (Obj, H) = (core::ptr::null_mut(), 0);
    if CreateStreamOnHGlobal(0, 0, &mut s) != 0 { return None; }
    let ok = gdiplus(img, |b| GdipSaveImageToStream(b, s, &codec(PNG), null())) == Some(0) && GetHGlobalFromStream(s, &mut g) == 0;
    com!(s, 2, (),);
    ok.then_some(g)
}
/// `png` may be 0. Either way it is the clipboard's from here on.
fn copy_with(hwnd: H, img: &Image, png: H) -> bool {
    unsafe {
        let n = img.px.len() * 4;
        let g = GlobalAlloc(2, 40 + n);
        if g == 0 { return false; }
        let p = GlobalLock(g) as *mut u8;
        *(p as *mut BITMAPINFOHEADER) = BITMAPINFOHEADER { image_size: n as u32, ..bmi(img.w, img.h) };
        // Clipboard bitmaps are stored bottom row first.
        let row = img.w as usize;
        for (i, r) in img.px.chunks(row).rev().enumerate() { core::ptr::copy_nonoverlapping(r.as_ptr() as *const u8, p.add(40 + i * row * 4), row * 4); }
        GlobalUnlock(g);
        let ok = clipboard(hwnd) && {
            EmptyClipboard();
            // The better one comes first, because apps take the first they know.
            if png != 0 { SetClipboardData(RegisterClipboardFormatW(w("PNG").as_ptr()), png); }
            let ok = SetClipboardData(8, g) != 0;
            CloseClipboard();
            ok
        };
        if !ok { GlobalFree(g); }
        ok
    }
}

pub fn file_name(jpg: bool) -> String {
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(&mut t); }
    format!("Stix {:04}-{:02}-{:02} at {:02}.{:02}.{:02}.{}", t[0], t[1], t[3], t[4], t[5], t[6], if jpg { "jpg" } else { "png" })
}
/// A path in `dir` that does not exist yet.
pub fn free_path(dir: &str, name: &str) -> String {
    let p = format!("{dir}\\{name}");
    if !exists(&p) { return p; }
    let (stem, ext) = name.rsplit_once('.').unwrap();
    (2..).map(|i| format!("{dir}\\{stem} ({i}).{ext}")).find(|p| !exists(p)).unwrap()
}

pub fn ask_path(owner: H, dir: &str, jpg: bool) -> Option<String> {
    helper::ask("path", owner, &[if jpg { b"jpg\n" } else { b"png\n" }, dir.as_bytes()], true).map_or_else(|_| ask_path_here(owner, dir, jpg), as_text)
}
fn as_text(b: Option<Vec<u8>>) -> Option<String> { String::from_utf8(b?).ok() }
#[inline(never)]
pub fn ask_path_here(owner: H, dir: &str, jpg: bool) -> Option<String> {
    let mut file = [0u16; 1024];
    put_w(&mut file, &file_name(jpg));
    let filter: Vec<u16> = "PNG picture\0*.png\0JPEG picture\0*.jpg;*.jpeg\0\0".encode_utf16().collect();
    make_dirs(dir);
    let (dir, ext) = (w(dir), w(if jpg { "jpg" } else { "png" }));
    let mut o = OPENFILENAMEW { size: 152, owner, filter: filter.as_ptr(), filter_index: 1 + jpg as u32, file: file.as_mut_ptr(), max_file: 1024, dir: dir.as_ptr(), def_ext: ext.as_ptr(),
        flags: 0x2 | 0x800 | 0x8 | 0x80000 | 0x4, ..Default::default() };
    unsafe { CoInitializeEx(core::ptr::null_mut(), 2); }
    if unsafe { GetSaveFileNameW(&mut o) } == 0 { return None; }
    Some(from_w(&file))
}

/// If a helper starts but ends without a word, the picture is saved from here, so it can't get lost.
pub fn save(path: &str, img: &Image) -> Result<(), String> {
    let e = helper::ask("save", 0, &[&(path.len() as u32).to_le_bytes(), path.as_bytes(), &img.w.to_le_bytes(), &img.h.to_le_bytes(), bytes(img)], false);
    match as_text(e.ok().flatten()) { Some(e) if e.is_empty() => Ok(()), Some(e) => Err(e), None => save_here(path, img) }
}
fn bytes(img: &Image) -> &[u8] { unsafe { core::slice::from_raw_parts(img.px.as_ptr() as *const u8, img.px.len() * 4) } }
const PNG: u32 = 0x557CF406;
const JPG: u32 = 0x557CF401;
const fn codec(n: u32) -> GUID { GUID { a: n, b: 0x1A04, c: 0x11D3, d: [0x9A, 0x73, 0, 0, 0xF8, 0x1E, 0xF3, 0x2E] } }
/// Lends a picture to Windows' encoder. `None` if that would not start.
unsafe fn gdiplus(img: &Image, f: impl FnOnce(PVOID) -> i32) -> Option<i32> {
    let (mut token, mut bmp) = (0usize, core::ptr::null_mut());
    let start = GdiplusStartupInput { version: 1, ..Default::default() };
    if GdiplusStartup(&mut token, &start, core::ptr::null_mut()) != 0 { return None; }
    // Only a cut picture has see-through pixels, so only there does the encoder look for them.
    let mut st = GdipCreateBitmapFromScan0(img.w, img.h, img.w * 4, if img.cut() { 0x26200A } else { 0x22009 }, img.px.as_ptr() as *const u8, &mut bmp);
    if st == 0 { st = f(bmp); GdipDisposeImage(bmp); }
    GdiplusShutdown(token);
    Some(st)
}
#[inline(never)]
pub fn save_here(path: &str, img: &Image) -> Result<(), String> {
    let dir = parent(path);
    if !make_dirs(dir) { return Err(format!("Stix can't create {dir}. Pick another folder.")); }
    const QUALITY: GUID = GUID { a: 0x1D5BE4B5, b: 0xFA4A, c: 0x452D, d: [0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB] };
    let jpg = path.rsplit('.').next().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    // A JPG can't be see-through, so its corners are black.
    let flat = (jpg && img.cut()).then(|| img.on(0));
    let q = 93u32;
    let ep = EncoderParameters { count: 1, guid: QUALITY, n: 1, ty: 4, value: &q as *const _ as _ };
    match unsafe { gdiplus(flat.as_ref().unwrap_or(img), |b| GdipSaveImageToFile(b, w(path).as_ptr(), &codec(if jpg { JPG } else { PNG }), if jpg { &ep } else { null() })) } {
        Some(0) => Ok(()),
        Some(_) => Err(format!("Windows can't write to {dir}. Pick another folder.")),
        None => Err("Windows could not start its picture encoder.".into()),
    }
}

pub fn print(img: &Image) -> Result<(), String> {
    match helper::ask("print", 0, &[&img.w.to_le_bytes(), &img.h.to_le_bytes(), bytes(img)], true) { Err(_) => print_here(img), Ok(e) => as_text(e).filter(|e| !e.is_empty()).map_or(Ok(()), Err) }
}
#[inline(never)]
pub fn print_here(img: &Image) -> Result<(), String> {
    let flat = img.cut().then(|| img.on(WHITE));
    let img = flat.as_ref().unwrap_or(img);
    unsafe {
        // Return a device context, hide "Selection" and "Pages".
        let mut p = PRINTDLGW { size: 120, flags: 0x100 | 0x4 | 0x8 | 0x40000, copies: 1, ..Default::default() };
        if PrintDlgW(&mut p) == 0 || p.hdc == 0 { return Ok(()); }
        let (pw, ph) = (GetDeviceCaps(p.hdc, 8), GetDeviceCaps(p.hdc, 10));
        let dpi = GetDeviceCaps(p.hdc, 88) as f32;
        // Actual size at 96 dpi, shrunk to fit the page if needed.
        let k = (dpi / 96.0).min(pw as f32 / img.w as f32).min(ph as f32 / img.h as f32);
        let (dw, dh) = ((img.w as f32 * k) as i32, (img.h as f32 * k) as i32);
        let name = w("Stix screenshot");
        let di = DOCINFOW { size: core::mem::size_of::<DOCINFOW>() as i32, name: name.as_ptr(), ..Default::default() };
        let mut ok = StartDocW(p.hdc, &di) > 0;
        if ok {
            StartPage(p.hdc);
            SetStretchBltMode(p.hdc, 4);
            ok = StretchDIBits(p.hdc, (pw - dw) / 2, 0, dw, dh, 0, 0, img.w, img.h, img.px.as_ptr() as _, &bmi(img.w, -img.h), 0, SRCCOPY) > 0;
            EndPage(p.hdc);
            EndDoc(p.hdc);
        }
        DeleteDC(p.hdc);
        for h in [p.devmode, p.devnames] { if h != 0 { GlobalFree(h); } }
        if ok { Ok(()) } else { Err("The printer did not accept the picture. Check that it is on and connected.".into()) }
    }
}

/// The modern folder picker.
pub fn pick_folder(owner: H) -> Option<String> { helper::ask("folder", owner, &[], true).map_or_else(|_| pick_folder_here(owner), as_text) }
#[inline(never)]
pub fn pick_folder_here(owner: H) -> Option<String> {
    const CLSID: GUID = GUID { a: 0xDC1C5A9C, b: 0xE88A, c: 0x4DDE, d: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7] };
    const IID: GUID = GUID { a: 0xD57C7288, b: 0xD4AD, c: 0x4768, d: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60] };
    unsafe {
        CoInitializeEx(core::ptr::null_mut(), 2);
        let mut d: Obj = core::ptr::null_mut();
        if CoCreateInstance(&CLSID, core::ptr::null_mut(), 1, &IID, &mut d as *mut _ as *mut PVOID) != 0 { return None; }
        let mut out = None;
        com!(d, 9, (u32), 0x20 | 0x40 | 0x800); // pick folders, real paths only
        if com!(d, 3, (H), owner) == 0 {
            let mut item: Obj = core::ptr::null_mut();
            if com!(d, 20, (*mut Obj), &mut item) == 0 {
                let mut s: *mut u16 = core::ptr::null_mut();
                if com!(item, 5, (u32, *mut *mut u16), 0x80058000, &mut s) == 0 && !s.is_null() {
                    out = Some(take_com_text(s));
                }
                com!(item, 2, (),);
            }
        }
        com!(d, 2, (),);
        out
    }
}

pub fn open_url(u: &str) { if !helper::tell("open", &[u.as_bytes()]) { open_here(u); } }
#[inline(never)]
pub fn open_here(u: &str) {
    let (verb, file) = (w("open"), w(u));
    unsafe {
        CoInitializeEx(core::ptr::null_mut(), 2);
        // Finished before it returns, because a helper ends right after.
        ShellExecuteExW(&mut SHELLEXECUTEINFOW { size: 112, mask: 0x100, verb: verb.as_ptr(), file: file.as_ptr(), show: 1, ..Default::default() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saves_png_and_jpg_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("stix-test-{}", std::process::id()));
        let d = dir.to_string_lossy().to_string();
        let img = Image { w: 3, h: 2, px: vec![0xFF9922D2; 6] };
        for (n, magic) in [("a.png", &b"\x89PNG"[..]), ("a.jpg", &b"\xFF\xD8\xFF"[..])] {
            let p = free_path(&d, n);
            save(&p, &img).unwrap();
            assert!(std::fs::read(&p).unwrap().starts_with(magic));
            assert_ne!(free_path(&d, n), p);
        }
        // Cut corners stay see-through in a PNG, and turn black in a JPG.
        let file = |n: &str, img: &Image| { let p = free_path(&d, n); save(&p, img).unwrap(); std::fs::read(&p).unwrap() };
        let round = Image { w: 3, h: 2, px: vec![0, 0x809922D2, 0xFF9922D2, 0xFF9922D2, 0xFF9922D2, 0xFF9922D2] };
        assert_ne!(file("c.png", &round), file("c.png", &round.on(WHITE)));
        assert_eq!(file("c.jpg", &round), file("c.jpg", &round.on(0)));
        assert_ne!(file("c.jpg", &round), file("c.jpg", &round.on(WHITE)));
        assert_eq!(round.on(0).px[0], 0xFF00_0000);
        assert!(save("Q:\\nope\\x.png", &img).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
