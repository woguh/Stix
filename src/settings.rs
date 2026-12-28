//! Preferences, kept in %APPDATA%\Stix\settings.ini as plain `key=value` lines.
use crate::{sys::*, win::*};

/// What Stix is called in Windows' lists, and the name of its folders.
pub const NAME: &str = "Stix";

#[derive(Clone, PartialEq, Debug)]
pub struct Settings { pub mods: u32, pub vk: u32, pub folder: String, pub ask: bool, pub jpg: bool, pub pointer: bool, pub dim: i32, pub color: u8, pub thick: i32,
    /// Look for updates weekly, and when that last worked (seconds since 1970).
    pub updates: bool, pub checked: i64 }
impl Default for Settings {
    fn default() -> Self { Settings { folder: pictures(), ..Settings::plain() } }
}
impl Settings {
    /// The defaults, but without a folder, because finding that brings a large library along.
    fn plain() -> Self { Settings { mods: 0, vk: 0x2C, folder: String::new(), ask: true, jpg: false, pointer: false, dim: 55, color: 0, thick: 4, updates: true, checked: 0 } }
}

fn pictures() -> String {
    known_folder(39).map_or("C:\\Stix".into(), |p| p + "\\Stix")
}
pub fn folder() -> Option<String> { settings_folder().map(|p| format!("{p}\\{NAME}")) }
fn file() -> Option<String> { folder().map(|p| p + "\\settings.ini") }

impl Settings {
    pub fn load() -> Self { file().and_then(|p| read_text(&p)).map_or_else(Self::default, |t| Self::parse(&t)) }
    pub fn parse(t: &str) -> Self {
        let mut s = Self::plain();
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            let v = v.trim();
            let n = v.parse::<i64>().ok();
            match (k.trim(), n) {
                ("mods", Some(n)) => s.mods = n as u32 & 15,
                ("key", Some(n)) if (1..255).contains(&n) => s.vk = n as u32,
                ("folder", _) if !v.is_empty() => s.folder = v.into(),
                ("ask", Some(n)) => s.ask = n != 0,
                ("jpg", Some(n)) => s.jpg = n != 0,
                ("pointer", Some(n)) => s.pointer = n != 0,
                ("dim", Some(n)) => s.dim = n.clamp(20, 80) as i32,
                ("color", Some(n)) => s.color = n.clamp(0, 6) as u8,
                ("thickness", Some(n)) => s.thick = n.clamp(1, crate::overlay::THICKEST as i64) as i32,
                ("updates", Some(n)) => s.updates = n != 0,
                ("checked", Some(n)) => s.checked = n.max(0),
                _ => {}
            }
        }
        if s.folder.is_empty() { s.folder = pictures(); }
        s
    }
    pub fn text(&self) -> String {
        format!("mods={}\nkey={}\nfolder={}\nask={}\njpg={}\npointer={}\ndim={}\ncolor={}\nthickness={}\nupdates={}\nchecked={}\n", self.mods, self.vk, self.folder,
            self.ask as u8, self.jpg as u8, self.pointer as u8, self.dim, self.color, self.thick, self.updates as u8, self.checked)
    }
    pub fn save(&self) {
        if cfg!(feature = "dev") { return; } // trial runs leave real settings alone
        if let Some(p) = file() {
            make_dirs(parent(&p));
            write_file(&p, self.text().as_bytes());
        }
    }
    pub fn hotkey(&self) -> String {
        let mut s = String::new();
        for (bit, n) in [(2, "Ctrl+"), (1, "Alt+"), (4, "Shift+"), (8, "Win+")] { if self.mods & bit != 0 { s += n; } }
        s + &key_name(self.vk)
    }
}
pub fn key_name(vk: u32) -> String {
    if vk == 0x2C { return "Print Screen".into(); }
    unsafe {
        let sc = MapVirtualKeyW(vk, 0);
        let ext = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E) as u32;
        let mut b = [0u16; 64];
        GetKeyNameTextW((sc << 16 | ext << 24) as i32, b.as_mut_ptr(), 64);
        let s = from_w(&b);
        if s.is_empty() { format!("Key {vk}") } else { s }
    }
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// The command Windows runs at sign-in, if Stix is set to start with it.
pub fn startup_command() -> Option<String> { reg_text(RUN, NAME) }
pub fn starts_with_windows() -> bool { startup_command().is_some() }
/// `exe` is the copy to start, or `None` to stop starting any.
pub fn set_starts_with_windows(exe: Option<&str>) {
    match exe { Some(p) => reg_set(RUN, NAME, &format!("\"{p}\"")), None => unsafe { RegDeleteKeyValueW(HKCU, w(RUN).as_ptr(), w(NAME).as_ptr()); } }
}

// The current user's part of the registry.
pub fn reg_text(key: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = 2048;
    (unsafe { RegGetValueW(HKCU, w(key).as_ptr(), w(name).as_ptr(), 2, core::ptr::null_mut(), b.as_mut_ptr() as _, &mut n) } == 0).then(|| from_w(&b))
}
pub fn reg_set(key: &str, name: &str, v: &str) { let v = w(v); unsafe { RegSetKeyValueW(HKCU, w(key).as_ptr(), w(name).as_ptr(), 1, v.as_ptr() as _, v.len() as u32 * 2); } }
pub fn reg_set_number(key: &str, name: &str, v: u32) { unsafe { RegSetKeyValueW(HKCU, w(key).as_ptr(), w(name).as_ptr(), 4, &v as *const u32 as _, 4); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip() {
        let s = Settings { mods: 6, vk: 0x53, folder: "D:\\A=B\\ü".into(), ask: false, jpg: true, pointer: true, dim: 70, color: 3, thick: 12, updates: false, checked: 1_800_000_000 };
        assert_eq!(Settings::parse(&s.text()), s);
    }
    #[test]
    fn damaged_settings_fall_back_safely() {
        let s = Settings::parse("dim=9999\ncolor=-4\nkey=0\nnonsense\nthickness=abc\nfolder=\n");
        assert_eq!((s.dim, s.color, s.vk, s.thick), (80, 0, 0x2C, 4));
        assert!(!s.folder.is_empty());
    }
}
