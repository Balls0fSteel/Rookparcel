//! PNG files as an icon pack brings them (D91): never a panic, the size cap kept, the pixels
//! as many as the header says, and the scaler's output always the square asked for.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rookparcel_frontend::icon_pack::{self, Image};
use rookparcel_frontend::icons::decode_png_limited;

fuzz_target!(|data: &[u8]| {
    if let Ok((w, h, rgba)) = decode_png_limited(data, icon_pack::MAX_SIDE) {
        assert!(w <= icon_pack::MAX_SIDE && h <= icon_pack::MAX_SIDE);
        assert_eq!(rgba.len(), w as usize * h as usize * 4);
        let img = Image { width: w, height: h, rgba };
        for px in [16, 24, 48] {
            let f = icon_pack::fit(&img, px);
            assert_eq!((f.width, f.height, f.rgba.len()), (px, px, (px * px * 4) as usize));
        }
    }
});
