//! PNG pictures in and out.
//!
//! A read accepts each PNG that the `png` library reads and gives 8-bit RGBA: a palette, a grey scale and
//! 16-bit samples are converted. A write gives an 8-bit file, RGBA or RGB. The same picture always gives the
//! same bytes.

use std::io::Cursor;

use crate::error::{Error, Result};
use crate::image::Image;

pub fn read_png(bytes: &[u8]) -> Result<Image> {
    read_png_alpha(bytes).map(|(image, _)| image)
}

/// The picture, and whether the file has transparency by LibreSprite's rule. LibreSprite opens a file with no
/// transparency as a background layer.
///
/// The rule: a file with an alpha channel has transparency. A palette file has it when one palette entry is
/// not opaque. An RGB or grey file with a transparent colour has it when one pixel has that colour.
pub fn read_png_alpha(bytes: &[u8]) -> Result<(Image, bool)> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|e| Error::Format(format!("not a PNG file that can be read: {e}")))?;
    // Before the memory of the picture is reserved: a header of a few bytes can claim any size.
    let (width, height) = (reader.info().width, reader.info().height);
    if crate::image::check_size(width, height).is_err() {
        return Err(Error::Format(format!(
            "the PNG file claims a picture of {width}x{height} pixels. The limit is {} pixels on a side and {} pixels in all",
            crate::image::MAX_SIDE,
            crate::image::MAX_PIXELS
        )));
    }
    // The `png` library (0.18.1) panics on a palette that is not whole entries of 3 bytes, when it converts
    // the picture. Found by the fuzz run of 2026-12-12.
    if let Some(palette) = &reader.info().palette
        && (palette.is_empty() || palette.len() % 3 != 0 || palette.len() > 256 * 3)
    {
        return Err(Error::Format(format!(
            "the PNG file is damaged: its palette has {} bytes. A palette has 1 to 256 colours of 3 bytes",
            palette.len()
        )));
    }
    let source = reader.info().color_type;
    let entry_alpha = reader.info().trns.as_ref().is_some_and(|alpha| alpha.iter().any(|&a| a < 255));
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| Error::Invalid("the PNG picture is too large".into()))?;
    let mut buffer = vec![0u8; size];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|e| Error::Format(format!("the PNG file is damaged: {e}")))?;
    buffer.truncate(info.buffer_size());
    if info.bit_depth != png::BitDepth::Eight {
        return Err(Error::Format("the PNG file did not convert to 8 bits".into()));
    }
    let pixels = info.width as usize * info.height as usize;
    let mut data = Vec::with_capacity(pixels * 4);
    match info.color_type {
        png::ColorType::Rgba => data = buffer,
        png::ColorType::Rgb => {
            for p in buffer.as_chunks::<3>().0 {
                data.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for p in buffer.as_chunks::<2>().0 {
                data.extend_from_slice(&[p[0], p[0], p[0], p[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &v in &buffer {
                data.extend_from_slice(&[v, v, v, 255]);
            }
        }
        png::ColorType::Indexed => return Err(Error::Format("the PNG palette did not convert to colours".into())),
    }
    let has_alpha = match source {
        png::ColorType::Rgba | png::ColorType::GrayscaleAlpha => true,
        png::ColorType::Indexed => entry_alpha,
        png::ColorType::Rgb | png::ColorType::Grayscale => data.as_chunks::<4>().0.iter().any(|p| p[3] < 255),
    };
    Ok((Image::from_rgba(info.width, info.height, data)?, has_alpha))
}

pub fn write_png(image: &Image) -> Result<Vec<u8>> {
    encode(image.width(), image.height(), png::ColorType::Rgba, image.data())
}

/// A file with no alpha channel: the alpha of each pixel is dropped. LibreSprite writes this form for a
/// sprite that has a visible background layer.
pub fn write_png_rgb(image: &Image) -> Result<Vec<u8>> {
    let mut rgb = Vec::with_capacity(image.data().len() / 4 * 3);
    for p in image.data().as_chunks::<4>().0 {
        rgb.extend_from_slice(&p[..3]);
    }
    encode(image.width(), image.height(), png::ColorType::Rgb, &rgb)
}

fn encode(width: u32, height: u32, color: png::ColorType, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| Error::Invalid(format!("cannot write the PNG header: {e}")))?;
        writer
            .write_image_data(data)
            .map_err(|e| Error::Invalid(format!("cannot write the PNG data: {e}")))?;
    }
    Ok(out)
}
