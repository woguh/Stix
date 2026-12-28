//! Asks GitHub whether a newer Stix is out, and what changed. It never downloads or installs the app.
use crate::{sys::*, win::*};
use core::ptr::{null, null_mut};

/// The `repository` line in Cargo.toml, such as `https://github.com/name/Stix`.
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const HOST: &str = "github.com";
/// Where GitHub keeps the plain text of files.
const FILES: &str = "raw.githubusercontent.com";
pub const VERSION: &str = env!("STIX_VERSION");
const WEEK: i64 = 7 * 86_400;

#[derive(Clone, PartialEq, Debug)]
pub enum News { Idle, Checking, Latest,
    /// The version, and the part of the changelog that is new to this copy.
    New(String, String), NoRelease, Offline }

/// Whether a week has passed, or the clock was set back since the last check.
pub fn due(last: i64, now: i64) -> bool { now < last || now - last >= WEEK }

/// Runs away from the interface thread, because the network can take seconds.
pub fn check() -> News {
    let Some(path) = REPO.strip_prefix("https://github.com/") else { return News::NoRelease };
    let path = path.trim_end_matches('/');
    match ask(HOST, "HEAD", &format!("/{path}/releases/latest")) {
        None => News::Offline,
        // GitHub forwards "latest" to the newest release's own page, so its address is the answer.
        Some((300..=399, to, _)) => match read(&to, VERSION) {
            News::New(v, _) => { let notes = tag(&to).and_then(|t| ask(FILES, "GET", &format!("/{path}/{t}/CHANGELOG.md"))).filter(|r| r.0 == 200).map_or(String::new(), |r| since(&r.2, VERSION)); News::New(v, notes) }
            n => n,
        },
        Some((404, ..)) => News::NoRelease,
        Some(_) => News::Offline,
    }
}
/// Always our own page, never an address that came back from the network.
pub fn open_page() { crate::output::open_url(&format!("{}/releases/latest", REPO.trim_end_matches('/'))); }

/// The release's tag, if it is as plain as ours are.
fn tag(to: &str) -> Option<&str> { to.rsplit_once("/releases/tag/").map(|t| t.1).filter(|t| t.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))) }
fn read(to: &str, have: &str) -> News {
    let Some(v) = tag(to).and_then(version) else { return News::NoRelease };
    if Some(v) <= version(have) { return News::Latest; }
    News::New(if v[2] == 0 { format!("{}.{}", v[0], v[1]) } else { format!("{}.{}.{}", v[0], v[1], v[2]) }, String::new())
}
/// The changelog's sections for versions after `have`. The newest is at the top.
pub fn since(log: &str, have: &str) -> String {
    let mut out = String::new();
    let mut on = false;
    for l in log.lines() {
        if let Some(v) = l.strip_prefix("## ") { if version(v) <= version(have) { break; } on = true; }
        if on { out += l.trim_end(); out.push('\n'); }
    }
    out
}
/// The first thing the changelog lists, short enough for a notification.
pub fn headline(notes: &str) -> String {
    let first = notes.lines().find_map(|l| l.strip_prefix("- ")).unwrap_or("");
    let mut out = String::new();
    for word in first.split_whitespace() {
        if out.len() + word.len() > 100 { out.push('…'); break; }
        if !out.is_empty() { out.push(' '); }
        out += word;
    }
    out
}
/// Reads `1.2.3`, `v1.2` or `Stix-1.2.3`.
fn version(t: &str) -> Option<[u32; 3]> {
    let t = &t[t.find(|c: char| c.is_ascii_digit())?..];
    let mut v = [0; 3];
    for (i, p) in t.split('.').take(3).enumerate() {
        let n = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
        v[i] = p[..n].parse().ok()?;
        if n < p.len() { break; }
    }
    Some(v)
}

/// Asks one of GitHub's servers for a page: its status, forwarding address and text.
fn ask(host: &str, verb: &str, path: &str) -> Option<(u32, String, String)> {
    unsafe {
        let s = WinHttpOpen(w("update-check").as_ptr(), 4, null(), null(), 0);
        if s.is_null() { return None; }
        WinHttpSetTimeouts(s, 10_000, 10_000, 10_000, 10_000);
        let c = WinHttpConnect(s, w(host).as_ptr(), 443, 0);
        let r = if c.is_null() { null_mut() } else { WinHttpOpenRequest(c, w(verb).as_ptr(), w(path).as_ptr(), null(), null(), null(), 0x80_0000) };
        let mut out = None;
        if !r.is_null() {
            let stay = 2u32; // do not follow the forwarding
            WinHttpSetOption(r, 63, &stay as *const u32 as _, 4);
            if WinHttpSendRequest(r, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, null_mut()) != 0 {
                let (mut code, mut n) = (0u32, 4u32);
                if WinHttpQueryHeaders(r, 19 | 0x2000_0000, null(), &mut code as *mut u32 as _, &mut n, null_mut()) != 0 {
                    let mut b = [0u16; 512];
                    let mut n = 1022;
                    let ok = WinHttpQueryHeaders(r, 33, null(), b.as_mut_ptr() as _, &mut n, null_mut()) != 0;
                    // The newest notes come first, so 64 KB is plenty even for a long changelog.
                    let (mut body, mut had) = (vec![0u8; if verb == "GET" { 65_536 } else { 0 }], 0);
                    let mut got = 0;
                    while had < body.len() && WinHttpReadData(r, body[had..].as_mut_ptr(), (body.len() - had) as u32, &mut got) != 0 && got != 0 { had += got as usize; }
                    out = Some((code, if ok { from_w(&b) } else { String::new() }, String::from_utf8_lossy(&body[..had]).into_owned()));
                }
            }
        }
        for h in [r, c, s] { if !h.is_null() { WinHttpCloseHandle(h); } }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_higher_version_counts_as_new() {
        let to = |t: &str| format!("https://github.com/a/b/releases/tag/{t}");
        for (t, new) in [("v0.4.0", "0.4"), ("0.3.10", "0.3.10"), ("v1", "1.0"), ("Stix-2.1", "2.1"), ("v0.4.0-beta", "0.4")] { assert_eq!(read(&to(t), "0.3.9"), News::New(new.into(), String::new()), "{t}"); }
        for t in ["v0.3.9", "0.3.8", "v0.2.99"] { assert_eq!(read(&to(t), "0.3.9"), News::Latest, "{t}"); }
        for t in ["https://github.com/a/b/releases", "", &to("nightly"), &to("99999999999")] { assert_eq!(read(t, "0.3.9"), News::NoRelease, "{t}"); }
    }
    #[test]
    fn notes_cover_every_missed_version() {
        let log = "# Changelog\n\nIntro.\n\n## 1.2 (2027-02-01)\n\n- Two\n\n## 1.1.1 (2027-01-02)\n\n- One\n\n## 1.0 (2026-12-27)\n\n- Old\n";
        assert_eq!(since(log, "1.0"), "## 1.2 (2027-02-01)\n\n- Two\n\n## 1.1.1 (2027-01-02)\n\n- One\n\n");
        assert_eq!(since(log, "1.1.1"), "## 1.2 (2027-02-01)\n\n- Two\n\n");
        assert_eq!((since(log, "1.2"), since("404: Not Found", "1.0")), (String::new(), String::new()));
        assert_eq!(headline(&since(log, "1.0")), "Two");
        let long = headline(&format!("- {}", "word ".repeat(60)));
        assert!(long.len() < 110 && long.ends_with("word…"));
    }
    /// A release without notes would stop halfway on GitHub.
    #[test]
    fn this_version_is_in_the_changelog() {
        let log = include_str!("../CHANGELOG.md");
        let top = log.lines().find_map(|l| l.strip_prefix("## ")).unwrap();
        assert!(top.starts_with(&format!("{VERSION} (")), "release.txt says {VERSION}, CHANGELOG.md starts with {top}");
    }
    #[test]
    fn checks_are_a_week_apart() {
        let t = 1_800_000_000;
        assert!(due(0, t) && due(t - WEEK, t) && due(t + 60, t));
        assert!(!due(t, t) && !due(t - WEEK + 1, t));
    }
    #[test]
    fn the_repository_is_on_github() { assert!(REPO.starts_with("https://github.com/") && REPO.matches('/').count() == 4); }
}
