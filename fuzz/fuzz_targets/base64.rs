//! The base64 decoder. Any text gives bytes or `None`. Encoded bytes decode to the same bytes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::base64::{decode, encode};

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = decode(text);
    }
    assert_eq!(decode(&encode(data)).as_deref(), Some(data));
});
