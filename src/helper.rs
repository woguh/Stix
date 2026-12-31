//! Rare, heavy jobs run in a second Stix that ends when the job is done. Windows never unloads what a
//! dialog, a web request or a printer driver brings along, so doing them here would leave the app in
//! the tray several times larger for good.
use crate::{gfx::Image, output, setup, sys::*, update, win::*};
use core::ptr::{copy_nonoverlapping, null, null_mut, read, write};

/// `/job <what> <shared memory> <window>` starts a helper.
const WORD: &str = "/job";
/// Shared memory starts with the length of the question and of the answer, then holds either.
const HEAD: usize = 8;
const ROOM: usize = 8192;
const NOTHING: u32 = u32::MAX;

/// Has a helper do `what` with `parts`, and waits for its answer. `Err` if there is no helper, so the
/// caller does the job itself. With `pump`, windows of this thread keep working meanwhile.
pub fn ask(what: &str, owner: H, parts: &[&[u8]], pump: bool) -> Result<Option<Vec<u8>>, ()> {
    unsafe {
        let (map, p) = start(what, owner, parts)?;
        let gone = if pump { !wait_and_pump(p) } else { WaitForSingleObject(p, u32::MAX); false };
        CloseHandle(p);
        // A dialog does this too, unless it was cut short.
        if owner != 0 { EnableWindow(owner, 1); }
        let mut answer = None;
        let at = MapViewOfFile(map, 6, 0, 0, 0) as *mut u8;
        if !at.is_null() {
            let n = read((at as *const u32).add(1));
            if n as usize <= ROOM && !gone { answer = Some(core::slice::from_raw_parts(at.add(HEAD), n as usize).to_vec()); }
            UnmapViewOfFile(at as PVOID);
        }
        CloseHandle(map);
        Ok(answer)
    }
}
/// Hands a job over without waiting for it.
pub fn tell(what: &str, parts: &[&[u8]]) -> bool {
    unsafe { let Ok((map, p)) = start(what, 0, parts) else { return false }; CloseHandle(p); CloseHandle(map); true }
}
unsafe fn start(what: &str, owner: H, parts: &[&[u8]]) -> Result<(H, H), ()> {
    // Tests and timings stay in one process.
    if cfg!(any(test, feature = "dev")) { return Err(()); }
    let len: usize = parts.iter().map(|p| p.len()).sum();
    let share = SECURITY_ATTRIBUTES { size: 24, desc: null_mut(), inherit: 1 };
    let size = (HEAD + len.max(ROOM)) as u64;
    let map = CreateFileMappingW(-1, &share as *const _ as PVOID, 4, (size >> 32) as u32, size as u32, null());
    if map == 0 { return Err(()); }
    let at = MapViewOfFile(map, 6, 0, 0, 0) as *mut u8;
    if at.is_null() { CloseHandle(map); return Err(()); }
    write(at as *mut u32, len as u32);
    write((at as *mut u32).add(1), NOTHING);
    let mut to = at.add(HEAD);
    for p in parts { copy_nonoverlapping(p.as_ptr(), to, p.len()); to = to.add(p.len()); }
    UnmapViewOfFile(at as PVOID);
    // Its windows may come to the front, as ours could.
    AllowSetForegroundWindow(u32::MAX);
    let exe = own_path();
    let p = setup::launch(&exe, &format!("\"{exe}\" {WORD} {what} {map} {owner}"), parent(&exe), 0);
    if p == 0 { CloseHandle(map); return Err(()); }
    Ok((map, p))
}
/// False if Stix was told to quit in the meantime.
unsafe fn wait_and_pump(p: H) -> bool {
    let mut m = MSG::default();
    loop {
        if MsgWaitForMultipleObjectsEx(1, &p, u32::MAX, 0x04FF, 4) == 0 { return true; }
        while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {
            if m.msg == 0x12 { TerminateProcess(p, 0); PostQuitMessage(m.wp as i32); return false; }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// The helper's side. False if this launch is not one.
pub fn serve(line: &str) -> bool {
    let mut words = line.split_whitespace().skip_while(|w| *w != WORD).skip(1);
    let (Some(what), Some(map), Some(owner)) = (words.next(), number(words.next()), number(words.next())) else { return false };
    unsafe {
        let at = MapViewOfFile(map, 6, 0, 0, 0) as *mut u8;
        if at.is_null() { return true; }
        let data = core::slice::from_raw_parts(at.add(HEAD), read(at as *const u32) as usize);
        let answer = work(what, owner, data);
        if let Some(a) = answer.filter(|a| a.len() <= ROOM) {
            copy_nonoverlapping(a.as_ptr(), at.add(HEAD), a.len());
            write((at as *mut u32).add(1), a.len() as u32);
        }
    }
    true
}
fn number(t: Option<&str>) -> Option<H> { t?.parse().ok() }
fn work(what: &str, owner: H, data: &[u8]) -> Option<Vec<u8>> {
    let text = || String::from_utf8_lossy(data).into_owned();
    match what {
        "check" => Some(update::check_here().pack().into_bytes()),
        "open" => { output::open_here(&text()); None }
        "folder" => output::pick_folder_here(owner).map(String::into_bytes),
        "path" => { let t = text(); let (kind, dir) = t.split_once('\n')?; output::ask_path_here(owner, dir, kind == "jpg").map(String::into_bytes) }
        "copy" => Some(if output::copy_round(&picture(data)?) { vec![1] } else { vec![] }),
        "print" => Some(output::print_here(&picture(data)?).err().unwrap_or_default().into_bytes()),
        "save" => {
            let n = int(data)? as usize;
            let path = core::str::from_utf8(data.get(4..4 + n)?).ok()?;
            Some(output::save_here(path, &picture(&data[4 + n..])?).err().unwrap_or_default().into_bytes())
        }
        _ => None,
    }
}
fn int(b: &[u8]) -> Option<i32> { b.get(..4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
/// A picture as its width, height and pixels.
fn picture(b: &[u8]) -> Option<Image> {
    let (w, h, px) = (int(b)?, int(b.get(4..)?)?, b.get(8..)?);
    if px.len() != w as usize * h as usize * 4 { return None; }
    let mut all = vec![0u32; px.len() / 4];
    unsafe { copy_nonoverlapping(px.as_ptr(), all.as_mut_ptr() as *mut u8, px.len()); }
    Some(Image { w, h, px: all })
}
