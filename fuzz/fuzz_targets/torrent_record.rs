//! A backup's torrent record (`torrents/<key>.ini`, D109) on arbitrary text: never a panic, and
//! a record that parses writes back to text that parses to the same record.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rookparcel_core::library::TorrentRecord;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else { return };
    if let Ok((record, prefs)) = TorrentRecord::from_text(text) {
        let again = record.to_text(&prefs);
        let (back, back_prefs) = TorrentRecord::from_text(&again).expect("its own text parses");
        assert_eq!(back, record);
        assert_eq!(back_prefs, prefs);
        let _ = record.magnet_params();
        let mut d = record.clone();
        d.distrust();
        assert!(
            d.mapped_files()
                .values()
                .all(|p| !p.starts_with(['/', '\\']) && !p.split('/').any(|c| c == ".."))
        );
    }
});
