//! Writes the seed corpora of the fuzz targets: `.ase` files of random sprites (the generator of the tests),
//! PNG files of each colour type and bit depth, rule sets for `check`, and `get_docs` topics.
//!
//! `cargo run --release --bin make_seeds -- <corpus folder>` writes `<folder>/<target>/<name>`.

#[path = "../../tests/common/mod.rs"]
#[allow(dead_code, unused_imports)]
mod common;

use std::path::Path;

use pixel_engine::ase::write_ase;
use pixel_engine::png_io::{write_png, write_png_rgb};

fn put(folder: &Path, target: &str, name: &str, bytes: &[u8]) {
    let dir = folder.join(target);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
}

/// A PNG with the `png` library, for the colour types and depths that the engine does not write.
fn png_file(width: u32, height: u32, colour: png::ColorType, depth: png::BitDepth, trns: Option<&[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(colour);
        encoder.set_depth(depth);
        if colour == png::ColorType::Indexed {
            encoder.set_palette((0..16u8).flat_map(|i| [i * 16, 255 - i * 16, i * 7]).collect::<Vec<u8>>());
        }
        if let Some(trns) = trns {
            encoder.set_trns(trns.to_vec());
        }
        let mut writer = encoder.write_header().unwrap();
        let samples = match colour {
            png::ColorType::Grayscale | png::ColorType::Indexed => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
        };
        let bits = samples * depth as u32;
        let row = (width * bits).div_ceil(8) as usize;
        let mut rng = common::Rng::new(width * 31 + height);
        let mut data: Vec<u8> = (0..row * height as usize).map(|_| rng.below(256) as u8).collect();
        if colour == png::ColorType::Indexed && depth == png::BitDepth::Eight {
            data.iter_mut().for_each(|b| *b %= 16);
        }
        writer.write_image_data(&data).unwrap();
    }
    out
}

fn main() {
    let folder = std::env::args().nth(1).expect("give the corpus folder");
    let folder = Path::new(&folder);

    let mut rng = common::Rng::new(5);
    for seed in 1..=40 {
        for (name, mut sprite) in [("random", common::random_sprite(seed)), ("aseprite", common::random_aseprite(seed))] {
            for layer in &mut sprite.layers {
                layer.blend_mode = rng.below(19) as u16;
            }
            let file = write_ase(&sprite).unwrap();
            put(folder, "ase", &format!("{name}-{seed}.ase"), &file);
            let edits: Vec<u8> = (0..24).map(|_| rng.below(256) as u8).collect();
            put(folder, "ase_edit", &format!("{name}-{seed}.bin"), &[edits, file].concat());
        }
    }
    for seed in 1..=8 {
        let image = common::random_image(&mut common::Rng::new(seed), seed * 3, seed * 2 + 1);
        put(folder, "png", &format!("rgba-{seed}.png"), &write_png(&image).unwrap());
        put(folder, "png", &format!("rgb-{seed}.png"), &write_png_rgb(&image).unwrap());
    }
    use png::{BitDepth as D, ColorType as C};
    let kinds: &[(&str, C, D, Option<&[u8]>)] = &[
        ("grey1", C::Grayscale, D::One, None),
        ("grey2", C::Grayscale, D::Two, None),
        ("grey4", C::Grayscale, D::Four, None),
        ("grey8", C::Grayscale, D::Eight, None),
        ("grey8-trns", C::Grayscale, D::Eight, Some(&[0, 7])),
        ("grey16", C::Grayscale, D::Sixteen, None),
        ("grey-alpha8", C::GrayscaleAlpha, D::Eight, None),
        ("grey-alpha16", C::GrayscaleAlpha, D::Sixteen, None),
        ("rgb16", C::Rgb, D::Sixteen, None),
        ("rgb8-trns", C::Rgb, D::Eight, Some(&[0, 1, 0, 2, 0, 3])),
        ("rgba16", C::Rgba, D::Sixteen, None),
        ("pal1", C::Indexed, D::One, None),
        ("pal2", C::Indexed, D::Two, None),
        ("pal4", C::Indexed, D::Four, None),
        ("pal8", C::Indexed, D::Eight, None),
        ("pal8-trns", C::Indexed, D::Eight, Some(&[0, 128, 255])),
    ];
    for &(name, colour, depth, trns) in kinds {
        put(folder, "png", &format!("{name}.png"), &png_file(7, 5, colour, depth, trns));
        put(folder, "png", &format!("{name}-9x9.png"), &png_file(9, 9, colour, depth, trns));
    }

    let rules = [
        r#"{"rules": [{"rule": "size", "width": 8, "height": 6}]}"#,
        r#"{"rules": [{"rule": "size", "cell": [4, 3]}]}"#,
        r#"{"rules": [{"rule": "colours", "min": 2, "max": 12}]}"#,
        r##"{"rules": [{"rule": "colours", "only": ["#c82828", "#141824ff"]}]}"##,
        r#"{"rules": [{"rule": "colours", "from": "a.ase", "area": {"x": 0, "y": 0, "width": 4, "height": 4}}]}"#,
        r#"{"rules": [{"rule": "colours", "max": 2, "area": {"cell": [0, 0], "size": [4, 4]}}]}"#,
        r#"{"rules": [{"rule": "alpha", "name": "hard edges"}]}"#,
        r#"{"rules": [{"rule": "unchanged", "base": "a.ase", "except": [{"cell": [1, 0], "size": [4, 4]}]}]}"#,
        r#"{"rules": [{"rule": "unchanged", "base": "b.png", "except": [{"x": 2, "y": 0, "width": 3, "height": 3}]}]}"#,
        r#"{"rules": [{"rule": "layers", "names": ["ink", "fill"]}]}"#,
        r#"[{"file": "a.ase", "frame": 0, "rules": [{"rule": "alpha"}]}, {"rules": [{"rule": "size", "width": 1}]}]"#,
    ];
    for (n, text) in rules.iter().enumerate() {
        put(folder, "check_rules", &format!("rules-{n}.json"), text.as_bytes());
    }

    for (n, text) in ["guide", "reference\ntools", "reference\nSprite", "examples", "reference\napp", "\n"]
        .iter()
        .enumerate()
    {
        put(folder, "docs", &format!("topic-{n}.txt"), text.as_bytes());
    }
    for (n, text) in ["aGVsbG8=", "AQID\n", "a-_b", "QQ==", ""].iter().enumerate() {
        put(folder, "base64", &format!("text-{n}.txt"), text.as_bytes());
    }
}
