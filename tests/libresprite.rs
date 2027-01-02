//! The file formats against LibreSprite, in both directions.
//!
//! These tests start the LibreSprite binary named in `PIXEL_ENGINE_LIBRESPRITE`. Without it they print
//! "skipped" and pass. With `PIXEL_ENGINE_REQUIRE_LIBRESPRITE=1` a missing binary is a failure.
//!
//! - What the engine writes, LibreSprite reads: LibreSprite opens the file and saves it again, and the
//!   engine reads that second file as the same sprite.
//! - Both programs show the same pixels: LibreSprite's flat PNG of each frame is the engine's flatten. So does
//!   each blend mode that LibreSprite has.
//! - What LibreSprite makes, the engine reads: a sprite that a LibreSprite script draws, with a layer
//!   opacity, a cel opacity, a moved cel, a second frame and a tag.

mod common;

use std::path::Path;

use common::{Rng, convert, js, libresprite, random_aseprite, random_image, random_sprite, run_script, same_picture, scratch};
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::flatten::flatten;
use pixel_engine::png_io::{read_png, write_png};
use pixel_engine::sprite::LAYER_VISIBLE;
use pixel_engine::{AniDir, Cel, CelContent, ColorMode, Image, Layer, Sprite};

/// LibreSprite's flat PNG of each frame. One frame gives `flat.png`; more frames give `flat1.png`, `flat2.png`...
fn flat_frames(folder: &Path, frames: usize) -> Vec<Image> {
    (0..frames)
        .map(|frame| {
            let single = folder.join("flat.png");
            let path = if frames == 1 && single.is_file() {
                single
            } else {
                folder.join(format!("flat{}.png", frame + 1))
            };
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("LibreSprite did not write {}: {e}", path.display()));
            read_png(&bytes).unwrap()
        })
        .collect()
}

/// The first difference between two sprites in words, or nothing.
fn difference(a: &Sprite, b: &Sprite) -> Option<String> {
    if (a.width, a.height) != (b.width, b.height) {
        return Some(format!("size {}x{} and {}x{}", a.width, a.height, b.width, b.height));
    }
    if a.frames != b.frames {
        return Some(format!("frames {:?} and {:?}", a.frames, b.frames));
    }
    if a.tags != b.tags {
        return Some(format!("tags {:?} and {:?}", a.tags, b.tags));
    }
    if a.palette != b.palette {
        return Some(format!("palettes of {} and {} colours differ", a.palette.len(), b.palette.len()));
    }
    if a.transparent_index != b.transparent_index {
        return Some("transparent index".into());
    }
    if a.layers.len() != b.layers.len() {
        return Some(format!("{} layers and {} layers", a.layers.len(), b.layers.len()));
    }
    for (i, (x, y)) in a.layers.iter().zip(&b.layers).enumerate() {
        if (&x.name, x.flags, x.blend_mode, x.opacity, &x.user_data) != (&y.name, y.flags, y.blend_mode, y.opacity, &y.user_data) {
            return Some(format!(
                "layer {i}: {:?} and {:?}",
                (&x.name, x.flags, x.blend_mode, x.opacity, &x.user_data),
                (&y.name, y.flags, y.blend_mode, y.opacity, &y.user_data)
            ));
        }
        if x.cels.keys().ne(y.cels.keys()) {
            return Some(format!("layer {i} has cels at {:?} and at {:?}", x.cels.keys(), y.cels.keys()));
        }
        for (frame, cel) in &x.cels {
            let other = &y.cels[frame];
            if (cel.x, cel.y, cel.opacity, &cel.user_data) != (other.x, other.y, other.opacity, &other.user_data) {
                return Some(format!(
                    "layer {i} frame {frame}: {:?} and {:?}",
                    (cel.x, cel.y, cel.opacity, &cel.user_data),
                    (other.x, other.y, other.opacity, &other.user_data)
                ));
            }
            if cel.content != other.content {
                return Some(format!("layer {i} frame {frame}: the cel content differs"));
            }
        }
    }
    None
}

#[test]
fn libresprite_reads_a_png_of_the_engine_and_the_engine_reads_a_png_of_libresprite() {
    let Some(binary) = libresprite() else { return };
    let mut rng = Rng::new(5);
    for round in 0..12 {
        let folder = scratch("png");
        let (w, h) = (rng.between(1, 48) as u32, rng.between(1, 48) as u32);
        let image = random_image(&mut rng, w, h);
        std::fs::write(folder.join("in.png"), write_png(&image).unwrap()).unwrap();
        let script = format!(
            "if (!app.open({})) console.log('@@E');\nelse {{ console.log('@@S|' + app.activeSprite.width + '|' + app.activeSprite.height); command.SaveFileCopyAs({{filename: {}}}); }}\nconsole.log('@@END');\n",
            js(&folder.join("in.png")),
            js(&folder.join("flat.png"))
        );
        let lines = run_script(&binary, &folder, &script);
        assert_eq!(
            lines,
            vec![format!("S|{w}|{h}")],
            "round {round}: LibreSprite did not open the engine's PNG"
        );
        let back = flat_frames(&folder, 1).remove(0);
        same_picture(&back, &image).unwrap_or_else(|e| panic!("round {round}: {e}"));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

#[test]
fn libresprite_reads_what_the_engine_writes_and_shows_the_same_pixels() {
    let Some(binary) = libresprite() else { return };
    // PIXEL_ENGINE_SPRITES sets how many random sprites pass through LibreSprite. The default is 60.
    let count = std::env::var("PIXEL_ENGINE_SPRITES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    for seed in 0..count {
        let sprite = random_sprite(seed);
        let folder = scratch("ase");
        std::fs::write(folder.join("in.ase"), write_ase(&sprite).unwrap()).unwrap();
        let script = format!(
            "if (!app.open({})) console.log('@@E');\nelse {{\n  const s = app.activeSprite;\n  console.log('@@S|' + s.width + '|' + s.height + '|' + s.layerCount + '|' + s.totalFrames);\n  command.SaveFileCopyAs({{filename: {}}});\n  command.SaveFileAs({{filename: {}}});\n}}\nconsole.log('@@END');\n",
            js(&folder.join("in.ase")),
            js(&folder.join("flat.png")),
            js(&folder.join("resaved.ase"))
        );
        let lines = run_script(&binary, &folder, &script);
        assert_eq!(
            lines,
            vec![format!(
                "S|{}|{}|{}|{}",
                sprite.width,
                sprite.height,
                sprite.layers.len(),
                sprite.frames.len()
            )],
            "seed {seed}: LibreSprite did not open the engine's file as it is"
        );

        // LibreSprite read the file and wrote it again: the engine reads the same sprite from that file.
        let resaved = read_ase(&std::fs::read(folder.join("resaved.ase")).unwrap()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        assert!(resaved.warnings.is_empty(), "seed {seed}: {:?}", resaved.warnings);
        if let Some(text) = difference(&sprite, &resaved) {
            panic!("seed {seed}: after a pass through LibreSprite: {text}");
        }

        // Both programs show the same pixels for each frame.
        for (frame, flat) in flat_frames(&folder, sprite.frames.len()).iter().enumerate() {
            let own = flatten(&sprite, frame as u16).unwrap();
            same_picture(&own, flat).unwrap_or_else(|e| panic!("seed {seed}, frame {frame}: the engine first, LibreSprite second: {e}"));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

#[test]
fn libresprite_reads_an_indexed_and_a_grey_scale_file_of_the_engine() {
    let Some(binary) = libresprite() else { return };
    for seed in 0..45 {
        let mut sprite = random_aseprite(seed);
        // LibreSprite does not have these, so it would show another picture, or not open the file at all: its
        // command line stops at a chunk that it does not know.
        sprite.groups.iter_mut().for_each(|group| group.flags |= LAYER_VISIBLE);
        sprite.slices.clear();
        sprite.chunks.retain(|entry| entry.chunk.kind == 0x2007);
        for cel in sprite.layers.iter_mut().flat_map(|layer| layer.cels.values_mut()) {
            cel.z_index = 0;
            cel.chunks.clear();
        }
        // It saves an indexed sprite as an indexed PNG, which cannot hold a colour that two layers mix.
        if sprite.color_mode == ColorMode::Indexed {
            for layer in &mut sprite.layers {
                layer.opacity = 255;
                layer.cels.values_mut().for_each(|cel| cel.opacity = 255);
            }
        }
        // Its PNG writer stops at a transparent index outside the palette.
        sprite.transparent_index = sprite.transparent_index.min((sprite.palette.len() - 1).min(255) as u8);
        let bytes = write_ase(&sprite).unwrap();
        let folder = scratch("modes");
        std::fs::write(folder.join("in.ase"), &bytes).unwrap();
        convert(&binary, &folder, "in.ase", &["resaved.ase", "flat.png"]);

        for (frame, flat) in flat_frames(&folder, sprite.frames.len()).iter().enumerate() {
            let own = flatten(&sprite, frame as u16).unwrap();
            same_picture(&own, flat).unwrap_or_else(|e| panic!("seed {seed}, frame {frame}: the engine first, LibreSprite second: {e}"));
        }

        // The file of LibreSprite has the same mode, the same palette and the same indexes.
        let (read, resaved) = (
            read_ase(&bytes).unwrap(),
            read_ase(&std::fs::read(folder.join("resaved.ase")).unwrap()).unwrap_or_else(|e| panic!("seed {seed}: {e}")),
        );
        assert_eq!(
            (resaved.color_mode, resaved.transparent_index, &resaved.palette),
            (read.color_mode, read.transparent_index, &read.palette),
            "seed {seed}"
        );
        for (number, (a, b)) in read.layers.iter().zip(&resaved.layers).enumerate() {
            assert_eq!(a.name, b.name, "seed {seed}");
            for (frame, cel) in a.cels.iter().filter(|(_, cel)| matches!(cel.content, CelContent::Image(_))) {
                let other = &b.cels[frame];
                assert!(
                    (cel.x, cel.y, &cel.content, &cel.indexes) == (other.x, other.y, &other.content, &other.indexes),
                    "seed {seed}, layer {number}, frame {frame}: the cel differs"
                );
                assert_eq!(cel.indexes.is_some(), read.color_mode == ColorMode::Indexed);
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

#[test]
fn a_blend_mode_gives_the_pixels_of_libresprite() {
    let Some(binary) = libresprite() else { return };
    let folder = scratch("blend");
    for (color_mode, number) in [ColorMode::Rgb, ColorMode::Greyscale]
        .into_iter()
        .flat_map(|color_mode| (0..16).map(move |number| (color_mode, number)))
    {
        let mut rng = Rng::new(7 + u32::from(number));
        let size = 128;
        let mut picture = |opaque: bool| {
            let mut data = Vec::new();
            for _ in 0..size * size {
                // Often the values at which a formula changes, and often two equal parts.
                let mut color = [0u8; 4];
                for i in 0..3 {
                    color[i] = match rng.below(6) {
                        0 => 0,
                        1 => 255,
                        2 => 127,
                        3 => color[0],
                        _ => rng.below(256) as u8,
                    };
                }
                if color_mode == ColorMode::Greyscale {
                    color = [color[2]; 4];
                }
                color[3] = if opaque || rng.chance(50) { 255 } else { rng.below(256) as u8 };
                data.extend_from_slice(&color);
            }
            Image::from_rgba(size, size, data).unwrap()
        };
        // An opaque backdrop: LibreSprite mixes a mode with the colour of an empty pixel, and the engine does not.
        let (below, above) = (picture(true), picture(false));
        let mut sprite = Sprite::new(size as u16, size as u16).unwrap();
        sprite.color_mode = color_mode;
        for (name, image, blend_mode, opacity) in [("base", &below, 0, 255), ("shade", &above, number, 190)] {
            let mut layer = Layer::new(name);
            layer.blend_mode = blend_mode;
            layer.opacity = opacity;
            layer.cels.insert(0, Cel::new(0, 0, image.clone()));
            sprite.layers.push(layer);
        }
        std::fs::write(folder.join("in.ase"), write_ase(&sprite).unwrap()).unwrap();
        convert(&binary, &folder, "in.ase", &["flat.png"]);
        let flat = flat_frames(&folder, 1).remove(0);
        let own = flatten(&sprite, 0).unwrap();
        for (x, y) in (0..size).flat_map(|y| (0..size).map(move |x| (x, y))) {
            let (b, a) = (below.get(x, y).unwrap(), above.get(x, y).unwrap());
            // LibreSprite's fault with a hue or a saturation, when the two least parts of a colour are equal.
            let mut least = if number == 12 { a } else { b };
            least[..3].sort_unstable();
            if color_mode == ColorMode::Rgb && (number == 12 || number == 13) && least[0] == least[1] {
                continue;
            }
            let (got, want) = (own.get(x, y).unwrap(), flat.get(x, y).unwrap());
            assert_eq!(got, want, "{color_mode:?}, mode {number}: {a:?} over {b:?}, LibreSprite second");
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The pixel that the LibreSprite script draws at (x, y) of layer `l`, frame `f`.
fn drawn(l: u32, f: u32, x: u32, y: u32) -> [u8; 4] {
    if (x * 3 + y * 5 + l * 7 + f).is_multiple_of(4) {
        return [0, 0, 0, 0];
    }
    let alpha = if (x + y + l).is_multiple_of(3) { 128 } else { 255 };
    [
        ((x * 40 + l * 90) % 256) as u8,
        ((y * 40 + f * 30) % 256) as u8,
        (((x + y) * 20 + l * 50) % 256) as u8,
        alpha,
    ]
}

#[test]
fn the_engine_reads_what_libresprite_makes() {
    let Some(binary) = libresprite() else { return };
    let folder = scratch("made");
    let script = format!(
        r#"const col = app.pixelColor;
command.NewFile({{width: 12, height: 10}});
const s = app.activeSprite;
s.layer(0).name = 'base';
const px = function (l, f, x, y) {{
  if ((x * 3 + y * 5 + l * 7 + f) % 4 === 0) return col.rgba(0, 0, 0, 0);
  return col.rgba((x * 40 + l * 90) % 256, (y * 40 + f * 30) % 256, ((x + y) * 20 + l * 50) % 256, (x + y + l) % 3 === 0 ? 128 : 255);
}};
const fill = function (img, l, f) {{ for (let y = 0; y < img.height; y++) for (let x = 0; x < img.width; x++) img.putPixel(x, y, px(l, f, x, y)); }};
fill(app.activeImage, 0, 0);
command.NewLayer({{name: 'glaze'}});
const cel = s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
fill(app.activeImage, 1, 0);
command.LayerProperties({{opacity: 150}});
cel.setPosition(4, -2);
command.CelProperties({{opacity: 200}});
command.NewLayer({{name: 'hidden notes'}});
s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
fill(app.activeImage, 2, 0);
s.layer(2).isVisible = false;
command.NewFrame({{content: 'empty'}});
s.layer(0).createCel(1);
fill(s.layer(0).cel(1).image, 0, 1);
command.NewFrameTag({{name: 'blink', from: 1, to: 2, 'ani-dir': 'reverse'}});
command.SaveFileCopyAs({{filename: {flat}}});
command.SaveFileAs({{filename: {ase}}});
console.log('@@S|' + s.layerCount + '|' + s.totalFrames);
console.log('@@END');
"#,
        flat = js(&folder.join("flat.png")),
        ase = js(&folder.join("made.ase"))
    );
    assert_eq!(run_script(&binary, &folder, &script), vec!["S|3|2".to_string()]);

    let sprite = read_ase(&std::fs::read(folder.join("made.ase")).unwrap()).unwrap();
    assert!(sprite.warnings.is_empty(), "{:?}", sprite.warnings);
    assert_eq!((sprite.width, sprite.height, sprite.frames.len()), (12, 10, 2));
    let names: Vec<&str> = sprite.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["base", "glaze", "hidden notes"]);
    assert_eq!(sprite.layers.iter().map(|l| l.opacity).collect::<Vec<_>>(), [255, 150, 255]);
    assert_eq!(
        sprite.layers.iter().map(|l| l.is_visible()).collect::<Vec<_>>(),
        [true, true, false]
    );
    assert_eq!(sprite.tags.len(), 1);
    assert_eq!(
        (
            sprite.tags[0].name.as_str(),
            sprite.tags[0].from,
            sprite.tags[0].to,
            sprite.tags[0].direction
        ),
        ("blink", 0, 1, AniDir::Reverse)
    );

    // Each cel holds the pixels that the script drew, at the place where the script put it.
    for (l, f, x0, y0, opacity) in [
        (0u32, 0u16, 0i16, 0i16, 255u8),
        (1, 0, 4, -2, 200),
        (2, 0, 0, 0, 255),
        (0, 1, 0, 0, 255),
    ] {
        let (cel, image) = sprite.layers[l as usize]
            .cel_image(f)
            .unwrap_or_else(|| panic!("layer {l} has no cel at frame {f}"));
        assert_eq!((cel.x, cel.y, cel.opacity), (x0, y0, opacity), "layer {l}, frame {f}");
        assert_eq!((image.width(), image.height()), (12, 10), "layer {l}, frame {f}");
        for y in 0..10 {
            for x in 0..12 {
                let (got, want) = (image.get(x, y).unwrap(), drawn(l, u32::from(f), x, y));
                assert!(
                    got == want || (got[3] == 0 && want[3] == 0),
                    "layer {l}, frame {f}, pixel ({x}, {y}): {got:?}, expected {want:?}"
                );
            }
        }
    }
    assert!(!sprite.layers[1].cels.contains_key(&1) && !sprite.layers[2].cels.contains_key(&1));

    for (frame, flat) in flat_frames(&folder, 2).iter().enumerate() {
        let own = flatten(&sprite, frame as u16).unwrap();
        same_picture(&own, flat).unwrap_or_else(|e| panic!("frame {frame}: the engine first, LibreSprite second: {e}"));
    }

    // The engine writes the sprite, and LibreSprite shows the same pixels again from that file.
    std::fs::write(folder.join("again.ase"), write_ase(&sprite).unwrap()).unwrap();
    let again = scratch("again");
    let script = format!(
        "if (!app.open({})) console.log('@@E');\nelse command.SaveFileCopyAs({{filename: {}}});\nconsole.log('@@END');\n",
        js(&folder.join("again.ase")),
        js(&again.join("flat.png"))
    );
    assert!(run_script(&binary, &again, &script).is_empty());
    for (frame, flat) in flat_frames(&again, 2).iter().enumerate() {
        same_picture(&flatten(&sprite, frame as u16).unwrap(), flat).unwrap_or_else(|e| panic!("again, frame {frame}: {e}"));
    }
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::remove_dir_all(&again).unwrap();
}

#[test]
fn blend_modes_and_layer_flags_come_back_from_libresprite() {
    let Some(binary) = libresprite() else { return };
    for seed in 0..12 {
        let mut rng = Rng::new(1000 + seed);
        let mut sprite = random_sprite(500 + seed);
        for layer in &mut sprite.layers {
            layer.blend_mode = rng.below(16) as u16;
            // Visible, editable, lock movement and continuous in each combination. Not the background bit.
            layer.flags = (rng.below(8) | (rng.below(2) << 4)) as u16;
        }
        let folder = scratch("modes");
        std::fs::write(folder.join("in.ase"), write_ase(&sprite).unwrap()).unwrap();
        let script = format!(
            "if (!app.open({})) console.log('@@E');\nelse command.SaveFileAs({{filename: {}}});\nconsole.log('@@END');\n",
            js(&folder.join("in.ase")),
            js(&folder.join("resaved.ase"))
        );
        assert!(run_script(&binary, &folder, &script).is_empty(), "seed {seed}");
        let resaved = read_ase(&std::fs::read(folder.join("resaved.ase")).unwrap()).unwrap();
        if let Some(text) = difference(&sprite, &resaved) {
            panic!("seed {seed}: after a pass through LibreSprite: {text}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

#[test]
fn the_engine_reads_a_sprite_with_a_background_layer_from_libresprite() {
    let Some(binary) = libresprite() else { return };
    for background in ["white", "black"] {
        let folder = scratch("background");
        let script = format!(
            r#"const col = app.pixelColor;
command.NewFile({{width: 9, height: 7, background: '{background}'}});
const s = app.activeSprite;
command.NewLayer({{name: 'paint'}});
s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
const img = app.activeImage;
for (let y = 0; y < 7; y++) for (let x = 0; x < 9; x++) if ((x + y) % 2) img.putPixel(x, y, col.rgba(x * 28, y * 36, 200, 40 + (x * y * 5) % 216));
command.LayerProperties({{opacity: 180}});
command.SaveFileCopyAs({{filename: {flat}}});
command.SaveFileAs({{filename: {ase}}});
console.log('@@S|' + s.layerCount + '|' + s.layer(0).isBackground);
console.log('@@END');
"#,
            flat = js(&folder.join("flat.png")),
            ase = js(&folder.join("made.ase"))
        );
        assert_eq!(run_script(&binary, &folder, &script), vec!["S|2|true".to_string()], "{background}");
        let sprite = read_ase(&std::fs::read(folder.join("made.ase")).unwrap()).unwrap();
        assert!(sprite.layers[0].is_background(), "{background}");
        let flat = flat_frames(&folder, 1).remove(0);
        same_picture(&flatten(&sprite, 0).unwrap(), &flat)
            .unwrap_or_else(|e| panic!("{background}: the engine first, LibreSprite second: {e}"));
        // Each pixel of the result is opaque: the background layer is under the paint.
        assert!(flat.data().as_chunks::<4>().0.iter().all(|p| p[3] == 255), "{background}");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
