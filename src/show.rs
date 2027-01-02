//! What the command line and the MCP server give back: the pictures of the sprites that a run saved, the view
//! of one sprite file, and the documentation texts.

use std::path::Path;

use crate::flatten::flatten_file;
use crate::image::Image;
use crate::paths::shown;
use crate::png_io::write_png;
use crate::script::session::{MAX_VIEW_FRAMES, Saved, read_sprite_file};
use crate::sprite::ColorMode;
use crate::view::{MAX_SCALE, MAX_SIDE, auto_scale, enlarge};

/// One run shows this number of saved sprites at most: the last ones.
pub const MAX_PICTURES: usize = 4;

/// A saved sprite for the result of a run: one line of text, and the larger picture when there is one.
pub struct Shown {
    pub caption: String,
    pub png: Option<Vec<u8>>,
    /// A second line and picture: the area that changed, as it was before the run and as it is now.
    pub change: Option<(String, Vec<u8>)>,
}

/// The colour of a changed pixel in the third part of the change picture.
const MARK: [u8; 4] = [255, 0, 255, 255];
/// The change picture shows this number of sprite pixels around the changed area.
const MARGIN: u32 = 2;

/// The pixels that differ between two pictures of one size: their number, and the smallest rectangle
/// (left, top, right, bottom) that has all of them. Two fully transparent pixels are the same pixel.
fn difference(before: &Image, after: &Image) -> (usize, Option<(u32, u32, u32, u32)>) {
    let (mut count, mut area): (usize, Option<(u32, u32, u32, u32)>) = (0, None);
    let pairs = before.data().as_chunks::<4>().0.iter().zip(after.data().as_chunks::<4>().0);
    for (index, (a, b)) in pairs.enumerate() {
        if a != b && !(a[3] == 0 && b[3] == 0) {
            let (x, y) = (index as u32 % after.width(), index as u32 / after.width());
            count += 1;
            area = Some(match area {
                None => (x, y, x, y),
                Some((l, t, r, bottom)) => (l.min(x), t.min(y), r.max(x), bottom.max(y)),
            });
        }
    }
    (count, area)
}

/// What a save changed in a file that was there before the run: a sentence for the caption, and a picture of
/// the changed area in three parts (before, after, the changed pixels in magenta on a dimmed copy).
fn change(before: &Image, after: &Image, picture: bool) -> (String, Option<(String, Vec<u8>)>) {
    if (before.width(), before.height()) != (after.width(), after.height()) {
        return (
            format!(" Before the run the file was {}x{} pixels.", before.width(), before.height()),
            None,
        );
    }
    let (count, Some((left, top, right, bottom))) = difference(before, after) else {
        return (" No pixel differs from the file before the run.".into(), None);
    };
    let total = u64::from(after.width()) * u64::from(after.height());
    let text = format!(
        " {} of {total} {} from the file before the run, from ({left}, {top}) to ({right}, {bottom}).",
        plural(count, "pixel"),
        if count == 1 { "differs" } else { "differ" }
    );
    if !picture {
        return (text, None);
    }
    let (x0, y0) = (left.saturating_sub(MARGIN), top.saturating_sub(MARGIN));
    let (x1, y1) = ((right + MARGIN).min(after.width() - 1), (bottom + MARGIN).min(after.height() - 1));
    let (width, height) = (x1 - x0 + 1, y1 - y0 + 1);
    let made = (|| -> crate::error::Result<(Vec<u8>, u32)> {
        let (mut old, mut new, mut marks) = (Image::new(width, height)?, Image::new(width, height)?, Image::new(width, height)?);
        for y in 0..height {
            for x in 0..width {
                let a = before.get(x0 + x, y0 + y).unwrap_or([0; 4]);
                let b = after.get(x0 + x, y0 + y).unwrap_or([0; 4]);
                old.put(x, y, a);
                new.put(x, y, b);
                let same = a == b || (a[3] == 0 && b[3] == 0);
                // An unchanged pixel is a dim grey copy, so that the place of each mark is clear.
                let grey = ((u32::from(b[0]) + u32::from(b[1]) + u32::from(b[2])) / 3 / 4 + 40) as u8;
                marks.put(
                    x,
                    y,
                    if !same {
                        MARK
                    } else if b[3] == 0 {
                        [24, 24, 24, 255]
                    } else {
                        [grey, grey, grey, 255]
                    },
                );
            }
        }
        let scale = auto_scale(width * 3 + 2, height);
        Ok((write_png(&enlarge(&[&old, &new, &marks], scale)?)?, scale))
    })();
    match made {
        Ok((png, scale)) => {
            let caption = format!(
                "The change from ({x0}, {y0}) to ({x1}, {y1}) at scale {scale}: before the run, now, and the changed pixels in magenta."
            );
            (text, Some((caption, png)))
        }
        Err(_) => (text, None),
    }
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// The largest number of frames that fit side by side, and their scale.
fn strip(width: u32, height: u32, frames: usize) -> Option<(usize, u32)> {
    (1..=frames).rev().find_map(|count| {
        let total = width * count as u32 + count as u32 - 1;
        (total <= MAX_SIDE && height <= MAX_SIDE).then(|| (count, auto_scale(total, height)))
    })
}

/// One line and one picture for each saved sprite. With `pictures` false, and for a sprite that is not one of
/// the last [`MAX_PICTURES`], there is the line only.
pub fn saved_sprites(saved: &[Saved], pictures: bool) -> Vec<Shown> {
    let first_shown = saved.len().saturating_sub(MAX_PICTURES);
    saved
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let Some(first) = entry.frames.first() else {
                return Shown {
                    caption: format!("Saved {}.", entry.paths.join(" and ")),
                    png: None,
                    change: None,
                };
            };
            let (width, height) = (first.width(), first.height());
            let mut caption = format!(
                "Saved {}: {width}x{height} pixels, {}, {}.",
                entry.paths.join(" and "),
                plural(entry.layers, "layer"),
                plural(entry.total_frames, "frame")
            );
            let with_picture = pictures && index >= first_shown;
            let change = match &entry.before {
                Some(before) => {
                    let (text, picture) = change(before, first, with_picture);
                    caption.push_str(&text);
                    picture
                }
                None => None,
            };
            if !pictures {
                return Shown {
                    caption,
                    png: None,
                    change,
                };
            }
            if index < first_shown {
                caption.push_str(&format!(" No picture: a run shows its last {MAX_PICTURES} saved sprites."));
                return Shown {
                    caption,
                    png: None,
                    change,
                };
            }
            let Some((count, scale)) = strip(width, height, entry.frames.len()) else {
                caption.push_str(&format!(" No picture: the limit is {MAX_SIDE} pixels on a side."));
                return Shown {
                    caption,
                    png: None,
                    change,
                };
            };
            let frames: Vec<&Image> = entry.frames.iter().take(count).collect();
            match enlarge(&frames, scale).and_then(|picture| write_png(&picture)) {
                Ok(png) => {
                    caption.push_str(&format!(" The picture shows it at scale {scale}"));
                    if entry.total_frames > 1 {
                        caption.push_str(&format!(", frames 0 to {} from left to right", count - 1));
                        if count < entry.total_frames {
                            caption.push_str(&format!(" of {}", entry.total_frames));
                        }
                    }
                    caption.push('.');
                    Shown {
                        caption,
                        png: Some(png),
                        change,
                    }
                }
                Err(error) => {
                    caption.push_str(&format!(" No picture: {error}."));
                    Shown {
                        caption,
                        png: None,
                        change,
                    }
                }
            }
        })
        .collect()
}

/// The view of one sprite file: a text about the sprite, and one larger picture for each frame that is shown.
pub struct FileView {
    pub summary: String,
    pub images: Vec<Vec<u8>>,
}

/// Shows a PNG file or an `.ase` file, as today's `view_sprite` tool does. The file does not change.
///
/// `frame`: one frame, from 0. `None`: each frame (the first [`MAX_VIEW_FRAMES`]). `scale`: the size of one
/// sprite pixel, from 1 to [`MAX_SCALE`]. `None`: a size that is easy to see.
pub fn view_file(path: &Path, frame: Option<i64>, scale: Option<i64>) -> Result<FileView, String> {
    let shown = shown(path);
    if !path.is_file() {
        return Err(format!("view: no file at {shown}"));
    }
    if let Some(scale) = scale.filter(|s| !(1..=i64::from(MAX_SCALE)).contains(s)) {
        return Err(format!(
            "view: scale is {scale}. Give a whole number from 1 to {MAX_SCALE}, or leave it out."
        ));
    }
    let sprite = read_sprite_file("view", path)?;
    let frames = sprite.frames.len();
    if let Some(frame) = frame.filter(|f| *f < 0 || *f >= frames as i64) {
        return Err(format!(
            "view: frame {frame} does not exist. The sprite has frames 0 to {}.",
            frames - 1
        ));
    }
    let (width, height) = (u32::from(sprite.width), u32::from(sprite.height));
    let long = width.max(height);
    if long > MAX_SIDE {
        return Err(format!(
            "view: the sprite is {width}x{height} pixels. The limit is {MAX_SIDE} on a side."
        ));
    }
    let mut used = scale.map_or_else(|| auto_scale(width, height), |s| s as u32);
    while used > 1 && long * used > MAX_SIDE {
        used -= 1;
    }
    let numbers: Vec<usize> = match frame {
        Some(frame) => vec![frame as usize],
        None => (0..frames.min(MAX_VIEW_FRAMES)).collect(),
    };
    let mut images = Vec::new();
    for &number in &numbers {
        let (flat, _) = flatten_file(&sprite, number as u16).map_err(|e| format!("view: {e}"))?;
        let big = enlarge(&[&flat], used)
            .and_then(|picture| write_png(&picture))
            .map_err(|e| format!("view: {e}"))?;
        images.push(big);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut lines = vec![
        format!(
            "{name}: {width}x{height} pixels, {}, {}, {}.",
            match sprite.color_mode {
                ColorMode::Rgb => "rgb",
                ColorMode::Greyscale => "grey-scale",
                ColorMode::Indexed => "indexed",
            },
            plural(sprite.layers.len(), "layer"),
            plural(frames, "frame")
        ),
        format!("Scale {used}: one sprite pixel is {used}x{used} image pixels. (0, 0) is the top left pixel."),
        format!(
            "Transparent pixels show as a grey checker pattern{}",
            if used >= 4 { ", one square for each sprite pixel." } else { "." }
        ),
    ];
    if let Some(asked) = scale.filter(|s| *s as u32 != used) {
        lines.push(format!(
            "The scale is {used}, not {asked}: an image has at most {MAX_SIDE} pixels on a side."
        ));
    }
    if frames > 1 {
        if let Some(frame) = frame {
            lines.push(format!("This is frame {frame} of frames 0 to {}.", frames - 1));
        } else if numbers.len() == frames {
            lines.push(format!("One image for each frame, in order: frames 0 to {}.", frames - 1));
        } else {
            lines.push(format!(
                "One image for each of the first {} frames, in order. The sprite has frames 0 to {}: give `frame` to see another one.",
                numbers.len(),
                frames - 1
            ));
        }
    }
    for warning in &sprite.warnings {
        lines.push(format!("Note: {warning}"));
    }
    Ok(FileView {
        summary: lines.join("\n"),
        images,
    })
}

// --- Documentation --------------------------------------------------------------------------------------

pub const TOPICS: [&str; 3] = ["guide", "reference", "examples"];
const GUIDE: &str = include_str!("docs/guide.md");
const REFERENCE: &str = include_str!("docs/reference.md");
const EXAMPLES: &str = include_str!("docs/examples.md");

/// The parts of the reference: the name in each `# ` heading, and the text to the next heading.
fn sections(text: &str) -> Vec<(&str, &str)> {
    let mut starts: Vec<usize> = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("# ") {
            starts.push(at);
        }
        at += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let end = starts.get(index + 1).copied().unwrap_or(text.len());
            let body = &text[start..end];
            (body.lines().next().unwrap_or("")[2..].trim(), body)
        })
        .collect()
}

/// The text of a documentation topic. `section` selects one part of the reference by the name in its heading.
pub fn docs(topic: &str, section: &str) -> Result<String, String> {
    let topic = topic.trim().to_ascii_lowercase();
    let text = match topic.as_str() {
        "" | "guide" => GUIDE,
        "reference" => REFERENCE,
        "examples" => EXAMPLES,
        other => return Err(format!("There is no topic \"{other}\". The topics are: {}.", TOPICS.join(", "))),
    };
    let wanted = section.trim().trim_matches('`').to_ascii_lowercase();
    if wanted.is_empty() {
        return Ok(text.to_string());
    }
    if topic != "reference" {
        return Err("Only the topic `reference` has sections. Leave `section` out for this topic.".into());
    }
    let parts = sections(text);
    match parts.iter().find(|(name, _)| name.to_ascii_lowercase() == wanted) {
        Some((_, body)) => Ok(format!("{}\n", body.trim_end())),
        None => Err(format!(
            "The reference has no section \"{}\". The sections are: {}.",
            section.trim(),
            parts.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_topic_has_text_and_the_reference_has_its_sections() {
        for topic in TOPICS {
            assert!(docs(topic, "").unwrap().len() > 200, "{topic}");
        }
        assert_eq!(docs("", "").unwrap(), docs("guide", "").unwrap());
        for name in [
            "app",
            "Sprite",
            "Layer",
            "Cel",
            "Image",
            "Selection",
            "command",
            "fs",
            "console",
            "tools",
            "Errors",
        ] {
            let part = docs("reference", name).unwrap();
            assert!(part.starts_with(&format!("# {name}")), "{name}: {}", &part[..40.min(part.len())]);
        }
        assert_eq!(docs("reference", " `image` ").unwrap(), docs("reference", "Image").unwrap());
        assert!(docs("reference", "palette").unwrap_err().contains("The sections are: app, "));
        assert!(docs("commands", "").unwrap_err().contains("guide, reference, examples"));
        assert!(docs("guide", "app").unwrap_err().contains("Only the topic `reference`"));
    }

    #[test]
    fn a_strip_holds_the_frames_that_fit() {
        assert_eq!(strip(16, 16, 3), Some((3, 10)));
        assert_eq!(strip(1000, 10, 3), Some((2, 1)));
        assert_eq!(strip(3000, 10, 1), None);
    }
}
