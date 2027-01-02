//! The edits of a script on a hostile `.ase` file. The first 24 bytes of the input select the edits, and the rest
//! is the file. An edit gives a result or an error. What is left saves and opens again, and the undo of each edit
//! gives the same file as before the edits, unless one of them is a resize or a move of a cel.
#![no_main]

use std::path::PathBuf;

use libfuzzer_sys::fuzz_target;
use pixel_engine::access::Access;
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::script::Session;

/// The edits of one input: 6 steps of 4 bytes.
const EDITS: usize = 24;

fuzz_target!(|data: &[u8]| {
    let Some((edits, file)) = data.split_at_checked(EDITS) else {
        return;
    };
    let Ok(sprite) = read_ase(file) else { return };
    // A resize of a large sprite is slow and is not a fault.
    if usize::from(sprite.width) * usize::from(sprite.height) * sprite.frames.len() > 1 << 16 || sprite.layers.is_empty() {
        return;
    }
    let path = std::env::temp_dir().join(format!("pixel-engine-fuzz-{}.ase", std::process::id()));
    let copy: PathBuf = path.with_extension("copy.ase");
    std::fs::write(&path, file).unwrap();
    let (path, copy) = (path.to_str().unwrap(), copy.to_str().unwrap());

    let mut session = Session::new(None, Access::default());
    let Ok(id) = session.open(path) else { return };
    let before = session.sprite(id).ok().and_then(|sprite| write_ase(sprite).ok());
    let mut steps = 0;
    // A resize changes the colours of invisible pixels first, and an undo does not change them back. The position
    // of a cel has no undo step.
    let stays = edits.iter().step_by(4).any(|kind| [2, 7].contains(&(kind % 9)));
    for edit in edits.as_chunks::<4>().0 {
        let [kind, a, b, c] = *edit;
        let color = u32::from_le_bytes([a, b, c, if c & 1 == 0 { 255 } else { b }]);
        let layer = session.layer_uid(id, i64::from(a) % 4).ok().flatten();
        let done = match kind % 9 {
            0 => session.new_layer(Some("new"), b & 1 == 0).is_ok(),
            1 => session.new_frame().is_ok(),
            // Up to twice the size: a larger factor is slow and is not a fault.
            2 => {
                let (width, height) = (session.width(id).unwrap(), session.height(id).unwrap());
                let side = |old: u16, new: u8| i64::from(new) % (i64::from(old) * 2) + 1;
                session.sprite_size(side(width, a), side(height, b)).is_ok()
            }
            3 => session.set_size(id, Some(i64::from(a) + 1), Some(i64::from(b) + 1)).is_ok(),
            4 => session.to_rgb().unwrap_or(false),
            5 => layer.is_some_and(|layer| session.put_pixel(id, layer, 0, i64::from(b), i64::from(c), color).is_ok()),
            6 => layer.is_some_and(|layer| session.create_cel(id, layer, i64::from(b) % 4).is_ok()),
            7 => layer.is_some_and(|layer| {
                let (x, y) = (i64::from(b as i8) * 300, i64::from(c as i8) * 300);
                session.set_cel_position(id, layer, 0, Some(x), Some(y)).is_ok()
            }),
            _ => session.select_all(id).is_ok() && session.crop_sprite().unwrap_or(false),
        };
        steps += usize::from(done);
    }
    if let Ok(sprite) = session.sprite(id) {
        sprite.validate().expect("the edits must leave a valid sprite");
    }
    // A save refuses a colour that the mode of the file cannot hold, and nothing else.
    match session.save_as(id, copy, true) {
        Ok(()) => {
            read_ase(&std::fs::read(copy).unwrap()).expect("a file that a save made must read");
        }
        Err(error) => assert!(error.contains("command.ChangePixelFormat"), "{error}"),
    }
    for _ in 0..steps * 2 {
        session.undo();
    }
    let after = session.sprite(id).ok().and_then(|sprite| write_ase(sprite).ok());
    assert!(stays || after == before, "the undo of each edit gives another file");
});
