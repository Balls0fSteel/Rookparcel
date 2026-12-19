//! The zip reader on arbitrary bytes: never a panic, every returned entry within the limits and
//! named safely.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rookparcel_core::util::zip::{Limits, read, safe_name};

fuzz_target!(|data: &[u8]| {
    let limits = Limits { max_entries: 1000, max_entry: 1 << 20, max_total: 4 << 20, max_ratio: 1000 };
    if let Ok(entries) = read(data, limits) {
        assert!(entries.len() <= 1000);
        let mut total = 0u64;
        for e in &entries {
            assert!(e.data.len() as u64 <= limits.max_entry);
            total += e.data.len() as u64;
            assert_eq!(safe_name(&e.name).as_deref(), Ok(e.name.as_str()));
        }
        assert!(total <= limits.max_total);
    }
    let _ = read(data, Limits::DEFAULT);
});
