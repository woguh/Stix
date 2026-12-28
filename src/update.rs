//! Asks GitHub whether a newer Stix is out. It only looks: nothing is downloaded or installed.
use crate::{sys::*, win::*};
use core::ptr::{null, null_mut};

/// The `repository` line in Cargo.toml, such as `https://github.com/name/Stix`.
const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const HOST: &str = "github.com";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const WEEK: i64 = 7 * 86_400;

#[derive(Clone, PartialEq, Debug)]
pub enum News { Idle, Checking, Latest, New(String), NoRelease, Offline }

/// Whether a week has passed, or the clock was set back since the last check.
pub fn due(last: i64, now: i64) -> bool { now < last || now - last >= WEEK }

/// Runs away from the interface thread, because the network can take seconds.
pub fn check() -> News {
    let Some(path) = REPO.strip_prefix("https://github.com/") else { return News::NoRelease };
    match latest(&format!("/{}/releases/latest", path.trim_end_matches('/'))) {
        None => News::Offline,
        // GitHub forwards "latest" to the newest release's own page, so its address is the answer.
        Some((300..=399, to)) => read(&to, VERSION),
        Some((404, _)) => News::NoRelease,
        Some(_) => News::Offline,
    }
}
/// Always our own page, never an address that came back from the network.
pub fn open_page() { crate::output::open_url(&format!("{}/releases/latest", REPO.trim_end_matches('/'))); }

fn read(to: &str, have: &str) -> News {
    let Some(v) = to.rsplit_once("/releases/tag/").and_then(|(_, t)| version(t)) else { return News::NoRelease };
    if Some(v) > version(have) { News::New(format!("{}.{}.{}", v[0], v[1], v[2])) } else { News::Latest }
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

/// The status and forwarding address for a page on GitHub, without fetching the page.
fn latest(path: &str) -> Option<(u32, String)> {
    unsafe {
        let s = WinHttpOpen(w("update-check").as_ptr(), 4, null(), null(), 0);
        if s.is_null() { return None; }
        WinHttpSetTimeouts(s, 10_000, 10_000, 10_000, 10_000);
        let c = WinHttpConnect(s, w(HOST).as_ptr(), 443, 0);
        let r = if c.is_null() { null_mut() } else { WinHttpOpenRequest(c, w("HEAD").as_ptr(), w(path).as_ptr(), null(), null(), null(), 0x80_0000) };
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
                    out = Some((code, if ok { from_w(&b) } else { String::new() }));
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
        for (t, new) in [("v0.4.0", "0.4.0"), ("0.3.10", "0.3.10"), ("v1", "1.0.0"), ("Stix-2.1", "2.1.0"), ("v0.4.0-beta", "0.4.0")] { assert_eq!(read(&to(t), "0.3.9"), News::New(new.into()), "{t}"); }
        for t in ["v0.3.9", "0.3.8", "v0.2.99"] { assert_eq!(read(&to(t), "0.3.9"), News::Latest, "{t}"); }
        for t in ["https://github.com/a/b/releases", "", &to("nightly"), &to("99999999999")] { assert_eq!(read(t, "0.3.9"), News::NoRelease, "{t}"); }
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
