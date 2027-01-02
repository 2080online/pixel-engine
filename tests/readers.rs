//! The PNG and `.ase` readers on damaged and hostile files: mutations of valid files, and files that claim a
//! size that they do not have. Each read gives a sprite or an error, never a crash, and never asks for more
//! memory in one piece than the largest picture that the engine allows.
//!
//! This is a mutation test on stable Rust, with no new dependency. It runs in `cargo test`.
//! `PIXEL_ENGINE_MUTATIONS=<n>` sets the number of mutations of each kind (default 5000).
//! A failure writes the input to the scratch folder and names the file.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use common::{Rng, random_aseprite, random_image, random_sprite, scratch};
use pixel_engine::ase::{read_ase, write_ase};
use pixel_engine::flatten::flatten;
use pixel_engine::image::MAX_PIXELS;
use pixel_engine::png_io::{read_png, write_png};

// --- The largest request for memory ------------------------------------------------------------------------

/// The system allocator, which also keeps the largest request of each thread. A request is a promise of
/// memory: on some systems a large one fails at once and stops the process, on others it succeeds and fails
/// later. This test sees each one on each system.
struct Watch;

thread_local! {
    static LARGEST: Cell<usize> = const { Cell::new(0) };
}

fn note(size: usize) {
    let _ = LARGEST.try_with(|largest| {
        if size > largest.get() {
            largest.set(size);
        }
    });
}

unsafe impl GlobalAlloc for Watch {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Watch = Watch;

/// The largest picture, RGBA, and 1 MiB for the rest.
const LIMIT: usize = (MAX_PIXELS as usize) * 4 + (1 << 20);

fn mutations() -> u32 {
    std::env::var("PIXEL_ENGINE_MUTATIONS")
        .ok()
        .map(|n| n.parse().expect("PIXEL_ENGINE_MUTATIONS is a whole number"))
        .unwrap_or(5000)
}

/// Reads `bytes` with `read`. A panic or a request larger than LIMIT fails the test and keeps the input.
fn read_safely<T>(what: &str, case: u32, bytes: &[u8], read: impl FnOnce(&[u8]) -> T) -> Option<T> {
    LARGEST.with(|largest| largest.set(0));
    let result = catch_unwind(AssertUnwindSafe(|| read(bytes)));
    let largest = LARGEST.with(Cell::get);
    if result.is_err() || largest > LIMIT {
        let file = scratch("readers-failure").join(format!("{what}-{case}.bin"));
        std::fs::write(&file, bytes).unwrap();
        let cause = if result.is_err() {
            "a panic".to_string()
        } else {
            format!("a request for {largest} bytes, and the limit is {LIMIT}")
        };
        panic!("{what}, case {case}: {cause}. The input is in {}", file.display());
    }
    result.ok()
}

// --- Mutations ---------------------------------------------------------------------------------------------

/// Values that often find faults in a size, a count or an offset.
const EDGES: [u32; 9] = [0, 1, 2, 0x7F, 0xFF, 0x7FFF, 0xFFFF, 0x7FFF_FFFF, 0xFFFF_FFFF];

/// One random change: a byte, an edge value in 16 or 32 bits, a cut, a removed or a repeated piece.
/// `big_endian`: the byte order of the format, for the edge values.
fn mutate(rng: &mut Rng, bytes: &mut Vec<u8>, big_endian: bool) {
    if bytes.is_empty() {
        return;
    }
    let at = rng.below(bytes.len() as u32) as usize;
    match rng.below(6) {
        0 => bytes[at] = rng.below(256) as u8,
        1 | 2 => {
            let value = EDGES[rng.below(EDGES.len() as u32) as usize];
            let wide = rng.chance(50);
            let field: Vec<u8> = match (wide, big_endian) {
                (true, true) => value.to_be_bytes().to_vec(),
                (true, false) => value.to_le_bytes().to_vec(),
                (false, true) => (value as u16).to_be_bytes().to_vec(),
                (false, false) => (value as u16).to_le_bytes().to_vec(),
            };
            for (i, byte) in field.into_iter().enumerate() {
                if let Some(place) = bytes.get_mut(at + i) {
                    *place = byte;
                }
            }
        }
        3 => bytes.truncate(at),
        4 => {
            let end = (at + rng.below(64) as usize).min(bytes.len());
            bytes.drain(at..end);
        }
        _ => {
            let end = (at + rng.below(64) as usize).min(bytes.len());
            let piece = bytes[at..end].to_vec();
            bytes.splice(at..at, piece);
        }
    }
}

// --- PNG ---------------------------------------------------------------------------------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Each chunk with a right CRC again, so that a mutation reaches the decoder and is not only a CRC error.
/// A chunk whose length does not fit stays as it is.
fn fix_crcs(bytes: &mut [u8]) {
    let mut at = 8;
    while at + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let Some(end) = (at + 8).checked_add(length).filter(|&end| end + 4 <= bytes.len()) else {
            return;
        };
        let crc = crc32(&bytes[at + 4..end]);
        bytes[end..end + 4].copy_from_slice(&crc.to_be_bytes());
        at = end + 4;
    }
}

/// A PNG file with one IHDR that claims `width` x `height`, RGBA, and a little picture data.
fn png_that_claims(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = write_png(&random_image(&mut Rng::new(4), 4, 4)).unwrap();
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    fix_crcs(&mut bytes);
    bytes
}

#[test]
fn the_png_reader_survives_mutations() {
    let mut rng = Rng::new(31);
    let seeds: Vec<Vec<u8>> = (0..12)
        .map(|_| {
            let (w, h) = (rng.between(1, 40) as u32, rng.between(1, 40) as u32);
            write_png(&random_image(&mut rng, w, h)).unwrap()
        })
        .collect();
    for case in 0..mutations() * 2 {
        let mut bytes = seeds[rng.below(seeds.len() as u32) as usize].clone();
        for _ in 0..rng.between(1, 4) {
            mutate(&mut rng, &mut bytes, true);
        }
        // Half of the cases have right CRCs, so that the decoder reads past them.
        if case % 2 == 0 {
            fix_crcs(&mut bytes);
        }
        if let Some(Ok(image)) = read_safely("png", case, &bytes, read_png) {
            // A picture that the reader gives is a picture that the writer takes and reads back the same.
            let again = write_png(&image).unwrap_or_else(|e| panic!("png, case {case}: the writer refused it: {e}"));
            assert_eq!(read_png(&again).unwrap(), image, "png, case {case}");
        }
    }
}

#[test]
fn a_png_that_claims_a_large_picture_is_refused_before_its_memory_is_reserved() {
    for (width, height) in [(65535, 65535), (16385, 16384), (65536, 1), (1 << 30, 1 << 30)] {
        let bytes = png_that_claims(width, height);
        let error = read_safely("png-claim", width, &bytes, read_png).unwrap().unwrap_err().to_string();
        assert!(
            error.contains("limits are exceeded") || error.starts_with(&format!("the PNG file claims a picture of {width}x{height} pixels. The limit is 65535 pixels on a side and 268435456 pixels in all")),
            "{width}x{height}: {error}"
        );
    }
}

// --- .ase --------------------------------------------------------------------------------------------------

/// The places of the parts of an `.ase` file that hold a size, a count or a type: the header, each frame
/// header, each chunk header and the fields of each cel. A structured mutation writes an edge value there.
fn ase_fields(bytes: &[u8]) -> Vec<(usize, bool)> {
    let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    // (place, true for 32 bits)
    let mut fields = vec![(0, true), (6, false), (8, false), (10, false), (12, false), (32, false)];
    let frames = u16_at(6);
    let mut at = 128;
    for _ in 0..frames {
        if at + 16 > bytes.len() {
            break;
        }
        let frame_size = u32_at(at) as usize;
        fields.extend([(at, true), (at + 6, false), (at + 12, true)]);
        let chunks = match u32_at(at + 12) {
            0 => u32::from(u16_at(at + 6)),
            n => n,
        };
        let mut chunk = at + 16;
        for _ in 0..chunks {
            if chunk + 6 > bytes.len() {
                break;
            }
            fields.extend([(chunk, true), (chunk + 4, false)]);
            if u16_at(chunk + 4) == 0x2005 && chunk + 26 <= bytes.len() {
                // Layer, x, y, type, and the width and the height of a picture.
                fields.extend([
                    (chunk + 6, false),
                    (chunk + 8, false),
                    (chunk + 13, false),
                    (chunk + 22, false),
                    (chunk + 24, false),
                ]);
            }
            chunk += (u32_at(chunk) as usize).max(6);
        }
        at += frame_size.max(16);
    }
    fields
}

#[test]
fn the_ase_reader_survives_mutations() {
    let mut rng = Rng::new(32);
    let sprites = (0..24).flat_map(|seed| [random_sprite(seed), random_aseprite(seed)]);
    let seeds: Vec<Vec<u8>> = sprites.map(|sprite| write_ase(&sprite).unwrap()).collect();
    for case in 0..mutations() * 2 {
        let mut bytes = seeds[rng.below(seeds.len() as u32) as usize].clone();
        if case % 2 == 0 {
            // A structured mutation: an edge value in a field that holds a size, a count or a type.
            let fields = ase_fields(&bytes);
            for _ in 0..rng.between(1, 2) {
                let (at, wide) = fields[rng.below(fields.len() as u32) as usize];
                let value = EDGES[rng.below(EDGES.len() as u32) as usize];
                let field = if wide {
                    value.to_le_bytes().to_vec()
                } else {
                    (value as u16).to_le_bytes().to_vec()
                };
                for (i, byte) in field.into_iter().enumerate() {
                    if let Some(place) = bytes.get_mut(at + i) {
                        *place = byte;
                    }
                }
            }
        } else {
            for _ in 0..rng.between(1, 4) {
                mutate(&mut rng, &mut bytes, false);
            }
        }
        if let Some(Ok(sprite)) = read_safely("ase", case, &bytes, read_ase) {
            // A sprite that the reader gives can be shown, or that gives an error. It can always be written and
            // read again.
            let _ = read_safely("ase-use", case, &bytes, |_| {
                for frame in 0..sprite.frames.len() as u16 {
                    let _ = flatten(&sprite, frame);
                }
                let bytes = write_ase(&sprite).unwrap();
                let again = read_ase(&bytes).unwrap();
                assert!(write_ase(&again).unwrap() == bytes, "a second save gives another file");
            });
        }
    }
}

/// A small `.ase` file with one compressed cel of 4x4 pixels, and the place of the cel's width.
fn ase_with_one_cel() -> (Vec<u8>, usize) {
    let mut sprite = pixel_engine::Sprite::new(4, 4).unwrap();
    let mut layer = pixel_engine::Layer::new("a");
    layer
        .cels
        .insert(0, pixel_engine::Cel::new(0, 0, random_image(&mut Rng::new(9), 4, 4)));
    sprite.layers.push(layer);
    let bytes = write_ase(&sprite).unwrap();
    // The first frame's chunks: the cel chunk is the one of type 0x2005. Its width is 22 bytes in.
    let mut chunk = 128 + 16;
    while u16::from_le_bytes([bytes[chunk + 4], bytes[chunk + 5]]) != 0x2005 {
        chunk += u32::from_le_bytes(bytes[chunk..chunk + 4].try_into().unwrap()) as usize;
    }
    let cel = chunk + 22;
    assert_eq!(u16::from_le_bytes([bytes[cel], bytes[cel + 1]]), 4, "the width of the cel");
    (bytes, cel)
}

#[test]
fn an_ase_cel_that_claims_a_large_picture_is_refused_before_its_memory_is_reserved() {
    let (bytes, cel) = ase_with_one_cel();
    for (width, height) in [(65535u16, 65535u16), (16385, 16384)] {
        let mut claim = bytes.clone();
        claim[cel..cel + 2].copy_from_slice(&width.to_le_bytes());
        claim[cel + 2..cel + 4].copy_from_slice(&height.to_le_bytes());
        let error = read_safely("ase-cel-claim", u32::from(width), &claim, read_ase)
            .unwrap()
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            format!("frame 0: a cel claims a picture of {width}x{height} pixels. The limit is 268435456 pixels in all")
        );
    }
}

#[test]
fn an_ase_sprite_larger_than_one_picture_is_refused() {
    let (mut bytes, _) = ase_with_one_cel();
    bytes[8..10].copy_from_slice(&65535u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&65535u16.to_le_bytes());
    let error = read_safely("ase-sprite-claim", 0, &bytes, read_ase)
        .unwrap()
        .unwrap_err()
        .to_string();
    assert_eq!(
        error,
        "the .ase file has a sprite of 65535x65535 pixels. The limit is 268435456 pixels"
    );
}

/// Found by the fuzz run of 2026-12-12: a palette of 49 bytes (not whole entries of 3 bytes) made the `png`
/// library (0.18.1) panic when it converted the picture.
const PNG_PALETTE_OF_49_BYTES: [u8; 153] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x09, 0x00, 0x00,
    0x00, 0x09, 0x01, 0x03, 0x00, 0x00, 0x00, 0xda, 0x5f, 0x94, 0x53, 0x00, 0x00, 0x00, 0x31, 0x50, 0x4c, 0x54, 0x45, 0x00, 0xff, 0x00,
    0x10, 0xef, 0x07, 0x20, 0xdf, 0x0e, 0x30, 0xcf, 0x15, 0x40, 0xbf, 0x1c, 0x50, 0xaf, 0x23, 0x60, 0x9f, 0x2a, 0x70, 0x8f, 0x31, 0x16,
    0x80, 0x7f, 0x38, 0x90, 0x68, 0x3f, 0xa0, 0x5f, 0x46, 0xb0, 0x4f, 0x4d, 0xc0, 0x3f, 0x54, 0xd0, 0x2f, 0x5b, 0xe0, 0x1f, 0x62, 0xf0,
    0x0f, 0x69, 0x2d, 0xfc, 0xfc, 0xcd, 0x00, 0x00, 0x00, 0x23, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x7a, 0x20, 0xcf, 0xc8, 0x65,
    0xcb, 0xa2, 0x25, 0xc4, 0x14, 0x74, 0x81, 0xf9, 0x63, 0x09, 0x63, 0xec, 0x45, 0xc6, 0xb7, 0xea, 0xcc, 0xac, 0xbd, 0xcc, 0xef, 0x78,
    0x01, 0x64, 0x23, 0x07, 0xed, 0xda, 0x56, 0x90, 0x42, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn a_png_palette_that_is_not_whole_entries_is_an_error() {
    let error = read_safely("png-palette-49", 0, &PNG_PALETTE_OF_49_BYTES, read_png)
        .unwrap()
        .unwrap_err()
        .to_string();
    assert!(error.contains("its palette has 49 bytes"), "{error}");
}

/// Found by the fuzz run of 2026-12-12: a file with a palette of 65536 colours read, but did not save, because
/// the header holds the number of colours in 16 bits. The reader now keeps 65535 colours and says so.
#[test]
fn an_ase_palette_of_65536_colours_reads_and_saves_again() {
    let mut sprite = pixel_engine::Sprite::new(2, 2).unwrap();
    sprite.palette = vec![[1, 2, 3, 255]; 65535];
    let mut bytes = write_ase(&sprite).unwrap();
    // The new palette chunk (0x2019): size, type, new size, first, last, 8 bytes, then 6 bytes for each entry.
    let chunk = (132..bytes.len() - 6).find(|&at| bytes[at + 4..at + 6] == [0x19, 0x20]).unwrap();
    let size = u32::from_le_bytes(bytes[chunk..chunk + 4].try_into().unwrap()) as usize;
    bytes[chunk + 6..chunk + 10].copy_from_slice(&65536u32.to_le_bytes());
    bytes[chunk + 14..chunk + 18].copy_from_slice(&65535u32.to_le_bytes());
    bytes.splice(chunk + size..chunk + size, [0, 0, 9, 9, 9, 255]);
    for at in [0, 128, chunk] {
        let value = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) + 6;
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    let read = read_safely("ase-palette-65536", 0, &bytes, read_ase).unwrap().unwrap();
    assert_eq!(read.palette.len(), 65535);
    assert!(
        read.warnings.iter().any(|w| w.contains("a palette of 65536 colours")),
        "{:?}",
        read.warnings
    );
    read_ase(&write_ase(&read).unwrap()).unwrap();
}
