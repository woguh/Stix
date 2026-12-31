//! Hand-written Win32 bindings: only what Stix uses.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]
use crate::sys::*;
use core::ffi::c_void;

pub type H = isize;
pub type PVOID = *mut c_void;
pub type WndProc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

macro_rules! zeroed { ($($t:ty),*) => { $(impl Default for $t { fn default() -> Self { unsafe { core::mem::zeroed() } } })* } }

#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct RECT { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct MSG { pub hwnd: H, pub msg: u32, pub wp: usize, pub lp: isize, pub time: u32, pub pt: POINT }
#[repr(C)] pub struct WNDCLASSEXW { pub size: u32, pub style: u32, pub proc_: Option<WndProc>, pub cls_extra: i32, pub wnd_extra: i32, pub inst: H, pub icon: H, pub cursor: H, pub bg: H, pub menu: *const u16, pub name: *const u16, pub icon_sm: H }
#[repr(C)] pub struct PAINTSTRUCT { pub hdc: H, pub erase: i32, pub rc: RECT, pub restore: i32, pub inc: i32, pub reserved: [u8; 32] }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct BITMAPINFOHEADER { pub size: u32, pub w: i32, pub h: i32, pub planes: u16, pub bpp: u16, pub compression: u32, pub image_size: u32, pub xppm: i32, pub yppm: i32, pub used: u32, pub important: u32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct MONITORINFO { pub size: u32, pub monitor: RECT, pub work: RECT, pub flags: u32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct GUID { pub a: u32, pub b: u16, pub c: u16, pub d: [u8; 8] }
#[repr(C)] pub struct NOTIFYICONDATAW { pub size: u32, pub hwnd: H, pub id: u32, pub flags: u32, pub callback: u32, pub icon: H, pub tip: [u16; 128], pub state: u32, pub state_mask: u32, pub info: [u16; 256], pub version: u32, pub info_title: [u16; 64], pub info_flags: u32, pub guid: GUID, pub balloon_icon: H }
#[repr(C)] pub struct ICONINFO { pub is_icon: i32, pub x: u32, pub y: u32, pub mask: H, pub color: H }
#[repr(C)] pub struct CURSORINFO { pub size: u32, pub flags: u32, pub cursor: H, pub pt: POINT }
#[repr(C)] pub struct OPENFILENAMEW { pub size: u32, pub owner: H, pub inst: H, pub filter: *const u16, pub custom: *mut u16, pub max_custom: u32, pub filter_index: u32, pub file: *mut u16, pub max_file: u32, pub title_out: *mut u16, pub max_title: u32, pub dir: *const u16, pub title: *const u16, pub flags: u32, pub off_file: u16, pub off_ext: u16, pub def_ext: *const u16, pub cust: isize, pub hook: isize, pub tmpl: *const u16, pub pv: isize, pub reserved: u32, pub flags_ex: u32 }
#[repr(C)] pub struct PRINTDLGW { pub size: u32, pub owner: H, pub devmode: H, pub devnames: H, pub hdc: H, pub flags: u32, pub from: u16, pub to: u16, pub min: u16, pub max: u16, pub copies: u16, pub inst: H, pub cust: isize, pub hook1: isize, pub hook2: isize, pub t1: isize, pub t2: isize, pub ht1: H, pub ht2: H }
#[repr(C)] pub struct DOCINFOW { pub size: i32, pub name: *const u16, pub output: *const u16, pub datatype: *const u16, pub ty: u32 }
#[repr(C)] pub struct GdiplusStartupInput { pub version: u32, pub cb: usize, pub no_thread: i32, pub no_codecs: i32 }
#[repr(C)] pub struct EncoderParameters { pub count: u32, pub guid: GUID, pub n: u32, pub ty: u32, pub value: *const c_void }
#[repr(C)] pub struct MENUITEMINFOW { pub size: u32, pub mask: u32, pub ty: u32, pub state: u32, pub id: u32, pub sub: H, pub on: H, pub off: H, pub data: usize, pub text: *const u16, pub cch: u32, pub bmp: H }
#[repr(C)] #[derive(Default)] pub struct MENUINFO { pub size: u32, pub mask: u32, pub style: u32, pub max: u32, pub back: H, pub help: u32, pub data: usize }
#[repr(C)] pub struct MEASUREITEM { pub ctl: u32, pub ctl_id: u32, pub id: u32, pub w: u32, pub h: u32, pub data: usize }
#[repr(C)] pub struct DRAWITEM { pub ctl: u32, pub ctl_id: u32, pub id: u32, pub action: u32, pub state: u32, pub item: H, pub dc: H, pub rc: RECT, pub data: usize }
#[repr(C)] pub struct SECURITY_ATTRIBUTES { pub size: u32, pub desc: PVOID, pub inherit: i32 }
#[repr(C)] pub struct STARTUPINFOW { pub size: u32, pub names: [usize; 3], pub place: [u32; 8], pub show: [u16; 2], pub extra: usize, pub pipes: [H; 3] }
#[repr(C)] pub struct PROCESS_INFORMATION { pub process: H, pub thread: H, pub pid: u32, pub tid: u32 }
#[repr(C)] pub struct SHELLEXECUTEINFOW { pub size: u32, pub mask: u32, pub hwnd: H, pub verb: *const u16, pub file: *const u16, pub words: *const u16, pub dir: *const u16, pub show: i32, pub inst: H, pub rest: [usize; 6] }
zeroed!(SHELLEXECUTEINFOW, STARTUPINFOW, PROCESS_INFORMATION, MENUITEMINFOW, WNDCLASSEXW, PAINTSTRUCT, NOTIFYICONDATAW, ICONINFO, CURSORINFO, OPENFILENAMEW, PRINTDLGW, DOCINFOW, GdiplusStartupInput);

#[link(name = "user32")]
#[cfg_attr(not(feature = "dev"), allow(dead_code))]
extern "system" {
    pub fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, p: PVOID) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn DestroyWindow(h: H) -> i32;
    pub fn ShowWindow(h: H, c: i32) -> i32;
    pub fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    pub fn GetWindowRect(h: H, r: *mut RECT) -> i32;
    pub fn GetClientRect(h: H, r: *mut RECT) -> i32;
    pub fn EnumWindows(f: unsafe extern "system" fn(H, isize) -> i32, p: isize) -> i32;
    pub fn IsWindowVisible(h: H) -> i32;
    pub fn IsIconic(h: H) -> i32;
    pub fn GetClassNameW(h: H, s: *mut u16, n: i32) -> i32;
    pub fn GetLayeredWindowAttributes(h: H, key: *mut u32, a: *mut u8, f: *mut u32) -> i32;
    pub fn SetForegroundWindow(h: H) -> i32;
    pub fn GetForegroundWindow() -> H;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn EnableWindow(h: H, on: i32) -> i32;
    pub fn MsgWaitForMultipleObjectsEx(n: u32, h: *const H, ms: u32, wake: u32, f: u32) -> u32;
    pub fn SetLayeredWindowAttributes(h: H, key: u32, a: u8, f: u32) -> i32;
    pub fn PeekMessageW(m: *mut MSG, h: H, a: u32, b: u32, f: u32) -> i32;
    pub fn WaitMessage() -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> isize;
    pub fn PostThreadMessageW(t: u32, m: u32, w: usize, l: isize) -> i32;
    pub fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    pub fn PostQuitMessage(c: i32);
    pub fn RegisterWindowMessageW(s: *const u16) -> u32;
    pub fn RegisterHotKey(h: H, id: i32, mods: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(h: H, id: i32) -> i32;
    pub fn GetDC(h: H) -> H;
    pub fn ReleaseDC(h: H, dc: H) -> i32;
    pub fn BeginPaint(h: H, p: *mut PAINTSTRUCT) -> H;
    pub fn EndPaint(h: H, p: *const PAINTSTRUCT) -> i32;
    pub fn InvalidateRect(h: H, r: *const RECT, e: i32) -> i32;
    pub fn GetSystemMetrics(i: i32) -> i32;
    pub fn SystemParametersInfoW(a: u32, b: u32, p: PVOID, f: u32) -> i32;
    pub fn GetCursorPos(p: *mut POINT) -> i32;
    pub fn GetCursorInfo(p: *mut CURSORINFO) -> i32;
    pub fn GetIconInfo(i: H, p: *mut ICONINFO) -> i32;
    pub fn DestroyIcon(i: H) -> i32;
    pub fn DrawIconEx(dc: H, x: i32, y: i32, i: H, w: i32, h: i32, step: u32, br: H, f: u32) -> i32;
    pub fn LoadCursorW(i: H, n: usize) -> H;
    pub fn SetCursor(c: H) -> H;
    pub fn SetCapture(h: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn GetKeyState(v: i32) -> i16;
    pub fn MapVirtualKeyW(c: u32, t: u32) -> u32;
    pub fn GetKeyNameTextW(l: i32, s: *mut u16, n: i32) -> i32;
    pub fn SetTimer(h: H, id: usize, ms: u32, p: usize) -> usize;
    pub fn KillTimer(h: H, id: usize) -> i32;
    pub fn MonitorFromPoint(p: POINT, f: u32) -> H;
    pub fn EnumDisplayMonitors(d: H, r: *const RECT, f: unsafe extern "system" fn(H, H, *const RECT, isize) -> i32, p: isize) -> i32;
    pub fn ValidateRect(h: H, r: *const RECT) -> i32;
    pub fn GetMonitorInfoW(m: H, i: *mut MONITORINFO) -> i32;
    pub fn SetProcessDpiAwarenessContext(c: isize) -> i32;
    pub fn AdjustWindowRectExForDpi(r: *mut RECT, s: u32, m: i32, ex: u32, dpi: u32) -> i32;
    pub fn DrawTextW(dc: H, s: *const u16, n: i32, r: *mut RECT, f: u32) -> i32;
    pub fn CreatePopupMenu() -> H;
    pub fn InsertMenuItemW(m: H, at: u32, by: i32, i: *const MENUITEMINFOW) -> i32;
    pub fn SetMenuInfo(m: H, i: *const MENUINFO) -> i32;
    pub fn LoadImageW(i: H, n: usize, t: u32, w: i32, h: i32, f: u32) -> H;
    pub fn TrackPopupMenu(m: H, f: u32, x: i32, y: i32, r: i32, h: H, rc: *const RECT) -> i32;
    pub fn DestroyMenu(m: H) -> i32;
    pub fn AddClipboardFormatListener(h: H) -> i32;
    pub fn RemoveClipboardFormatListener(h: H) -> i32;
    pub fn GetClipboardOwner() -> H;
    pub fn EnumClipboardFormats(f: u32) -> u32;
    pub fn EndMenu() -> i32;
    pub fn RegisterClipboardFormatW(n: *const u16) -> u32;
    pub fn OpenClipboard(h: H) -> i32;
    pub fn GetClipboardData(f: u32) -> H;
    pub fn CreateWindowStationW(n: *const u16, f: u32, a: u32, s: PVOID) -> H;
    pub fn SetProcessWindowStation(h: H) -> i32;
    pub fn CreateDesktopW(n: *const u16, d: *const u16, m: PVOID, f: u32, a: u32, s: PVOID) -> H;
    pub fn SetThreadDesktop(h: H) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(f: u32, h: H) -> H;
    pub fn CloseClipboard() -> i32;
    pub fn FindWindowW(c: *const u16, n: *const u16) -> H;
    pub fn GetWindowThreadProcessId(h: H, pid: *mut u32) -> u32;
    pub fn GetWindowLongPtrW(h: H, i: i32) -> isize;
    pub fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize;
    pub fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize;
    pub fn MessageBoxW(h: H, t: *const u16, c: *const u16, f: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn GetObjectW(h: H, n: i32, out: PVOID) -> i32;
    pub fn CreateCompatibleDC(dc: H) -> H;
    pub fn DeleteDC(dc: H) -> i32;
    pub fn CreateDIBSection(dc: H, bi: *const BITMAPINFOHEADER, u: u32, bits: *mut PVOID, sec: H, off: u32) -> H;
    pub fn CreateSolidBrush(c: u32) -> H;
    pub fn SelectObject(dc: H, o: H) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn BitBlt(d: H, x: i32, y: i32, w: i32, h: i32, s: H, sx: i32, sy: i32, rop: u32) -> i32;
    pub fn StretchBlt(d: H, x: i32, y: i32, w: i32, h: i32, s: H, sx: i32, sy: i32, sw: i32, sh: i32, rop: u32) -> i32;
    pub fn SetStretchBltMode(d: H, m: i32) -> i32;
    pub fn StretchDIBits(d: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, bits: *const c_void, bi: *const BITMAPINFOHEADER, u: u32, rop: u32) -> i32;
    pub fn PatBlt(d: H, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn CreateFontW(h: i32, w: i32, e: i32, o: i32, wt: i32, i: u32, u: u32, s: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, n: *const u16) -> H;
    pub fn SetTextColor(d: H, c: u32) -> u32;
    pub fn SetBkMode(d: H, m: i32) -> i32;
    pub fn GetDeviceCaps(d: H, i: i32) -> i32;
    pub fn StartDocW(d: H, i: *const DOCINFOW) -> i32;
    pub fn EndDoc(d: H) -> i32;
    pub fn StartPage(d: H) -> i32;
    pub fn EndPage(d: H) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(n: *const u16) -> H;
    pub fn GetProcAddress(m: H, n: *const u8) -> H;
    pub fn GetModuleFileNameW(h: H, s: *mut u16, n: u32) -> u32;
    pub fn GetLastError() -> u32;
    pub fn SetDefaultDllDirectories(f: u32) -> i32;
    pub fn CreateMutexW(a: PVOID, o: i32, n: *const u16) -> H;
    pub fn GlobalAlloc(f: u32, n: usize) -> H;
    pub fn GlobalLock(h: H) -> PVOID;
    pub fn GlobalUnlock(h: H) -> i32;
    pub fn GlobalFree(h: H) -> H;
    pub fn GetProcessHeap() -> H;
    pub fn HeapAlloc(h: H, f: u32, n: usize) -> *mut u8;
    pub fn HeapReAlloc(h: H, f: u32, p: *mut u8, n: usize) -> *mut u8;
    pub fn HeapFree(h: H, f: u32, p: *mut u8) -> i32;
    pub fn ExitProcess(c: u32) -> !;
    pub fn QueryPerformanceCounter(t: *mut i64) -> i32;
    pub fn QueryPerformanceFrequency(t: *mut i64) -> i32;
    pub fn CreateThread(a: PVOID, s: usize, f: unsafe extern "system" fn(PVOID) -> u32, p: PVOID, c: u32, id: *mut u32) -> H;
    pub fn CloseHandle(h: H) -> i32;
    pub fn CreateFileW(n: *const u16, a: u32, s: u32, sa: PVOID, d: u32, f: u32, t: H) -> H;
    pub fn ReadFile(h: H, b: *mut u8, n: u32, got: *mut u32, o: PVOID) -> i32;
    pub fn WriteFile(h: H, b: *const u8, n: u32, put: *mut u32, o: PVOID) -> i32;
    pub fn GetEnvironmentVariableW(n: *const u16, b: *mut u16, size: u32) -> u32;
    pub fn GetFileAttributesW(n: *const u16) -> u32;
    pub fn GetFileSizeEx(h: H, n: *mut i64) -> i32;
    pub fn MoveFileExW(a: *const u16, b: *const u16, f: u32) -> i32;
    pub fn DeleteFileW(n: *const u16) -> i32;
    pub fn RemoveDirectoryW(n: *const u16) -> i32;
    pub fn GetTempPathW(n: u32, b: *mut u16) -> u32;
    pub fn GetCommandLineW() -> *const u16;
    pub fn OpenProcess(a: u32, inherit: i32, pid: u32) -> H;
    pub fn QueryFullProcessImageNameW(h: H, f: u32, b: *mut u16, n: *mut u32) -> i32;
    pub fn CreateProcessW(app: *const u16, line: *mut u16, pa: PVOID, ta: PVOID, inherit: i32, f: u32, env: PVOID, dir: *const u16, start: *const STARTUPINFOW, out: *mut PROCESS_INFORMATION) -> i32;
    pub fn WaitForSingleObject(h: H, ms: u32) -> u32;
    pub fn TerminateProcess(h: H, code: u32) -> i32;
    pub fn HeapSetInformation(heap: H, what: u32, p: *const u32, n: usize) -> i32;
    pub fn CreateFileMappingW(f: H, sa: PVOID, prot: u32, hi: u32, lo: u32, name: *const u16) -> H;
    pub fn MapViewOfFile(m: H, access: u32, hi: u32, lo: u32, n: usize) -> PVOID;
    pub fn UnmapViewOfFile(p: PVOID) -> i32;
    pub fn Sleep(ms: u32);
    pub fn IsProcessorFeaturePresent(f: u32) -> i32;
    pub fn GetLocalTime(t: *mut [u16; 8]);
    pub fn GetSystemTimeAsFileTime(t: *mut u64);
}
#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(m: u32, d: *const NOTIFYICONDATAW) -> i32;
    pub fn ShellExecuteExW(p: *mut SHELLEXECUTEINFOW) -> i32;
    pub fn ShellExecuteW(h: H, op: *const u16, f: *const u16, p: *const u16, d: *const u16, s: i32) -> isize;
    pub fn SHCreateDirectoryExW(h: H, p: *const u16, a: *const c_void) -> i32;
    pub fn SHGetFolderPathW(h: H, id: i32, t: H, f: u32, out: *mut u16) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    pub fn RegSetKeyValueW(k: isize, sub: *const u16, v: *const u16, ty: u32, d: *const c_void, n: u32) -> i32;
    pub fn RegDeleteTreeW(k: isize, sub: *const u16) -> i32;
    pub fn RegDeleteKeyValueW(k: isize, sub: *const u16, v: *const u16) -> i32;
    pub fn RegGetValueW(k: isize, sub: *const u16, v: *const u16, f: u32, ty: *mut u32, d: PVOID, n: *mut u32) -> i32;
}
#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmFlush() -> i32;
    pub fn DwmSetWindowAttribute(h: H, a: u32, p: *const c_void, n: u32) -> i32;
    pub fn DwmGetWindowAttribute(h: H, a: u32, p: PVOID, n: u32) -> i32;
}
#[link(name = "shcore")]
extern "system" { pub fn GetDpiForMonitor(m: H, t: i32, x: *mut u32, y: *mut u32) -> i32; }
#[link(name = "comdlg32")]
extern "system" {
    pub fn GetSaveFileNameW(o: *mut OPENFILENAMEW) -> i32;
    pub fn PrintDlgW(p: *mut PRINTDLGW) -> i32;
}
#[link(name = "winhttp")]
extern "system" {
    pub fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, f: u32) -> PVOID;
    pub fn WinHttpSetTimeouts(h: PVOID, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    pub fn WinHttpConnect(s: PVOID, host: *const u16, port: u16, r: u32) -> PVOID;
    pub fn WinHttpOpenRequest(c: PVOID, verb: *const u16, path: *const u16, ver: *const u16, from: *const u16, types: *const *const u16, f: u32) -> PVOID;
    pub fn WinHttpSetOption(h: PVOID, o: u32, v: *const c_void, n: u32) -> i32;
    pub fn WinHttpSendRequest(r: PVOID, head: *const u16, n: u32, body: *const c_void, bn: u32, total: u32, ctx: usize) -> i32;
    pub fn WinHttpReceiveResponse(r: PVOID, x: PVOID) -> i32;
    pub fn WinHttpQueryHeaders(r: PVOID, what: u32, name: *const u16, out: PVOID, n: *mut u32, i: *mut u32) -> i32;
    pub fn WinHttpReadData(r: PVOID, b: *mut u8, n: u32, got: *mut u32) -> i32;
    pub fn WinHttpCloseHandle(h: PVOID) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    pub fn CoInitializeEx(p: PVOID, f: u32) -> i32;
    pub fn CoCreateInstance(c: *const GUID, o: PVOID, ctx: u32, i: *const GUID, out: *mut PVOID) -> i32;
    pub fn CoTaskMemFree(p: PVOID);
    pub fn CreateStreamOnHGlobal(g: H, free: i32, out: *mut Obj) -> i32;
    pub fn GetHGlobalFromStream(s: Obj, out: *mut H) -> i32;
}
#[link(name = "gdiplus")]
extern "system" {
    pub fn GdiplusStartup(t: *mut usize, i: *const GdiplusStartupInput, o: PVOID) -> i32;
    pub fn GdiplusShutdown(t: usize);
    pub fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, fmt: i32, bits: *const u8, out: *mut PVOID) -> i32;
    pub fn GdipSaveImageToFile(i: PVOID, f: *const u16, c: *const GUID, p: *const EncoderParameters) -> i32;
    pub fn GdipSaveImageToStream(i: PVOID, s: Obj, c: *const GUID, p: *const EncoderParameters) -> i32;
    pub fn GdipDisposeImage(i: PVOID) -> i32;
}

pub const SRCCOPY: u32 = 0x00CC0020;
pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;

/// UTF-16, NUL-terminated.
/// A Windows object, and a call to one of its functions by position.
pub type Obj = *mut *const usize;
macro_rules! com { ($o:expr, $i:expr, ($($t:ty),*), $($a:expr),*) => { core::mem::transmute::<usize, unsafe extern "system" fn(Obj $(, $t)*) -> i32>(*(*$o).add($i))($o $(, $a)*) } }
pub(crate) use com;

/// Whether the user lets Windows animate things.
pub fn animations() -> bool { let mut on = 1i32; unsafe { SystemParametersInfoW(0x1042, 0, &mut on as *mut _ as PVOID, 0); } on != 0 }
/// Colors a title bar to match the window under it.
pub fn title_bar(h: H) {
    use crate::raster::{DEEP, PLUM, WHITE};
    for (what, v) in [(20, 1), (35, bgr(PLUM)), (36, bgr(WHITE)), (34, bgr(DEEP))] { unsafe { DwmSetWindowAttribute(h, what, &v as *const u32 as _, 4); } }
}

pub fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
pub fn from_w(s: &[u16]) -> String { String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]) }
pub fn put_w(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    let mut i = 0;
    for c in s.encode_utf16().take(n) { dst[i] = c; i += 1; }
    dst[i] = 0;
}
pub fn bmi(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER { size: 40, w, h, planes: 1, bpp: 32, ..Default::default() }
}
/// Windows stores colors the other way round.
pub fn bgr(c: u32) -> u32 { (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF }
/// Shows a system pointer, or none for 0.
pub fn set_pointer(id: usize) { unsafe { SetCursor(if id == 0 { 0 } else { LoadCursorW(0, id) }); } }
pub fn key_down(vk: i32) -> bool { unsafe { GetKeyState(vk) < 0 } }
pub fn inst() -> H { unsafe { GetModuleHandleW(core::ptr::null()) } }
pub fn cursor_pos() -> POINT { let mut p = POINT::default(); unsafe { GetCursorPos(&mut p); } p }

/// Every screen, on the desktop's own coordinates.
pub fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn add(_: H, _: H, r: *const RECT, out: isize) -> i32 { (*(out as *mut Vec<RECT>)).push(*r); 1 }
    let mut v = Vec::new();
    unsafe { EnumDisplayMonitors(0, core::ptr::null(), add, &mut v as *mut Vec<RECT> as isize); }
    v
}
/// How far Windows rounds a window's corners, in pixels of an unscaled screen.
unsafe fn rounding(h: H) -> i32 {
    // What the window asked for: 0 leaves it to Windows, 1 is square, 2 round, 3 a little round.
    // Before Windows 11 there is no answer, and nothing is round.
    let mut asked = 0u32;
    if DwmGetWindowAttribute(h, 33, &mut asked as *mut _ as PVOID, 4) != 0 { return 0; }
    let style = GetWindowLongPtrW(h, -16);
    // Left to Windows, only windows with a frame are round. No maximized one is.
    let round = match asked { 0 if style & 0x4_0000 != 0 || style & 0xC0_0000 == 0xC0_0000 => 8, 2 => 8, 3 => 4, _ => 0 };
    if round == 0 || style & 0x100_0000 != 0 { return 0; }
    // Nor is one that is snapped to a side. Older versions of Windows can't tell.
    let snapped = GetProcAddress(GetModuleHandleW(w("user32.dll").as_ptr()), c"IsWindowArranged".as_ptr() as _);
    if snapped != 0 && core::mem::transmute::<isize, unsafe extern "system" fn(H) -> i32>(snapped)(h) != 0 { return 0; }
    round
}
/// Where every window that can be seen is and how far its corners are rounded, the topmost first,
/// without the desktop itself and `skip`.
pub fn windows(skip: H) -> Vec<(RECT, f32)> {
    unsafe extern "system" fn add(h: H, out: isize) -> i32 {
        let (skip, out) = &mut *(out as *mut (H, Vec<(RECT, f32)>));
        if h == *skip || IsWindowVisible(h) == 0 || IsIconic(h) != 0 { return 1; }
        let style = GetWindowLongPtrW(h, -20);
        // Some are there but can't be seen: hidden by Windows, let clicks through, or are see-through.
        let mut hidden = 0u32;
        DwmGetWindowAttribute(h, 14, &mut hidden as *mut _ as PVOID, 4);
        let (mut key, mut alpha, mut flags) = (0, 255, 0);
        if style & 0x8_0000 != 0 { GetLayeredWindowAttributes(h, &mut key, &mut alpha, &mut flags); }
        if hidden != 0 || style & 0x20 != 0 || (flags & 2 != 0 && alpha == 0) { return 1; }
        let mut name = [0u16; 16];
        GetClassNameW(h, name.as_mut_ptr(), 16);
        if matches!(from_w(&name).as_str(), "Progman" | "WorkerW") { return 1; }
        // What is seen of it, without the invisible border that Windows puts around for resizing.
        let mut r = RECT::default();
        if DwmGetWindowAttribute(h, 9, &mut r as *mut _ as PVOID, 16) != 0 { GetWindowRect(h, &mut r); }
        if r.r - r.l < 16 || r.b - r.t < 16 { return 1; }
        let mut round = rounding(h) as f32;
        if round > 0.0 {
            // The outermost line of a rounded window is half see-through, so what is behind it shows.
            let mut rim = 1i32;
            if DwmGetWindowAttribute(h, 37, &mut rim as *mut _ as PVOID, 4) != 0 { rim = 1; }
            round = round * monitor_at((r.l + r.r) / 2, (r.t + r.b) / 2).2 - rim as f32;
            r = RECT { l: r.l + rim, t: r.t + rim, r: r.r - rim, b: r.b - rim };
        }
        out.push((r, round.max(0.0)));
        1
    }
    let mut v = (skip, Vec::new());
    unsafe { EnumWindows(add, &mut v as *mut (H, Vec<(RECT, f32)>) as isize); }
    v.1
}
/// The monitor holding a screen point: (whole area, work area, scale).
pub fn monitor_at(x: i32, y: i32) -> (RECT, RECT, f32) {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, 2);
        let mut i = MONITORINFO { size: 40, ..Default::default() };
        GetMonitorInfoW(m, &mut i);
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, 0, &mut dx, &mut dy);
        (i.monitor, i.work, dx as f32 / 96.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    #[test]
    fn struct_sizes_match_the_64_bit_windows_abi() {
        assert_eq!(size_of::<NOTIFYICONDATAW>(), 976);
        assert_eq!(size_of::<OPENFILENAMEW>(), 152);
        assert_eq!(size_of::<PRINTDLGW>(), 120);
        assert_eq!(size_of::<WNDCLASSEXW>(), 80);
        assert_eq!(size_of::<PAINTSTRUCT>(), 72);
        assert_eq!(size_of::<ICONINFO>(), 32);
        assert_eq!(size_of::<CURSORINFO>(), 24);
        assert_eq!(size_of::<MSG>(), 48);
        assert_eq!(size_of::<MENUITEMINFOW>(), 80);
        assert_eq!(size_of::<MENUINFO>(), 40);
        assert_eq!(size_of::<DRAWITEM>(), 64);
        assert_eq!(size_of::<EncoderParameters>(), 40);
    }
}
