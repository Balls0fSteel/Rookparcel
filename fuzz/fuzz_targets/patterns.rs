//! The excluded file names list (D74): `patterns::SkipPatterns` (the `*` / `?` matcher compiled to
//! a bit-parallel automaton) against a plain dynamic-programming matcher, and `exclude`'s
//! `to_stored` bounds and `mask` rules. The input is a pattern list, a NUL, then file names one
//! per line (a leading `!` on a line marks a pad file).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rookparcel_frontend::exclude::{MAX_BYTES, MAX_PATTERNS, mask, to_stored};
use rookparcel_frontend::patterns::SkipPatterns;

/// `*` any run, `?` one character, over characters; the reference the automaton must agree with.
fn reference(pattern: &[char], name: &[char]) -> bool {
    // row[j]: the first j characters of the name match the pattern so far
    let mut row = vec![false; name.len() + 1];
    row[0] = true;
    for &p in pattern {
        let mut next = vec![false; name.len() + 1];
        if p == '*' {
            let mut any = false;
            for j in 0..=name.len() {
                any |= row[j];
                next[j] = any;
            }
        } else {
            for j in 1..=name.len() {
                next[j] = row[j - 1] && (p == '?' || p == name[j - 1]);
            }
        }
        row = next;
    }
    row[name.len()]
}

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let (list, names) = text.split_once('\0').unwrap_or((&text, ""));

    // the stored form: bounded, and a fixed point
    let stored = to_stored(list);
    assert!(stored.len() <= MAX_BYTES);
    assert!(stored.split("; ").filter(|p| !p.is_empty()).count() <= MAX_PATTERNS);
    assert_eq!(to_stored(&stored), stored);

    // the patterns the way `parse` reads them, kept short enough for the reference
    let p = SkipPatterns::parse(list);
    let texts: Vec<Vec<char>> = list
        .split(['|', ';', '\n', '\r'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.to_lowercase().chars().collect())
        .collect();
    assert_eq!(p.is_empty(), texts.is_empty());
    let small = texts.len() <= 8 && texts.iter().all(|t| t.len() <= 400);

    let mut files = Vec::new();
    for line in names.lines().take(64) {
        let (pad, name) = line.strip_prefix('!').map_or((false, line), |n| (true, n));
        let matched = p.matches(name);
        if small && name.len() <= 400 {
            let lower: Vec<char> = name.to_lowercase().chars().collect();
            let want = texts.iter().any(|t| reference(t, &lower));
            assert_eq!(matched, want, "{list:?} against {name:?}");
        }
        files.push((name, pad));
    }

    let m = mask(files.iter().copied(), &p);
    assert_eq!(m.len(), files.len());
    for (&excluded, &(_, pad)) in m.iter().zip(&files) {
        assert!(!(pad && excluded));
    }
    // a torrent is never left without a file to download, if it has one
    if files.iter().any(|f| !f.1) {
        assert!(files.iter().zip(&m).any(|(f, &e)| !f.1 && !e));
    }
});
