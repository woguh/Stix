//! The few things Stix needs from a runtime, taken straight from Windows. The normal build has no
//! standard library; tests and the `dev` feature use it.
use crate::win::*;
pub use alloc::{boxed::Box, format, rc::Rc, string::{String, ToString}, vec, vec::Vec};

/// A value only the interface thread touches.
#[cfg(not(any(test, feature = "dev")))]
macro_rules! local { ($n:ident: $t:ty = $v:expr) => {
    #[allow(non_camel_case_types)] struct $n { c: core::cell::RefCell<$t> }
    unsafe impl Sync for $n {}
    static $n: $n = $n { c: core::cell::RefCell::new($v) };
    #[allow(dead_code)] impl $n { fn with<R>(&self, f: impl FnOnce(&core::cell::RefCell<$t>) -> R) -> R { f(&self.c) } }
} }
#[cfg(any(test, feature = "dev"))]
macro_rules! local { ($n:ident: $t:ty = $v:expr) => { std::thread_local! { static $n: core::cell::RefCell<$t> = const { core::cell::RefCell::new($v) }; } } }
pub(crate) use local;

#[cfg(not(any(test, feature = "dev")))]
mod bare {
    use super::*;
    use core::alloc::{GlobalAlloc, Layout};
    struct Heap;
    // The process heap hands out 16-byte aligned blocks, and nothing here needs more.
    unsafe impl GlobalAlloc for Heap {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 { HeapAlloc(GetProcessHeap(), 0, l.size()) }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { HeapAlloc(GetProcessHeap(), 8, l.size()) }
        unsafe fn dealloc(&self, p: *mut u8, _: Layout) { HeapFree(GetProcessHeap(), 0, p); }
        unsafe fn realloc(&self, p: *mut u8, _: Layout, n: usize) -> *mut u8 { HeapReAlloc(GetProcessHeap(), 0, p, n) }
    }
    #[global_allocator] static HEAP: Heap = Heap;
    #[panic_handler] fn panic(_: &core::panic::PanicInfo) -> ! { unsafe { ExitProcess(101) } }
    #[no_mangle] static _fltused: i32 = 0;
    // Asked about crashes that pass through Rust code. Nothing here ever catches one, so the answer
    // is always "keep looking", and Microsoft's C++ exception code can stay out of the app.
    #[no_mangle] extern "C" fn __CxxFrameHandler3() -> i32 { 1 }
    #[no_mangle] pub extern "system" fn mainCRTStartup() -> ! { crate::start(); unsafe { ExitProcess(0) } }
    // Static helpers only (memcpy and friends), so there is no runtime DLL to install.
    #[link(name = "libvcruntime")] extern "C" {}
}

/// Seconds on a steady clock.
pub fn now() -> f64 {
    let (mut t, mut f) = (0i64, 0i64);
    unsafe { QueryPerformanceCounter(&mut t); QueryPerformanceFrequency(&mut f); }
    t as f64 / f as f64
}
/// Seconds since 1970.
pub fn unix_time() -> i64 {
    let mut t = 0u64;
    unsafe { GetSystemTimeAsFileTime(&mut t); }
    (t / 10_000_000) as i64 - 11_644_473_600
}
/// Runs `f` on its own thread. False if Windows would not start one.
pub fn spawn(f: Box<dyn FnOnce()>) -> bool {
    unsafe extern "system" fn run(p: PVOID) -> u32 { Box::from_raw(p as *mut Box<dyn FnOnce()>)(); 0 }
    unsafe { let h = CreateThread(core::ptr::null_mut(), 0, run, Box::into_raw(Box::new(f)) as PVOID, 0, core::ptr::null_mut()); if h != 0 { CloseHandle(h); } h != 0 }
}
pub fn read_text(path: &str) -> Option<String> { read_file(path).map(|b| String::from_utf8_lossy(&b).into_owned()) }
pub fn read_file(path: &str) -> Option<Vec<u8>> {
    unsafe {
        let h = CreateFileW(w(path).as_ptr(), 0x8000_0000, 1 | 4, core::ptr::null_mut(), 3, 0, 0);
        if h == -1 { return None; }
        let mut size = 0;
        GetFileSizeEx(h, &mut size);
        let mut b = vec![0u8; size.clamp(0, 64 << 20) as usize];
        let mut n = 0;
        let ok = ReadFile(h, b.as_mut_ptr(), b.len() as u32, &mut n, core::ptr::null_mut());
        CloseHandle(h);
        b.truncate(n as usize);
        if ok == 0 { None } else { Some(b) }
    }
}
pub fn write_file(path: &str, t: &[u8]) -> bool {
    unsafe {
        let h = CreateFileW(w(path).as_ptr(), 0x4000_0000, 0, core::ptr::null_mut(), 2, 0x80, 0);
        if h == -1 { return false; }
        let mut n = 0;
        let ok = WriteFile(h, t.as_ptr(), t.len() as u32, &mut n, core::ptr::null_mut());
        CloseHandle(h);
        ok != 0 && n as usize == t.len()
    }
}
pub fn file_size(path: &str) -> usize {
    unsafe {
        let h = CreateFileW(w(path).as_ptr(), 0, 1 | 2 | 4, core::ptr::null_mut(), 3, 0, 0);
        if h == -1 { return 0; }
        let mut n = 0;
        GetFileSizeEx(h, &mut n);
        CloseHandle(h);
        n as usize
    }
}
/// Where this copy of Stix is.
pub fn own_path() -> String {
    let mut b = [0u16; 1024];
    unsafe { GetModuleFileNameW(0, b.as_mut_ptr(), 1024); }
    from_w(&b)
}
pub fn exists(path: &str) -> bool { unsafe { GetFileAttributesW(w(path).as_ptr()) != u32::MAX } }
/// Windows' own function for this brings a large library along, so it is only asked if there is something to do.
pub fn make_dirs(path: &str) -> bool { let a = unsafe { GetFileAttributesW(w(path).as_ptr()) }; (a != u32::MAX && a & 16 != 0) || matches!(unsafe { SHCreateDirectoryExW(0, w(path).as_ptr(), core::ptr::null()) }, 0 | 80 | 183) }
pub fn parent(path: &str) -> &str { path.rfind('\\').map_or(path, |i| &path[..i]) }

/// The folder for apps' settings.
pub fn settings_folder() -> Option<String> {
    let mut b = [0u16; 512];
    let n = unsafe { GetEnvironmentVariableW(w("APPDATA").as_ptr(), b.as_mut_ptr(), 512) };
    if (4..512).contains(&n) { Some(from_w(&b)) } else { known_folder(26) }
}
/// Gives memory that Windows keeps ready for this app back to it.
pub fn tidy_heap() { unsafe { HeapSetInformation(0, 3, [1u32, 0].as_ptr(), 8); } }
/// A standard Windows folder, such as Pictures.
pub fn known_folder(id: i32) -> Option<String> {
    let mut p = [0u16; 260];
    if unsafe { SHGetFolderPathW(0, id, 0, 0, p.as_mut_ptr()) } == 0 { Some(from_w(&p)) } else { None }
}
pub unsafe fn take_com_text(p: *mut u16) -> String {
    let mut n = 0;
    while *p.add(n) != 0 { n += 1; }
    let s = String::from_utf16_lossy(core::slice::from_raw_parts(p, n));
    CoTaskMemFree(p as PVOID);
    s
}
