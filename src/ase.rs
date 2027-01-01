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
//! What the reader keeps: RGB sprites, layers, cels (raw, compressed and linked), frame durations, tags, the
//! palette of the first frame, and the user data of layers and cels. What it cannot keep goes into
//! `Sprite::warnings`. Indexed and grey-scale sprites give an error.

use std::io::{Read, Write};
use std::sync::Arc;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::error::{Error, Result};
use crate::image::{Image, Rgba};
use crate::sprite::{AniDir, Cel, CelContent, Frame, LAYER_BACKGROUND, Layer, Sprite, Tag, UserData};

const MAGIC: u16 = 0xA5E0;
const FRAME_MAGIC: u16 = 0xF1FA;
const HEADER_SIZE: usize = 128;
const FLAG_LAYER_OPACITY: u32 = 1;

const CHUNK_OLD_PALETTE_8: u16 = 0x0004;
// LibreSprite uses the number 11 for the old 6-bit palette. The format's text says 0x0011.
const CHUNK_OLD_PALETTE_6: u16 = 0x000B;
const CHUNK_OLD_PALETTE_6_TEXT: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_COLOR_PROFILE: u16 = 0x2007;
const CHUNK_MASK: u16 = 0x2016;
const CHUNK_PATH: u16 = 0x2017;
const CHUNK_TAGS: u16 = 0x2018;
const CHUNK_PALETTE: u16 = 0x2019;
const CHUNK_USER_DATA: u16 = 0x2020;

const CEL_RAW: u16 = 0;
const CEL_LINK: u16 = 1;
const CEL_COMPRESSED: u16 = 2;

const MAX_PALETTE: usize = 65536;
/// The most colours that a written file holds: the header has the number in 16 bits.
const MAX_WRITTEN_PALETTE: usize = 65535;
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

    fn rgba(&mut self) -> Result<Rgba> {
        let b = self.bytes(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    fn string(&mut self) -> Result<String> {
        let length = usize::from(self.u16()?);
        Ok(String::from_utf8_lossy(self.bytes(length)?).into_owned())
    }
}

/// The thing that a user data chunk belongs to: the last layer or cel that was read.
enum Owner {
    None,
    Layer(usize),
    Cel(usize, u16),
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
    match depth {
        32 => {}
        8 => {
            return Err(Error::Unsupported(
                "the file is an indexed sprite. This engine reads RGB sprites".into(),
            ));
        }
        16 => {
            return Err(Error::Unsupported(
                "the file is a grey-scale sprite. This engine reads RGB sprites".into(),
            ));
        }
        other => return Err(Error::Format(format!("the .ase file has a colour depth of {other} bits"))),
    }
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

    let mut sprite = Sprite {
        width,
        height,
        frames: vec![Frame { duration_ms: speed }; usize::from(frame_count)],
        layers: Vec::new(),
        tags: Vec::new(),
        palette: vec![[0, 0, 0, 255]; colors],
        transparent_index,
        warnings: Vec::new(),
    };
    // The number of a layer in the file, for each layer chunk: a group has no place in the flat list.
    let mut layer_of_index: Vec<Option<usize>> = Vec::new();
    // The pixels of the cel pictures so far, against max_file_pixels.
    let mut pixels_read: u64 = 0;
    let mut groups: Vec<String> = Vec::new();
    let mut owner = Owner::None;
    let mut new_palette_seen = false;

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
                    groups.truncate(level);
                    match layer_type {
                        0 => {
                            // A layer in a group gets the names of its groups in front, as in LibreSprite.
                            let full = if groups.is_empty() {
                                name
                            } else {
                                format!("{}-{name}", groups.join("-"))
                            };
                            let mut layer = Layer::new(&full);
                            layer.flags = layer_flags;
                            // LibreSprite gives a background layer no blend mode and no opacity.
                            if layer_flags & LAYER_BACKGROUND == 0 {
                                layer.blend_mode = blend_mode;
                                if flags & FLAG_LAYER_OPACITY != 0 {
                                    layer.opacity = opacity;
                                }
                            }
                            layer_of_index.push(Some(sprite.layers.len()));
                            owner = Owner::Layer(sprite.layers.len());
                            sprite.layers.push(layer);
                        }
                        1 => {
                            groups.push(name);
                            layer_of_index.push(None);
                            owner = Owner::None;
                            warn_once(
                                &mut sprite,
                                "The file has layer groups. Each layer of a group is now a top layer with the group's name in front, as LibreSprite reads it. A save loses the groups.",
                            );
                        }
                        other => {
                            return Err(Error::Unsupported(format!(
                                "layer \"{name}\" is of type {other}. This engine reads image layers"
                            )));
                        }
                    }
                }
                CHUNK_CEL => {
                    let index = usize::from(b.u16()?);
                    let x = b.i16()?;
                    let y = b.i16()?;
                    let opacity = b.u8()?;
                    let cel_type = b.u16()?;
                    b.skip(7)?;
                    owner = Owner::None;
                    let Some(&Some(layer_number)) = layer_of_index.get(index) else {
                        sprite.warnings.push(format!(
                            "Frame {frame} has a cel for layer number {index}, which is not an image layer. The cel was not kept."
                        ));
                        c.pos = chunk_end;
                        continue;
                    };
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
                                let expected = w as usize * h as usize * 4;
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
                                Some(CelContent::Image(Arc::new(Image::from_rgba(w, h, pixels)?)))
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
                                content,
                                user_data: UserData::default(),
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
                CHUNK_PALETTE => {
                    let new_size = b.u32()? as usize;
                    let from = b.u32()? as usize;
                    let to = (b.u32()? as usize).min(MAX_PALETTE - 1);
                    b.skip(8)?;
                    let keep = frame == 0;
                    if keep && new_size > 0 && new_size <= MAX_PALETTE {
                        sprite.palette.resize(new_size, [0, 0, 0, 255]);
                    }
                    for i in from..=to {
                        let entry_flags = b.u16()?;
                        let color = b.rgba()?;
                        if entry_flags & 1 != 0 {
                            b.string()?;
                        }
                        if keep && i < sprite.palette.len() {
                            sprite.palette[i] = color;
                        }
                    }
                    if !keep {
                        warn_once(
                            &mut sprite,
                            "The file changes its palette after the first frame. Only the first palette was kept.",
                        );
                    }
                    new_palette_seen = true;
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
                                if frame == 0 && i < sprite.palette.len() {
                                    sprite.palette[i] = color;
                                }
                            }
                        }
                        if frame != 0 {
                            warn_once(
                                &mut sprite,
                                "The file changes its palette after the first frame. Only the first palette was kept.",
                            );
                        }
                    }
                }
                CHUNK_TAGS => {
                    let count = b.u16()?;
                    b.skip(8)?;
                    for _ in 0..count {
                        let from = b.u16()?;
                        let to = b.u16()?;
                        let direction = match b.u8()? {
                            1 => AniDir::Reverse,
                            2 => AniDir::PingPong,
                            _ => AniDir::Forward,
                        };
                        b.skip(8)?;
                        let rgb = b.bytes(3)?;
                        let color = [rgb[0], rgb[1], rgb[2]];
                        b.skip(1)?;
                        let name = b.string()?;
                        sprite.add_tag(Tag {
                            name,
                            from,
                            to,
                            direction,
                            color,
                        });
                    }
                    owner = Owner::None;
                }
                CHUNK_USER_DATA => {
                    let data_flags = b.u32()?;
                    let mut user_data = UserData::default();
                    if data_flags & 1 != 0 {
                        user_data.text = b.string()?;
                    }
                    if data_flags & 2 != 0 {
                        user_data.color = b.rgba()?;
                    }
                    match owner {
                        Owner::Layer(i) => sprite.layers[i].user_data = user_data,
                        Owner::Cel(i, at) => {
                            if let Some(cel) = sprite.layers[i].cels.get_mut(&at) {
                                cel.user_data = user_data;
                            }
                        }
                        Owner::None => warn_once(
                            &mut sprite,
                            "The file has user data that belongs to no layer and no cel. It was not kept.",
                        ),
                    }
                }
                // LibreSprite reads these and keeps nothing of them.
                CHUNK_COLOR_PROFILE | CHUNK_MASK | CHUNK_PATH => {}
                other => {
                    let text =
                        format!("The file has a chunk of type 0x{other:04X}, which this engine does not read. A save does not have it.");
                    warn_once(&mut sprite, &text);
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
    sprite
        .validate()
        .map_err(|e| Error::Format(format!("the .ase file is not consistent: {e}")))?;
    Ok(sprite)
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
            return Ok(());
        }
        self.chunk(CHUNK_USER_DATA, |o| {
            let has_text = !user_data.text.is_empty();
            let has_color = user_data.color[3] != 0;
            o.u32(u32::from(has_text) | (u32::from(has_color) << 1));
            if has_text {
                o.string(&user_data.text, "a user data text")?;
            }
            if has_color {
                o.data.extend_from_slice(&user_data.color);
            }
            Ok(())
        })
    }
}

pub fn write_ase(sprite: &Sprite) -> Result<Vec<u8>> {
    sprite.validate()?;
    if sprite.palette.len() > MAX_WRITTEN_PALETTE {
        return Err(Error::Invalid("an .ase file holds a palette of up to 65535 colours".into()));
    }
    let mut o = Out {
        data: vec![0; HEADER_SIZE],
        chunks: 0,
    };

    for (number, frame) in sprite.frames.iter().enumerate() {
        let number = number as u16;
        let frame_start = o.data.len();
        o.pad(16);
        o.chunks = 0;

        if number == 0 {
            let palette = &sprite.palette;
            // LibreSprite writes the new palette chunk only when the old one cannot hold the palette.
            if palette.len() != 256 || palette.iter().any(|color| color[3] != 255) {
                o.chunk(CHUNK_PALETTE, |o| {
                    o.u32(palette.len() as u32);
                    o.u32(0);
                    o.u32(palette.len() as u32 - 1);
                    o.pad(8);
                    for color in palette {
                        o.u16(0);
                        o.data.extend_from_slice(color);
                    }
                    Ok(())
                })?;
            }
            if palette.len() <= 256 {
                o.chunk(CHUNK_OLD_PALETTE_8, |o| {
                    o.u16(1);
                    o.u8(0);
                    o.u8(if palette.len() == 256 { 0 } else { palette.len() as u8 });
                    for color in palette {
                        o.data.extend_from_slice(&color[..3]);
                    }
                    Ok(())
                })?;
            }
            for layer in &sprite.layers {
                o.chunk(CHUNK_LAYER, |o| {
                    o.u16(layer.flags);
                    o.u16(0); // An image layer.
                    o.u16(0); // Child level: the list is flat.
                    o.u16(0);
                    o.u16(0);
                    o.u16(layer.blend_mode);
                    o.u8(layer.opacity);
                    o.pad(3);
                    o.string(&layer.name, "a layer name")
                })?;
                o.user_data(&layer.user_data)?;
            }
            if !sprite.tags.is_empty() {
                o.chunk(CHUNK_TAGS, |o| {
                    o.u16(sprite.tags.len() as u16);
                    o.pad(8);
                    for tag in &sprite.tags {
                        o.u16(tag.from);
                        o.u16(tag.to);
                        o.u8(match tag.direction {
                            AniDir::Forward => 0,
                            AniDir::Reverse => 1,
                            AniDir::PingPong => 2,
                        });
                        o.pad(8);
                        o.data.extend_from_slice(&tag.color);
                        o.u8(0);
                        o.string(&tag.name, "a tag name")?;
                    }
                    Ok(())
                })?;
            }
        }

        for (index, layer) in sprite.layers.iter().enumerate() {
            let Some(cel) = layer.cels.get(&number) else { continue };
            o.chunk(CHUNK_CEL, |o| {
                o.u16(index as u16);
                o.u16(cel.x as u16);
                o.u16(cel.y as u16);
                o.u8(cel.opacity);
                match &cel.content {
                    CelContent::Link(target) => {
                        o.u16(CEL_LINK);
                        o.pad(7);
                        o.u16(*target);
                    }
                    CelContent::Image(image) => {
                        o.u16(CEL_COMPRESSED);
                        o.pad(7);
                        o.u16(image.width() as u16);
                        o.u16(image.height() as u16);
                        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
                        encoder.write_all(image.data())?;
                        o.data.extend_from_slice(&encoder.finish()?);
                    }
                }
                Ok(())
            })?;
            if matches!(cel.content, CelContent::Image(_)) {
                o.user_data(&cel.user_data)?;
            }
        }

        let Ok(chunks) = u16::try_from(o.chunks) else {
            return Err(Error::Invalid(format!("frame {number} has more than 65535 chunks")));
        };
        let size = (o.data.len() - frame_start) as u32;
        let header = &mut o.data[frame_start..frame_start + 16];
        header[0..4].copy_from_slice(&size.to_le_bytes());
        header[4..6].copy_from_slice(&FRAME_MAGIC.to_le_bytes());
        header[6..8].copy_from_slice(&chunks.to_le_bytes());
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
    header.u16(32);
    header.u32(FLAG_LAYER_OPACITY);
    header.u16(sprite.frames[0].duration_ms);
    header.u32(0);
    header.u32(0);
    header.u8(sprite.transparent_index);
    header.pad(3);
    header.u16(sprite.palette.len() as u16);
    o.data[..header.data.len()].copy_from_slice(&header.data);
    Ok(o.data)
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
