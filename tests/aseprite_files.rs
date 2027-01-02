//! Files that Aseprite makes and LibreSprite does not: indexed and grey-scale sprites, groups, slices, and the
//! data that the engine keeps and does not read.
//!
//! The files of these tests come from a small writer in this file, not from the engine's writer, so that a fault
//! in the engine cannot hide itself. `chunks` reads a file back in the same way.

mod common;

use std::io::{Read, Write};
use std::path::Path;

use common::{js, scratch};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use pixel_engine::ase::{read_ase, write_ase, write_ase_file};
use pixel_engine::flatten::flatten;
use pixel_engine::script::{Run, RunOptions, run};
use pixel_engine::{ColorMode, Image, Sprite};

// --- A small writer and reader ---------------------------------------------------------------------------

type Chunk = (u16, Vec<u8>);

/// Joins numbers and texts into the bytes of a chunk.
#[derive(Default)]
struct Body(Vec<u8>);

impl Body {
    fn u8(mut self, values: &[u8]) -> Self {
        self.0.extend_from_slice(values);
        self
    }
    fn u16(mut self, values: &[u16]) -> Self {
        values.iter().for_each(|v| self.0.extend_from_slice(&v.to_le_bytes()));
        self
    }
    fn i32(mut self, values: &[i32]) -> Self {
        values.iter().for_each(|v| self.0.extend_from_slice(&v.to_le_bytes()));
        self
    }
    fn zeros(mut self, count: usize) -> Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
    fn text(self, text: &str) -> Self {
        self.u16(&[text.len() as u16]).u8(text.as_bytes())
    }
    fn of(self, kind: u16) -> Chunk {
        (kind, self.0)
    }
}

fn body() -> Body {
    Body::default()
}

struct Header {
    depth: u16,
    size: (u16, u16),
    flags: i32,
    transparent: u8,
    colors: u16,
    ratio_and_grid: [u8; 10],
}

const INDEXED: Header = Header {
    depth: 8,
    size: (4, 3),
    flags: 1,
    transparent: 0,
    colors: 5,
    ratio_and_grid: [0; 10],
};

fn file(header: &Header, frames: &[Vec<Chunk>]) -> Vec<u8> {
    let mut parts = Vec::new();
    for chunks in frames {
        let mut data = Vec::new();
        for (kind, bytes) in chunks {
            data.extend_from_slice(&(bytes.len() as u32 + 6).to_le_bytes());
            data.extend_from_slice(&kind.to_le_bytes());
            data.extend_from_slice(bytes);
        }
        let head = body()
            .i32(&[data.len() as i32 + 16])
            .u16(&[0xF1FA, chunks.len() as u16, 100])
            .zeros(6);
        parts.extend_from_slice(&head.0);
        parts.extend_from_slice(&data);
    }
    let mut out = body()
        .i32(&[parts.len() as i32 + 128])
        .u16(&[0xA5E0, frames.len() as u16, header.size.0, header.size.1, header.depth])
        .i32(&[header.flags])
        .u16(&[100])
        .zeros(8)
        .u8(&[header.transparent, 0, 0, 0])
        .u16(&[header.colors])
        .u8(&header.ratio_and_grid)
        .zeros(84)
        .0;
    assert_eq!(out.len(), 128);
    out.extend_from_slice(&parts);
    out
}

/// The chunks of each frame of a file.
fn chunks(file: &[u8]) -> Vec<Vec<Chunk>> {
    let u32_at = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let u16_at = |at: usize| u16::from_le_bytes([file[at], file[at + 1]]);
    let mut at = 128;
    let mut frames = Vec::new();
    for _ in 0..u16_at(6) {
        let end = at + u32_at(at);
        let count = usize::from(u16_at(at + 6));
        let mut chunk = at + 16;
        let mut list = Vec::new();
        while chunk < end {
            let size = u32_at(chunk);
            list.push((u16_at(chunk + 4), file[chunk + 6..chunk + size].to_vec()));
            chunk += size;
        }
        assert_eq!(list.len(), count, "the number of chunks in the frame header");
        frames.push(list);
        at = end;
    }
    assert_eq!(at, file.len());
    frames
}

fn palette(colors: &[[u8; 4]]) -> Chunk {
    let count = colors.len() as i32;
    let mut out = body().i32(&[count, 0, count - 1]).zeros(8);
    for color in colors {
        out = out.u16(&[0]).u8(color);
    }
    out.of(0x2019)
}

/// The palette chunk that the engine writes beside the new one, for LibreSprite.
fn old_palette(colors: &[[u8; 4]]) -> Chunk {
    let mut out = body().u16(&[1]).u8(&[0, colors.len() as u8]);
    for color in colors {
        out = out.u8(&color[..3]);
    }
    out.of(0x0004)
}

fn layer(name: &str, kind: u16, level: u16, flags: u16, uuid: Option<u8>) -> Chunk {
    let out = body().u16(&[flags, kind, level, 0, 0, 0]).u8(&[255, 0, 0, 0]).text(name);
    match uuid {
        Some(byte) => out.u8(&[byte; 16]),
        None => out,
    }
    .of(0x2004)
}

fn cel(layer: u16, x: i16, y: i16, z_index: i16, size: (u16, u16), pixels: &[u8]) -> Chunk {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(pixels).unwrap();
    body()
        .u16(&[layer, x as u16, y as u16])
        .u8(&[255])
        .u16(&[2, z_index as u16])
        .zeros(5)
        .u16(&[size.0, size.1])
        .u8(&encoder.finish().unwrap())
        .of(0x2005)
}

/// The size and the pixels of each picture cel of a file, in the order of the file.
fn cel_pixels(file: &[u8]) -> Vec<((u16, u16), Vec<u8>)> {
    let cels = chunks(file)
        .into_iter()
        .flatten()
        .filter(|(kind, data)| *kind == 0x2005 && data[7] == 2);
    cels.map(|(_, data)| {
        let mut pixels = Vec::new();
        ZlibDecoder::new(&data[20..]).read_to_end(&mut pixels).unwrap();
        let side = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
        ((side(16), side(18)), pixels)
    })
    .collect()
}

/// The palette of a file, from its new palette chunk.
fn file_palette(file: &[u8]) -> Vec<[u8; 4]> {
    let frames = chunks(file);
    let (_, data) = frames[0].iter().find(|(kind, _)| *kind == 0x2019).expect("a palette chunk");
    data[20..]
        .as_chunks::<6>()
        .0
        .iter()
        .map(|&[_, _, r, g, b, a]| [r, g, b, a])
        .collect()
}

// --- Indexed sprites ---------------------------------------------------------------------------------------

const BLACK: [u8; 4] = [0, 0, 0, 255];
const RED: [u8; 4] = [200, 40, 40, 255];
const GREEN: [u8; 4] = [30, 160, 60, 255];
const CLEAR: [u8; 4] = [0; 4];

/// Index 0 is transparent and its colour is black. The entries 1 and 3 have the same colour.
const COLORS: [[u8; 4]; 5] = [BLACK, RED, GREEN, RED, [9, 9, 9, 128]];
const PIXELS: [u8; 12] = [0, 1, 3, 2, 3, 1, 0, 4, 2, 2, 3, 0];

fn indexed() -> Vec<u8> {
    file(
        &INDEXED,
        &[vec![
            palette(&COLORS),
            old_palette(&COLORS),
            layer("ink", 0, 0, 3, None),
            cel(0, 0, 0, 0, (4, 3), &PIXELS),
        ]],
    )
}

fn image_of(sprite: &Sprite) -> &Image {
    sprite.layers[0].cel_image(0).unwrap().1
}

#[test]
fn an_indexed_file_reads_as_its_colours_and_saves_as_the_same_bytes() {
    let bytes = indexed();
    let sprite = read_ase(&bytes).unwrap();
    assert_eq!(sprite.color_mode, ColorMode::Indexed);
    let expected: Vec<u8> = PIXELS
        .iter()
        .flat_map(|&index| if index == 0 { CLEAR } else { COLORS[usize::from(index)] })
        .collect();
    assert_eq!(image_of(&sprite).data(), expected);
    assert_eq!(write_ase(&sprite).unwrap(), bytes);
    assert!(
        sprite.warnings[0].starts_with("The file is an indexed sprite with a palette of 5 colours"),
        "{:?}",
        sprite.warnings
    );
}

#[test]
fn a_background_layer_shows_the_transparent_index() {
    let bytes = file(
        &INDEXED,
        &[vec![
            palette(&COLORS),
            old_palette(&COLORS),
            layer("Background", 0, 0, 8 | 7, None),
            cel(0, 0, 0, 0, (4, 3), &PIXELS),
        ]],
    );
    let mut sprite = read_ase(&bytes).unwrap();
    assert_eq!(image_of(&sprite).get(0, 0), Some(BLACK));
    assert_eq!(write_ase(&sprite).unwrap(), bytes);
    // Black from a tool finds the same index: on this layer it shows.
    let pixels = std::sync::Arc::new(Image::from_rgba(4, 3, BLACK.repeat(12)).unwrap());
    sprite.layers[0].cels.get_mut(&0).unwrap().content = pixel_engine::CelContent::Image(pixels);
    let saved = write_ase_file(&sprite).unwrap();
    assert!(saved.new_colors.is_empty());
    assert_eq!(cel_pixels(&saved.data)[0].1, [0; 12]);
}

#[test]
fn an_index_outside_the_palette_shows_black_and_stays_black() {
    let bytes = file(
        &INDEXED,
        &[vec![
            palette(&COLORS),
            layer("ink", 0, 0, 3, None),
            cel(0, 0, 0, 0, (2, 1), &[5, 1]),
        ]],
    );
    assert!(read_ase(&bytes).unwrap().warnings[0].contains("an index outside its palette of 5 colours"));
    let after = edited(&bytes, "app.activeImage.putPixel(1, 0, rgba(1, 2, 3, 255));");
    assert_eq!(cel_pixels(&after)[0].1, [5, 6]);
    assert_eq!(file_palette(&after), [&COLORS[..], &[BLACK, [1, 2, 3, 255]]].concat());
}

#[test]
fn a_palette_that_changes_in_a_later_frame_is_an_error_only_when_it_changes_a_colour() {
    let frames = |later: &[[u8; 4]]| {
        file(
            &INDEXED,
            &[
                vec![palette(&COLORS), layer("ink", 0, 0, 3, None), cel(0, 0, 0, 0, (4, 3), &PIXELS)],
                vec![palette(later)],
            ],
        )
    };
    assert!(read_ase(&frames(&COLORS)).is_ok());
    let error = read_ase(&frames(&[BLACK, GREEN, GREEN, RED, RED])).unwrap_err().to_string();
    assert!(error.contains("changes its palette after the first frame"), "{error}");
}

fn script(text: &str) -> Run {
    run(text, &RunOptions::default())
}

/// Saves `bytes` as a file, runs a script with it as `sprite` and the colour function as `rgba`, and gives the
/// run and the bytes of the file after it.
fn edit(bytes: &[u8], work: &str) -> (Run, Vec<u8>) {
    let folder = scratch("aseprite");
    let path = folder.join("art.aseprite");
    std::fs::write(&path, bytes).unwrap();
    let text = format!(
        "const sprite = app.open({}), rgba = app.pixelColor.rgba;\n{work}\nsprite.save();",
        js(&path)
    );
    let result = script(&text);
    let after = std::fs::read(&path).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    (result, after)
}

fn edited(bytes: &[u8], work: &str) -> Vec<u8> {
    let (result, after) = edit(bytes, work);
    assert_eq!(result.error, None, "{work}");
    after
}

#[test]
fn an_edit_keeps_the_index_of_each_pixel_that_it_does_not_change() {
    let after = edited(&indexed(), "app.activeImage.putPixel(0, 0, rgba(30, 160, 60, 255));");
    let mut expected = PIXELS;
    expected[0] = 2;
    assert_eq!(cel_pixels(&after), [((4, 3), expected.to_vec())]);
    assert_eq!(file_palette(&after), COLORS);

    // A tool makes the picture as small as its visible pixels: the indexes move with it.
    let after = edited(
        &indexed(),
        "tools.rectangle({x1: 0, y1: 0, x2: 3, y2: 0, filled: true, ink: 'eraser'});",
    );
    assert_eq!(cel_pixels(&after), [((4, 2), PIXELS[4..].to_vec())]);

    // So do a moved cel, a cropped sprite, a new frame, and an undo of each.
    let after = edited(&indexed(), "sprite.layer(0).cel(0).setPosition(1, 1);");
    assert_eq!(cel_pixels(&after)[0].1, PIXELS);
    let after = edited(&indexed(), "sprite.selection.select(1, 1, 2, 2); command.CropSprite();");
    assert_eq!(cel_pixels(&after)[0].1, PIXELS);
    let after = edited(&indexed(), "command.NewFrame();");
    assert_eq!(cel_pixels(&after), [((4, 3), PIXELS.to_vec()), ((4, 3), PIXELS.to_vec())]);
    let after = edited(
        &indexed(),
        "command.SpriteSize({width: 2, height: 2}); command.Undo(); tools.fill({x: 1, y: 0, color: rgba(1, 2, 3, 255)}); command.Undo();",
    );
    assert_eq!(after, indexed());
}

#[test]
fn a_resize_keeps_the_index_of_each_pixel_that_it_copies() {
    let after = edited(&indexed(), "command.SpriteSize({width: 8, height: 6});");
    let doubled: Vec<u8> = (0..48).map(|at| PIXELS[(at / 8 / 2) * 4 + at % 8 / 2]).collect();
    assert_eq!(cel_pixels(&after), [((8, 6), doubled)]);
}

#[test]
fn a_new_colour_goes_at_the_end_of_the_palette_and_the_result_names_it() {
    let (result, after) = edit(
        &indexed(),
        "app.activeImage.putPixel(0, 0, rgba(0, 0, 0, 255)); app.activeImage.putPixel(1, 0, rgba(1, 2, 3, 255)); app.activeImage.putPixel(2, 0, rgba(0, 0, 0, 255));",
    );
    assert_eq!(result.error, None);
    // Black is in the palette at the transparent index only, and a pixel with that index does not show.
    let mut expected = PIXELS;
    expected[..3].copy_from_slice(&[5, 6, 5]);
    assert_eq!(cel_pixels(&after)[0].1, expected);
    assert_eq!(file_palette(&after), [&COLORS[..], &[BLACK, [1, 2, 3, 255]]].concat());
    let note = result.notes.last().unwrap();
    assert!(
        note.ends_with("art.aseprite: the palette has 2 new colours: #000000 at index 5, #010203 at index 6."),
        "{note}"
    );
}

#[test]
fn a_second_save_in_one_run_adds_nothing_again() {
    let (result, after) = edit(&indexed(), "app.activeImage.putPixel(0, 0, rgba(1, 2, 3, 255)); sprite.save();");
    assert_eq!(
        result.notes.iter().filter(|note| note.contains("new colour")).count(),
        1,
        "{:?}",
        result.notes
    );
    assert_eq!(file_palette(&after).len(), 6);
}

#[test]
fn a_new_colour_does_not_take_the_transparent_index() {
    let header = Header { transparent: 5, ..INDEXED };
    let bytes = file(
        &header,
        &[vec![
            palette(&COLORS),
            layer("ink", 0, 0, 3, None),
            cel(0, 0, 0, 0, (2, 1), &[5, 1]),
        ]],
    );
    let (result, after) = edit(&bytes, "app.activeImage.putPixel(1, 0, rgba(1, 2, 3, 255));");
    assert_eq!(cel_pixels(&after)[0].1, [5, 6]);
    assert_eq!(file_palette(&after)[6], [1, 2, 3, 255]);
    assert!(
        result.notes.last().unwrap().ends_with("1 new colour: #010203 at index 6."),
        "{:?}",
        result.notes
    );
}

#[test]
fn a_full_palette_is_an_error_that_names_the_way_out() {
    let colors: Vec<[u8; 4]> = (0..=255).map(|v| [v, 0, 0, 255]).collect();
    let header = Header { colors: 256, ..INDEXED };
    let bytes = file(
        &header,
        &[vec![
            palette(&colors),
            layer("ink", 0, 0, 3, None),
            cel(0, 0, 0, 0, (4, 3), &PIXELS),
        ]],
    );
    let (result, after) = edit(&bytes, "app.activeImage.putPixel(2, 1, rgba(1, 2, 3, 255));");
    let error = result.error.unwrap();
    assert!(
        error.contains("layer \"ink\", frame 0: the colour #010203 at (2, 1) is not in the palette") && error.contains("format: 'rgb'"),
        "{error}"
    );
    assert_eq!(after, bytes, "a save that fails must not touch the file");

    let after = edited(
        &bytes,
        "app.activeImage.putPixel(2, 1, rgba(1, 2, 3, 255)); command.ChangePixelFormat({format: 'rgb'});",
    );
    let sprite = read_ase(&after).unwrap();
    assert_eq!((sprite.color_mode, sprite.palette.len()), (ColorMode::Rgb, 256));
    assert_eq!(image_of(&sprite).get(2, 1), Some([1, 2, 3, 255]));
    assert_eq!(image_of(&sprite).get(1, 0), Some([1, 0, 0, 255]));
}

#[test]
fn a_script_sees_the_colour_mode_and_can_undo_a_change_of_it() {
    let (result, after) = edit(
        &indexed(),
        "console.log(sprite.colorMode === ColorMode.INDEXED, command.ChangePixelFormat({format: 'rgb'}), sprite.colorMode, command.ChangePixelFormat({format: 'rgb'}), command.Undo(), sprite.colorMode);",
    );
    assert_eq!(result.error, None);
    assert_eq!(result.output, "true 1 0 0 1 2\n");
    assert_eq!(after, indexed());
}

#[test]
fn a_png_copy_of_an_indexed_sprite_has_its_colours() {
    let folder = scratch("indexed-png");
    let (input, output) = (folder.join("art.ase"), folder.join("art.png"));
    std::fs::write(&input, indexed()).unwrap();
    let result = script(&format!("app.open({}).saveAs({}, true);", js(&input), js(&output)));
    assert_eq!(result.error, None);
    let picture = pixel_engine::png_io::read_png(&std::fs::read(&output).unwrap()).unwrap();
    assert_eq!(picture, flatten(&read_ase(&indexed()).unwrap(), 0).unwrap());
    std::fs::remove_dir_all(&folder).unwrap();
}

// --- Grey-scale sprites --------------------------------------------------------------------------------------

fn grey() -> Vec<u8> {
    let header = Header {
        depth: 16,
        size: (2, 2),
        ..INDEXED
    };
    let pixels = [0, 255, 200, 255, 90, 0, 90, 128];
    file(
        &header,
        &[vec![
            palette(&COLORS),
            old_palette(&COLORS),
            layer("ink", 0, 0, 3, None),
            cel(0, 0, 0, 0, (2, 2), &pixels),
        ]],
    )
}

#[test]
fn a_grey_scale_file_reads_as_greys_and_stays_grey_scale() {
    let sprite = read_ase(&grey()).unwrap();
    assert_eq!(sprite.color_mode, ColorMode::Greyscale);
    assert_eq!(
        image_of(&sprite).data(),
        [0, 0, 0, 255, 200, 200, 200, 255, 90, 90, 90, 0, 90, 90, 90, 128]
    );
    assert_eq!(write_ase(&sprite).unwrap(), grey());
    let after = edited(&grey(), "app.activeImage.putPixel(0, 1, rgba(7, 7, 7, 255));");
    assert_eq!(cel_pixels(&after)[0].1, [0, 255, 200, 255, 7, 255, 90, 128]);
}

#[test]
fn a_colour_in_a_grey_scale_sprite_is_an_error() {
    let (result, after) = edit(&grey(), "app.activeImage.putPixel(1, 1, rgba(7, 7, 8, 255));");
    let error = result.error.unwrap();
    assert!(
        error.contains("the colour #070708 at (1, 1) is not a grey") && error.contains("format: 'rgb'"),
        "{error}"
    );
    assert_eq!(after, grey());
}

// --- What the engine keeps -----------------------------------------------------------------------------------

fn user_data(text: &str, color: [u8; 4]) -> Chunk {
    body().i32(&[3]).text(text).u8(&color).of(0x2020)
}

/// A slice with one key for each `(frame, [x, y, width, height])`, a centre and a pivot.
fn slice(name: &str, keys: &[(i32, [i32; 4])]) -> Chunk {
    let mut out = body().i32(&[keys.len() as i32, 3, 0]).text(name);
    for (frame, place) in keys {
        out = out.i32(&[*frame]).i32(place).i32(&[1, 1, 2, 2]).i32(&[2, 1]);
    }
    out.of(0x2022)
}

/// An RGB file with one of each thing that Aseprite writes, in the order of the engine's writer.
fn everything() -> Vec<u8> {
    let header = Header {
        depth: 32,
        size: (8, 6),
        flags: 7,
        colors: 2,
        // A pixel ratio of 2:1 and a grid of 8x8 at (1, 2).
        ratio_and_grid: [2, 1, 1, 0, 2, 0, 8, 0, 8, 0],
        ..INDEXED
    };
    let picture = |v: u8| [v, 10, 20, 255].repeat(4);
    // Text, a colour and one property map: the key 0, and the property "hp" with the 32-bit number 7.
    let map = body().i32(&[0, 1]).text("hp").u16(&[6]).i32(&[7]).0;
    let with_properties = body()
        .i32(&[7])
        .text("sprite note")
        .u8(&[1, 2, 3, 255])
        .i32(&[map.len() as i32 + 8, 1])
        .u8(&map)
        .of(0x2020);
    let mut named = body().i32(&[2, 0, 1]).zeros(8).u16(&[1]).u8(&BLACK).text("night");
    named = named.u16(&[0]).u8(&RED);
    let tags = body()
        .u16(&[2])
        .zeros(8)
        .u16(&[0, 1])
        .u8(&[3])
        .u16(&[4])
        .zeros(6)
        .u8(&[5, 6, 7, 0])
        .text("walk")
        .u16(&[1, 1])
        .u8(&[0])
        .u16(&[0])
        .zeros(6)
        .u8(&[8, 9, 10, 0])
        .text("stop")
        .of(0x2018);
    let first = vec![
        // The colour profile and the external files.
        body().u16(&[1, 0]).i32(&[0]).zeros(8).of(0x2007),
        body()
            .i32(&[1])
            .zeros(8)
            .i32(&[1])
            .u8(&[2])
            .zeros(7)
            .text("someone/Extension")
            .of(0x2008),
        named.of(0x2019),
        old_palette(&[BLACK, RED]),
        with_properties,
        // A tileset with no tiles, and its user data.
        body().i32(&[0, 4, 0]).u16(&[8, 8, 1]).zeros(14).text("tiles").of(0x2023),
        user_data("tileset note", [1, 1, 1, 255]),
        layer("base", 0, 0, 3, Some(1)),
        layer("body", 1, 0, 1 | 32, Some(2)),
        user_data("group note", [2, 2, 2, 255]),
        layer("arm", 1, 1, 1, Some(3)),
        layer("hand", 0, 2, 3, Some(4)),
        user_data("layer note", [3, 3, 3, 255]),
        layer("empty", 1, 1, 1, Some(5)),
        layer("leg", 0, 1, 3, Some(6)),
        layer("top", 0, 0, 3, Some(7)),
        tags,
        user_data("walk note", [5, 6, 7, 255]),
        body().i32(&[0]).of(0x2020),
        slice("head", &[(0, [1, 1, 4, 4]), (1, [2, 1, 4, 4])]),
        user_data("slice note", [4, 4, 4, 255]),
        cel(0, 0, 0, 0, (2, 2), &picture(1)),
        // A chunk of a type that does not exist, and its user data.
        body().u8(b"from the future").of(0x2077),
        user_data("future note", [6, 6, 6, 255]),
        cel(3, 1, 1, 0, (2, 2), &picture(2)),
        // The exact bounds of the cel.
        body().i32(&[1, 1 << 15, 1 << 16, 3 << 16, 2 << 16]).zeros(16).of(0x2006),
        user_data("cel note", [5, 5, 5, 255]),
        cel(5, 0, 0, 2, (2, 2), &picture(3)),
        cel(6, 0, 0, 0, (2, 2), &picture(4)),
    ];
    let second = vec![cel(0, 0, 0, 0, (2, 2), &picture(5))];
    file(&header, &[first, second])
}

#[test]
fn a_save_keeps_each_chunk_of_a_file_byte_for_byte() {
    let bytes = everything();
    let sprite = read_ase(&bytes).unwrap();
    let after = write_ase(&sprite).unwrap();
    assert_eq!(chunks(&after), chunks(&bytes));
    assert_eq!(after, bytes);
    let names: Vec<&str> = sprite.layers.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["base", "body-arm-hand", "body-leg", "top"]);
    // Only the chunk of an unknown type needs a word.
    assert_eq!(sprite.warnings.len(), 1, "{:?}", sprite.warnings);
    assert!(sprite.warnings[0].contains("0x2077"), "{:?}", sprite.warnings);
}

#[test]
fn a_cel_with_a_z_index_shows_above_the_layers_that_it_passes() {
    let sprite = read_ase(&everything()).unwrap();
    // The cel of "leg" (layer 5 of the file) is 2 layers higher, so it covers the cel of "top" (layer 6).
    assert_eq!(flatten(&sprite, 0).unwrap().get(0, 0), Some([3, 10, 20, 255]));
}

/// The slice keys of a file: frame, x, y, width, height.
fn slice_keys(file: &[u8]) -> Vec<[i32; 5]> {
    let sprite = read_ase(file).unwrap();
    let keys = sprite.slices[0].keys.iter();
    keys.map(|key| [key.frame as i32, key.x, key.y, key.width as i32, key.height as i32])
        .collect()
}

#[test]
fn slices_move_with_the_sprite() {
    let all = everything();
    let after = edited(&all, "sprite.selection.select(1, 1, 5, 4); command.CropSprite();");
    assert_eq!(slice_keys(&after), [[0, 0, 0, 4, 4], [1, 1, 0, 4, 4]]);
    let after = edited(&all, "command.SpriteSize({width: 16, height: 18});");
    assert_eq!(slice_keys(&after), [[0, 2, 3, 8, 12], [1, 4, 3, 8, 12]]);
    let key = read_ase(&after).unwrap().slices[0].keys[0];
    assert_eq!((key.center, key.pivot), (Some((2, 3, 4, 6)), Some((4, 3))));
    // The new frame is a copy of the first one, so it has the slice of the first one.
    let after = edited(&all, "command.NewFrame();");
    assert_eq!(slice_keys(&after), [[0, 1, 1, 4, 4], [2, 2, 1, 4, 4]]);
    for work in [
        "sprite.selection.select(1, 1, 5, 4); command.CropSprite(); command.Undo();",
        "command.SpriteSize({width: 3, height: 3}); command.Undo();",
        "command.NewFrame(); command.Undo();",
        "command.NewLayer({name: 'x'}); command.Undo();",
    ] {
        assert_eq!(edited(&all, work), all, "{work}");
    }
}

/// The level, the type (0 is a layer, 1 is a group) and the name of a layer chunk.
type LayerLine = (u8, u8, String);

/// Each layer chunk of a file, and the UUIDs.
fn layer_lines(file: &[u8]) -> (Vec<LayerLine>, Vec<Vec<u8>>) {
    let layers = chunks(file).remove(0).into_iter().filter(|(kind, _)| *kind == 0x2004);
    layers
        .map(|(_, data)| {
            let end = 18 + usize::from(data[16]);
            let name = String::from_utf8(data[18..end].to_vec()).unwrap();
            ((data[4], data[2], name), data[end..].to_vec())
        })
        .unzip()
}

#[test]
fn a_new_layer_goes_into_the_group_of_the_active_layer() {
    let bytes = file(
        &Header {
            depth: 32,
            flags: 5,
            ..INDEXED
        },
        &[vec![
            palette(&COLORS),
            layer("body", 1, 0, 1, Some(1)),
            layer("arm", 0, 1, 3, Some(2)),
            layer("more", 1, 1, 1, Some(3)),
            layer("leg", 0, 2, 3, Some(4)),
            layer("last", 1, 0, 1, Some(5)),
        ]],
    );
    let line = |level: u8, kind: u8, name: &str| (level, kind, name.to_string());
    let (lines, uuids) = layer_lines(&edited(
        &bytes,
        "command.NewLayer({name: 'new'}); command.NewLayer({name: 'top', top: true});",
    ));
    assert_eq!(
        lines,
        [
            line(0, 1, "body"),
            line(1, 0, "arm"),
            line(1, 0, "new"),
            line(1, 1, "more"),
            line(2, 0, "leg"),
            line(0, 1, "last"),
            line(0, 0, "top"),
        ]
    );
    // Each layer of this file has a UUID, so the new layers get one each. The same script gives the same one.
    assert!(uuids.iter().all(|uuid| uuid.len() == 16), "{uuids:?}");
    assert!(uuids.iter().enumerate().all(|(i, uuid)| !uuids[..i].contains(uuid)), "{uuids:?}");
    let again = layer_lines(&edited(
        &bytes,
        "command.NewLayer({name: 'new'}); command.NewLayer({name: 'top', top: true});",
    ));
    assert_eq!(again.1, uuids);

    // A name with the group in front keeps the group out of the file's name. Another name is the name.
    let (lines, _) = layer_lines(&edited(
        &bytes,
        "sprite.layer(0).name = 'body-hand'; sprite.layer(1).name = 'foot';",
    ));
    assert_eq!((lines[1].2.as_str(), lines[3].2.as_str()), ("hand", "foot"));
}

#[test]
fn a_hidden_group_hides_its_layers() {
    let bytes = file(
        &Header { depth: 32, ..INDEXED },
        &[vec![
            palette(&COLORS),
            layer("notes", 1, 0, 0, None),
            layer("sketch", 0, 1, 3, None),
            cel(1, 0, 0, 0, (1, 1), &RED),
        ]],
    );
    let sprite = read_ase(&bytes).unwrap();
    assert_eq!(flatten(&sprite, 0).unwrap().get(0, 0), Some(CLEAR));
    assert!(
        sprite.warnings[0].contains("The group \"notes\" is hidden"),
        "{:?}",
        sprite.warnings
    );
    // The grid of one layer shows it, as it shows a hidden layer.
    let (result, _) = edit(&bytes, "console.log(sprite.grid({layer: 0}));");
    assert!(result.output.contains("#c82828"), "{}", result.output);
}

#[test]
fn a_cel_that_changes_its_size_loses_the_exact_bounds_of_the_old_one() {
    let extra = |bytes: &[u8]| {
        chunks(bytes)[0]
            .iter()
            .find(|(kind, _)| *kind == 0x2006)
            .map(|(_, data)| data[..12].to_vec())
    };
    let moved = edited(&everything(), "sprite.layer(1).cel(0).setPosition(3, 1);");
    assert_eq!(extra(&moved), Some(body().i32(&[1, (1 << 15) + (2 << 16), 1 << 16]).0));
    let drawn = edited(
        &everything(),
        "tools.stroke({layer: 1, points: [[6, 5]], color: rgba(1, 2, 3, 255)});",
    );
    assert_eq!(extra(&drawn), None);
}

/// Found by the fuzz run of 2027-01-02: linked cels have one position, so the save refused a sprite in which a
/// script moved only one of them.
#[test]
fn a_move_of_a_linked_cel_moves_each_cel_that_shows_its_picture() {
    let link = |to: u16| (0x2005, body().u16(&[0, 0, 0]).u8(&[255]).u16(&[1, 0]).zeros(5).u16(&[to]).0);
    let bytes = file(
        &INDEXED,
        &[
            vec![palette(&COLORS), layer("ink", 0, 0, 3, None), cel(0, 0, 0, 0, (4, 3), &PIXELS)],
            vec![link(0)],
            vec![cel(0, 0, 0, 0, (4, 3), &PIXELS)],
            vec![link(0)],
        ],
    );
    for (moved, want) in [
        (0, [(2, 1), (2, 1), (0, 0), (2, 1)]),
        (3, [(2, 1), (2, 1), (0, 0), (2, 1)]),
        (2, [(0, 0), (0, 0), (2, 1), (0, 0)]),
    ] {
        let after = edited(
            &bytes,
            &format!("const cel = sprite.layer(0).cel({moved}); cel.x = 2; cel.setPosition(2, 1);"),
        );
        let sprite = read_ase(&after).unwrap();
        let places: Vec<(i16, i16)> = sprite.layers[0].cels.values().map(|cel| (cel.x, cel.y)).collect();
        assert_eq!(places, want, "a move of the cel at frame {moved}");
    }
}

/// Found by the fuzz run of 2027-01-02: the undo of a new frame changed a slice key with the largest frame number.
#[test]
fn an_undo_of_a_new_frame_puts_each_slice_key_back() {
    let bytes = file(
        &INDEXED,
        &[vec![
            palette(&COLORS),
            layer("ink", 0, 0, 3, None),
            slice("door", &[(0, [0, 0, 2, 2]), (1, [1, 1, 2, 2]), (-1, [1, 0, 1, 1])]),
            cel(0, 0, 0, 0, (4, 3), &PIXELS),
        ]],
    );
    let same = edited(&bytes, "");
    let undone = edited(&bytes, "command.NewFrame(); command.NewFrame(); command.Undo(); command.Undo();");
    assert!(undone == same);
}

/// Found by the fuzz run of 2027-01-02: a frame with no duration got 0 ms, and another number after the next save.
/// LibreSprite gives it 1 ms.
#[test]
fn a_frame_with_no_duration_gets_one_millisecond() {
    let mut bytes = indexed();
    bytes[18..20].fill(0); // the speed in the header
    bytes[136..138].fill(0); // the duration of the first frame
    let sprite = read_ase(&bytes).unwrap();
    assert_eq!(sprite.frames[0].duration_ms, 1);
}

/// Found by the fuzz run of 2027-01-02: such a chunk moved to the frame before.
#[test]
fn an_unknown_chunk_at_the_start_of_a_frame_stays_in_that_frame() {
    let unknown: Chunk = (0x2099, vec![1, 2, 3]);
    let bytes = file(
        &INDEXED,
        &[
            vec![palette(&COLORS), layer("ink", 0, 0, 3, None), cel(0, 0, 0, 0, (4, 3), &PIXELS)],
            vec![unknown.clone(), cel(0, 0, 0, 0, (4, 3), &PIXELS)],
        ],
    );
    let after = write_ase(&read_ase(&bytes).unwrap()).unwrap();
    assert!(!chunks(&after)[0].contains(&unknown));
    assert_eq!(chunks(&after)[1][0], unknown);
}

#[test]
fn a_tilemap_layer_is_an_error_in_words() {
    let mut tilemap = layer("ground", 2, 0, 3, None);
    tilemap.1.extend_from_slice(&[0; 4]);
    let error = read_ase(&file(&Header { depth: 32, ..INDEXED }, &[vec![tilemap]]))
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "not supported: layer \"ground\" is a tilemap layer. This engine reads image layers and groups"
    );
}

/// Real files, for a check by hand: `PIXEL_ENGINE_ASE_FILES=<folder>` reads each `.ase` and `.aseprite` file there,
/// writes it, and compares the two sprites. The repository has none of these files.
#[test]
fn files_of_a_folder_come_back_the_same() {
    let Some(folder) = std::env::var_os("PIXEL_ENGINE_ASE_FILES") else {
        eprintln!("skipped: set PIXEL_ENGINE_ASE_FILES to a folder of .aseprite files to run this test");
        return;
    };
    let (mut count, mut problems) = (0, Vec::new());
    let mut folders = vec![Path::new(&folder).to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if !path.extension().is_some_and(|end| end == "ase" || end == "aseprite") {
                continue;
            }
            count += 1;
            match read_ase(&std::fs::read(&path).unwrap()) {
                Err(error) => problems.push(format!("{}: {error}", path.display())),
                Ok(sprite) => {
                    let again = read_ase(&write_ase(&sprite).unwrap()).unwrap();
                    assert!(again == sprite, "{} changed", path.display());
                }
            }
        }
    }
    eprintln!("{count} files, {} not read:\n{}", problems.len(), problems.join("\n"));
}
