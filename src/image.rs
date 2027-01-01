//! A picture in memory: 8 bits for each of red, green, blue and alpha. Alpha is not premultiplied.

use crate::error::{Error, Result};

pub type Rgba = [u8; 4];

/// The largest width or height. An `.ase` file stores a size in 16 bits.
pub const MAX_SIDE: u32 = 65535;
/// The largest number of pixels in one picture.
pub const MAX_PIXELS: u64 = 1 << 28;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

/// An error when a picture of this size has no pixels or is larger than the limits. A reader calls it before it
/// reserves the memory of a picture.
pub fn check_size(width: u32, height: u32) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(Error::Invalid(format!("a picture of {width}x{height} pixels has no pixels")));
    }
    if width > MAX_SIDE || height > MAX_SIDE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Error::Invalid(format!(
            "a picture of {width}x{height} pixels is too large. The limit is {MAX_SIDE} pixels on a side and {MAX_PIXELS} pixels in all"
        )));
    }
    Ok(())
}

impl Image {
    /// A fully transparent picture.
    pub fn new(width: u32, height: u32) -> Result<Self> {
        check_size(width, height)?;
        Ok(Image {
            width,
            height,
            data: vec![0; width as usize * height as usize * 4],
        })
    }

    /// A picture from RGBA bytes, row by row from the top.
    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Result<Self> {
        check_size(width, height)?;
        let expected = width as usize * height as usize * 4;
        if data.len() != expected {
            return Err(Error::Invalid(format!(
                "a picture of {width}x{height} pixels needs {expected} bytes, and {} were given",
                data.len()
            )));
        }
        Ok(Image { width, height, data })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The RGBA bytes, row by row from the top.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// The pixel at (x, y), or `None` outside the picture.
    pub fn get(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        Some([self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]])
    }

    /// Sets the pixel at (x, y). Returns false outside the picture.
    pub fn put(&mut self, x: u32, y: u32, pixel: Rgba) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.data[i..i + 4].copy_from_slice(&pixel);
        true
    }
}
