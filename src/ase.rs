// pixel-engine: this file follows LibreSprite's `src/app/file/ase_format.cpp` (GPL-2.0-only) and `src/doc` (MIT).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! `.ase` files in and out (the same format has the name `.aseprite`).
//!
//! The reader and the writer follow what LibreSprite does with this format: the chunks that it writes, their
//! order, and how it reads each field. The tests pass files through LibreSprite in both directions.
//!
//! What LibreSprite does not have (slices, groups, the later fields of cels, tags and layers) follows Aseprite's
//! published text about the format, `docs/ase-file-specs.md`, and no source code.
//!
//! The reader keeps RGB, grey-scale and indexed sprites, layers and groups, cels (raw, compressed and linked), frame
//! durations, tags, slices, the palette of the first frame and all user data. It keeps a chunk that it does not
//! read as its bytes, and the writer puts it back. What it cannot keep goes into `Sprite::warnings`. A tilemap
//! layer is an error.
//!
//! Each picture in memory is RGBA. The writer puts the pixels of an indexed sprite back to the indexes that they
//! had, finds the index of a new pixel by its colour, and adds a colour that the palette does not have at the end
//! of the palette. It never changes the place of a colour.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::blend::BlendMode;
use crate::error::{Error, Result};
use crate::image::{Image, Rgba};
use crate::sprite::{
    AniDir, Cel, CelContent, ColorMode, Frame, FrameChunk, Group, Indexes, LAYER_BACKGROUND, LAYER_VISIBLE, Layer, Node, PreciseBounds,
    RawChunk, Slice, SliceKey, Sprite, Tag, UserData,
};

/// The last frame that a slice key can have. A file claims any number, and the sprite has up to 65535 frames: this
/// limit leaves room for each frame that a script adds in front of the key.
const LAST_SLICE_FRAME: u32 = u32::MAX - 0xFFFF;

const MAGIC: u16 = 0xA5E0;
const FRAME_MAGIC: u16 = 0xF1FA;
const HEADER_SIZE: usize = 128;
const FLAG_LAYER_OPACITY: u32 = 1;
const FLAG_GROUP_BLEND: u32 = 2;
const FLAG_LAYER_UUIDS: u32 = 4;
/// The place of the pixel ratio and the grid in the header.
const RATIO_AND_GRID: std::ops::Range<usize> = 34..44;

const CHUNK_OLD_PALETTE_8: u16 = 0x0004;
// LibreSprite uses the number 11 for the old 6-bit palette. The format's text says 0x0011.
const CHUNK_OLD_PALETTE_6: u16 = 0x000B;
const CHUNK_OLD_PALETTE_6_TEXT: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_CEL_EXTRA: u16 = 0x2006;
const CHUNK_COLOR_PROFILE: u16 = 0x2007;
const CHUNK_EXTERNAL_FILES: u16 = 0x2008;
const CHUNK_MASK: u16 = 0x2016;
const CHUNK_PATH: u16 = 0x2017;
const CHUNK_TAGS: u16 = 0x2018;
const CHUNK_PALETTE: u16 = 0x2019;
const CHUNK_USER_DATA: u16 = 0x2020;
const CHUNK_SLICE: u16 = 0x2022;
const CHUNK_TILESET: u16 = 0x2023;

const CEL_RAW: u16 = 0;
const CEL_LINK: u16 = 1;
const CEL_COMPRESSED: u16 = 2;

const MAX_PALETTE: usize = 65536;
/// The most colours that a written file holds: the header has the number in 16 bits.
const MAX_WRITTEN_PALETTE: usize = 65535;
/// The most colours that an index of 8 bits can name.
const MAX_INDEXED: usize = 256;
/// The most pixels of all the cel pictures of one file together. A small compressed file can claim many large
/// cels, so the limit of one picture is not enough. Linked cels do not count: they share a picture.
pub const MAX_FILE_PIXELS: u64 = crate::image::MAX_PIXELS;

// --- Reading -------------------------------------------------------------------------------------------

struct In<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> In<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(count).filter(|&end| end <= self.data.len());
        let Some(end) = end else {
            return Err(Error::Format("the .ase file ends in the middle of a value".into()));
        };
        let part = &self.data[self.pos..end];
        self.pos = end;
        Ok(part)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        self.bytes(count).map(|_| ())
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    fn rgba(&mut self) -> Result<Rgba> {
        let b = self.bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    fn string(&mut self) -> Result<String> {
        let length = usize::from(self.u16()?);
        Ok(String::from_utf8_lossy(self.bytes(length)?).into_owned())
    }
}

/// The place of a chunk that the engine does not read.
#[derive(Clone, Copy)]
enum Home {
    Layer(usize),
    Group(usize),
    Cel(usize, u16),
    /// `true`: in front of the palette.
    Frame(bool),
}

/// The thing that a user data chunk belongs to: the last one that was read.
#[derive(Clone, Copy)]
enum Owner {
    None,
    Sprite,
    Layer(usize),
    Group(usize),
    Cel(usize, u16),
    /// The next tag that gets user data: a file has one chunk for each tag, after the tags.
    Tag(usize),
    Slice(usize),
    /// A chunk that the engine does not read. Its user data stays next to it.
    Raw(Home),
}

/// Keeps a chunk as its bytes, after the thing that it follows in the file.
fn keep_chunk(sprite: &mut Sprite, frame: u16, home: Home, kind: u16, data: &[u8]) {
    let chunk = RawChunk { kind, data: data.to_vec() };
    match home {
        Home::Layer(i) => sprite.layers[i].chunks.push(chunk),
        Home::Group(i) => sprite.groups[i].chunks.push(chunk),
        Home::Cel(i, at) => {
            if let Some(cel) = sprite.layers[i].cels.get_mut(&at) {
                cel.chunks.push(chunk);
            }
        }
        Home::Frame(first) => sprite.chunks.push(FrameChunk { frame, first, chunk }),
    }
}

/// Sets one palette colour of the first frame. For a later frame it only says whether the palette changes.
fn palette_color(sprite: &mut Sprite, frame: u16, index: usize, color: Rgba) -> bool {
    match sprite.palette.get_mut(index) {
        Some(place) if frame == 0 => {
            *place = color;
            false
        }
        Some(place) => *place != color,
        None => false,
    }
}

/// The colour that an index of an indexed sprite shows. `None`: the palette has no such colour.
fn index_color(sprite: &Sprite, background: bool, index: u8) -> Option<Rgba> {
    if index == sprite.transparent_index && !background {
        return Some([0; 4]);
    }
    sprite.palette.get(usize::from(index)).copied()
}

/// Gives each cel of an indexed sprite its colours. The palette can come after a cel in the file, so this is the
/// last step of a read.
fn color_indexes(sprite: &mut Sprite) {
    // LibreSprite shows an index outside the palette as black. The palette gets that black, so that the index
    // does not show another colour when the palette grows.
    let mut count = sprite.palette.len();
    for layer in &sprite.layers {
        for indexes in layer.cels.values().filter_map(|cel| cel.indexes.as_ref()) {
            let shows = |index: &&u8| layer.is_background() || **index != sprite.transparent_index;
            count = count.max(indexes.data.iter().filter(shows).max().map_or(0, |&index| usize::from(index) + 1));
        }
    }
    if count > sprite.palette.len() {
        sprite.warnings.push(format!(
            "The file has pixels with an index outside its palette of {} colours. They are black, and the palette now has {count} colours.",
            sprite.palette.len()
        ));
        sprite.palette.resize(count, [0, 0, 0, 255]);
    }
    for number in 0..sprite.layers.len() {
        let background = sprite.layers[number].is_background();
        let colors: Vec<Rgba> = (0..=255)
            .map(|index| index_color(sprite, background, index).unwrap_or_default())
            .collect();
        for cel in sprite.layers[number].cels.values_mut() {
            let (CelContent::Image(image), Some(indexes)) = (&mut cel.content, &cel.indexes) else {
                continue;
            };
            let pixels = Arc::make_mut(image).data_mut().as_chunks_mut::<4>().0;
            for (pixel, &index) in pixels.iter_mut().zip(indexes.data.iter()) {
                *pixel = colors[usize::from(index)];
            }
        }
    }
}

fn scale_6_to_8(v: u8) -> u8 {
    (v << 2) | (v >> 4)
}

fn warn_once(sprite: &mut Sprite, text: &str) {
    if !sprite.warnings.iter().any(|w| w == text) {
        sprite.warnings.push(text.to_string());
    }
}

pub fn read_ase(data: &[u8]) -> Result<Sprite> {
    read_with_limit(data, MAX_FILE_PIXELS)
}

/// `max_file_pixels`: MAX_FILE_PIXELS, or a smaller number in a test.
fn read_with_limit(data: &[u8], max_file_pixels: u64) -> Result<Sprite> {
    if data.len() < HEADER_SIZE {
        return Err(Error::Format("not an .ase file: it is shorter than the header of one".into()));
    }
    let mut c = In { data, pos: 0 };
    c.u32()?; // The file size. LibreSprite does not check it.
    if c.u16()? != MAGIC {
        return Err(Error::Format("not an .ase file".into()));
    }
    let frame_count = c.u16()?;
    let width = c.u16()?;
    let height = c.u16()?;
    let depth = c.u16()?;
    let flags = c.u32()?;
    let speed = c.u16()?;
    c.skip(8)?;
    let transparent_index = c.u8()?;
    c.skip(3)?;
    let colors = match c.u16()? {
        0 => 256,
        n => usize::from(n),
    };
    let color_mode = match depth {
        32 => ColorMode::Rgb,
        16 => ColorMode::Greyscale,
        8 => ColorMode::Indexed,
        other => return Err(Error::Format(format!("the .ase file has a colour depth of {other} bits"))),
    };
    let pixel_size = usize::from(depth / 8);
    if width == 0 || height == 0 {
        return Err(Error::Format("the .ase file has a sprite with no pixels".into()));
    }
    if frame_count == 0 {
        return Err(Error::Format("the .ase file has no frames".into()));
    }
    if u64::from(width) * u64::from(height) > crate::image::MAX_PIXELS {
        return Err(Error::Format(format!(
            "the .ase file has a sprite of {width}x{height} pixels. The limit is {} pixels",
            crate::image::MAX_PIXELS
        )));
    }

    let mut sprite = Sprite::new(width, height)?;
    // A frame has 1 ms at least, as in LibreSprite.
    sprite.frames = vec![Frame { duration_ms: speed.max(1) }; usize::from(frame_count)];
    sprite.color_mode = color_mode;
    sprite.palette = vec![[0, 0, 0, 255]; colors];
    sprite.transparent_index = transparent_index;
    sprite.ratio_and_grid.copy_from_slice(&data[RATIO_AND_GRID]);
    sprite.group_blend = flags & FLAG_GROUP_BLEND != 0;
    sprite.layer_uuids = flags & FLAG_LAYER_UUIDS != 0;
    // The layer or the group of each layer chunk, in the order of the file.
    let mut nodes: Vec<Node> = Vec::new();
    // The pixels of the cel pictures so far, against max_file_pixels.
    let mut pixels_read: u64 = 0;
    // The groups around the next layer, from the outside in.
    let mut open: Vec<usize> = Vec::new();
    // The tags in the order of the file, which is the order of their user data. The sprite has another order.
    let mut tags: Vec<Tag> = Vec::new();
    let mut new_palette_seen = false;
    let mut palette_changes = false;

    c.pos = HEADER_SIZE;
    for frame in 0..frame_count {
        let frame_start = c.pos;
        let frame_size = c.u32()? as usize;
        if c.u16()? != FRAME_MAGIC {
            return Err(Error::Format(format!("the .ase file is damaged at frame {frame}")));
        }
        let old_count = c.u16()?;
        let duration = c.u16()?;
        c.skip(2)?;
        // A newer Aseprite puts the count here when the 16-bit field is too small. LibreSprite writes zero.
        let new_count = c.u32()?;
        let chunk_count = if new_count != 0 {
            new_count as usize
        } else {
            usize::from(old_count)
        };
        if duration > 0 {
            sprite.frames[usize::from(frame)].duration_ms = duration;
        }
        let frame_end = frame_start.checked_add(frame_size).filter(|&end| end <= data.len() && end >= c.pos);
        let Some(frame_end) = frame_end else {
            return Err(Error::Format(format!("the .ase file ends in the middle of frame {frame}")));
        };
        // Each frame starts new: a chunk at its start does not belong to the last cel of the frame before it.
        let mut owner = Owner::None;

        for _ in 0..chunk_count {
            let chunk_start = c.pos;
            let chunk_size = c.u32()? as usize;
            let kind = c.u16()?;
            let chunk_end = chunk_start
                .checked_add(chunk_size)
                .filter(|&end| chunk_size >= 6 && end <= frame_end);
            let Some(chunk_end) = chunk_end else {
                return Err(Error::Format(format!("the .ase file has a damaged chunk in frame {frame}")));
            };
            let mut b = In {
                data: &data[..chunk_end],
                pos: c.pos,
            };
            match kind {
                CHUNK_LAYER => {
                    let layer_flags = b.u16()?;
                    let layer_type = b.u16()?;
                    let level = usize::from(b.u16()?);
                    b.skip(4)?;
                    let blend_mode = b.u16()?;
                    let opacity = b.u8()?;
                    b.skip(3)?;
                    let name = b.string()?;
                    if layer_type > 1 {
                        let what = if layer_type == 2 {
                            "a tilemap layer".into()
                        } else {
                            format!("of type {layer_type}")
                        };
                        return Err(Error::Unsupported(format!(
                            "layer \"{name}\" is {what}. This engine reads image layers and groups"
                        )));
                    }
                    let uuid = if sprite.layer_uuids { Some(b.array::<16>()?) } else { None };
                    open.truncate(level);
                    if layer_type == 1 {
                        let number = sprite.groups.len();
                        if layer_flags & LAYER_VISIBLE == 0 {
                            sprite
                                .warnings
                                .push(format!("The group \"{name}\" is hidden, so no picture shows its layers."));
                        }
                        if sprite.group_blend && (blend_mode != 0 || opacity != 255) {
                            sprite.warnings.push(format!(
                                "The group \"{name}\" has its own opacity or blend mode. A save keeps it, and the pictures do not show it."
                            ));
                        }
                        sprite.groups.push(Group {
                            name,
                            flags: layer_flags,
                            blend_mode,
                            opacity,
                            parent: open.last().copied(),
                            at: sprite.layers.len(),
                            user_data: UserData::default(),
                            uuid,
                            chunks: Vec::new(),
                        });
                        open.push(number);
                        nodes.push(Node::Group(number));
                        owner = Owner::Group(number);
                    } else {
                        // A layer in a group gets the names of its groups in front, as in LibreSprite.
                        let group = open.last().copied();
                        let full = sprite.group_prefix(group) + &name;
                        if full.len() > usize::from(u16::MAX) {
                            return Err(Error::Format("a layer name with the names of its groups is too long".into()));
                        }
                        let mut layer = Layer::new(&full);
                        layer.flags = layer_flags;
                        layer.group = group;
                        layer.uuid = uuid;
                        // LibreSprite gives a background layer no blend mode and no opacity.
                        if layer_flags & LAYER_BACKGROUND == 0 {
                            layer.blend_mode = blend_mode;
                            if BlendMode::from_number(blend_mode).is_none() {
                                sprite.warnings.push(format!(
                                    "The layer \"{full}\" has the blend mode {blend_mode}, which this engine does not know. A save keeps it, and the pictures show the normal mode."
                                ));
                            }
                            if flags & FLAG_LAYER_OPACITY != 0 {
                                layer.opacity = opacity;
                            }
                        }
                        nodes.push(Node::Layer(sprite.layers.len()));
                        owner = Owner::Layer(sprite.layers.len());
                        sprite.layers.push(layer);
                    }
                }
                CHUNK_CEL => {
                    let index = usize::from(b.u16()?);
                    let x = b.i16()?;
                    let y = b.i16()?;
                    let opacity = b.u8()?;
                    let cel_type = b.u16()?;
                    let z_index = b.i16()?;
                    b.skip(5)?;
                    owner = Owner::None;
                    let Some(&Node::Layer(layer_number)) = nodes.get(index) else {
                        sprite.warnings.push(format!(
                            "Frame {frame} has a cel for layer number {index}, which is not an image layer. The cel was not kept."
                        ));
                        c.pos = chunk_end;
                        continue;
                    };
                    let mut indexes = None;
                    let content = match cel_type {
                        CEL_RAW | CEL_COMPRESSED => {
                            let w = u32::from(b.u16()?);
                            let h = u32::from(b.u16()?);
                            if w == 0 || h == 0 {
                                None
                            } else {
                                // Before the memory is reserved: the size is a claim of the file.
                                if crate::image::check_size(w, h).is_err() {
                                    return Err(Error::Format(format!(
                                        "frame {frame}: a cel claims a picture of {w}x{h} pixels. The limit is {} pixels in all",
                                        crate::image::MAX_PIXELS
                                    )));
                                }
                                pixels_read += u64::from(w) * u64::from(h);
                                if pixels_read > max_file_pixels {
                                    return Err(Error::Format(format!(
                                        "frame {frame}: the cels of the file have more than {max_file_pixels} pixels together. That is the limit of one file"
                                    )));
                                }
                                let expected = w as usize * h as usize * pixel_size;
                                let pixels = if cel_type == CEL_RAW {
                                    b.bytes(expected)?.to_vec()
                                } else {
                                    let mut pixels = Vec::with_capacity(expected);
                                    ZlibDecoder::new(&data[b.pos..chunk_end])
                                        .take(expected as u64)
                                        .read_to_end(&mut pixels)
                                        .map_err(|e| Error::Format(format!("frame {frame}: a cel's picture is damaged: {e}")))?;
                                    if pixels.len() != expected {
                                        return Err(Error::Format(format!(
                                            "frame {frame}: a cel's picture has {} bytes, and {w}x{h} pixels need {expected}",
                                            pixels.len()
                                        )));
                                    }
                                    pixels
                                };
                                let image = match color_mode {
                                    ColorMode::Rgb => Image::from_rgba(w, h, pixels)?,
                                    ColorMode::Greyscale => {
                                        let mut image = Image::new(w, h)?;
                                        let grey = pixels.as_chunks::<2>().0;
                                        for (pixel, &[v, a]) in image.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(grey) {
                                            *pixel = [v, v, v, a];
                                        }
                                        image
                                    }
                                    ColorMode::Indexed => {
                                        indexes = Some(Indexes {
                                            width: w,
                                            height: h,
                                            x: 0,
                                            y: 0,
                                            data: Arc::new(pixels),
                                        });
                                        // `color_indexes` sets the colours.
                                        Image::new(w, h)?
                                    }
                                };
                                Some(CelContent::Image(Arc::new(image)))
                            }
                        }
                        CEL_LINK => {
                            let target = b.u16()?;
                            let layer = &sprite.layers[layer_number];
                            match layer.cels.get(&target) {
                                None => None,
                                Some(other) => {
                                    let root = match other.content {
                                        CelContent::Link(root) => root,
                                        CelContent::Image(_) => target,
                                    };
                                    if (other.x, other.y, other.opacity) == (x, y, opacity) {
                                        Some(CelContent::Link(root))
                                    } else {
                                        // A link with its own position or opacity is a copy, as in LibreSprite.
                                        indexes = layer.cels.get(&root).and_then(|cel| cel.indexes.clone());
                                        layer.cel_image(target).map(|(_, image)| CelContent::Image(Arc::new(image.clone())))
                                    }
                                }
                            }
                        }
                        other => {
                            return Err(Error::Unsupported(format!(
                                "frame {frame} has a cel of type {other}. This engine reads picture cels and linked cels"
                            )));
                        }
                    };
                    match content {
                        Some(content) => {
                            let cel = Cel {
                                x,
                                y,
                                opacity,
                                z_index,
                                content,
                                user_data: UserData::default(),
                                indexes,
                                precise: None,
                                chunks: Vec::new(),
                            };
                            sprite.layers[layer_number].cels.insert(frame, cel);
                            owner = Owner::Cel(layer_number, frame);
                        }
                        None => sprite.warnings.push(format!(
                            "Frame {frame}, layer \"{}\": a cel with no picture or with a link to nothing was not kept.",
                            sprite.layers[layer_number].name
                        )),
                    }
                }
                CHUNK_CEL_EXTRA => {
                    let has_bounds = b.u32()? & 1 != 0;
                    let bounds = [b.i32()?, b.i32()?, b.i32()?, b.i32()?];
                    if let Owner::Cel(i, at) = owner
                        && has_bounds
                        && let Some((width, height)) = sprite.layers[i].cel_image(at).map(|(_, image)| (image.width(), image.height()))
                        && let Some(cel) = sprite.layers[i].cels.get_mut(&at)
                    {
                        cel.precise = Some(PreciseBounds {
                            bounds,
                            x: cel.x,
                            y: cel.y,
                            width,
                            height,
                        });
                    }
                }
                CHUNK_PALETTE => {
                    let new_size = b.u32()? as usize;
                    let from = b.u32()? as usize;
                    let to = (b.u32()? as usize).min(MAX_PALETTE - 1);
                    b.skip(8)?;
                    if frame > 0 {
                        palette_changes |= new_size > 0 && new_size != sprite.palette.len();
                    } else if new_size > 0 && new_size <= MAX_PALETTE {
                        sprite.palette.resize(new_size, [0, 0, 0, 255]);
                    }
                    for i in from..=to {
                        let entry_flags = b.u16()?;
                        let color = b.rgba()?;
                        palette_changes |= palette_color(&mut sprite, frame, i, color);
                        if entry_flags & 1 != 0 {
                            let name = b.string()?;
                            if frame == 0 {
                                sprite.palette_names.insert(i, name);
                            }
                        }
                    }
                    new_palette_seen = true;
                    owner = if frame == 0 { Owner::Sprite } else { Owner::None };
                }
                CHUNK_OLD_PALETTE_8 | CHUNK_OLD_PALETTE_6 | CHUNK_OLD_PALETTE_6_TEXT => {
                    // LibreSprite ignores the old chunks from the first new palette chunk on.
                    if !new_palette_seen {
                        let packets = b.u16()?;
                        let mut skip = 0usize;
                        for _ in 0..packets {
                            skip += usize::from(b.u8()?);
                            let size = match b.u8()? {
                                0 => 256,
                                n => usize::from(n),
                            };
                            for i in skip..skip + size {
                                let rgb = b.bytes(3)?;
                                let color = if kind == CHUNK_OLD_PALETTE_8 {
                                    [rgb[0], rgb[1], rgb[2], 255]
                                } else {
                                    [scale_6_to_8(rgb[0]), scale_6_to_8(rgb[1]), scale_6_to_8(rgb[2]), 255]
                                };
                                palette_changes |= palette_color(&mut sprite, frame, i, color);
                            }
                        }
                    }
                    owner = if frame == 0 { Owner::Sprite } else { Owner::None };
                }
                CHUNK_TAGS => {
                    let count = b.u16()?;
                    b.skip(8)?;
                    owner = Owner::Tag(tags.len());
                    for _ in 0..count {
                        let from = b.u16()?;
                        let to = b.u16()?;
                        let direction = match b.u8()? {
                            1 => AniDir::Reverse,
                            2 => AniDir::PingPong,
                            3 => AniDir::PingPongReverse,
                            _ => AniDir::Forward,
                        };
                        let repeat = b.u16()?;
                        b.skip(6)?;
                        let color = b.array::<3>()?;
                        b.skip(1)?;
                        let name = b.string()?;
                        tags.push(Tag {
                            name,
                            from,
                            to,
                            direction,
                            repeat,
                            color,
                            user_data: UserData::default(),
                        });
                    }
                }
                CHUNK_SLICE => {
                    let count = b.u32()?;
                    let slice_flags = b.u32()?;
                    b.skip(4)?;
                    let name = b.string()?;
                    // The count is a claim of the file, so it reserves no memory.
                    let mut keys = Vec::new();
                    for _ in 0..count {
                        keys.push(SliceKey {
                            frame: b.u32()?.min(LAST_SLICE_FRAME),
                            x: b.i32()?,
                            y: b.i32()?,
                            width: b.u32()?,
                            height: b.u32()?,
                            center: if slice_flags & 1 != 0 {
                                Some((b.i32()?, b.i32()?, b.u32()?, b.u32()?))
                            } else {
                                None
                            },
                            pivot: if slice_flags & 2 != 0 { Some((b.i32()?, b.i32()?)) } else { None },
                        });
                    }
                    owner = Owner::Slice(sprite.slices.len());
                    sprite.slices.push(Slice {
                        name,
                        flags: slice_flags,
                        keys,
                        user_data: UserData::default(),
                    });
                }
                CHUNK_USER_DATA => {
                    let body = b.pos;
                    let data_flags = b.u32()?;
                    let mut user_data = UserData::default();
                    if data_flags & 1 != 0 {
                        user_data.text = b.string()?;
                    }
                    if data_flags & 2 != 0 {
                        user_data.color = b.rgba()?;
                    }
                    if data_flags & 4 != 0 {
                        user_data.properties = data[b.pos..chunk_end].to_vec();
                    }
                    match owner {
                        Owner::Sprite => sprite.user_data = user_data,
                        Owner::Layer(i) => sprite.layers[i].user_data = user_data,
                        Owner::Group(i) => sprite.groups[i].user_data = user_data,
                        Owner::Cel(i, at) => {
                            if let Some(cel) = sprite.layers[i].cels.get_mut(&at) {
                                cel.user_data = user_data;
                            }
                        }
                        Owner::Tag(i) if i < tags.len() => {
                            tags[i].user_data = user_data;
                            owner = Owner::Tag(i + 1);
                        }
                        Owner::Slice(i) => sprite.slices[i].user_data = user_data,
                        Owner::Raw(home) => keep_chunk(&mut sprite, frame, home, kind, &data[body..chunk_end]),
                        Owner::None | Owner::Tag(_) => warn_once(
                            &mut sprite,
                            "The file has user data that belongs to nothing that the engine reads. It was not kept.",
                        ),
                    }
                }
                other => {
                    let home = match (other, owner) {
                        (CHUNK_COLOR_PROFILE | CHUNK_EXTERNAL_FILES, _) => Home::Frame(true),
                        (CHUNK_TILESET | CHUNK_MASK | CHUNK_PATH, _) => Home::Frame(false),
                        (_, Owner::Layer(i)) => Home::Layer(i),
                        (_, Owner::Group(i)) => Home::Group(i),
                        (_, Owner::Cel(i, at)) => Home::Cel(i, at),
                        (_, Owner::Raw(home)) => home,
                        _ => Home::Frame(false),
                    };
                    if !matches!(
                        other,
                        CHUNK_COLOR_PROFILE | CHUNK_EXTERNAL_FILES | CHUNK_TILESET | CHUNK_MASK | CHUNK_PATH
                    ) {
                        let text = format!(
                            "The file has a chunk of type 0x{other:04X}, which this engine does not know. A save keeps it as it is, also when the sprite changes."
                        );
                        warn_once(&mut sprite, &text);
                    }
                    keep_chunk(&mut sprite, frame, home, other, &data[b.pos..chunk_end]);
                    owner = Owner::Raw(home);
                }
            }
            c.pos = chunk_end;
        }
        c.pos = frame_end;
    }

    // The header holds the number of colours in 16 bits, so a file that the engine writes has 65535 colours
    // or fewer. Found by the fuzz run of 2026-12-12: a file of 65536 colours read, then did not save.
    if sprite.palette.len() > MAX_WRITTEN_PALETTE {
        let text = format!(
            "The file has a palette of {} colours. The engine keeps the first {MAX_WRITTEN_PALETTE}, the most that an .ase file can hold.",
            sprite.palette.len()
        );
        sprite.palette.truncate(MAX_WRITTEN_PALETTE);
        warn_once(&mut sprite, &text);
    }
    sprite.palette_names.split_off(&sprite.palette.len());
    if palette_changes {
        if color_mode == ColorMode::Indexed {
            return Err(Error::Unsupported(
                "the file is an indexed sprite that changes its palette after the first frame. This engine reads one palette for each file"
                    .into(),
            ));
        }
        warn_once(
            &mut sprite,
            "The file changes its palette after the first frame. Only the first palette was kept.",
        );
    }
    match color_mode {
        ColorMode::Rgb => {}
        ColorMode::Greyscale => sprite.warnings.push(
            "The file is a grey-scale sprite, and a save keeps it grey-scale. Draw with greys only: red, green and blue the same.".into(),
        ),
        ColorMode::Indexed => {
            color_indexes(&mut sprite);
            let text = format!(
                "The file is an indexed sprite with a palette of {} colours, and a save keeps it indexed. A colour that is not in the palette goes at the end of it, up to {MAX_INDEXED} colours.",
                sprite.palette.len()
            );
            sprite.warnings.push(text);
        }
    }
    for tag in tags {
        sprite.add_tag(tag);
    }
    sprite
        .validate()
        .map_err(|e| Error::Format(format!("the .ase file is not consistent: {e}")))?;
    Ok(sprite)
}

// --- Pixels of an indexed or a grey-scale file ----------------------------------------------------------

pub fn color_text(color: Rgba) -> String {
    let [r, g, b, a] = color;
    let alpha = if a == 255 { String::new() } else { format!(" alpha {a}") };
    format!("#{r:02x}{g:02x}{b:02x}{alpha}")
}

/// Finds the index of each colour, and the colours that the palette needs at its end.
struct Indexer<'a> {
    sprite: &'a Sprite,
    /// The lowest index of each colour. The transparent index has no place here: a pixel with that index shows
    /// nothing, so an opaque pixel of the same colour needs another one.
    of_color: HashMap<Rgba, u8>,
    new_colors: Vec<Rgba>,
}

impl<'a> Indexer<'a> {
    fn new(sprite: &'a Sprite) -> Self {
        let mut of_color = HashMap::new();
        for (index, &color) in sprite.palette.iter().take(MAX_INDEXED).enumerate() {
            if index != usize::from(sprite.transparent_index) {
                of_color.entry(color).or_insert(index as u8);
            }
        }
        Indexer {
            sprite,
            of_color,
            new_colors: Vec::new(),
        }
    }

    /// The index of a colour that is not in the palette: the next free place. `None`: the palette is full.
    fn add(&mut self, color: Rgba) -> Option<u8> {
        let mut next = self.sprite.palette.len() + self.new_colors.len();
        if next == usize::from(self.sprite.transparent_index) {
            // A colour at this place would not show.
            self.new_colors.push([0, 0, 0, 255]);
            next += 1;
        }
        let index = u8::try_from(next).ok()?;
        self.new_colors.push(color);
        self.of_color.insert(color, index);
        Some(index)
    }

    fn picture(&mut self, layer: &Layer, frame: u16, cel: &Cel, image: &Image) -> Result<Vec<u8>> {
        let transparent = self.sprite.transparent_index;
        let background = layer.is_background();
        let mut out = Vec::with_capacity(image.width() as usize * image.height() as usize);
        for (row, line) in image.data().chunks_exact(image.width() as usize * 4).enumerate() {
            for (column, &pixel) in line.as_chunks::<4>().0.iter().enumerate() {
                let old = cel.indexes.as_ref().and_then(|indexes| indexes.get(column as u32, row as u32));
                if let Some(old) = old.filter(|&old| index_color(self.sprite, background, old) == Some(pixel)) {
                    out.push(old);
                    continue;
                }
                if pixel[3] == 0 && !background {
                    out.push(transparent);
                    continue;
                }
                // A background layer has no transparency: the picture shows each pixel opaque.
                let opaque = [pixel[0], pixel[1], pixel[2], 255];
                let color = if background && !self.of_color.contains_key(&pixel) {
                    opaque
                } else {
                    pixel
                };
                let found = self.of_color.get(&color).copied();
                let found = found.or_else(|| {
                    let same = background && index_color(self.sprite, true, transparent) == Some(color);
                    same.then_some(transparent)
                });
                let Some(index) = found.or_else(|| self.add(color)) else {
                    return Err(Error::Invalid(format!(
                        "layer \"{}\", frame {frame}: the colour {} at ({}, {}) is not in the palette, and the palette of this indexed sprite is full ({MAX_INDEXED} colours). Draw with the colours of the palette, or call command.ChangePixelFormat({{format: 'rgb'}}) to save the sprite as RGB",
                        layer.name,
                        color_text(color),
                        i32::from(cel.x) + column as i32,
                        i32::from(cel.y) + row as i32,
                    )));
                };
                out.push(index);
            }
        }
        Ok(out)
    }
}

fn grey_picture(layer: &Layer, frame: u16, cel: &Cel, image: &Image) -> Result<Vec<u8>> {
    let width = image.width() as usize;
    let mut out = Vec::with_capacity(width * image.height() as usize * 2);
    for (at, &pixel) in image.data().as_chunks::<4>().0.iter().enumerate() {
        let [r, g, b, a] = pixel;
        if r == g && g == b {
            out.extend_from_slice(&[r, a]);
        } else if a == 0 {
            out.extend_from_slice(&[0, 0]);
        } else {
            return Err(Error::Invalid(format!(
                "layer \"{}\", frame {frame}: the colour {} at ({}, {}) is not a grey, and the sprite is grey-scale. Draw with greys, or call command.ChangePixelFormat({{format: 'rgb'}}) to save the sprite as RGB",
                layer.name,
                color_text(pixel),
                i32::from(cel.x) + (at % width) as i32,
                i32::from(cel.y) + (at / width) as i32,
            )));
        }
    }
    Ok(out)
}

/// The pixels of each picture cel as the file holds them, by layer and frame, and the colours that come after the
/// palette. An RGB sprite has none of them: its pictures are in the file as they are in memory.
type FilePictures = (BTreeMap<(usize, u16), Vec<u8>>, Vec<Rgba>);

fn file_pictures(sprite: &Sprite) -> Result<FilePictures> {
    let mut pictures = BTreeMap::new();
    if sprite.color_mode == ColorMode::Rgb {
        return Ok((pictures, Vec::new()));
    }
    let mut indexer = Indexer::new(sprite);
    for (number, layer) in sprite.layers.iter().enumerate() {
        for (&frame, cel) in &layer.cels {
            let CelContent::Image(image) = &cel.content else { continue };
            let picture = if sprite.color_mode == ColorMode::Indexed {
                indexer.picture(layer, frame, cel, image)?
            } else {
                grey_picture(layer, frame, cel, image)?
            };
            pictures.insert((number, frame), picture);
        }
    }
    Ok((pictures, indexer.new_colors))
}

/// A UUID for each layer and group that has none, in a file where each one must have it. It comes from the sprite
/// and not from a random number, so that the same script gives the same file.
fn new_uuid(sprite: &Sprite, place: usize, name: &str) -> [u8; 16] {
    // FNV-1a with 128 bits.
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    let mut add = |bytes: &[u8]| {
        for &byte in bytes {
            hash = (hash ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    };
    let old = sprite
        .layers
        .iter()
        .map(|layer| layer.uuid)
        .chain(sprite.groups.iter().map(|group| group.uuid));
    old.flatten().for_each(|uuid| add(&uuid));
    add(&(place as u64).to_le_bytes());
    add(name.as_bytes());
    let mut uuid = hash.to_be_bytes();
    // Version 8 of RFC 9562: the bits have a meaning of their own.
    uuid[6] = uuid[6] & 0x0F | 0x80;
    uuid[8] = uuid[8] & 0x3F | 0x80;
    uuid
}

// --- Writing -------------------------------------------------------------------------------------------

struct Out {
    data: Vec<u8>,
    chunks: u32,
}

impl Out {
    fn u8(&mut self, v: u8) {
        self.data.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn pad(&mut self, count: usize) {
        self.data.resize(self.data.len() + count, 0);
    }

    fn string(&mut self, text: &str, what: &str) -> Result<()> {
        let Ok(length) = u16::try_from(text.len()) else {
            return Err(Error::Invalid(format!("{what} is longer than 65535 bytes")));
        };
        self.u16(length);
        self.data.extend_from_slice(text.as_bytes());
        Ok(())
    }

    /// Writes one chunk: its size is known when `body` ends.
    fn chunk(&mut self, kind: u16, body: impl FnOnce(&mut Out) -> Result<()>) -> Result<()> {
        let start = self.data.len();
        self.u32(0);
        self.u16(kind);
        body(self)?;
        let size = (self.data.len() - start) as u32;
        self.data[start..start + 4].copy_from_slice(&size.to_le_bytes());
        self.chunks += 1;
        Ok(())
    }

    fn user_data(&mut self, user_data: &UserData) -> Result<()> {
        if user_data.is_empty() {
            Ok(())
        } else {
            self.any_user_data(user_data)
        }
    }

    /// Writes a chunk for empty user data too: the chunk of a tag is found by its place.
    fn any_user_data(&mut self, user_data: &UserData) -> Result<()> {
        self.chunk(CHUNK_USER_DATA, |o| {
            let has_text = !user_data.text.is_empty();
            let has_color = user_data.color[3] != 0;
            let has_properties = !user_data.properties.is_empty();
            o.u32(u32::from(has_text) | (u32::from(has_color) << 1) | (u32::from(has_properties) << 2));
            if has_text {
                o.string(&user_data.text, "a user data text")?;
            }
            if has_color {
                o.data.extend_from_slice(&user_data.color);
            }
            o.data.extend_from_slice(&user_data.properties);
            Ok(())
        })
    }

    fn raw<'a>(&mut self, chunks: impl IntoIterator<Item = &'a RawChunk>) -> Result<()> {
        for chunk in chunks {
            self.chunk(chunk.kind, |o| {
                o.data.extend_from_slice(&chunk.data);
                Ok(())
            })?;
        }
        Ok(())
    }

    fn palette(&mut self, palette: &[Rgba], names: &BTreeMap<usize, String>) -> Result<()> {
        // LibreSprite writes the new palette chunk only when the old one cannot hold the palette.
        if palette.len() != 256 || !names.is_empty() || palette.iter().any(|color| color[3] != 255) {
            self.chunk(CHUNK_PALETTE, |o| {
                o.u32(palette.len() as u32);
                o.u32(0);
                o.u32(palette.len() as u32 - 1);
                o.pad(8);
                for (index, color) in palette.iter().enumerate() {
                    let name = names.get(&index);
                    o.u16(u16::from(name.is_some()));
                    o.data.extend_from_slice(color);
                    if let Some(name) = name {
                        o.string(name, "a colour name")?;
                    }
                }
                Ok(())
            })?;
        }
        if palette.len() <= 256 {
            self.chunk(CHUNK_OLD_PALETTE_8, |o| {
                o.u16(1);
                o.u8(0);
                o.u8(if palette.len() == 256 { 0 } else { palette.len() as u8 });
                for color in palette {
                    o.data.extend_from_slice(&color[..3]);
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    fn layer(&mut self, line: &LayerLine) -> Result<()> {
        self.chunk(CHUNK_LAYER, |o| {
            o.u16(line.flags);
            o.u16(u16::from(line.is_group));
            o.u16(line.level as u16);
            o.u16(0);
            o.u16(0);
            o.u16(line.blend_mode);
            o.u8(line.opacity);
            o.pad(3);
            o.string(line.name, "a layer name")?;
            if let Some(uuid) = line.uuid {
                o.data.extend_from_slice(&uuid);
            }
            Ok(())
        })?;
        self.user_data(line.user_data)?;
        self.raw(line.chunks)
    }

    fn tags(&mut self, tags: &[Tag]) -> Result<()> {
        if tags.is_empty() {
            return Ok(());
        }
        self.chunk(CHUNK_TAGS, |o| {
            o.u16(tags.len() as u16);
            o.pad(8);
            for tag in tags {
                o.u16(tag.from);
                o.u16(tag.to);
                o.u8(match tag.direction {
                    AniDir::Forward => 0,
                    AniDir::Reverse => 1,
                    AniDir::PingPong => 2,
                    AniDir::PingPongReverse => 3,
                });
                o.u16(tag.repeat);
                o.pad(6);
                o.data.extend_from_slice(&tag.color);
                o.u8(0);
                o.string(&tag.name, "a tag name")?;
            }
            Ok(())
        })?;
        if tags.iter().any(|tag| !tag.user_data.is_empty()) {
            for tag in tags {
                self.any_user_data(&tag.user_data)?;
            }
        }
        Ok(())
    }

    fn slice(&mut self, slice: &Slice) -> Result<()> {
        self.chunk(CHUNK_SLICE, |o| {
            o.u32(slice.keys.len() as u32);
            o.u32(slice.flags);
            o.u32(0);
            o.string(&slice.name, "a slice name")?;
            for key in &slice.keys {
                for value in [key.frame, key.x as u32, key.y as u32, key.width, key.height] {
                    o.u32(value);
                }
                if slice.flags & 1 != 0 {
                    let (x, y, width, height) = key.center.unwrap_or_default();
                    [x as u32, y as u32, width, height].into_iter().for_each(|value| o.u32(value));
                }
                if slice.flags & 2 != 0 {
                    let (x, y) = key.pivot.unwrap_or_default();
                    o.u32(x as u32);
                    o.u32(y as u32);
                }
            }
            Ok(())
        })?;
        self.user_data(&slice.user_data)
    }
}

/// What a layer chunk holds, for a layer and for a group.
struct LayerLine<'a> {
    name: &'a str,
    is_group: bool,
    level: usize,
    flags: u16,
    blend_mode: u16,
    opacity: u8,
    uuid: Option<[u8; 16]>,
    user_data: &'a UserData,
    chunks: &'a [RawChunk],
}

/// An `.ase` file in memory.
pub struct AseFile {
    pub data: Vec<u8>,
    /// The colours that the file has at the end of its palette, after the colours of the sprite. Only an indexed
    /// sprite gets new ones.
    pub new_colors: Vec<Rgba>,
}

pub fn write_ase(sprite: &Sprite) -> Result<Vec<u8>> {
    write_ase_file(sprite).map(|file| file.data)
}

pub fn write_ase_file(sprite: &Sprite) -> Result<AseFile> {
    sprite.validate()?;
    if sprite.palette.len() > MAX_WRITTEN_PALETTE {
        return Err(Error::Invalid("an .ase file holds a palette of up to 65535 colours".into()));
    }
    let tree = sprite.tree()?;
    // The number of each layer in the file, where a group has a number too.
    let mut numbers = vec![0u16; sprite.layers.len()];
    for (number, (node, _)) in tree.iter().enumerate() {
        if let Node::Layer(layer) = node {
            numbers[*layer] = number as u16;
        }
    }
    let mut frame_chunks: BTreeMap<u16, Vec<&FrameChunk>> = BTreeMap::new();
    for entry in &sprite.chunks {
        frame_chunks.entry(entry.frame).or_default().push(entry);
    }
    let (pictures, new_colors) = file_pictures(sprite)?;
    let palette = [&sprite.palette[..], &new_colors[..]].concat();
    let mut o = Out {
        data: vec![0; HEADER_SIZE],
        chunks: 0,
    };

    for (number, frame) in sprite.frames.iter().enumerate() {
        let number = number as u16;
        let frame_start = o.data.len();
        o.pad(16);
        o.chunks = 0;

        let here = frame_chunks.get(&number).map_or(&[][..], Vec::as_slice);
        o.raw(here.iter().filter(|entry| entry.first).map(|entry| &entry.chunk))?;
        if number == 0 {
            o.palette(&palette, &sprite.palette_names)?;
            o.user_data(&sprite.user_data)?;
        }
        o.raw(here.iter().filter(|entry| !entry.first).map(|entry| &entry.chunk))?;
        if number == 0 {
            for (place, &(node, level)) in tree.iter().enumerate() {
                let mut line = match node {
                    Node::Layer(i) => {
                        let layer = &sprite.layers[i];
                        // The name in the sprite has the names of the groups in front.
                        let prefix = sprite.group_prefix(layer.group);
                        LayerLine {
                            name: layer.name.strip_prefix(&prefix).unwrap_or(&layer.name),
                            is_group: false,
                            level,
                            flags: layer.flags,
                            blend_mode: layer.blend_mode,
                            opacity: layer.opacity,
                            uuid: layer.uuid,
                            user_data: &layer.user_data,
                            chunks: &layer.chunks,
                        }
                    }
                    Node::Group(i) => {
                        let group = &sprite.groups[i];
                        LayerLine {
                            name: &group.name,
                            is_group: true,
                            level,
                            flags: group.flags,
                            blend_mode: group.blend_mode,
                            opacity: group.opacity,
                            uuid: group.uuid,
                            user_data: &group.user_data,
                            chunks: &group.chunks,
                        }
                    }
                };
                line.uuid = match line.uuid {
                    _ if !sprite.layer_uuids => None,
                    None => Some(new_uuid(sprite, place, line.name)),
                    uuid => uuid,
                };
                o.layer(&line)?;
            }
            o.tags(&sprite.tags)?;
            for slice in &sprite.slices {
                o.slice(slice)?;
            }
        }

        for (index, layer) in sprite.layers.iter().enumerate() {
            let Some(cel) = layer.cels.get(&number) else { continue };
            o.chunk(CHUNK_CEL, |o| {
                o.u16(numbers[index]);
                o.u16(cel.x as u16);
                o.u16(cel.y as u16);
                o.u8(cel.opacity);
                match &cel.content {
                    CelContent::Link(target) => {
                        o.u16(CEL_LINK);
                        o.u16(cel.z_index as u16);
                        o.pad(5);
                        o.u16(*target);
                    }
                    CelContent::Image(image) => {
                        o.u16(CEL_COMPRESSED);
                        o.u16(cel.z_index as u16);
                        o.pad(5);
                        o.u16(image.width() as u16);
                        o.u16(image.height() as u16);
                        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                        encoder.write_all(pictures.get(&(index, number)).map_or(image.data(), Vec::as_slice))?;
                        o.data.extend_from_slice(&encoder.finish()?);
                    }
                }
                Ok(())
            })?;
            // The exact bounds are about a picture of one size. A cel that moved takes them along.
            let size = layer.cel_image(number).map(|(_, image)| (image.width(), image.height()));
            if let Some(precise) = cel.precise.as_ref().filter(|p| size == Some((p.width, p.height))) {
                let moved =
                    |value: i32, from: i16, to: i16| value.saturating_add((i32::from(to) - i32::from(from)).saturating_mul(1 << 16));
                let [x, y, width, height] = precise.bounds;
                o.chunk(CHUNK_CEL_EXTRA, |o| {
                    o.u32(1);
                    for value in [moved(x, precise.x, cel.x), moved(y, precise.y, cel.y), width, height] {
                        o.u32(value as u32);
                    }
                    o.pad(16);
                    Ok(())
                })?;
            }
            o.user_data(&cel.user_data)?;
            o.raw(&cel.chunks)?;
        }

        let chunks = o.chunks;
        let size = (o.data.len() - frame_start) as u32;
        let header = &mut o.data[frame_start..frame_start + 16];
        header[0..4].copy_from_slice(&size.to_le_bytes());
        header[4..6].copy_from_slice(&FRAME_MAGIC.to_le_bytes());
        // A count that does not fit in 16 bits goes into the field that newer programs read.
        let (old_count, new_count) = u16::try_from(chunks).map_or((u16::MAX, chunks), |count| (count, 0));
        header[6..8].copy_from_slice(&old_count.to_le_bytes());
        header[12..16].copy_from_slice(&new_count.to_le_bytes());
        header[8..10].copy_from_slice(&frame.duration_ms.to_le_bytes());
    }

    let size = o.data.len() as u32;
    let mut header = Out {
        data: Vec::with_capacity(HEADER_SIZE),
        chunks: 0,
    };
    header.u32(size);
    header.u16(MAGIC);
    header.u16(sprite.frames.len() as u16);
    header.u16(sprite.width);
    header.u16(sprite.height);
    header.u16(match sprite.color_mode {
        ColorMode::Rgb => 32,
        ColorMode::Greyscale => 16,
        ColorMode::Indexed => 8,
    });
    let group_blend = if sprite.group_blend { FLAG_GROUP_BLEND } else { 0 };
    let layer_uuids = if sprite.layer_uuids { FLAG_LAYER_UUIDS } else { 0 };
    header.u32(FLAG_LAYER_OPACITY | group_blend | layer_uuids);
    header.u16(sprite.frames[0].duration_ms);
    header.u32(0);
    header.u32(0);
    header.u8(sprite.transparent_index);
    header.pad(3);
    header.u16(palette.len() as u16);
    header.data.extend_from_slice(&sprite.ratio_and_grid);
    o.data[..header.data.len()].copy_from_slice(&header.data);
    Ok(AseFile { data: o.data, new_colors })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two cels of 3x2 pixels: 12 pixels in all.
    fn two_cels() -> Vec<u8> {
        let mut sprite = Sprite::new(4, 4).unwrap();
        sprite.frames.push(Frame { duration_ms: 100 });
        let mut layer = Layer::new("a");
        for frame in 0..2 {
            layer.cels.insert(frame, Cel::new(0, 0, Image::new(3, 2).unwrap()));
        }
        sprite.layers.push(layer);
        write_ase(&sprite).unwrap()
    }

    #[test]
    fn the_cels_of_one_file_have_a_limit_together() {
        let bytes = two_cels();
        assert!(read_with_limit(&bytes, 12).is_ok());
        let error = read_with_limit(&bytes, 11).unwrap_err().to_string();
        assert_eq!(
            error,
            "frame 1: the cels of the file have more than 11 pixels together. That is the limit of one file"
        );
    }
}
