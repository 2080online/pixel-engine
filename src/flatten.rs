// pixel-engine: this file follows LibreSprite's `src/render` and `src/doc` (MIT).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! One picture from the visible layers of a frame.
//!
//! This engine and LibreSprite give the same pixels for the same sprite (see [`crate::blend`] for two exceptions).
//! The tests compare the two programs.

use crate::blend::{BlendMode, blend, mul_un8};
use crate::error::{Error, Result};
use crate::image::Image;
use crate::sprite::{ColorMode, Layer, Node, Sprite};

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
        let mode = match BlendMode::from_number(layer.blend_mode) {
            // A grey has no hue and no saturation: LibreSprite uses the normal mode in a grey-scale sprite.
            Some(BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity)
                if sprite.color_mode == ColorMode::Greyscale =>
            {
                BlendMode::Normal
            }
            // The reader has a warning about a number that the format does not have.
            mode => mode.unwrap_or(BlendMode::Normal),
        };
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
                out.put(x as u32, y as u32, blend(mode, backdrop, src, opacity));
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
