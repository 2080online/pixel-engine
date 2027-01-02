//! What an agent gets to look at: a sprite as a larger picture, and the pixels of a sprite as text.
//!
//! The picture follows the rules of today's `view_sprite` tool: no smoothing, and a grey checker pattern under
//! transparent pixels.

use crate::error::{Error, Result};
use crate::flatten::flatten;
use crate::image::Image;
use crate::sprite::Sprite;

/// The larger side of a picture, when the caller gives no scale.
pub const TARGET_SIDE: u32 = 512;
/// No picture is larger than this on a side.
pub const MAX_SIDE: u32 = 2048;
pub const MAX_SCALE: u32 = 64;
/// A text grid has this number of pixels at most.
pub const MAX_GRID_PIXELS: i64 = 16_384;
/// A text grid has this number of pixels in a row at most.
pub const MAX_GRID_WIDTH: i64 = 256;

const CHECKER: [u32; 2] = [192, 128];
const GAP: [u8; 4] = [40, 40, 40, 255];
const SYMBOLS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The scale that makes the larger side about [`TARGET_SIDE`] pixels, from 1 to 32.
pub fn auto_scale(width: u32, height: u32) -> u32 {
    let long = width.max(height).max(1);
    let mut scale = (TARGET_SIDE / long).clamp(1, 32);
    while scale > 1 && long * scale > MAX_SIDE {
        scale -= 1;
    }
    scale
}

/// Pictures of the same size, side by side, each pixel as a square of `scale` pixels.
///
/// A transparent pixel shows the checker pattern: one square for each sprite pixel when the scale is 4 or more,
/// else one square for 8 sprite pixels. One dark column of sprite-pixel width separates two pictures.
pub fn enlarge(frames: &[&Image], scale: u32) -> Result<Image> {
    let Some(first) = frames.first() else {
        return Err(Error::Invalid("there is no picture to show".into()));
    };
    let (width, height) = (first.width(), first.height());
    if frames.iter().any(|frame| frame.width() != width || frame.height() != height) {
        return Err(Error::Invalid("the pictures of one view must have one size".into()));
    }
    let count = frames.len() as u32;
    let total = u64::from(width) * u64::from(count) + u64::from(count - 1);
    if scale == 0 || total * u64::from(scale) > u64::from(MAX_SIDE) || height * scale > MAX_SIDE {
        return Err(Error::Invalid(format!(
            "a view of {total}x{height} sprite pixels at scale {scale} is larger than {MAX_SIDE} pixels on a side"
        )));
    }
    let total = total as u32;
    let mut out = Image::new(total * scale, height * scale)?;
    let shift = if scale >= 4 { 0 } else { 3 };
    let out_width = (total * scale) as usize;
    let data = out.data_mut();
    for (index, frame) in frames.iter().enumerate() {
        let left = index as u32 * (width + 1);
        let source = frame.data();
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                let alpha = u32::from(source[i + 3]);
                let back = CHECKER[(((x >> shift) + (y >> shift)) & 1) as usize] * (255 - alpha);
                let mix = |c: u8| ((u32::from(c) * alpha + back) / 255) as u8;
                let pixel = [mix(source[i]), mix(source[i + 1]), mix(source[i + 2]), 255];
                fill(data, out_width, (left + x) * scale, y * scale, scale, pixel);
            }
        }
        if index > 0 {
            for y in 0..height {
                fill(data, out_width, (left - 1) * scale, y * scale, scale, GAP);
            }
        }
    }
    Ok(out)
}

fn fill(data: &mut [u8], width: usize, left: u32, top: u32, size: u32, pixel: [u8; 4]) {
    for dy in 0..size {
        let start = ((top + dy) as usize * width + left as usize) * 4;
        for target in data[start..start + size as usize * 4].as_chunks_mut::<4>().0 {
            *target = pixel;
        }
    }
}

/// The part of a sprite that [`grid_text`] shows.
#[derive(Clone, Debug, Default)]
pub struct GridArea {
    pub x: i64,
    pub y: i64,
    /// `None`: to the right edge of the sprite.
    pub width: Option<i64>,
    /// `None`: to the bottom edge of the sprite.
    pub height: Option<i64>,
    /// `None`: all visible layers. `Some`: this layer only, also when it is hidden.
    pub layer: Option<usize>,
    pub frame: u16,
}

/// The width and height of an area. Errors: the area is not inside the `owner` of size `full`, or it is too large for
/// one text grid.
fn grid_size(
    x: i64,
    y: i64,
    width: Option<i64>,
    height: Option<i64>,
    full: (i64, i64),
    owner: &str,
) -> std::result::Result<(i64, i64), String> {
    let (full_width, full_height) = full;
    let width = width.unwrap_or(full_width - x);
    let height = height.unwrap_or(full_height - y);
    let inside = x >= 0 && y >= 0 && width > 0 && height > 0 && x + width <= full_width && y + height <= full_height;
    if !inside {
        return Err(format!(
            "grid: the area x {x}, y {y}, width {width}, height {height} is not inside the {owner} of {full_width}x{full_height} pixels"
        ));
    }
    if width > MAX_GRID_WIDTH || width * height > MAX_GRID_PIXELS {
        return Err(format!(
            "grid: {width}x{height} pixels is too large for one text grid. The limits are {MAX_GRID_WIDTH} pixels in a row and {MAX_GRID_PIXELS} pixels in all. Give x, y, width and height for a part of the {owner}."
        ));
    }
    Ok((width, height))
}

/// The pixels of a sprite as text: one character for each pixel, then a legend with the colour of each character.
pub fn grid_text(sprite: &Sprite, area: &GridArea) -> std::result::Result<String, String> {
    let full = (i64::from(sprite.width), i64::from(sprite.height));
    let (width, height) = grid_size(area.x, area.y, area.width, area.height, full, "sprite")?;
    if usize::from(area.frame) >= sprite.frames.len() {
        return Err(format!(
            "grid: frame {} does not exist. The sprite has frames 0 to {}.",
            area.frame,
            sprite.frames.len() - 1
        ));
    }
    let (picture, what) = match area.layer {
        None => (
            flatten(sprite, area.frame).map_err(|e| format!("grid: {e}"))?,
            "all visible layers".to_string(),
        ),
        Some(index) => {
            let Some(layer) = sprite.layers.get(index) else {
                return Err(format!(
                    "grid: layer {index} does not exist. The sprite has layers 0 to {}.",
                    sprite.layers.len().saturating_sub(1)
                ));
            };
            let mut one = sprite.clone();
            one.layers = vec![layer.clone()];
            one.layers[0].group = None;
            one.groups.clear();
            one.layers[0].set_visible(true);
            one.layers[0].opacity = 255;
            for cel in one.layers[0].cels.values_mut() {
                cel.opacity = 255;
            }
            let picture = flatten(&one, area.frame).map_err(|e| format!("grid: {e}"))?;
            (picture, format!("layer {index} \"{}\"", layer.name))
        }
    };
    let what = format!("frame {}, {what}", area.frame);
    Ok(render(&picture, area.x, area.y, width, height, &what))
}

/// The pixels of one picture as text, for `image.grid()`. Positions are in the picture. `what` names the picture
/// in the first line.
pub fn image_grid_text(
    picture: &Image,
    x: i64,
    y: i64,
    width: Option<i64>,
    height: Option<i64>,
    what: &str,
) -> std::result::Result<String, String> {
    let full = (i64::from(picture.width()), i64::from(picture.height()));
    let (width, height) = grid_size(x, y, width, height, full, "image")?;
    Ok(render(picture, x, y, width, height, what))
}

/// The text of a grid: an area of a picture that [`grid_size`] checked.
fn render(picture: &Image, x0: i64, y0: i64, width: i64, height: i64, what: &str) -> String {
    let mut colors: Vec<[u8; 4]> = Vec::new();
    let mut more = std::collections::BTreeSet::new();
    let mut rows = Vec::with_capacity(height as usize);
    for y in y0..y0 + height {
        let mut row = String::with_capacity(width as usize);
        for x in x0..x0 + width {
            let pixel = picture.get(x as u32, y as u32).unwrap_or_default();
            if pixel[3] == 0 {
                row.push('.');
                continue;
            }
            let index = match colors.iter().position(|&known| known == pixel) {
                Some(index) => Some(index),
                None if colors.len() < SYMBOLS.len() => {
                    colors.push(pixel);
                    Some(colors.len() - 1)
                }
                None => None,
            };
            match index {
                Some(index) => row.push(SYMBOLS[index] as char),
                None => {
                    more.insert(pixel);
                    row.push('?');
                }
            }
        }
        rows.push(row);
    }

    let label = (y0 + height - 1).to_string().len();
    let pad = " ".repeat(label + 1);
    let mut out = format!("Grid of {width}x{height} pixels from ({x0}, {y0}), {what}. One character is one pixel.\n");
    if x0 + width > 10 {
        let tens: String = (x0..x0 + width)
            .map(|x| {
                if x % 10 == 0 {
                    char::from(b'0' + ((x / 10) % 10) as u8)
                } else {
                    ' '
                }
            })
            .collect();
        out.push_str(&format!("{pad}{}\n", tens.trim_end()));
    }
    let ones: String = (x0..x0 + width).map(|x| char::from(b'0' + (x % 10) as u8)).collect();
    out.push_str(&format!("{pad}{ones}\n"));
    for (offset, row) in rows.iter().enumerate() {
        out.push_str(&format!("{:>label$} {row}\n", y0 + offset as i64));
    }
    out.push_str("Legend:\n  . transparent\n");
    for (index, color) in colors.iter().enumerate() {
        let [r, g, b, a] = *color;
        let alpha = if a == 255 { String::new() } else { format!(" alpha {a}") };
        out.push_str(&format!("  {} #{r:02x}{g:02x}{b:02x}{alpha}\n", SYMBOLS[index] as char));
    }
    if !more.is_empty() {
        out.push_str(&format!(
            "  ? {} more colours: the grid has {} characters for colours\n",
            more.len(),
            SYMBOLS.len()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sprite::{Cel, Layer};

    #[test]
    fn the_scale_follows_the_larger_side() {
        assert_eq!(auto_scale(16, 16), 32);
        assert_eq!(auto_scale(32, 8), 16);
        assert_eq!(auto_scale(100, 100), 5);
        assert_eq!(auto_scale(1024, 16), 1);
        assert_eq!(auto_scale(1, 1), 32);
    }

    #[test]
    fn a_transparent_pixel_shows_the_checker_and_a_visible_pixel_its_colour() {
        let mut image = Image::new(2, 1).unwrap();
        image.put(1, 0, [10, 20, 30, 255]);
        let big = enlarge(&[&image], 4).unwrap();
        assert_eq!((big.width(), big.height()), (8, 4));
        assert_eq!(big.get(0, 0), Some([192, 192, 192, 255]));
        assert_eq!(big.get(7, 3), Some([10, 20, 30, 255]));
        // Half transparent: the colour and the checker mix, with the arithmetic of today's tool.
        image.put(0, 0, [255, 0, 0, 128]);
        let big = enlarge(&[&image], 4).unwrap();
        assert_eq!(big.get(0, 0), Some([223, 95, 95, 255]));
    }

    #[test]
    fn two_frames_stand_side_by_side_with_one_dark_column() {
        let a = Image::new(2, 2).unwrap();
        let b = Image::new(2, 2).unwrap();
        let strip = enlarge(&[&a, &b], 4).unwrap();
        assert_eq!((strip.width(), strip.height()), (20, 8));
        assert_eq!(strip.get(8, 0), Some(GAP));
        assert_eq!(strip.get(12, 0), Some([192, 192, 192, 255]));
    }

    fn sample() -> Sprite {
        let mut sprite = Sprite::new(4, 2).unwrap();
        let mut image = Image::new(4, 2).unwrap();
        image.put(1, 0, [255, 0, 0, 255]);
        image.put(2, 0, [255, 0, 0, 255]);
        image.put(3, 1, [0, 255, 0, 128]);
        let mut layer = Layer::new("base");
        layer.cels.insert(0, Cel::new(0, 0, image));
        sprite.layers.push(layer);
        sprite
    }

    #[test]
    fn the_grid_has_one_character_for_each_pixel_and_a_legend() {
        let text = grid_text(&sample(), &GridArea::default()).unwrap();
        let expected = "Grid of 4x2 pixels from (0, 0), frame 0, all visible layers. One character is one pixel.\n  0123\n0 .00.\n1 ...1\nLegend:\n  . transparent\n  0 #ff0000\n  1 #00ff00 alpha 128\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn the_grid_of_one_image_has_positions_in_the_image() {
        let sprite = sample();
        let crate::sprite::CelContent::Image(image) = &sprite.layers[0].cels[&0].content else {
            panic!("the sample has an image")
        };
        let text = image_grid_text(image, 2, 1, Some(2), None, "the image").unwrap();
        let expected = "Grid of 2x1 pixels from (2, 1), the image. One character is one pixel.\n  23\n1 .0\nLegend:\n  . transparent\n  0 #00ff00 alpha 128\n";
        assert_eq!(text, expected);
        let error = image_grid_text(image, 0, 0, Some(5), None, "the image").unwrap_err();
        assert!(error.contains("not inside the image of 4x2 pixels"), "{error}");
    }

    #[test]
    fn the_grid_refuses_an_area_outside_the_sprite_and_names_the_limit() {
        let area = GridArea {
            x: 2,
            width: Some(3),
            ..GridArea::default()
        };
        assert!(grid_text(&sample(), &area).unwrap_err().contains("not inside the sprite of 4x2"));
        let big = Sprite::new(300, 300).unwrap();
        assert!(grid_text(&big, &GridArea::default()).unwrap_err().contains("256 pixels in a row"));
    }
}
