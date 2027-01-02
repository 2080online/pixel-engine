// pixel-engine: this file follows LibreSprite's `src/doc/blend_funcs.cpp` (MIT).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2027-01. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! The blend modes of a layer.
//!
//! Each mode makes a new colour from the backdrop and the source, and the normal blend then puts that colour over
//! the backdrop. The arithmetic is LibreSprite's, so that both programs give the same pixels.

use crate::image::Rgba;

/// A blend mode of the `.ase` format. The number in the file is the place in this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    Addition,
    Subtract,
    Divide,
}

impl BlendMode {
    const ALL: [BlendMode; 19] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
        BlendMode::Addition,
        BlendMode::Subtract,
        BlendMode::Divide,
    ];

    /// The mode of a number in a file, or nothing for a number that the format does not have.
    pub fn from_number(number: u16) -> Option<BlendMode> {
        BlendMode::ALL.get(usize::from(number)).copied()
    }
}

/// a * b / 255, rounded, for values from 0 to 255.
pub fn mul_un8(a: u32, b: u32) -> u32 {
    let t = a * b + 0x80;
    ((t >> 8) + t) >> 8
}

/// a / b as a part of 255, rounded, for a < b.
fn div_un8(a: u32, b: u32) -> u32 {
    (a * 255 + b / 2) / b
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

/// The source pixel over the backdrop pixel in a blend mode, with an opacity from 0 to 255.
///
/// The mode counts as much as the backdrop is opaque, as in the W3C's "Compositing and Blending Level 1": where
/// there is nothing below, the source keeps its colour. LibreSprite mixes with the black of an empty pixel there.
pub fn blend(mode: BlendMode, backdrop: Rgba, src: Rgba, opacity: u8) -> Rgba {
    if mode == BlendMode::Normal || backdrop[3] == 0 || src[3] == 0 {
        return blend_normal(backdrop, src, opacity);
    }
    let (below, above) = ([backdrop[0], backdrop[1], backdrop[2]], [src[0], src[1], src[2]]);
    let mixed = mixed(mode, below, above);
    let part = u32::from(backdrop[3]);
    let [r, g, b] = std::array::from_fn(|i| ((u32::from(mixed[i]) * part + u32::from(above[i]) * (255 - part) + 127) / 255) as u8);
    blend_normal(backdrop, [r, g, b, src[3]], opacity)
}

fn mixed(mode: BlendMode, backdrop: [u8; 3], src: [u8; 3]) -> [u8; 3] {
    let channels = |f: fn(u32, u32) -> u32| std::array::from_fn(|i| f(u32::from(backdrop[i]), u32::from(src[i])) as u8);
    match mode {
        BlendMode::Normal => src,
        BlendMode::Multiply => channels(mul_un8),
        BlendMode::Screen => channels(screen),
        BlendMode::Overlay => channels(|b, s| hard_light(s, b)),
        BlendMode::Darken => channels(u32::min),
        BlendMode::Lighten => channels(u32::max),
        BlendMode::ColorDodge => channels(|b, s| match (b, 255 - s) {
            (0, _) => 0,
            (b, s) if b >= s => 255,
            (b, s) => div_un8(b, s),
        }),
        BlendMode::ColorBurn => channels(|b, s| match (255 - b, s) {
            (0, _) => 255,
            (b, s) if b >= s => 0,
            (b, s) => 255 - div_un8(b, s),
        }),
        BlendMode::HardLight => channels(hard_light),
        BlendMode::SoftLight => channels(soft_light),
        BlendMode::Difference => channels(u32::abs_diff),
        BlendMode::Exclusion => channels(|b, s| b + s - 2 * mul_un8(b, s)),
        BlendMode::Hue => {
            let (b, s) = (parts(backdrop), parts(src));
            bytes(set_lum(set_sat(s, sat(b)), lum(b)))
        }
        BlendMode::Saturation => {
            let (b, s) = (parts(backdrop), parts(src));
            bytes(set_lum(set_sat(b, sat(s)), lum(b)))
        }
        BlendMode::Color => bytes(set_lum(parts(src), lum(parts(backdrop)))),
        BlendMode::Luminosity => bytes(set_lum(parts(backdrop), lum(parts(src)))),
        BlendMode::Addition => channels(|b, s| (b + s).min(255)),
        BlendMode::Subtract => channels(u32::saturating_sub),
        BlendMode::Divide => channels(|b, s| match (b, s) {
            (0, _) => 0,
            (b, s) if b >= s => 255,
            (b, s) => div_un8(b, s),
        }),
    }
}

fn screen(b: u32, s: u32) -> u32 {
    b + s - mul_un8(b, s)
}

fn hard_light(b: u32, s: u32) -> u32 {
    if s < 128 { mul_un8(b, s * 2) } else { screen(b, s * 2 - 255) }
}

fn soft_light(b: u32, s: u32) -> u32 {
    let (b, s) = (f64::from(b) / 255.0, f64::from(s) / 255.0);
    (((1.0 - 2.0 * s) * b * b + 2.0 * s * b) * 255.0 + 0.5) as u32
}

// The four modes that take a colour apart into hue, saturation and luminosity. Values from 0 to 1.

fn parts(color: [u8; 3]) -> [f64; 3] {
    color.map(|v| f64::from(v) / 255.0)
}

fn bytes(color: [f64; 3]) -> [u8; 3] {
    color.map(|v| (v * 255.0) as u8)
}

fn lum([r, g, b]: [f64; 3]) -> f64 {
    0.3 * r + 0.59 * g + 0.11 * b
}

fn least([r, g, b]: [f64; 3]) -> f64 {
    r.min(g.min(b))
}

fn most([r, g, b]: [f64; 3]) -> f64 {
    r.max(g.max(b))
}

fn sat(color: [f64; 3]) -> f64 {
    most(color) - least(color)
}

/// The colour with another luminosity. A part that leaves the range from 0 to 1 pulls the colour towards its grey.
fn set_lum(color: [f64; 3], l: f64) -> [f64; 3] {
    let d = l - lum(color);
    let mut color = color.map(|v| v + d);
    let l = lum(color);
    let (n, x) = (least(color), most(color));
    if n < 0.0 {
        color = color.map(|v| l + (((v - l) * l) / (l - n)));
    }
    if x > 1.0 {
        color = color.map(|v| l + (((v - l) * (1.0 - l)) / (x - l)));
    }
    color
}

/// The colour with another saturation: the least part becomes 0 and the greatest part becomes `s`.
///
/// LibreSprite leaves one part as it was when the two least parts are equal, which makes a grey red. Aseprite
/// corrected that in 1.3.13 and 1.3.15.1.
fn set_sat(color: [f64; 3], s: f64) -> [f64; 3] {
    let (n, x) = (least(color), most(color));
    if x <= n {
        return [0.0; 3];
    }
    let mut out = color.map(|v| (v - n) * s / (x - n));
    // `s` itself for the greatest part, because the division can give a number beside it. Of two equal parts
    // only the last gets it, as in LibreSprite.
    if let Some(i) = color.iter().rposition(|&v| v == x) {
        out[i] = s;
    }
    out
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

    /// The colours come from the formulas of the W3C's text, worked out by hand. Soft light is the older formula
    /// (1 - 2s)b² + 2sb, and the last three modes are not in that text.
    #[test]
    fn each_mode_gives_its_colour() {
        let below = [200, 100, 50, 255];
        let above = [100, 200, 30, 255];
        for (number, want) in [
            (0, [100, 200, 30]),
            (1, [78, 78, 6]),
            (2, [222, 222, 74]),
            (3, [188, 157, 12]),
            (4, [100, 100, 30]),
            (5, [200, 200, 50]),
            (6, [255, 255, 57]),
            (7, [115, 57, 0]),
            (8, [157, 188, 12]),
            (9, [191, 135, 19]),
            (10, [100, 100, 20]),
            (11, [144, 144, 68]),
            (16, [255, 255, 80]),
            (17, [100, 0, 20]),
            (18, [255, 128, 255]),
        ] {
            let mode = BlendMode::from_number(number).unwrap();
            let [r, g, b, a] = blend(mode, below, above, 255);
            assert_eq!(([r, g, b], a), (want, 255), "{mode:?}");
        }
        assert_eq!(BlendMode::from_number(19), None);
    }

    #[test]
    fn hue_saturation_color_and_luminosity_keep_the_parts_that_they_name() {
        let (below, above) = ([200u8, 100, 50, 255], [60u8, 90, 220, 255]);
        let close = |a: f64, b: f64| (a - b).abs() < 0.01;
        for mode in [BlendMode::Hue, BlendMode::Saturation, BlendMode::Color, BlendMode::Luminosity] {
            let [r, g, b, _] = blend(mode, below, above, 255);
            let (got, below, above) = (parts([r, g, b]), parts([200, 100, 50]), parts([60, 90, 220]));
            let light = if mode == BlendMode::Luminosity { above } else { below };
            assert!(close(lum(got), lum(light)), "{mode:?}: {got:?}");
            let blue = mode == BlendMode::Hue || mode == BlendMode::Color;
            assert_eq!(b > r, blue, "{mode:?}: {got:?}");
        }
    }

    #[test]
    fn a_grey_stays_grey_when_it_gets_a_saturation() {
        let red = [255, 0, 0, 255];
        assert_eq!(blend(BlendMode::Saturation, [127, 127, 127, 255], red, 255), [127, 127, 127, 255]);
        // Two equal least parts stay equal.
        let [r, g, b, _] = blend(BlendMode::Hue, [200, 100, 50, 255], [40, 40, 220, 255], 255);
        assert!(r == g && b > r, "{r} {g} {b}");
    }

    #[test]
    fn a_mode_counts_as_much_as_the_backdrop_is_opaque() {
        let white = |alpha| [255, 255, 255, alpha];
        let ink = [40, 80, 120, 255];
        for number in 0..19 {
            let mode = BlendMode::from_number(number).unwrap();
            assert_eq!(blend(mode, [0; 4], ink, 255), ink, "{mode:?}");
            assert_eq!(blend(mode, white(128), [9, 9, 9, 0], 255), white(128), "{mode:?}");
            assert_eq!(blend(mode, white(255), ink, 0), white(255), "{mode:?}");
        }
        // Screen on white is white. At half the alpha below, the ink goes half of the way to it.
        assert_eq!(blend(BlendMode::Screen, white(255), ink, 255), white(255));
        assert_eq!(blend(BlendMode::Screen, white(128), ink, 255), [148, 168, 188, 255]);
    }
}
