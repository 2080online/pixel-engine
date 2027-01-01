//! The rules of `check` (JSON from an agent or a file). Wrong rules give an error, never a panic.
//! A file that a rule names is one fixed sprite ("a.ase") or an error, so the target reads no real file.
#![no_main]

use libfuzzer_sys::fuzz_target;
use pixel_engine::check::{Source, run};
use pixel_engine::{Cel, Image, Layer, Sprite};

fn sprite() -> Sprite {
    let mut sprite = Sprite::new(8, 6).unwrap();
    let mut data = Vec::new();
    for i in 0..(5 * 4) {
        data.extend_from_slice(&[i as u8 * 12, 40, 200 - i as u8, if i % 3 == 0 { 0 } else { 255 }]);
    }
    let mut layer = Layer::new("ink");
    layer.cels.insert(0, Cel::new(1, 1, Image::from_rgba(5, 4, data).unwrap()));
    sprite.layers.push(layer);
    sprite.layers.push(Layer::new("fill"));
    sprite
}

fuzz_target!(|data: &[u8]| {
    let Ok(rules) = serde_json::from_slice::<serde_json::Value>(data) else {
        return;
    };
    let active = sprite();
    let load = |path: &str| -> Result<Sprite, String> {
        if path == "a.ase" {
            Ok(sprite())
        } else {
            Err(format!("no file at {path}"))
        }
    };
    let source = Source {
        active: Some(&active),
        load: &load,
    };
    if let Ok(report) = run(&rules, &source) {
        let _ = report.text();
        let _ = report.json();
    }
});
