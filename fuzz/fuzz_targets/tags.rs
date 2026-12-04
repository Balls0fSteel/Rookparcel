//! Tag names and lists (D76): `tags::normalize`, `parse_list`, the sort order that `sort` and
//! `cmp_lists` use, and the preference key helpers. The checks: a normalized name is a fixed
//! point of `normalize`; a parsed list holds valid names, each once, in order, and joins and
//! parses back as it was; `cmp` is a total order (a sort panics on one that is not).
#![no_main]

use std::cmp::Ordering;

use libfuzzer_sys::fuzz_target;
use rookparcel_frontend::tags::{
    MAX_TAG_BYTES, cmp, cmp_lists, display, join, key_of, menu_text, normalize, parse_list, sort, torrent_key,
};

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);

    if let Ok(n) = normalize(&text) {
        assert!(!n.is_empty() && n.len() <= MAX_TAG_BYTES);
        assert!(!n.contains(',') && !n.chars().any(char::is_control));
        assert_eq!(n, n.trim());
        assert_eq!(normalize(&n), Ok(n.clone()));
        let _ = menu_text(&n);
    }

    let list = parse_list(&text);
    for (i, t) in list.iter().enumerate() {
        assert_eq!(normalize(t).as_deref(), Ok(t.as_str()));
        if i > 0 {
            assert_ne!(cmp(&list[i - 1], t), Ordering::Greater, "{list:?}");
            assert_ne!(list[i - 1], *t, "duplicate in {list:?}");
        }
    }
    assert_eq!(parse_list(&join(&list)), list);
    let _ = display(&list);

    // order laws over three names from the input
    let names: Vec<&str> = text.split(',').take(3).collect();
    if let [a, b, c] = names[..] {
        assert_eq!(cmp(a, b), cmp(b, a).reverse());
        assert_eq!(cmp(a, a), Ordering::Equal);
        if cmp(a, b) != Ordering::Greater && cmp(b, c) != Ordering::Greater {
            assert_ne!(cmp(a, c), Ordering::Greater, "{a:?} {b:?} {c:?}");
        }
        if cmp(a, b) == Ordering::Equal {
            assert_eq!(cmp(a, c), cmp(b, c), "{a:?} {b:?} {c:?}");
        }
    }
    let mut all: Vec<String> = text.split(',').map(str::to_owned).collect();
    sort(&mut all);
    if let (Some(a), Some(b)) = (all.first(), all.get(1)) {
        assert_eq!(cmp_lists(std::slice::from_ref(a), std::slice::from_ref(b)), cmp(a, b));
    }

    // preference keys
    let _ = key_of(&text);
    if !text.is_empty() && !text.contains('.') {
        assert_eq!(key_of(&torrent_key(&text)), Some(&*text));
    }
});
