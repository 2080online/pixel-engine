//! The `.ase` reader. A read gives a sprite or an error. A sprite that the reader gives can be shown (each
//! frame flattened, as `view_sprite` and `check` do), validated, written and read again.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::flatten::flatten_file;

fuzz_target!(|data: &[u8]| {
    let Ok(sprite) = read_ase(data) else { return };
    for frame in 0..sprite.frames.len().min(4) {
        let _ = flatten_file(&sprite, frame as u16);
    }
    if sprite.validate().is_err() {
        return;
    }
    let bytes = write_ase(&sprite).expect("a valid sprite that the reader gave must write");
    let again = read_ase(&bytes).expect("a file that the writer made must read");
    assert_eq!(again.layers.len(), sprite.layers.len());
    assert_eq!(again.frames.len(), sprite.frames.len());
});
