//! Turns logo.svg into the icon and writes it, the version info and the manifest as a resource file.
use std::{env, fs, path::Path};

type Line = [f32; 4];
/// The logo's outlines as straight lines, on a 0 to 1 square cropped to the art.
fn logo() -> Vec<Line> {
    let svg = fs::read_to_string("logo.svg").unwrap();
    let mut out = vec![];
    for d in svg.split(" d=\"").skip(1).map(|p| p.split('"').next().unwrap()) {
        let (mut at, mut first) = ((0.0, 0.0), (0.0, 0.0));
        let mut line = |a: &mut (f32, f32), b: (f32, f32)| { let m = |v: f32| (v - 148.0) / 731.0; out.push([m(a.0), m(a.1), m(b.0), m(b.1)]); *a = b; };
        for (i, _) in d.match_indices(|c: char| c.is_ascii_alphabetic()) {
            let body = d[i + 1..].split(|c: char| c.is_ascii_alphabetic()).next().unwrap();
            let v: Vec<f32> = body.split([' ', ',']).filter(|t| !t.is_empty()).map(|t| t.parse().unwrap()).collect();
            match &d[i..i + 1] {
                "M" => { at = (v[0], v[1]); first = at; }
                "L" => for p in v.chunks(2) { line(&mut at, (p[0], p[1])); },
                "C" => for c in v.chunks(6) {
                    let a = at;
                    for k in 1..=12 {
                        let t = k as f32 / 12.0;
                        let b = |p0: f32, p1: f32, p2: f32, p3: f32| { let u = 1.0 - t; u * u * u * p0 + 3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t * p3 };
                        line(&mut at, (b(a.0, c[0], c[2], c[4]), b(a.1, c[1], c[3], c[5])));
                    }
                },
                _ => line(&mut at, first),
            }
        }
    }
    out
}
/// A plainer cut of the logo for tiny sizes, where its inner brackets would blur into a blob:
/// rounded corner brackets and a solid cross, on whole pixels.
fn small(n: i32) -> [Vec<Line>; 2] {
    let (wd, arm, cut) = (if n < 24 { 2 } else { 3 }, n * 3 / 8, n / 8);
    let (c, reach) = (n / 2 - 1, n * 5 / 16);
    let f = |v: i32| v as f32 / n as f32;
    let shape = |p: &[(i32, i32)]| -> Vec<Line> { (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); [f(a.0), f(a.1), f(b.0), f(b.1)] }).collect() };
    let mut brackets = vec![];
    for (mx, my) in [(false, false), (true, false), (false, true), (true, true)] {
        let p = [(cut, 0), (arm, 0), (arm, wd), (cut + 1, wd), (wd, cut + 1), (wd, arm), (0, arm), (0, cut)];
        brackets.extend(shape(&p.map(|(x, y)| (if mx { n - x } else { x }, if my { n - y } else { y }))));
    }
    let cross = shape(&[(c, reach), (c + 2, reach), (c + 2, c), (n - reach, c), (n - reach, c + 2), (c + 2, c + 2), (c + 2, n - reach), (c, n - reach), (c, c + 2), (reach, c + 2), (reach, c), (c, c)]);
    [brackets, cross]
}
/// The icon at one size, always in two purples: Windows takes a one-color icon for a plain symbol
/// and inverts it in notifications, which turns purple into green. It uses the small icon from the
/// tray, but a large one once Stix is in the Start menu. Tiny ones are a little brighter, to read on
/// a dark taskbar as well as a light one.
fn icon(n: i32) -> Vec<u32> {
    let ([a, b], (one, two)) = if n >= 32 { (parts(), (0x9922D2, 0xC45BF2)) } else { (small(n), (0xB24BE2, 0xD07AFA)) };
    fill(n, &a, one).iter().zip(fill(n, &b, two)).map(|(a, b)| a | b).collect()
}
/// The logo's outer brackets, and everything inside them.
fn parts() -> [Vec<Line>; 2] {
    let (mut outer, mut inner, mut shape) = (vec![], vec![], vec![]);
    for q in logo() {
        // An outline ends where it began.
        shape.push(q);
        let first: Line = shape[0];
        if (q[2], q[3]) != (first[0], first[1]) { continue; }
        let edge = shape.iter().any(|q| q.iter().any(|v| !(0.12..0.88).contains(v)));
        if edge { &mut outer } else { &mut inner }.append(&mut shape);
    }
    outer.append(&mut shape);
    [outer, inner]
}
/// Fills outlines, eight samples each way per pixel.
fn fill(n: i32, lines: &[Line], color: u32) -> Vec<u32> {
    const K: i32 = 8;
    let big = (n * K) as f32;
    let mut sum = vec![0u32; (n * n) as usize];
    for y in 0..n * K {
        let sy = (y as f32 + 0.5) / big;
        let mut x: Vec<(f32, i32)> = lines.iter().filter(|q| (q[1] <= sy) != (q[3] <= sy)).map(|q| (q[0] + (sy - q[1]) / (q[3] - q[1]) * (q[2] - q[0]), if q[3] > q[1] { 1 } else { -1 })).collect();
        x.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut wind = 0;
        for i in 0..x.len().saturating_sub(1) {
            wind += x[i].1;
            if wind != 0 { for sx in (x[i].0 * big).round() as i32..((x[i + 1].0 * big).round() as i32).min(n * K) { if sx >= 0 { sum[(y / K * n + sx / K) as usize] += 1; } } }
        }
    }
    sum.iter().map(|v| { let a = v * 255 / (K * K) as u32; if a == 0 { 0 } else { a << 24 | color } }).collect()
}
/// A PNG that only looks for repeated pixels and rows: plenty for flat art, without a library.
fn png(n: i32, px: &[u32]) -> Vec<u8> {
    let mut raw = vec![];
    for r in px.chunks(n as usize) { raw.push(0); for p in r { raw.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]); } }
    let (mut z, mut acc, mut bits) = (vec![0x78u8, 0x01], 0u64, 0);
    let mut put = |z: &mut Vec<u8>, v: u32, n: u32| { acc |= (v as u64) << bits; bits += n; while bits >= 8 { z.push(acc as u8); acc >>= 8; bits -= 8; } };
    let rev = |v: u32, n: u32| v.reverse_bits() >> (32 - n);
    let sym = |s: u32| match s { 0..=143 => (rev(0x30 + s, 8), 8), 144..=255 => (rev(0x190 + s - 144, 9), 9), 256..=279 => (rev(s - 256, 7), 7), _ => (rev(0xC0 + s - 280, 8), 8) };
    put(&mut z, 3, 3);
    let stride = n as usize * 4 + 1;
    let mut i = 0;
    while i < raw.len() {
        // Repeat the previous pixel (distance 4) or the previous row, whichever goes on longer.
        let run = |d: usize| if i < d { 0 } else { (0..258.min(raw.len() - i)).take_while(|k| raw[i + k] == raw[i + k - d]).count() };
        let (d, len) = if run(stride) >= run(4) { (stride, run(stride)) } else { (4, run(4)) };
        if len >= 4 {
            let l = len as u32 - 3;
            let e = if l < 8 { 0 } else { 29 - l.leading_zeros() };
            let (code, more) = if len == 258 { (285, 0) } else if l < 8 { (257 + l, 0) } else { (261 + 4 * e + (l >> e & 3), e) };
            let (c, b) = sym(code); put(&mut z, c, b); put(&mut z, l & ((1 << more) - 1), more);
            let (code, extra, base) = if d == 4 { (3u32, 0u32, 4usize) } else { let e = (usize::BITS - 1 - (d - 1).leading_zeros()) - 1; let half = (d - 1) >> e & 1; (2 * e + 2 + half as u32, e, ((2 + half) << e) + 1) };
            put(&mut z, rev(code, 5), 5); put(&mut z, (d - base) as u32, extra);
            i += len;
        } else { let (c, b) = sym(raw[i] as u32); put(&mut z, c, b); i += 1; }
    }
    let (c, b) = sym(256); put(&mut z, c, b); put(&mut z, 0, 7);
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw { a = (a + *v as u32) % 65521; b = (b + a) % 65521; }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = vec![]; for v in [n as u32, n as u32] { head.extend(v.to_be_bytes()); } head.extend([8, 6, 0, 0, 0]);
    for (t, d) in [(b"IHDR", head), (b"IDAT", z), (b"IEND", vec![])] {
        out.extend((d.len() as u32).to_be_bytes());
        let body: Vec<u8> = t.iter().copied().chain(d).collect();
        let crc = !body.iter().fold(!0u32, |c, v| (0..8).fold(c ^ *v as u32, |c, _| if c & 1 != 0 { 0xEDB88320 ^ c >> 1 } else { c >> 1 }));
        out.extend(&body); out.extend(crc.to_be_bytes());
    }
    out
}
fn wide(s: &str) -> Vec<u8> { s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }
fn pad(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }
/// One node of a version resource: header, name, value, children.
fn node(key: &str, text: bool, value: &[u8], kids: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0u8; 2];
    v.extend((if text { value.len() / 2 } else { value.len() } as u16).to_le_bytes());
    v.extend((text as u16).to_le_bytes());
    v.extend(wide(key)); pad(&mut v);
    v.extend(value);
    for k in kids { pad(&mut v); v.extend(k); }
    let n = v.len() as u16; v[..2].copy_from_slice(&n.to_le_bytes());
    v
}
fn res(out: &mut Vec<u8>, ty: u16, id: u16, data: &[u8]) {
    pad(out);
    for v in [data.len() as u32, 32] { out.extend(v.to_le_bytes()); }
    for v in [0xFFFF, ty, 0xFFFF, id, 0, 0, 0x1030, 0x0409, 0, 0, 0, 0] { out.extend(v.to_le_bytes()); }
    out.extend(data);
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=logo.svg");
    let mut out = Vec::new();
    res(&mut out, 0, 0, &[]);
    let sizes = [16i32, 20, 24, 32, 48, 256];
    let mut group: Vec<u8> = [0u16, 1, sizes.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (i, &n) in sizes.iter().enumerate() {
        let px = icon(n);
        let d = if n >= 48 { png(n, &px) } else {
            let mut d: Vec<u8> = [40u32, n as u32, 2 * n as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
            for r in px.chunks(n as usize).rev() { for p in r { d.extend(p.to_le_bytes()); } }
            d.extend(vec![0u8; ((n + 31) / 32 * 4 * n) as usize]);
            d
        };
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((d.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
        res(&mut out, 3, i as u16 + 1, &d);
    }
    res(&mut out, 14, 1, &group);
    println!("cargo:rerun-if-changed=release.txt");
    let ver = fs::read_to_string("release.txt").unwrap().lines().find(|l| l.starts_with(|c: char| c.is_ascii_digit())).expect("a version in release.txt").trim().to_string();
    println!("cargo:rustc-env=STIX_VERSION={ver}");
    let mut n: Vec<u32> = ver.split('.').map(|v| v.parse().expect("a version such as 1.0 or 1.0.1 in release.txt")).collect();
    n.resize(3, 0);
    let (hi, lo) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0u32].iter().flat_map(|v| v.to_le_bytes()).collect();
    // Task Manager shows FileDescription as the app's name.
    let text: Vec<_> = [("FileDescription", "Stix"), ("ProductName", "Stix"), ("InternalName", "Stix"), ("OriginalFilename", "Stix.exe"), ("FileVersion", &ver), ("ProductVersion", &ver)].iter().map(|(k, v)| node(k, true, &wide(v), &[])).collect();
    res(&mut out, 16, 1, &node("VS_VERSION_INFO", false, &fixed, &[
        node("StringFileInfo", true, &[], &[node("040904b0", true, &[], &text)]),
        node("VarFileInfo", true, &[], &[node("Translation", false, &[9, 4, 0xB0, 4], &[])]),
    ]));
    res(&mut out, 24, 1, br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility><application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings></application></assembly>"#);
    let p = Path::new(&env::var("OUT_DIR").unwrap()).join("stix.res");
    fs::write(&p, out).unwrap();
    println!("cargo:rustc-link-arg-bins={}", p.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    // Take Windows' files from System32 only. Otherwise a fake one lying next to a downloaded
    // installer would be loaded in place of the real one.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // Loaded only when a picture is saved, a dialog opens or an update is looked for, which keeps the idle app small.
    for d in ["gdiplus", "comdlg32", "ole32", "winhttp"] { println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{d}.dll"); }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}
