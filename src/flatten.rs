// pixel-engine: this file follows LibreSprite's `src/render` and `src/doc` (MIT).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! One picture from the visible layers of a frame.
//!
//! The arithmetic is the integer arithmetic of LibreSprite's normal blend, so that this engine and LibreSprite
//! give the same pixels for the same sprite. The tests compare the two programs.

use crate::error::{Error, Result};
use crate::image::{Image, Rgba};
use crate::sprite::{BLEND_NORMAL, Layer, Node, Sprite};

/// a * b / 255, rounded, for values from 0 to 255.
fn mul_un8(a: u32, b: u32) -> u32 {
    let t = a * b + 0x80;
    ((t >> 8) + t) >> 8
}

/// The source pixel over the backdrop pixel, with an opacity from 0 to 255.
pub fn blend_normal(backdrop: Rgba, src: Rgba, opacity: u8) -> Rgba {
    if backdrop[3] == 0 {
        // The colour of the source stays, also when its alpha becomes 0.
        return [src[0], src[1], src[2], mul_un8(u32::from(src[3]), u32::from(opacity)) as u8];
    }
    if src[3] == 0 {
        return backdrop;
    }
    let ba = i32::from(backdrop[3]);
    let sa = mul_un8(u32::from(src[3]), u32::from(opacity)) as i32;
    let ra = ba + sa - mul_un8(ba as u32, sa as u32) as i32;
    // The division rounds toward zero, for a negative difference too.
    let channel = |b: u8, s: u8| (i32::from(b) + (i32::from(s) - i32::from(b)) * sa / ra) as u8;
    [
        channel(backdrop[0], src[0]),
        channel(backdrop[1], src[1]),
        channel(backdrop[2], src[2]),
        ra as u8,
    ]
}

/// The layers of one frame, the lowest first. A cel with a z-index shows above or below its own layer: the order
/// is that of NOTE.5 in Aseprite's text about the format, where a group counts as a layer.
fn drawing_order(sprite: &Sprite, frame: u16) -> Result<Vec<&Layer>> {
    let z_index = |layer: &Layer| layer.cels.get(&frame).map_or(0, |cel| i64::from(cel.z_index));
    if sprite.layers.iter().all(|layer| z_index(layer) == 0) {
        return Ok(sprite.layers.iter().collect());
    }
    let mut order = Vec::with_capacity(sprite.layers.len());
    for (number, (node, _)) in sprite.tree()?.into_iter().enumerate() {
        if let Node::Layer(layer) = node {
            let layer = &sprite.layers[layer];
            let z_index = z_index(layer);
            order.push((number as i64 + z_index, z_index, layer));
        }
    }
    order.sort_by_key(|&(place, z_index, _)| (place, z_index));
    Ok(order.into_iter().map(|(_, _, layer)| layer).collect())
}

/// The visible layers of one frame as one picture of the sprite's size, on a transparent ground.
pub fn flatten(sprite: &Sprite, frame: u16) -> Result<Image> {
    if usize::from(frame) >= sprite.frames.len() {
        return Err(Error::Invalid(format!(
            "frame {frame} does not exist: the sprite has frames 0 to {}",
            sprite.frames.len().saturating_sub(1)
        )));
    }
    let mut out = Image::new(u32::from(sprite.width), u32::from(sprite.height))?;
    let (width, height) = (i64::from(sprite.width), i64::from(sprite.height));
    for layer in drawing_order(sprite, frame)? {
        if !sprite.layer_shows(layer) {
            continue;
        }
        let Some((cel, image)) = layer.cel_image(frame) else { continue };
        if layer.blend_mode != BLEND_NORMAL {
            return Err(Error::Unsupported(format!(
                "layer \"{}\" has blend mode {}: this engine flattens the normal blend mode only",
                layer.name, layer.blend_mode
            )));
        }
        let opacity = mul_un8(u32::from(cel.opacity), u32::from(layer.opacity)) as u8;
        // LibreSprite copies a background layer: a pixel that is not opaque keeps its colour. Only
        // `putPixel` can put such a pixel on a background layer.
        let copy = layer.is_background();
        let source = image.data();
        let image_width = image.width() as usize;
        for row in 0..image.height() {
            let y = i64::from(cel.y) + i64::from(row);
            if y < 0 || y >= height {
                continue;
            }
            for column in 0..image.width() {
                let x = i64::from(cel.x) + i64::from(column);
                if x < 0 || x >= width {
                    continue;
                }
                let i = (row as usize * image_width + column as usize) * 4;
                let src = [source[i], source[i + 1], source[i + 2], source[i + 3]];
                if copy {
                    out.put(x as u32, y as u32, src);
                    continue;
                }
                // LibreSprite leaves out a pixel with the value 0. A fully transparent pixel with a colour
                // is not left out: `blend_normal` gives its colour to a fully transparent backdrop.
                if src == [0; 4] {
                    continue;
                }
                let backdrop = out.get(x as u32, y as u32).unwrap_or([0; 4]);
                out.put(x as u32, y as u32, blend_normal(backdrop, src, opacity));
            }
        }
    }
    Ok(out)
}

/// One frame as a picture file shows it, and whether that picture has no transparency.
///
/// LibreSprite writes a picture with no alpha channel when the sprite has a visible background layer: the
/// colours are those of [`flatten`], and each pixel is opaque.
pub fn flatten_file(sprite: &Sprite, frame: u16) -> Result<(Image, bool)> {
    let mut image = flatten(sprite, frame)?;
    let opaque = sprite.layers.iter().any(|layer| layer.is_background() && sprite.layer_shows(layer));
    if opaque {
        for pixel in image.data_mut().as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
    }
    Ok((image, opaque))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mul_un8_is_a_rounded_product() {
        for a in 0..=255u32 {
            assert_eq!(mul_un8(a, 255), a);
            assert_eq!(mul_un8(a, 0), 0);
            for b in 0..=255u32 {
                let exact = (a * b * 2 + 255) / 510;
                assert_eq!(mul_un8(a, b), exact, "{a} * {b}");
            }
        }
    }

    #[test]
    fn an_opaque_source_replaces_the_backdrop() {
        assert_eq!(blend_normal([10, 20, 30, 255], [200, 100, 50, 255], 255), [200, 100, 50, 255]);
        assert_eq!(blend_normal([10, 20, 30, 0], [200, 100, 50, 255], 255), [200, 100, 50, 255]);
    }

    #[test]
    fn a_transparent_source_keeps_the_backdrop() {
        assert_eq!(blend_normal([10, 20, 30, 77], [200, 100, 50, 0], 255), [10, 20, 30, 77]);
        assert_eq!(blend_normal([10, 20, 30, 255], [200, 100, 50, 255], 0), [10, 20, 30, 255]);
    }

    #[test]
    fn a_source_on_nothing_keeps_its_colour_and_scales_its_alpha() {
        assert_eq!(blend_normal([0, 0, 0, 0], [200, 100, 50, 255], 128), [200, 100, 50, 128]);
        assert_eq!(blend_normal([9, 9, 9, 0], [200, 100, 50, 0], 255), [200, 100, 50, 0]);
    }
}
