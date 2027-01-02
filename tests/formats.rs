//! The file formats against themselves: what the engine writes, it reads back as the same thing, and
//! damaged input gives an error and never a crash.

mod common;

use common::{Rng, random_aseprite, random_image, random_sprite};
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::flatten::flatten;
use pixel_engine::png_io::{read_png, write_png};
use pixel_engine::sprite::LAYER_VISIBLE;
use pixel_engine::{Cel, CelContent, ColorMode, Error, Image, Layer, Sprite};

#[test]
fn png_keeps_every_pixel_and_the_same_picture_gives_the_same_bytes() {
    let mut rng = Rng::new(1);
    for _ in 0..60 {
        let (w, h) = (rng.between(1, 70) as u32, rng.between(1, 70) as u32);
        let image = random_image(&mut rng, w, h);
        let bytes = write_png(&image).unwrap();
        assert_eq!(read_png(&bytes).unwrap(), image);
        assert_eq!(write_png(&image).unwrap(), bytes);
    }
}

#[test]
fn png_reader_gives_an_error_for_data_that_is_not_a_png() {
    assert!(matches!(read_png(b"this is not a png"), Err(Error::Format(_))));
    let bytes = write_png(&Image::new(8, 8).unwrap()).unwrap();
    assert!(read_png(&bytes[..bytes.len() / 2]).is_err());
}

#[test]
fn ase_keeps_the_whole_sprite() {
    for seed in 0..300 {
        let sprite = random_sprite(seed);
        let bytes = write_ase(&sprite).unwrap();
        let back = read_ase(&bytes).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert_eq!(back, sprite, "seed {seed}");
        assert_eq!(write_ase(&back).unwrap(), bytes, "seed {seed}: the same sprite gave other bytes");
    }
}

#[test]
fn ase_reader_gives_an_error_for_a_file_that_ends_early() {
    let bytes = write_ase(&random_sprite(7)).unwrap();
    for end in (0..bytes.len()).step_by(11) {
        assert!(read_ase(&bytes[..end]).is_err(), "a file cut at byte {end} was read");
    }
}

#[test]
fn ase_reader_never_crashes_on_damaged_bytes() {
    let mut rng = Rng::new(99);
    for seed in 0..40 {
        let bytes = write_ase(&random_sprite(seed)).unwrap();
        for _ in 0..60 {
            let mut damaged = bytes.clone();
            for _ in 0..rng.between(1, 4) {
                let at = rng.below(damaged.len() as u32) as usize;
                damaged[at] = rng.below(256) as u8;
            }
            // Each result is right: the sprite that the bytes now describe, or an error.
            let _ = read_ase(&damaged);
        }
    }
}

#[test]
fn ase_keeps_what_aseprite_has_and_libresprite_does_not() {
    for seed in 0..300 {
        let sprite = random_aseprite(seed);
        let bytes = write_ase(&sprite).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        let mut back = read_ase(&bytes).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        for frame in 0..sprite.frames.len() as u16 {
            assert_eq!(
                flatten(&back, frame).unwrap(),
                flatten(&sprite, frame).unwrap(),
                "seed {seed}, frame {frame}"
            );
        }
        assert_eq!(write_ase(&back).unwrap(), bytes, "seed {seed}: the same sprite gave other bytes");
        // The read adds notes, the indexes of the file and the colours that the palette did not have.
        assert_eq!(back.palette[..sprite.palette.len()], sprite.palette, "seed {seed}");
        back.palette.truncate(sprite.palette.len());
        back.warnings.clear();
        for cel in back.layers.iter_mut().flat_map(|layer| layer.cels.values_mut()) {
            cel.indexes = None;
        }
        assert_eq!(back, sprite, "seed {seed}");
    }
}

#[test]
fn ase_writer_refuses_a_link_that_points_forward() {
    let mut sprite = Sprite::new(4, 4).unwrap();
    sprite.frames.push(sprite.frames[0]);
    let mut layer = Layer::new("ink");
    layer.cels.insert(1, Cel::new(0, 0, Image::new(4, 4).unwrap()));
    layer.cels.insert(0, Cel::with_content(CelContent::Link(1)));
    sprite.layers.push(layer);
    let error = write_ase(&sprite).unwrap_err();
    assert!(error.to_string().contains("earlier frame"), "{error}");
}

#[test]
fn flatten_puts_the_upper_layer_over_the_lower_one_and_skips_a_hidden_layer() {
    let mut sprite = Sprite::new(2, 1).unwrap();
    let mut lower = Layer::new("fill");
    lower.cels.insert(
        0,
        Cel::new(0, 0, Image::from_rgba(2, 1, vec![255, 0, 0, 255, 255, 0, 0, 255]).unwrap()),
    );
    let mut upper = Layer::new("ink");
    upper
        .cels
        .insert(0, Cel::new(1, 0, Image::from_rgba(1, 1, vec![0, 0, 255, 255]).unwrap()));
    sprite.layers = vec![lower, upper];
    assert_eq!(flatten(&sprite, 0).unwrap().data(), &[255, 0, 0, 255, 0, 0, 255, 255]);
    sprite.layers[1].flags &= !LAYER_VISIBLE;
    assert_eq!(flatten(&sprite, 0).unwrap().data(), &[255, 0, 0, 255, 255, 0, 0, 255]);
}

#[test]
fn flatten_clips_a_cel_that_is_partly_outside_the_sprite() {
    let mut sprite = Sprite::new(2, 2).unwrap();
    let mut layer = Layer::new("ink");
    layer
        .cels
        .insert(0, Cel::new(-1, 1, Image::from_rgba(2, 2, [9, 9, 9, 255].repeat(4)).unwrap()));
    sprite.layers.push(layer);
    let flat = flatten(&sprite, 0).unwrap();
    assert_eq!(flat.get(0, 0), Some([0, 0, 0, 0]));
    assert_eq!(flat.get(0, 1), Some([9, 9, 9, 255]));
    assert_eq!(flat.get(1, 1), Some([0, 0, 0, 0]));
}

/// A sprite of 2 × 1 pixels: a colour and an empty pixel, with a layer above it in a blend mode.
fn two_layers(blend_mode: u16, below: [u8; 4], above: [u8; 4]) -> Sprite {
    let mut sprite = Sprite::new(2, 1).unwrap();
    let mut base = Layer::new("base");
    base.cels.insert(0, Cel::new(0, 0, Image::from_rgba(1, 1, below.to_vec()).unwrap()));
    let mut shade = Layer::new("shade");
    shade.blend_mode = blend_mode;
    shade
        .cels
        .insert(0, Cel::new(0, 0, Image::from_rgba(2, 1, above.repeat(2)).unwrap()));
    sprite.layers.extend([base, shade]);
    sprite
}

#[test]
fn flatten_shows_the_blend_mode_of_a_layer() {
    let sprite = two_layers(1, [200, 100, 50, 255], [100, 200, 30, 255]);
    let flat = flatten(&sprite, 0).unwrap();
    assert_eq!(flat.get(0, 0), Some([78, 78, 6, 255]));
    // Nothing is below the second pixel, so it keeps its colour.
    assert_eq!(flat.get(1, 0), Some([100, 200, 30, 255]));

    // The mode is in the file again after a save.
    let read = read_ase(&write_ase(&sprite).unwrap()).unwrap();
    assert_eq!(read.layers[1].blend_mode, 1);
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
}

#[test]
fn a_grey_scale_sprite_has_no_hue_or_saturation_modes() {
    let (below, above) = ([200, 200, 200, 255], [40, 40, 40, 255]);
    for mode in 12..16 {
        let mut sprite = two_layers(mode, below, above);
        sprite.color_mode = ColorMode::Greyscale;
        assert_eq!(flatten(&sprite, 0).unwrap().get(0, 0), Some(above), "mode {mode}");
    }
}

#[test]
fn a_blend_mode_with_an_unknown_number_stays_in_the_file() {
    let sprite = two_layers(40, [200, 100, 50, 255], [100, 200, 30, 255]);
    assert_eq!(flatten(&sprite, 0).unwrap().get(0, 0), Some([100, 200, 30, 255]));
    let read = read_ase(&write_ase(&sprite).unwrap()).unwrap();
    assert_eq!(read.layers[1].blend_mode, 40);
    assert!(read.warnings[0].contains("\"shade\" has the blend mode 40"), "{:?}", read.warnings);
}
