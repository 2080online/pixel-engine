//! The `.ase` reader. A read gives a sprite or an error. A sprite that the reader gives can be shown (each
//! frame flattened, as `view_sprite` and `check` do), validated, written and read again. The second file is the
//! same as the first, and it shows the same pixels: a save loses nothing that the reader took.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::flatten::flatten_file;

fuzz_target!(|data: &[u8]| {
    let Ok(sprite) = read_ase(data) else { return };
    let frames = sprite.frames.len().min(4) as u16;
    let pictures: Vec<_> = (0..frames).map(|frame| flatten_file(&sprite, frame).ok()).collect();
    if sprite.validate().is_err() {
        return;
    }
    let bytes = write_ase(&sprite).expect("a valid sprite that the reader gave must write");
    let again = read_ase(&bytes).expect("a file that the writer made must read");
    assert_eq!(again.layers.len(), sprite.layers.len());
    assert_eq!(again.frames.len(), sprite.frames.len());
    for (frame, picture) in pictures.iter().enumerate() {
        assert!(
            flatten_file(&again, frame as u16).ok() == *picture,
            "frame {frame} shows other pixels after a save"
        );
    }
    assert!(
        write_ase(&again).expect("the second write") == bytes,
        "a second save gives another file"
    );
});
