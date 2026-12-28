//! Asks GitHub whether a newer Stix is out, and fetches its installer when the user presses Install.
use crate::{sys::*, win::*};
use core::ptr::{null, null_mut};

/// The `repository` line in Cargo.toml, such as `https://github.com/name/Stix`.
pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const HOST: &str = "github.com";
pub const VERSION: &str = env!("STIX_VERSION");
const WEEK: i64 = 7 * 86_400;
/// Far more than an installer needs, so a wrong file can't fill the memory.
const LARGEST: usize = 32 << 20;

/// A newer version, and the tag its release has on GitHub.
#[derive(Clone, PartialEq, Debug)]
pub struct Release { pub version: String, tag: String }
#[derive(Clone, PartialEq, Debug)]
pub enum News { Idle, Checking, Latest, NoRelease, Offline, New(Release), Installing(Release),
    /// Installing did not work, and what to do about it.
    Stuck(Release, &'static str) }
impl News {
    pub fn release(&self) -> Option<&Release> { match self { News::New(r) | News::Installing(r) | News::Stuck(r, _) => Some(r), _ => None } }
    pub fn busy(&self) -> bool { matches!(self, News::Checking | News::Installing(_)) }
    /// The outcome of a check as text, for the way back from a helper.
    pub fn pack(&self) -> String { match self { News::New(r) => format!("{}\n{}", r.version, r.tag), News::Latest => "latest".into(), News::NoRelease => "none".into(), _ => "offline".into() } }
    pub fn unpack(t: &str) -> News { match t { "latest" => News::Latest, "none" => News::NoRelease, _ => t.split_once('\n').map_or(News::Offline, |(v, t)| News::New(Release { version: v.into(), tag: t.into() })) } }
}

/// Whether a week has passed, or the clock was set back since the last check.
pub fn due(last: i64, now: i64) -> bool { now < last || now - last >= WEEK }

/// Runs away from the interface thread, because the network can take seconds.
pub fn check() -> News { crate::helper::ask("check", 0, &[], false).map_or_else(|_| check_here(), |b| b.map_or(News::Offline, |b| News::unpack(&String::from_utf8_lossy(&b)))) }
#[inline(never)]
pub fn check_here() -> News {
    match ask("HEAD", &format!("{}/releases/latest", path()), false) {
        None => News::Offline,
        // GitHub forwards "latest" to the newest release's own page, so its address is the answer.
        Some((300..=399, to, _)) => read(&to, VERSION),
        Some((404, ..)) => News::NoRelease,
        Some(_) => News::Offline,
    }
}
/// The installer of a release, complete or not at all. Also for a thread of its own.
pub fn fetch(r: &Release) -> Option<Vec<u8>> {
    let (code, _, file) = ask("GET", &format!("{}/releases/download/{}/Stix-Setup.exe", path(), r.tag), true)?;
    (code == 200 && program(&file)).then_some(file)
}
/// Whether a file is a 64-bit Windows program. Windows answers anything else with an error box.
fn program(f: &[u8]) -> bool {
    let at = f.get(60..64).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    f.starts_with(b"MZ") && f.get(at..).is_some_and(|h| h.starts_with(b"PE\0\0\x64\x86"))
}
/// Always a page of our own repository, never an address that came back from the network.
pub fn open_page(r: &Release) { crate::output::open_url(&format!("https://{HOST}{}/releases/tag/{}", path(), r.tag)); }
/// The repository's place on GitHub, such as `/name/Stix`.
fn path() -> &'static str { REPO["https://github.com".len()..].trim_end_matches('/') }

/// The release's tag, if it is as plain as ours are.
fn tag(to: &str) -> Option<&str> { to.rsplit_once("/releases/tag/").map(|t| t.1).filter(|t| t.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))) }
fn read(to: &str, have: &str) -> News {
    let Some((tag, v)) = tag(to).and_then(|t| Some((t, version(t)?))) else { return News::NoRelease };
    if Some(v) <= version(have) { return News::Latest; }
    News::New(Release { version: if v[2] == 0 { format!("{}.{}", v[0], v[1]) } else { format!("{}.{}.{}", v[0], v[1], v[2]) }, tag: tag.into() })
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

/// Asks GitHub for a page or file over HTTPS: its status, forwarding address and contents.
fn ask(verb: &str, path: &str, follow: bool) -> Option<(u32, String, Vec<u8>)> {
    unsafe {
        let s = WinHttpOpen(w("update-check").as_ptr(), 4, null(), null(), 0);
        if s.is_null() { return None; }
        WinHttpSetTimeouts(s, 10_000, 10_000, 10_000, 10_000);
        let c = WinHttpConnect(s, w(HOST).as_ptr(), 443, 0);
        let r = if c.is_null() { null_mut() } else { WinHttpOpenRequest(c, w(verb).as_ptr(), w(path).as_ptr(), null(), null(), null(), 0x80_0000) };
        let mut out = None;
        if !r.is_null() {
            let stay = 2u32;
            if !follow { WinHttpSetOption(r, 63, &stay as *const u32 as _, 4); }
            if WinHttpSendRequest(r, null(), 0, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(r, null_mut()) != 0 {
                let number = |what: u32| { let (mut v, mut n) = (0u32, 4u32); (WinHttpQueryHeaders(r, what | 0x2000_0000, null(), &mut v as *mut u32 as _, &mut n, null_mut()) != 0).then_some(v) };
                let (mut b, mut n) = ([0u16; 512], 1022);
                let to = if WinHttpQueryHeaders(r, 33, null(), b.as_mut_ptr() as _, &mut n, null_mut()) != 0 { from_w(&b) } else { String::new() };
                let body = if verb == "GET" { contents(r).filter(|b| number(5).map_or(true, |n| n as usize == b.len())) } else { Some(vec![]) };
                if let (Some(code), Some(body)) = (number(19), body) { out = Some((code, to, body)); }
            }
        }
        for h in [r, c, s] { if !h.is_null() { WinHttpCloseHandle(h); } }
        out
    }
}
unsafe fn contents(r: PVOID) -> Option<Vec<u8>> {
    let (mut all, mut part, mut got) = (vec![], vec![0u8; 65_536], 0);
    loop {
        if WinHttpReadData(r, part.as_mut_ptr(), part.len() as u32, &mut got) == 0 || all.len() > LARGEST { return None; }
        if got == 0 { return Some(all); }
        all.extend_from_slice(&part[..got as usize]);
    }
}

#[cfg(any(test, feature = "dev"))]
impl Release { pub fn made_up(v: &str) -> Release { Release { version: v.into(), tag: format!("v{v}") } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_outcome_of_a_check_survives_the_way_back() {
        for n in [News::Latest, News::NoRelease, News::Offline, News::New(Release::made_up("1.4.2"))] { assert_eq!(News::unpack(&n.pack()), n); }
        assert_eq!(News::unpack(""), News::Offline);
    }
    #[test]
    fn only_a_higher_version_counts_as_new() {
        let to = |t: &str| format!("https://github.com/a/b/releases/tag/{t}");
        for (t, new) in [("v0.4.0", "0.4"), ("0.3.10", "0.3.10"), ("v1", "1.0"), ("Stix-2.1", "2.1"), ("v0.4.0-beta", "0.4")] { assert_eq!(read(&to(t), "0.3.9"), News::New(Release { version: new.into(), tag: t.into() }), "{t}"); }
        for t in ["v0.3.9", "0.3.8", "v0.2.99"] { assert_eq!(read(&to(t), "0.3.9"), News::Latest, "{t}"); }
        for t in ["https://github.com/a/b/releases", "", &to("nightly"), &to("99999999999")] { assert_eq!(read(t, "0.3.9"), News::NoRelease, "{t}"); }
    }
    #[test]
    fn only_a_program_is_run() {
        let me = read_file(&own_path()).unwrap();
        assert!(program(&me));
        for f in [&b""[..], b"MZ", b"MZ nonsense", b"<!DOCTYPE html>", &[b'M'; 80], &me[1..], &me[..100]] { assert!(!program(f)); }
        let mut far = me[..200].to_vec();
        far[60..64].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(!program(&far));
    }
    /// The tag ends up in an address, so nothing that could lead elsewhere may pass.
    #[test]
    fn a_strange_tag_is_refused() {
        for t in ["v9.0/../../x", "v9.0?a=b", "v9.0#x", "v9 0", "v9.0%2F", "v9.0\\x"] { assert_eq!(read(&format!("https://github.com/a/b/releases/tag/{t}"), "1.0"), News::NoRelease, "{t}"); }
        assert!(path().starts_with('/') && path().matches('/').count() == 2);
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
