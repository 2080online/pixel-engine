//! `get_docs`: any topic and section give the text or an error.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::show::docs;

fuzz_target!(|data: &[u8]| {
    let text = String::from_utf8_lossy(data);
    let (topic, section) = text.split_once('\n').unwrap_or((&text, ""));
    let _ = docs(topic, section);
});
