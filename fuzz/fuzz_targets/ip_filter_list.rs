//! A fetched IP block list: `ip_filter_list::parse_list`, with the gzip detection and inflating
//! in front of the parser. The same text wrapped as a stored gzip member must be read as the
//! text itself, and an accepted list must hold a rule, with no more lines refused than rules
//! taken.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rookparcel_frontend::ip_filter_list::parse_list;

/// `text` as a gzip member holding one stored deflate block (the trailer is not checked).
fn gzip_stored(text: &[u8]) -> Vec<u8> {
    let n = text.len().min(0xFFFF) as u16;
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 1];
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&(!n).to_le_bytes());
    out.extend_from_slice(&text[..n as usize]);
    out.extend_from_slice(&[0; 8]);
    out
}

fuzz_target!(|data: &[u8]| {
    if let Ok(l) = parse_list(data) {
        assert!(l.rules > 0 && l.invalid <= l.rules);
        assert!(!l.filter.is_empty());
    }
    if !data.starts_with(&[0x1f, 0x8b]) {
        let text = &data[..data.len().min(0xFFFF)];
        let unzipped = parse_list(&gzip_stored(text));
        let direct = parse_list(text);
        match (unzipped, direct) {
            (Ok(a), Ok(b)) => assert_eq!((a.rules, a.invalid), (b.rules, b.invalid)),
            (Err(a), Err(b)) => assert_eq!(a, b),
            (a, b) => panic!("gzip {:?} against plain {:?}", a.map(|l| l.rules), b.map(|l| l.rules)),
        }
    }
});
