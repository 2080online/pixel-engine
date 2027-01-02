// pixel-engine: this file follows the behaviour of LibreSprite's script API, `src/app/script` (GPL-2.0-only).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! The state of one script run: the open sprites, each selection, the undo steps and the files that the run saved.
//!
//! Each function here does what the same call does in LibreSprite. The tests in `tests/script_libresprite.rs`
//! run one script in both programs and compare the results.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::ase;
use crate::flatten::flatten_file;
use crate::image::{Image, Rgba};
use crate::paths::{self, shown};
use crate::png_io;
use crate::sprite::{
    Cel, CelContent, ColorMode, Indexes, LAYER_BACKGROUND, LAYER_EDITABLE, LAYER_LOCK_MOVE, LAYER_VISIBLE, Layer, Slice, Sprite,
};
use crate::tools::{self, Brush, Canvas, FloodSource, InkProc, MaskBuilder, Painter, Pt, Rect, Shape, Sink};

pub use crate::tools::Selection;

/// The result of a call from a script. The text of an error goes to the script as a JavaScript `Error`.
pub type Res<T> = std::result::Result<T, String>;

/// A saved sprite shows this number of frames at most.
pub const MAX_VIEW_FRAMES: usize = 12;
/// The undo steps of one sprite: the oldest steps go when there are more.
const MAX_UNDO_STEPS: usize = 1_000_000;
/// The pictures that the undo steps of one sprite keep: the oldest steps go when they hold more bytes.
const MAX_UNDO_BYTES: usize = 256 << 20;
/// The console text of one run.
const MAX_OUTPUT: usize = 200_000;
/// The colours that a note about a save names, when a palette grew.
const MAX_LISTED_COLORS: usize = 16;
/// The largest numbers for a sprite and for a layer in one run: the image handle of the script layer has
/// 16 bits for the sprite and 21 bits for the layer.
const MAX_IDS: (u32, u32) = (65_000, 2_000_000);

/// The largest working picture of a tool: the cel's picture and the sprite's area together.
const MAX_CANVAS_PIXELS: i64 = 1 << 28;
/// The colours of LibreSprite's colour bar with no settings file: white in front, black behind.
const FOREGROUND: u32 = 0xFFFF_FFFF;
const BACKGROUND: u32 = 0xFF00_0000;

/// A paint tool of LibreSprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaintTool {
    Pencil,
    Eraser,
    Contour,
    Line,
    Rectangle,
    Ellipse,
    Fill,
}

/// An ink of LibreSprite, by its name there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InkKind {
    Paint,
    PaintFg,
    PaintBg,
    PaintCopy,
    PaintLockAlpha,
    Eraser,
    ReplaceFgWithBg,
    ReplaceBgWithFg,
}

/// One call of `tools`. `None` for the layer or the frame means the active one.
pub struct PaintJob {
    pub tool: PaintTool,
    pub ink: Option<InkKind>,
    pub layer: Option<i64>,
    pub frame: Option<i64>,
    pub color: Option<u32>,
    pub opacity: i32,
    pub brush: Brush,
    pub filled: bool,
    pub tolerance: i32,
    pub contiguous: bool,
    /// The points of a stroke, the two corners of a shape, or the start of a fill.
    pub points: Vec<Pt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectKind {
    Lasso,
    Polygon,
    MagicWand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    Replace,
    Add,
    Subtract,
}

/// One call of a selection tool.
pub struct SelectJob {
    pub kind: SelectKind,
    pub mode: SelectMode,
    pub layer: Option<i64>,
    pub frame: Option<i64>,
    pub tolerance: i32,
    pub contiguous: bool,
    pub points: Vec<Pt>,
}

struct CelUndo {
    uid: u32,
    frame: u16,
    x: i16,
    y: i16,
    /// The picture, and the palette indexes that the file had for it.
    image: Option<(Arc<Image>, Option<Indexes>)>,
}

struct GeometryUndo {
    width: u16,
    height: u16,
    cels: Vec<CelUndo>,
    slices: Vec<Slice>,
    /// The selection before the step, when the step changed it.
    selection: Option<Option<Selection>>,
}

/// What one undo step puts back. A raw pixel write is one step, as in LibreSprite, so that entry is small.
/// The cels of the frames of one layer. A frame with `None` has no cel.
type CelsBefore = Vec<(u16, Option<Cel>)>;
/// The areas that a tool changed, and the place of the cel after the tool.
type Patch = (Vec<Rect>, i32, i32);

enum Undo {
    Pixel {
        uid: u32,
        frame: u16,
        x: u16,
        y: u16,
        old: Rgba,
    },
    Image(Box<(u32, u16, Arc<Image>)>),
    Selection(Box<Option<Selection>>),
    NewLayer {
        uid: u32,
        active_layer: u32,
    },
    NewFrame {
        frame: u16,
        active_frame: u16,
    },
    NewCel {
        uid: u32,
        frame: u16,
    },
    Geometry(Box<GeometryUndo>),
    ColorMode(ColorMode),
    /// The cels of one layer as they were before a tool: a frame with `None` had no cel. With rectangles
    /// (in sprite positions), the first cel goes back as LibreSprite puts it back: see `put_back`.
    /// The two numbers are the place of the cel after the tool.
    Cels(Box<(u32, CelsBefore, Option<Patch>)>),
    Group(Box<[Undo]>),
}

impl Undo {
    /// The bytes of the pictures that the step keeps.
    fn cost(&self) -> usize {
        match self {
            Undo::Image(entry) => entry.2.data().len(),
            Undo::Geometry(geometry) => geometry
                .cels
                .iter()
                .filter_map(|cel| cel.image.as_ref())
                .map(|(image, _)| image.data().len())
                .sum(),
            Undo::Cels(entry) => entry
                .1
                .iter()
                .filter_map(|(_, cel)| match cel.as_ref().map(|cel| &cel.content) {
                    Some(CelContent::Image(image)) => Some(image.data().len()),
                    _ => None,
                })
                .sum(),
            Undo::Group(steps) => steps.iter().map(Undo::cost).sum(),
            _ => 0,
        }
    }
}

struct Doc {
    id: u32,
    sprite: Sprite,
    /// One number for each layer, in the order of `sprite.layers`. A layer keeps its number when its place changes.
    uids: Vec<u32>,
    filename: String,
    has_file: bool,
    active_layer: usize,
    active_frame: u16,
    selection: Option<Selection>,
    undo: VecDeque<Undo>,
    undo_bytes: usize,
    /// The number of undo steps at the start of the open transaction, when a step came after that start.
    tx_mark: Option<usize>,
    /// The cel that `command.NewLayer` made with the layer. In LibreSprite the script makes it with `createCel`,
    /// and that call is an undo step: the first `createCel` for this cel is an empty step here.
    auto_cel: Option<(u32, u16)>,
}

/// A sprite that the run saved, as its file shows it.
pub struct Saved {
    pub paths: Vec<String>,
    /// The first frames, flat.
    pub frames: Vec<Image>,
    pub total_frames: usize,
    pub layers: usize,
    /// The flat picture of the file from before the run, when the file was there and has one frame.
    pub before: Option<Image>,
}

pub struct Session {
    docs: Vec<Doc>,
    next_doc: u32,
    next_uid: u32,
    new_sprites: u32,
    tx_depth: u32,
    base_dir: Option<PathBuf>,
    access: crate::access::Access,
    output: String,
    output_lost: usize,
    pub saved: Vec<Saved>,
    /// Each file that the run wrote, with its picture from before the first write. `None`: there was no
    /// file, or it was not a sprite file with one frame.
    before: std::collections::HashMap<PathBuf, Option<Image>>,
    /// What a file read could not keep.
    pub notes: Vec<String>,
}

fn io_cause(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "the file or its folder does not exist".into(),
        std::io::ErrorKind::PermissionDenied => "the system does not permit it".into(),
        _ => error.to_string(),
    }
}

/// `strtol` of C for a decimal number: spaces, a sign, digits. Text with no number gives 0.
fn strtol(text: &str) -> i64 {
    let text = text.trim_start();
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    sign * digits[..end]
        .parse::<i64>()
        .unwrap_or(if end == 0 { 0 } else { i64::from(i32::MAX) })
}

/// Sets the colour of each fully transparent pixel to the mean colour of the visible pixels around it.
/// LibreSprite does this to a picture before it changes the picture's size, and the change stays in the picture.
fn fix_transparent_colors(image: &mut Image) {
    let (width, height) = (image.width() as i64, image.height() as i64);
    let source = image.data().to_vec();
    let data = image.data_mut();
    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;
            if source[at + 3] != 0 {
                continue;
            }
            let (mut r, mut g, mut b, mut count) = (0u32, 0u32, 0u32, 0u32);
            for ny in (y - 1).max(0)..=(y + 1).min(height - 1) {
                for nx in (x - 1).max(0)..=(x + 1).min(width - 1) {
                    let n = ((ny * width + nx) * 4) as usize;
                    if source[n + 3] > 0 {
                        r += u32::from(source[n]);
                        g += u32::from(source[n + 1]);
                        b += u32::from(source[n + 2]);
                        count += 1;
                    }
                }
            }
            if let (Some(r), Some(g), Some(b)) = (r.checked_div(count), g.checked_div(count), b.checked_div(count)) {
                data[at] = r as u8;
                data[at + 1] = g as u8;
                data[at + 2] = b as u8;
            }
        }
    }
}

/// The source column or row of LibreSprite's nearest-neighbour resize, with its floating-point arithmetic.
fn nearest(at: u32, ratio: f64, limit: u32) -> u32 {
    ((f64::from(at) * ratio).floor() as u32).min(limit - 1)
}

fn resize_nearest(source: &Image, width: u32, height: u32) -> Res<Image> {
    let mut out = Image::new(width, height).map_err(|e| e.to_string())?;
    let x_ratio = f64::from(source.width()) / f64::from(width);
    let y_ratio = f64::from(source.height()) / f64::from(height);
    let from = source.data();
    let source_width = source.width() as usize;
    let to = out.data_mut();
    let mut o = 0;
    for y in 0..height {
        let row = nearest(y, y_ratio, source.height()) as usize * source_width;
        for x in 0..width {
            let i = (row + nearest(x, x_ratio, source.width()) as usize) * 4;
            to[o..o + 4].copy_from_slice(&from[i..i + 4]);
            o += 4;
        }
    }
    Ok(out)
}

/// The indexes of a picture after [`resize_nearest`]: each pixel takes the index of the pixel that it is a copy of.
fn resize_indexes(source: &Indexes, old: (u32, u32), new: (u32, u32)) -> Indexes {
    let (width, height) = new;
    let ratio_x = f64::from(old.0) / f64::from(width);
    let ratio_y = f64::from(old.1) / f64::from(height);
    let columns: Vec<u32> = (0..width).map(|x| nearest(x, ratio_x, old.0)).collect();
    let mut data = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        let row = nearest(y, ratio_y, old.1);
        // A pixel that the file did not have gets any index: the writer takes an index only when its colour is
        // the colour of the pixel.
        data.extend(columns.iter().map(|&column| source.get(column, row).unwrap_or(0)));
    }
    Indexes {
        width,
        height,
        x: 0,
        y: 0,
        data: Arc::new(data),
    }
}

/// A start and a length along one axis of a slice after a resize of the sprite. A length above 0 stays above 0:
/// a slice with no width is a hidden slice.
fn scale_range(start: i32, length: u32, old: i32, new: i32) -> (i32, u32) {
    let scaled = |value: i64| (i128::from(value) * i128::from(new)).div_euclid(i128::from(old)) as i64;
    let (from, to) = (scaled(i64::from(start)), scaled(i64::from(start) + i64::from(length)));
    let clamped = from.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    (clamped, (to - from).clamp(i64::from(length.min(1)), i64::from(u32::MAX)) as u32)
}

/// The range of a selection along one axis after LibreSprite's resize of the selection mask. LibreSprite adds one
/// empty pixel on each side, resizes that mask with the nearest neighbour, and keeps the pixels that are set.
fn scale_span(start: i32, size: i32, old: i32, new: i32) -> Option<(i32, i32)> {
    let origin = (i64::from(start) - 1) * i64::from(new) / i64::from(old);
    let source = i64::from(size) + 2;
    let target = (source * i64::from(new) / i64::from(old)).max(1);
    let ratio = source as f64 / target as f64;
    let source_at = |i: i64| (i as f64 * ratio).floor() as i64;
    // The source position does not go down when the target position goes up, so two searches find the range.
    let search = |wanted: &dyn Fn(i64) -> bool| {
        let (mut low, mut high) = (0i64, target);
        while low < high {
            let middle = (low + high) / 2;
            if wanted(source_at(middle)) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        low
    };
    let first = search(&|s| s >= 1);
    let end = search(&|s| s > i64::from(size));
    if first >= end {
        return None;
    }
    Some((i32::try_from(origin + first).ok()?, i32::try_from(end - first).ok()?))
}

/// LibreSprite's resize of a selection that is not a rectangle: one empty pixel on each side, the nearest
/// neighbour, and then the smallest rectangle that has each selected pixel.
fn scale_mask(selection: &Selection, bits: &[u8], old: (i32, i32), new: (i32, i32)) -> Option<Selection> {
    let scale = |value: i64, axis: usize| {
        let (old, new) = if axis == 0 { (old.0, new.0) } else { (old.1, new.1) };
        value * i64::from(new) / i64::from(old)
    };
    let (source_width, source_height) = (i64::from(selection.width) + 2, i64::from(selection.height) + 2);
    let width = scale(source_width, 0).max(1);
    let height = scale(source_height, 1).max(1);
    if width * height > MAX_CANVAS_PIXELS {
        return None;
    }
    let origin = (scale(i64::from(selection.x) - 1, 0), scale(i64::from(selection.y) - 1, 1));
    let (x_ratio, y_ratio) = (source_width as f64 / width as f64, source_height as f64 / height as f64);
    let at = |x: i64, y: i64| {
        let inside = x >= 1 && y >= 1 && x <= i64::from(selection.width) && y <= i64::from(selection.height);
        inside && bits[((y - 1) * i64::from(selection.width) + x - 1) as usize] != 0
    };
    // The working area of the builder is the new rectangle: (0, 0) is its top left pixel.
    let mut builder = MaskBuilder::new(None, (width as i32, height as i32), (width as i32, height as i32), false).ok()?;
    for y in 0..height {
        let source_y = ((y as f64 * y_ratio).floor() as i64).min(source_height - 1);
        for x in 0..width {
            let source_x = ((x as f64 * x_ratio).floor() as i64).min(source_width - 1);
            if at(source_x, source_y) {
                tools::Sink::hline(&mut builder, x as i32, y as i32, x as i32);
            }
        }
    }
    let mut made = builder.finish()?;
    made.x = i32::try_from(i64::from(made.x) + origin.0).ok()?;
    made.y = i32::try_from(i64::from(made.y) + origin.1).ok()?;
    Some(made)
}

/// The areas that LibreSprite keeps for the undo of a tool, in sprite positions. `valid` has the pixels
/// that the steps of the tool could change. LibreSprite holds them as rows of rectangles: a new row starts
/// where the pixels of a line are not those of the line above. For each rectangle it keeps the smallest
/// rectangle with all its changed pixels.
fn changed_areas(valid: &[bool], source: &Canvas, target: &[u32]) -> Vec<Rect> {
    let width = source.width as usize;
    let spans = |row: usize| -> Vec<(usize, usize)> {
        let line = &valid[row * width..(row + 1) * width];
        let mut spans = Vec::new();
        let mut x = 0;
        while x < width {
            if line[x] {
                let from = x;
                while x < width && line[x] {
                    x += 1;
                }
                spans.push((from, x));
            } else {
                x += 1;
            }
        }
        spans
    };
    let mut areas = Vec::new();
    let height = source.height as usize;
    let mut top = 0;
    while top < height {
        let band = spans(top);
        let mut bottom = top + 1;
        while bottom < height && valid[bottom * width..(bottom + 1) * width] == valid[top * width..(top + 1) * width] {
            bottom += 1;
        }
        for (from, to) in band {
            let (mut left, mut right, mut first, mut last) = (usize::MAX, 0, usize::MAX, 0);
            for y in top..bottom {
                for x in from..to {
                    if source.pixels[y * width + x] != target[y * width + x] {
                        left = left.min(x);
                        right = right.max(x);
                        first = first.min(y);
                        last = y;
                    }
                }
            }
            if left != usize::MAX {
                areas.push(Rect {
                    x: source.x + left as i32,
                    y: source.y + first as i32,
                    w: (right - left + 1) as i32,
                    h: (last - first + 1) as i32,
                });
            }
        }
        top = bottom;
    }
    areas
}

/// Changes `old`, the cel before a tool, into the cel that LibreSprite has after the undo of the tool.
/// LibreSprite puts back the pixels of the areas that the tool changed. It makes the picture as large as
/// it was, but the pixels that the tool's trim cut off come back with the value 0: a fully transparent
/// pixel that had a colour loses the colour. `now` is the cel before the undo.
///
/// LibreSprite does this work in positions of the picture, not of the sprite: `placed` is the place that
/// the cel had after the tool, and a cel that a script moved after the tool is read as if it was there.
fn put_back(old: &mut Cel, now: &Cel, placed: (i32, i32), patch: &[Rect]) {
    let (CelContent::Image(old_image), CelContent::Image(now_image)) = (&old.content, &now.content) else {
        return;
    };
    let (width, height) = (old_image.width() as i32, old_image.height() as i32);
    let (now_width, now_height) = (now_image.width() as i32, now_image.height() as i32);
    let (dx, dy) = (i32::from(old.x) - placed.0, i32::from(old.y) - placed.1);
    if (dx, dy, width, height) == (0, 0, now_width, now_height) && patch.is_empty() && old_image.data() == now_image.data() {
        return;
    }
    let mut data = old_image.data().to_vec();
    let mut changed = false;
    for y in 0..height {
        for x in 0..width {
            let (sx, sy) = (i32::from(old.x) + x, i32::from(old.y) + y);
            if patch.iter().any(|r| sx >= r.x && sx < r.x + r.w && sy >= r.y && sy < r.y + r.h) {
                continue;
            }
            let at = ((y * width + x) * 4) as usize;
            let (nx, ny) = (x + dx, y + dy);
            let value: [u8; 4] = if nx >= 0 && ny >= 0 && nx < now_width && ny < now_height {
                let from = ((ny * now_width + nx) * 4) as usize;
                [
                    now_image.data()[from],
                    now_image.data()[from + 1],
                    now_image.data()[from + 2],
                    now_image.data()[from + 3],
                ]
            } else {
                [0; 4]
            };
            if data[at..at + 4] != value {
                data[at..at + 4].copy_from_slice(&value);
                changed = true;
            }
        }
    }
    if changed && let Ok(image) = Image::from_rgba(width as u32, height as u32, data) {
        old.content = CelContent::Image(Arc::new(image));
    }
}

/// The smallest rectangle that has each pixel with an alpha above 0. `None`: no such pixel.
fn visible_area(pixels: &[u32], width: i32) -> Option<Rect> {
    let width = width as usize;
    let seen = |pixel: &u32| pixel >> 24 != 0;
    let mut rows = pixels.chunks_exact(width).enumerate().filter(|(_, row)| row.iter().any(seen));
    let top = rows.next()?.0;
    let bottom = rows.next_back().map_or(top, |(index, _)| index);
    let used = &pixels[top * width..(bottom + 1) * width];
    let column = |x: usize| used.iter().skip(x).step_by(width).any(seen);
    let left = (0..width).find(|&x| column(x))?;
    let right = (0..width).rev().find(|&x| column(x))?;
    Some(Rect {
        x: left as i32,
        y: top as i32,
        w: (right - left + 1) as i32,
        h: (bottom - top + 1) as i32,
    })
}

fn check_side(call: &str, name: &str, value: i64) -> Res<u16> {
    u16::try_from(value)
        .ok()
        .filter(|&side| side > 0)
        .ok_or_else(|| format!("{call}: the {name} is {value}. A sprite has a {name} from 1 to 65535 pixels."))
}

impl Doc {
    fn layer_index(&self, uid: u32) -> Res<usize> {
        self.uids
            .iter()
            .position(|&other| other == uid)
            .ok_or_else(|| "this layer is no longer in the sprite".to_string())
    }

    /// The frame of the cel that has the picture: a linked cel shows the picture of an earlier frame.
    fn owner(&self, layer: usize, frame: u16) -> Res<u16> {
        let cels = &self.sprite.layers[layer].cels;
        let mut at = frame;
        for _ in 0..=cels.len() {
            match cels.get(&at).map(|cel| &cel.content) {
                Some(CelContent::Image(_)) => return Ok(at),
                Some(CelContent::Link(target)) => at = *target,
                None => break,
            }
        }
        Err(format!(
            "layer \"{}\" has no cel at frame {frame} now",
            self.sprite.layers[layer].name
        ))
    }

    /// The frames of the cels that show the picture of the cel at `owner` through a link.
    fn linked(&self, layer: usize, owner: u16) -> Vec<u16> {
        let mut linked: Vec<u16> = Vec::new();
        // A link points to an earlier frame, so one pass in the order of the frames finds each link to a link.
        for (&at, cel) in &self.sprite.layers[layer].cels {
            if matches!(cel.content, CelContent::Link(to) if to == owner || linked.contains(&to)) {
                linked.push(at);
            }
        }
        linked
    }

    fn image(&self, uid: u32, frame: u16) -> Res<&Arc<Image>> {
        let layer = self.layer_index(uid)?;
        let owner = self.owner(layer, frame)?;
        match &self.sprite.layers[layer].cels[&owner].content {
            CelContent::Image(image) => Ok(image),
            CelContent::Link(_) => Err("the cel has no picture".into()),
        }
    }

    /// The picture of a cel for a change, with the frame of the cel that has it.
    fn image_mut(&mut self, uid: u32, frame: u16) -> Res<(u16, &mut Arc<Image>)> {
        let layer = self.layer_index(uid)?;
        let owner = self.owner(layer, frame)?;
        match self.sprite.layers[layer].cels.get_mut(&owner).map(|cel| &mut cel.content) {
            Some(CelContent::Image(image)) => Ok((owner, image)),
            _ => Err("the cel has no picture".into()),
        }
    }

    fn push(&mut self, step: Undo, in_transaction: bool) {
        if in_transaction {
            if self.tx_mark.is_none() {
                self.tx_mark = Some(self.undo.len());
            }
        } else {
            while self.undo.len() >= MAX_UNDO_STEPS || (self.undo_bytes > MAX_UNDO_BYTES && !self.undo.is_empty()) {
                if let Some(old) = self.undo.pop_front() {
                    self.undo_bytes -= old.cost();
                }
            }
        }
        self.undo_bytes += step.cost();
        self.undo.push_back(step);
    }

    fn pop(&mut self) -> Option<Undo> {
        let step = self.undo.pop_back()?;
        self.undo_bytes -= step.cost();
        Some(step)
    }

    fn revert(&mut self, step: Undo) {
        match step {
            Undo::Pixel { uid, frame, x, y, old } => {
                if let Ok((_, image)) = self.image_mut(uid, frame) {
                    Arc::make_mut(image).put(u32::from(x), u32::from(y), old);
                }
            }
            Undo::Image(entry) => {
                let (uid, frame, old) = *entry;
                if let Ok((_, image)) = self.image_mut(uid, frame) {
                    *image = old;
                }
            }
            Undo::Selection(old) => self.selection = *old,
            Undo::NewLayer { uid, active_layer } => {
                if let Ok(index) = self.layer_index(uid) {
                    self.sprite.remove_layer(index);
                    self.uids.remove(index);
                }
                self.active_layer = active_layer as usize;
            }
            Undo::NewFrame { frame, active_frame } => {
                self.remove_frame(frame);
                self.active_frame = active_frame;
            }
            Undo::NewCel { uid, frame } => {
                if let Ok(index) = self.layer_index(uid) {
                    self.sprite.layers[index].cels.remove(&frame);
                }
            }
            Undo::Geometry(geometry) => {
                let geometry = *geometry;
                self.sprite.width = geometry.width;
                self.sprite.height = geometry.height;
                for old in geometry.cels {
                    let Ok(index) = self.layer_index(old.uid) else { continue };
                    let Some(cel) = self.sprite.layers[index].cels.get_mut(&old.frame) else {
                        continue;
                    };
                    cel.x = old.x;
                    cel.y = old.y;
                    if let Some((image, indexes)) = old.image {
                        cel.content = CelContent::Image(image);
                        cel.indexes = indexes;
                    }
                }
                self.sprite.slices = geometry.slices;
                if let Some(selection) = geometry.selection {
                    self.selection = selection;
                }
            }
            Undo::ColorMode(old) => self.sprite.color_mode = old,
            Undo::Cels(entry) => {
                let (uid, mut cels, patch) = *entry;
                if let Ok(index) = self.layer_index(uid) {
                    if let (Some((patch, x, y)), Some((frame, Some(old)))) = (patch, cels.first_mut())
                        && let Some(now) = self.sprite.layers[index].cels.get(frame)
                    {
                        put_back(old, now, (x, y), &patch);
                    }
                    for (frame, cel) in cels {
                        match cel {
                            Some(cel) => self.sprite.layers[index].cels.insert(frame, cel),
                            None => self.sprite.layers[index].cels.remove(&frame),
                        };
                    }
                }
            }
            Undo::Group(steps) => {
                for step in steps.into_vec().into_iter().rev() {
                    self.revert(step);
                }
            }
        }
    }

    /// Adds a frame at `at`: the frames from `at` get the next number.
    fn insert_frame(&mut self, at: u16, source: u16) {
        let duration = self.sprite.frames[usize::from(source)];
        self.sprite.frames.insert(usize::from(at), duration);
        let up = |frame: u16| if frame >= at { frame + 1 } else { frame };
        for layer in &mut self.sprite.layers {
            let cels = std::mem::take(&mut layer.cels);
            for (frame, mut cel) in cels {
                if let CelContent::Link(target) = cel.content {
                    cel.content = CelContent::Link(up(target));
                }
                layer.cels.insert(up(frame), cel);
            }
            // The new frame shows what the source frame shows. A change to the copy does not change the source.
            let Some(placed) = layer.cels.get(&source) else { continue };
            let (x, y, opacity, z_index, precise) = (placed.x, placed.y, placed.opacity, placed.z_index, placed.precise.clone());
            let mut owner = source;
            let mut picture = None;
            for _ in 0..=layer.cels.len() {
                let Some(cel) = layer.cels.get(&owner) else { break };
                match &cel.content {
                    CelContent::Image(image) => {
                        picture = Some((image.clone(), cel.indexes.clone()));
                        break;
                    }
                    CelContent::Link(target) => owner = *target,
                }
            }
            if let Some((image, indexes)) = picture {
                let cel = Cel {
                    x,
                    y,
                    opacity,
                    z_index,
                    content: CelContent::Image(image),
                    user_data: Default::default(),
                    indexes,
                    precise,
                    chunks: Vec::new(),
                };
                layer.cels.insert(at, cel);
            }
        }
        for tag in &mut self.sprite.tags {
            tag.from = up(tag.from);
            tag.to = up(tag.to);
        }
        for entry in &mut self.sprite.chunks {
            entry.frame = up(entry.frame);
        }
        for key in self.sprite.slices.iter_mut().flat_map(|slice| &mut slice.keys) {
            if key.frame >= u32::from(at) {
                key.frame += 1;
            }
        }
    }

    fn remove_frame(&mut self, at: u16) {
        if usize::from(at) >= self.sprite.frames.len() || self.sprite.frames.len() < 2 {
            return;
        }
        self.sprite.frames.remove(usize::from(at));
        let down = |frame: u16| if frame > at { frame - 1 } else { frame };
        for layer in &mut self.sprite.layers {
            let cels = std::mem::take(&mut layer.cels);
            for (frame, mut cel) in cels {
                if frame == at {
                    continue;
                }
                if let CelContent::Link(target) = cel.content {
                    cel.content = CelContent::Link(down(target));
                }
                layer.cels.insert(down(frame), cel);
            }
        }
        for tag in &mut self.sprite.tags {
            tag.from = down(tag.from);
            tag.to = down(tag.to);
        }
        for entry in &mut self.sprite.chunks {
            entry.frame = down(entry.frame);
        }
        for key in self.sprite.slices.iter_mut().flat_map(|slice| &mut slice.keys) {
            if key.frame > u32::from(at) {
                key.frame -= 1;
            }
        }
    }

    /// The layer and the frame of a tool call, after the checks that LibreSprite makes.
    fn tool_target(&self, call: &str, layer: Option<i64>, frame: Option<i64>, needs_layer: bool) -> Res<(usize, u16)> {
        let frames = self.sprite.frames.len();
        let frame = match frame {
            None => self.active_frame,
            Some(given) => u16::try_from(given)
                .ok()
                .filter(|&f| usize::from(f) < frames)
                .ok_or_else(|| format!("{call}: frame {given} does not exist. The sprite has frames 0 to {}.", frames - 1))?,
        };
        if !needs_layer {
            return Ok((self.active_layer, frame));
        }
        let count = self.sprite.layers.len();
        let index = match layer {
            None => self.active_layer,
            Some(given) => usize::try_from(given).ok().filter(|&i| i < count).ok_or_else(|| {
                format!(
                    "{call}: layer {given} does not exist. The sprite has layers 0 to {}.",
                    count.max(1) - 1
                )
            })?,
        };
        let Some(target) = self.sprite.layers.get(index) else {
            return Err(format!("{call}: the sprite has no layer"));
        };
        if !target.is_visible() {
            return Err(format!(
                "{call}: layer {index} (\"{}\") is hidden, and a tool does not work on a hidden layer. Set its isVisible to true first.",
                target.name
            ));
        }
        if target.flags & LAYER_EDITABLE == 0 {
            return Err(format!(
                "{call}: layer {index} (\"{}\") is locked, and a tool does not work on a locked layer.",
                target.name
            ));
        }
        Ok((index, frame))
    }

    /// The working picture of a tool for a cel: the cel's picture and the sprite's area together.
    /// The second value is the frame of the cel that has the picture, when the layer has a cel at `frame`.
    fn canvas(&self, call: &str, layer: usize, frame: u16) -> Res<(Canvas, Option<u16>)> {
        let sprite_area = Rect {
            x: 0,
            y: 0,
            w: i32::from(self.sprite.width),
            h: i32::from(self.sprite.height),
        };
        let cels = &self.sprite.layers[layer].cels;
        let owner = if cels.contains_key(&frame) {
            Some(self.owner(layer, frame)?)
        } else {
            None
        };
        let placed = owner.and_then(|owner| match &cels[&owner] {
            Cel {
                x,
                y,
                content: CelContent::Image(image),
                ..
            } => Some((i32::from(*x), i32::from(*y), image)),
            _ => None,
        });
        let area = match &placed {
            Some((x, y, image)) => Rect {
                x: *x,
                y: *y,
                w: image.width() as i32,
                h: image.height() as i32,
            }
            .union(&sprite_area),
            None => sprite_area,
        };
        if i64::from(area.w) * i64::from(area.h) > MAX_CANVAS_PIXELS {
            return Err(format!(
                "{call}: the cel and the sprite together are {}x{} pixels, and that is too large for a tool",
                area.w, area.h
            ));
        }
        let mut pixels = vec![0u32; area.w as usize * area.h as usize];
        if let Some((x, y, image)) = placed {
            let (left, top) = ((x - area.x) as usize, (y - area.y) as usize);
            let width = image.width() as usize;
            for (row, line) in image.data().chunks_exact(width * 4).enumerate() {
                let start = (top + row) * area.w as usize + left;
                for (target, pixel) in pixels[start..start + width].iter_mut().zip(line.as_chunks::<4>().0) {
                    *target = u32::from_le_bytes(*pixel);
                }
            }
        }
        let canvas = Canvas {
            x: area.x,
            y: area.y,
            width: area.w,
            height: area.h,
            pixels,
        };
        Ok((canvas, owner))
    }

    /// The picture that the flood fill reads, in sprite positions. LibreSprite uses the working picture
    /// when the cel is at (0, 0), and a picture of the sprite's size when the cel is at another place.
    /// `None`: the working picture itself.
    fn flood_pixels(&self, canvas: &Canvas, layer: usize, owner: Option<u16>) -> Option<(i32, i32, Vec<u32>)> {
        let cel = self.sprite.layers[layer].cels.get(&owner?)?;
        if cel.x == 0 && cel.y == 0 {
            return None;
        }
        let (width, height) = (i32::from(self.sprite.width), i32::from(self.sprite.height));
        let mut pixels = vec![0u32; width as usize * height as usize];
        for y in 0..height {
            let from = ((y - canvas.y) * canvas.width - canvas.x) as usize;
            pixels[(y * width) as usize..((y + 1) * width) as usize].copy_from_slice(&canvas.pixels[from..from + width as usize]);
        }
        Some((width, height, pixels))
    }

    /// The position and the picture of each cel, for an undo step.
    fn cel_records(&self, with_images: bool) -> Vec<CelUndo> {
        let mut records = Vec::new();
        for (layer, &uid) in self.sprite.layers.iter().zip(&self.uids) {
            for (&frame, cel) in &layer.cels {
                let image = match &cel.content {
                    CelContent::Image(image) if with_images => Some((image.clone(), cel.indexes.clone())),
                    _ => None,
                };
                records.push(CelUndo {
                    uid,
                    frame,
                    x: cel.x,
                    y: cel.y,
                    image,
                });
            }
        }
        records
    }
}

impl Session {
    /// `base_dir` is the folder for a relative path. With `None`, a relative path is an error.
    pub fn new(base_dir: Option<PathBuf>, access: crate::access::Access) -> Self {
        Session {
            docs: Vec::new(),
            next_doc: 1,
            next_uid: 1,
            new_sprites: 0,
            tx_depth: 0,
            base_dir,
            access,
            output: String::new(),
            output_lost: 0,
            saved: Vec::new(),
            before: std::collections::HashMap::new(),
            notes: Vec::new(),
        }
    }

    // --- Output ---------------------------------------------------------------------------------------

    pub fn log(&mut self, text: &str) {
        if self.output.len() + text.len() + 1 > MAX_OUTPUT {
            self.output_lost += 1;
            return;
        }
        self.output.push_str(text);
        self.output.push('\n');
    }

    /// The console text of the run. A last line says how many lines the limit removed.
    pub fn take_output(&mut self) -> String {
        let mut output = std::mem::take(&mut self.output);
        if self.output_lost > 0 {
            output.push_str(&format!(
                "(The output limit is {MAX_OUTPUT} characters: {} more console.log calls are not shown.)\n",
                self.output_lost
            ));
            self.output_lost = 0;
        }
        output
    }

    // --- Paths ----------------------------------------------------------------------------------------

    pub fn resolve(&self, call: &str, path: &str) -> Res<PathBuf> {
        let full = paths::full(call, path, self.base_dir.as_deref())?;
        self.access.check(call, &full)?;
        Ok(full)
    }

    // --- Documents ------------------------------------------------------------------------------------

    fn doc(&self, id: u32) -> Res<&Doc> {
        self.docs
            .iter()
            .find(|doc| doc.id == id)
            .ok_or_else(|| "this sprite is closed".to_string())
    }

    fn doc_mut(&mut self, id: u32) -> Res<&mut Doc> {
        self.docs
            .iter_mut()
            .find(|doc| doc.id == id)
            .ok_or_else(|| "this sprite is closed".to_string())
    }

    fn active_mut(&mut self, call: &str) -> Res<&mut Doc> {
        self.docs.last_mut().ok_or_else(|| {
            format!("{call}: no sprite is open. Open one with app.open(path), or make one with command.NewFile({{width, height}}).")
        })
    }

    fn add(&mut self, sprite: Sprite, filename: String, has_file: bool) -> Res<u32> {
        let id = self.next_doc;
        if id > MAX_IDS.0 {
            return Err(format!(
                "this run opened or made {} sprites, and that is the limit of one run",
                MAX_IDS.0
            ));
        }
        self.next_doc += 1;
        let uids = sprite.layers.iter().map(|_| self.fresh_uid()).collect::<Res<Vec<u32>>>()?;
        self.docs.push(Doc {
            id,
            sprite,
            uids,
            filename,
            has_file,
            active_layer: 0,
            active_frame: 0,
            selection: None,
            undo: VecDeque::new(),
            undo_bytes: 0,
            tx_mark: None,
            auto_cel: None,
        });
        Ok(id)
    }

    fn fresh_uid(&mut self) -> Res<u32> {
        let uid = self.next_uid;
        if uid > MAX_IDS.1 {
            return Err(format!("this run made {} layers, and that is the limit of one run", MAX_IDS.1));
        }
        self.next_uid += 1;
        Ok(uid)
    }

    /// The picture of the active layer at the active frame, as sprite, layer and frame. `None`: there is none.
    pub fn active_image(&self) -> Option<(u32, u32, u16)> {
        let doc = self.docs.last()?;
        let uid = *doc.uids.get(doc.active_layer)?;
        let has_cel = doc.sprite.layers[doc.active_layer].cels.contains_key(&doc.active_frame);
        has_cel.then_some((doc.id, uid, doc.active_frame))
    }

    /// The numbers of the active layer and the active frame. With no open sprite, both are 0.
    pub fn active_numbers(&self) -> (usize, u16) {
        self.docs.last().map_or((0, 0), |doc| (doc.active_layer, doc.active_frame))
    }

    /// The sprite that the calls of `app` and `command` use: the one that was opened or made last.
    pub fn active(&self) -> Option<u32> {
        self.docs.last().map(|doc| doc.id)
    }

    /// Runs rules (JSON text, see [`crate::check`]) and gives the report as JSON text. With no `file` in the
    /// rules, the check is about the active sprite as it is now, saved or not.
    pub fn check(&self, rules: &str) -> Res<String> {
        let rules: serde_json::Value = serde_json::from_str(rules).map_err(|e| format!("app.check: the rules are not valid: {e}"))?;
        let load = |path: &str| -> Res<Sprite> {
            let full = self.resolve("app.check", path)?;
            read_sprite_file("app.check", &full)
        };
        let source = crate::check::Source {
            active: self.docs.last().map(|doc| &doc.sprite),
            load: &load,
        };
        let report = crate::check::run(&rules, &source).map_err(|e| format!("app.check: {e}"))?;
        Ok(report.json().to_string())
    }

    pub fn open(&mut self, path: &str) -> Res<u32> {
        let full = self.resolve("app.open", path)?;
        let sprite = read_sprite_file("app.open", &full)?;
        let name = shown(&full);
        for warning in &sprite.warnings {
            self.notes.push(format!("{name}: {warning}"));
        }
        self.add(sprite, name, true)
    }

    /// `background`: 0 is transparent, 1 is white, 2 is black.
    pub fn new_file(&mut self, width: i64, height: i64, background: u8) -> Res<u32> {
        let width = check_side("command.NewFile", "width", width)?;
        let height = check_side("command.NewFile", "height", height)?;
        let mut sprite = Sprite::new(width, height).map_err(|e| e.to_string())?;
        let mut image = Image::new(u32::from(width), u32::from(height)).map_err(|e| format!("command.NewFile: {e}"))?;
        let mut layer = Layer::new("Layer 1");
        if background != 0 {
            let value = if background == 1 { 255 } else { 0 };
            for pixel in image.data_mut().as_chunks_mut::<4>().0 {
                *pixel = [value, value, value, 255];
            }
            layer.name = "Background".into();
            layer.flags = LAYER_VISIBLE | LAYER_EDITABLE | LAYER_LOCK_MOVE | LAYER_BACKGROUND;
        }
        layer.cels.insert(0, Cel::new(0, 0, image));
        sprite.layers.push(layer);
        self.new_sprites += 1;
        let name = format!("Sprite-{:04}", self.new_sprites);
        self.add(sprite, name, false)
    }

    pub fn close(&mut self, id: u32) -> Res<()> {
        self.doc(id)?;
        self.docs.retain(|doc| doc.id != id);
        Ok(())
    }

    pub fn width(&self, id: u32) -> Res<u16> {
        Ok(self.doc(id)?.sprite.width)
    }

    pub fn height(&self, id: u32) -> Res<u16> {
        Ok(self.doc(id)?.sprite.height)
    }

    /// Changes the size of the canvas only: the pictures stay as they are.
    pub fn set_size(&mut self, id: u32, width: Option<i64>, height: Option<i64>) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let new_width = match width {
            Some(value) => check_side("sprite.width", "width", value)?,
            None => doc.sprite.width,
        };
        let new_height = match height {
            Some(value) => check_side("sprite.height", "height", value)?,
            None => doc.sprite.height,
        };
        let step = GeometryUndo {
            width: doc.sprite.width,
            height: doc.sprite.height,
            cels: Vec::new(),
            slices: doc.sprite.slices.clone(),
            selection: None,
        };
        doc.sprite.width = new_width;
        doc.sprite.height = new_height;
        doc.push(Undo::Geometry(Box::new(step)), in_transaction);
        Ok(())
    }

    pub fn filename(&self, id: u32) -> Res<String> {
        Ok(self.doc(id)?.filename.clone())
    }

    pub fn layer_count(&self, id: u32) -> Res<usize> {
        Ok(self.doc(id)?.sprite.layers.len())
    }

    pub fn frame_count(&self, id: u32) -> Res<usize> {
        Ok(self.doc(id)?.sprite.frames.len())
    }

    pub fn frame_duration(&self, id: u32, frame: usize) -> Res<u16> {
        let doc = self.doc(id)?;
        doc.sprite
            .frames
            .get(frame)
            .map(|f| f.duration_ms)
            .ok_or_else(|| "the frame does not exist".into())
    }

    pub fn active_layer(&self, id: u32) -> Res<usize> {
        Ok(self.doc(id)?.active_layer)
    }

    pub fn active_frame(&self, id: u32) -> Res<u16> {
        Ok(self.doc(id)?.active_frame)
    }

    /// The number of the layer at a place, or `None` when the sprite has no layer there.
    pub fn layer_uid(&self, id: u32, index: i64) -> Res<Option<u32>> {
        let doc = self.doc(id)?;
        Ok(usize::try_from(index).ok().and_then(|i| doc.uids.get(i).copied()))
    }

    pub fn layer_index(&self, id: u32, uid: u32) -> Res<usize> {
        self.doc(id)?.layer_index(uid)
    }

    // --- Layers and cels ------------------------------------------------------------------------------

    pub fn layer_name(&self, id: u32, uid: u32) -> Res<String> {
        let doc = self.doc(id)?;
        Ok(doc.sprite.layers[doc.layer_index(uid)?].name.clone())
    }

    pub fn set_layer_name(&mut self, id: u32, uid: u32, name: &str) -> Res<()> {
        let doc = self.doc_mut(id)?;
        let index = doc.layer_index(uid)?;
        doc.sprite.layers[index].name = name.to_string();
        Ok(())
    }

    pub fn layer_visible(&self, id: u32, uid: u32) -> Res<bool> {
        let doc = self.doc(id)?;
        Ok(doc.sprite.layers[doc.layer_index(uid)?].is_visible())
    }

    pub fn set_layer_visible(&mut self, id: u32, uid: u32, visible: bool) -> Res<()> {
        let doc = self.doc_mut(id)?;
        let index = doc.layer_index(uid)?;
        doc.sprite.layers[index].set_visible(visible);
        Ok(())
    }

    pub fn has_cel(&self, id: u32, uid: u32, frame: i64) -> Res<bool> {
        let doc = self.doc(id)?;
        let index = doc.layer_index(uid)?;
        Ok(u16::try_from(frame).is_ok_and(|frame| doc.sprite.layers[index].cels.contains_key(&frame)))
    }

    /// Makes an empty cel of the sprite's size. A frame that has a cel keeps it.
    pub fn create_cel(&mut self, id: u32, uid: u32, frame: i64) -> Res<u16> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let index = doc.layer_index(uid)?;
        let frames = doc.sprite.frames.len();
        let Some(frame) = u16::try_from(frame).ok().filter(|&f| usize::from(f) < frames) else {
            return Err(format!(
                "createCel: frame {frame} does not exist. The sprite has frames 0 to {}.",
                frames - 1
            ));
        };
        if doc.sprite.layers[index].cels.contains_key(&frame) {
            if doc.auto_cel == Some((uid, frame)) {
                doc.auto_cel = None;
                // LibreSprite makes the cel here, so an undo must remove it.
                doc.push(Undo::Cels(Box::new((uid, vec![(frame, None)], None))), in_transaction);
            }
            return Ok(frame);
        }
        let image = Image::new(u32::from(doc.sprite.width), u32::from(doc.sprite.height)).map_err(|e| e.to_string())?;
        doc.sprite.layers[index].cels.insert(frame, Cel::new(0, 0, image));
        doc.push(Undo::NewCel { uid, frame }, in_transaction);
        Ok(frame)
    }

    pub fn cel_position(&self, id: u32, uid: u32, frame: u16) -> Res<(i16, i16)> {
        let doc = self.doc(id)?;
        let index = doc.layer_index(uid)?;
        let cel = doc.sprite.layers[index]
            .cels
            .get(&frame)
            .ok_or("this cel is no longer in the sprite")?;
        Ok((cel.x, cel.y))
    }

    /// Moves a cel. Linked cels are one cel in more than one frame and have one position, so each of them moves.
    pub fn set_cel_position(&mut self, id: u32, uid: u32, frame: u16, x: Option<i64>, y: Option<i64>) -> Res<()> {
        let doc = self.doc_mut(id)?;
        let index = doc.layer_index(uid)?;
        let cel = doc.sprite.layers[index]
            .cels
            .get(&frame)
            .ok_or("this cel is no longer in the sprite")?;
        let place =
            |value: i64| i16::try_from(value).map_err(|_| format!("a cel position is from -32768 to 32767, and {value} is outside"));
        let x = x.map_or(Ok(cel.x), place)?;
        let y = y.map_or(Ok(cel.y), place)?;
        let owner = doc.owner(index, frame)?;
        let mut frames = doc.linked(index, owner);
        frames.push(owner);
        for frame in frames {
            if let Some(cel) = doc.sprite.layers[index].cels.get_mut(&frame) {
                (cel.x, cel.y) = (x, y);
            }
        }
        Ok(())
    }

    // --- Pictures -------------------------------------------------------------------------------------

    pub fn image_size(&self, id: u32, uid: u32, frame: u16) -> Res<(u32, u32)> {
        let image = self.doc(id)?.image(uid, frame)?;
        Ok((image.width(), image.height()))
    }

    pub fn get_pixel(&self, id: u32, uid: u32, frame: u16, x: i64, y: i64) -> Res<u32> {
        let image = self.doc(id)?.image(uid, frame)?;
        let inside = x >= 0 && y >= 0 && x < i64::from(image.width()) && y < i64::from(image.height());
        if !inside {
            return Err(format!(
                "getPixel({x}, {y}) is outside the image: x is from 0 to {}, y is from 0 to {}",
                image.width() - 1,
                image.height() - 1
            ));
        }
        Ok(u32::from_le_bytes(image.get(x as u32, y as u32).unwrap_or_default()))
    }

    /// A write outside the picture does nothing, as in LibreSprite.
    pub fn put_pixel(&mut self, id: u32, uid: u32, frame: u16, x: i64, y: i64, color: u32) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let (owner, image) = doc.image_mut(uid, frame)?;
        if x < 0 || y < 0 || x >= i64::from(image.width()) || y >= i64::from(image.height()) {
            return Ok(());
        }
        let (x, y) = (x as u32, y as u32);
        let image = Arc::make_mut(image);
        let old = image.get(x, y).unwrap_or_default();
        image.put(x, y, color.to_le_bytes());
        doc.push(
            Undo::Pixel {
                uid,
                frame: owner,
                x: x as u16,
                y: y as u16,
                old,
            },
            in_transaction,
        );
        Ok(())
    }

    pub fn image_data(&self, id: u32, uid: u32, frame: u16) -> Res<Vec<u8>> {
        Ok(self.doc(id)?.image(uid, frame)?.data().to_vec())
    }

    /// The pixels of a cel's picture as text, for `image.grid()`. Positions are in the picture, not in the sprite.
    pub fn image_grid(&self, id: u32, uid: u32, frame: u16, at: (i64, i64), size: (Option<i64>, Option<i64>)) -> Res<String> {
        let doc = self.doc(id)?;
        let layer = doc.layer_index(uid)?;
        let cel = &doc.sprite.layers[layer].cels[&doc.owner(layer, frame)?];
        let what = format!(
            "frame {frame}, the image of layer {layer} \"{}\" (the image is at ({}, {}) in the sprite)",
            doc.sprite.layers[layer].name, cel.x, cel.y
        );
        crate::view::image_grid_text(doc.image(uid, frame)?, at.0, at.1, size.0, size.1, &what)
    }

    fn replace_image(&mut self, id: u32, uid: u32, frame: u16, new: Image) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let (owner, image) = doc.image_mut(uid, frame)?;
        let old = std::mem::replace(image, Arc::new(new));
        doc.push(Undo::Image(Box::new((uid, owner, old))), in_transaction);
        Ok(())
    }

    pub fn put_image_data(&mut self, id: u32, uid: u32, frame: u16, bytes: &[u8]) -> Res<()> {
        let (width, height) = self.image_size(id, uid, frame)?;
        let expected = width as usize * height as usize * 4;
        if bytes.len() != expected {
            return Err(format!(
                "putImageData: the array has {} bytes. The image is {width}x{height} pixels, so it needs {expected} bytes (4 for each pixel: red, green, blue, alpha).",
                bytes.len()
            ));
        }
        let new = Image::from_rgba(width, height, bytes.to_vec()).map_err(|e| e.to_string())?;
        self.replace_image(id, uid, frame, new)
    }

    pub fn clear(&mut self, id: u32, uid: u32, frame: u16, color: u32) -> Res<()> {
        let (width, height) = self.image_size(id, uid, frame)?;
        let mut new = Image::new(width, height).map_err(|e| e.to_string())?;
        if color != 0 {
            let pixel = color.to_le_bytes();
            for target in new.data_mut().as_chunks_mut::<4>().0 {
                *target = pixel;
            }
        }
        self.replace_image(id, uid, frame, new)
    }

    // --- Selection ------------------------------------------------------------------------------------

    pub fn selection(&self, id: u32) -> Res<Option<&Selection>> {
        Ok(self.doc(id)?.selection.as_ref())
    }

    /// Sets the selection. Each change is one undo step.
    pub fn set_selection(&mut self, id: u32, selection: Option<Selection>) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let selection = selection.filter(|s| s.width > 0 && s.height > 0);
        // LibreSprite makes an undo step also when there was no selection and there is none now.
        let old = std::mem::replace(&mut doc.selection, selection);
        doc.push(Undo::Selection(Box::new(old)), in_transaction);
        Ok(())
    }

    pub fn select_all(&mut self, id: u32) -> Res<()> {
        let doc = self.doc(id)?;
        let all = Selection {
            x: 0,
            y: 0,
            width: i32::from(doc.sprite.width),
            height: i32::from(doc.sprite.height),
            bits: None,
        };
        self.set_selection(id, Some(all))
    }

    // --- Tools ----------------------------------------------------------------------------------------

    /// A paint tool of LibreSprite on a cel of the active sprite: one undo step.
    ///
    /// As in LibreSprite, the cel's picture is afterwards as small as its visible pixels on a layer that
    /// is not a background, and a cel with no visible pixel goes away.
    pub fn paint(&mut self, call: &str, mut job: PaintJob) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.active_mut(call)?;
        let (index, frame) = doc.tool_target(call, job.layer, job.frame, true)?;
        let background = doc.sprite.layers[index].is_background();
        let uid = doc.uids[index];
        let (source, owner) = doc.canvas(call, index, frame)?;

        // The ink: how it changes a pixel, and its two colours.
        let front = job.color.unwrap_or(FOREGROUND);
        let default_ink = if job.tool == PaintTool::Eraser {
            InkKind::Eraser
        } else {
            InkKind::Paint
        };
        let (proc, mut color, second) = match job.ink.unwrap_or(default_ink) {
            InkKind::Paint => {
                let opaque = job.opacity == 255 && front >> 24 == 255;
                let proc = if opaque { InkProc::Copy } else { InkProc::Transparent };
                (proc, front, BACKGROUND)
            }
            InkKind::PaintFg => (InkProc::Transparent, front, front),
            InkKind::PaintBg => (InkProc::Transparent, BACKGROUND, BACKGROUND),
            InkKind::PaintCopy => (InkProc::Copy, front, BACKGROUND),
            InkKind::PaintLockAlpha => (InkProc::LockAlpha, front, BACKGROUND),
            InkKind::Eraser => {
                // A background layer gets the colour behind, and another layer becomes transparent.
                let clear = if background { BACKGROUND } else { 0 };
                let proc = if job.opacity == 255 {
                    InkProc::Copy
                } else if background {
                    InkProc::Transparent
                } else {
                    InkProc::Merge
                };
                (proc, clear, clear)
            }
            InkKind::ReplaceFgWithBg => (InkProc::Replace, front, BACKGROUND),
            InkKind::ReplaceBgWithFg => (InkProc::Replace, BACKGROUND, front),
        };
        if proc == InkProc::Copy && background {
            color |= 0xFF00_0000;
        }

        let mut target = source.pixels.clone();
        let valid = {
            let mut painter = Painter {
                source: &source,
                target: &mut target,
                mask: doc.selection.as_ref(),
                proc,
                color,
                second,
                opacity: job.opacity,
                brush: job.brush.bounds(),
                valid: vec![false; source.pixels.len()],
            };
            let mut shape = Shape::Brush(&mut job.brush);
            let points = &job.points;
            let corners = || (points.first().copied(), points.get(1).copied());
            match job.tool {
                PaintTool::Pencil | PaintTool::Eraser => tools::freehand(&mut painter, &mut shape, points, false),
                PaintTool::Contour => tools::freehand(&mut painter, &mut shape, points, true),
                PaintTool::Line => {
                    painter.step(points);
                    tools::join_lines(&mut painter, &mut shape, points, false);
                }
                PaintTool::Rectangle => {
                    if let (Some(a), Some(b)) = corners() {
                        tools::rectangle(&mut painter, &mut shape, a, b, job.filled);
                    }
                }
                PaintTool::Ellipse => {
                    if let (Some(a), Some(b)) = corners() {
                        tools::ellipse_tool(&mut painter, &mut shape, a, b, job.filled);
                    }
                }
                PaintTool::Fill => {
                    if let Some(start) = points.first() {
                        let flood = doc.flood_pixels(&source, index, owner);
                        let (width, height, pixels) = match &flood {
                            Some((width, height, pixels)) => (*width, *height, pixels.as_slice()),
                            None => (source.width, source.height, source.pixels.as_slice()),
                        };
                        let bounds = Rect {
                            x: 0,
                            y: 0,
                            w: width.min(i32::from(doc.sprite.width)),
                            h: height.min(i32::from(doc.sprite.height)),
                        };
                        let picture = FloodSource { width, height, pixels };
                        painter.validate(bounds);
                        tools::flood_fill(
                            &picture,
                            doc.selection.as_ref(),
                            (start.x, start.y),
                            bounds,
                            job.tolerance,
                            job.contiguous,
                            &mut painter,
                        );
                    }
                }
            }
            painter.valid
        };
        let patch = changed_areas(&valid, &source, &target);

        // The part of the working picture that becomes the cel's picture.
        let kept = if background {
            let layer = &doc.sprite.layers[index];
            match owner.and_then(|owner| layer.cel_image(owner)) {
                Some((cel, image)) => Some(Rect {
                    x: i32::from(cel.x) - source.x,
                    y: i32::from(cel.y) - source.y,
                    w: image.width() as i32,
                    h: image.height() as i32,
                }),
                None => Some(Rect {
                    x: 0,
                    y: 0,
                    w: source.width,
                    h: source.height,
                }),
            }
        } else {
            visible_area(&target, source.width)
        };
        let new_cel = match kept {
            None => None,
            Some(area) => {
                let place = |value: i32| {
                    i16::try_from(value).map_err(|_| format!("{call}: the cel would be more than 32767 pixels from the sprite"))
                };
                let (x, y) = (place(source.x + area.x)?, place(source.y + area.y)?);
                let old = owner.and_then(|owner| doc.sprite.layers[index].cels.get(&owner));
                let unchanged = target == source.pixels;
                let same_picture = match old {
                    Some(Cel {
                        x: old_x,
                        y: old_y,
                        content: CelContent::Image(image),
                        ..
                    }) => unchanged && (*old_x, *old_y) == (x, y) && (image.width() as i32, image.height() as i32) == (area.w, area.h),
                    _ => false,
                };
                let content = match old {
                    Some(old) if same_picture => old.content.clone(),
                    _ => {
                        let mut data = Vec::with_capacity(area.w as usize * area.h as usize * 4);
                        for row in area.y..area.y + area.h {
                            let start = (row * source.width + area.x) as usize;
                            for pixel in &target[start..start + area.w as usize] {
                                data.extend_from_slice(&pixel.to_le_bytes());
                            }
                        }
                        let image = Image::from_rgba(area.w as u32, area.h as u32, data).map_err(|e| format!("{call}: {e}"))?;
                        CelContent::Image(Arc::new(image))
                    }
                };
                Some(match old {
                    None => Cel {
                        x,
                        y,
                        ..Cel::with_content(content)
                    },
                    Some(old) => {
                        let mut cel = Cel {
                            x,
                            y,
                            content,
                            ..old.clone()
                        };
                        // The picture starts at another place of the indexes that the file had.
                        if let Some(indexes) = &mut cel.indexes {
                            indexes.x += i32::from(x) - i32::from(old.x);
                            indexes.y += i32::from(y) - i32::from(old.y);
                        }
                        cel
                    }
                })
            }
        };

        // The cel with the picture, and each cel that shows that picture through a link.
        let owner = owner.unwrap_or(frame);
        let linked = doc.linked(index, owner);
        let layer = &mut doc.sprite.layers[index];
        let mut before = vec![(owner, layer.cels.get(&owner).cloned())];
        for &at in &linked {
            before.push((at, layer.cels.get(&at).cloned()));
        }
        let placed = new_cel.as_ref().map(|cel| (i32::from(cel.x), i32::from(cel.y)));
        match new_cel {
            Some(cel) => {
                for at in &linked {
                    if let Some(link) = layer.cels.get_mut(at) {
                        link.x = cel.x;
                        link.y = cel.y;
                    }
                }
                layer.cels.insert(owner, cel);
            }
            None => {
                layer.cels.remove(&owner);
                for at in &linked {
                    layer.cels.remove(at);
                }
            }
        }
        if doc.auto_cel == Some((uid, owner)) {
            doc.auto_cel = None;
            // LibreSprite had no cel here before the tool, so an undo must leave none.
            for entry in before.iter_mut().filter(|entry| entry.0 == owner) {
                entry.1 = None;
            }
        }
        doc.push(
            Undo::Cels(Box::new((uid, before, placed.map(|(x, y)| (patch, x, y))))),
            in_transaction,
        );
        Ok(())
    }

    /// A selection tool of LibreSprite on a sprite: one undo step.
    pub fn select_tool(&mut self, id: u32, call: &str, job: SelectJob) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.doc_mut(id)?;
        let wand = job.kind == SelectKind::MagicWand;
        let (index, frame) = doc.tool_target(call, job.layer, job.frame, wand)?;
        let sprite = (i32::from(doc.sprite.width), i32::from(doc.sprite.height));
        let old = if job.mode == SelectMode::Replace {
            None
        } else {
            doc.selection.as_ref()
        };
        let subtract = job.mode == SelectMode::Subtract;
        let new = if wand {
            let (source, owner) = doc.canvas(call, index, frame)?;
            let mut builder = MaskBuilder::new(old, sprite, (source.width, source.height), subtract).map_err(|e| format!("{call}: {e}"))?;
            if let Some(start) = job.points.first() {
                let flood = doc.flood_pixels(&source, index, owner);
                let (width, height, pixels) = match &flood {
                    Some((width, height, pixels)) => (*width, *height, pixels.as_slice()),
                    None => (source.width, source.height, source.pixels.as_slice()),
                };
                let bounds = Rect {
                    x: 0,
                    y: 0,
                    w: width.min(sprite.0),
                    h: height.min(sprite.1),
                };
                let picture = FloodSource { width, height, pixels };
                tools::flood_fill(
                    &picture,
                    None,
                    (start.x, start.y),
                    bounds,
                    job.tolerance,
                    job.contiguous,
                    &mut builder,
                );
            }
            builder.finish()
        } else {
            let mut builder = MaskBuilder::new(old, sprite, sprite, subtract).map_err(|e| format!("{call}: {e}"))?;
            if job.kind == SelectKind::Polygon {
                tools::fill_lines(&mut builder, &mut Shape::Pixel, &tools::polygon_stroke(&job.points));
            } else {
                tools::fill_lines(&mut builder, &mut Shape::Pixel, &job.points);
            }
            builder.finish()
        };
        let old = std::mem::replace(&mut doc.selection, new);
        doc.push(Undo::Selection(Box::new(old)), in_transaction);
        Ok(())
    }

    // --- Commands -------------------------------------------------------------------------------------

    /// A new layer above the active layer, or at the top. It becomes the active layer.
    /// It has an empty cel at the active frame: LibreSprite gives it no cel.
    pub fn new_layer(&mut self, name: Option<&str>, top: bool) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let uid = self.fresh_uid()?;
        let doc = self.active_mut("command.NewLayer")?;
        if doc.sprite.layers.len() >= usize::from(u16::MAX) {
            return Err("command.NewLayer: the sprite has the largest number of layers".into());
        }
        let name = match name.filter(|n| !n.is_empty()) {
            Some(name) => name.to_string(),
            None => {
                // LibreSprite's rule: one more than the largest number of a layer with the name "Layer N".
                let largest = doc
                    .sprite
                    .layers
                    .iter()
                    .filter_map(|layer| layer.name.strip_prefix("Layer "))
                    .map(strtol)
                    .fold(0, i64::max);
                format!("Layer {}", largest + 1)
            }
        };
        let mut layer = Layer::new(&name);
        let image = Image::new(u32::from(doc.sprite.width), u32::from(doc.sprite.height)).map_err(|e| e.to_string())?;
        layer.cels.insert(doc.active_frame, Cel::new(0, 0, image));
        let count = doc.sprite.layers.len();
        let at = if top || count == 0 {
            count
        } else {
            (doc.active_layer + 1).min(count)
        };
        doc.sprite.insert_layer(at, layer, !top && count > 0);
        doc.uids.insert(at, uid);
        let old = doc.active_layer;
        doc.active_layer = at;
        doc.auto_cel = Some((uid, doc.active_frame));
        doc.push(
            Undo::NewLayer {
                uid,
                active_layer: old as u32,
            },
            in_transaction,
        );
        Ok(())
    }

    /// A new frame after the active frame, with a copy of each cel of the active frame. It becomes the active frame.
    pub fn new_frame(&mut self) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.active_mut("command.NewFrame")?;
        if doc.sprite.frames.len() >= usize::from(u16::MAX) {
            return Err("command.NewFrame: the sprite has the largest number of frames".into());
        }
        let source = doc.active_frame;
        let at = source + 1;
        doc.insert_frame(at, source);
        // LibreSprite copies a cel of a background layer onto the background colour, and its copy leaves
        // out each pixel with the value 0. Only `putPixel` can put such a pixel on a background layer.
        for layer in doc.sprite.layers.iter_mut().filter(|layer| layer.is_background()) {
            if let Some(Cel {
                content: CelContent::Image(image),
                ..
            }) = layer.cels.get_mut(&at)
                && image.data().as_chunks::<4>().0.contains(&[0; 4])
            {
                for pixel in Arc::make_mut(image).data_mut().as_chunks_mut::<4>().0 {
                    if *pixel == [0; 4] {
                        *pixel = BACKGROUND.to_le_bytes();
                    }
                }
            }
        }
        doc.active_frame = at;
        doc.push(
            Undo::NewFrame {
                frame: at,
                active_frame: source,
            },
            in_transaction,
        );
        Ok(())
    }

    /// Makes the sprite as large as the selection. Returns false when nothing is selected.
    pub fn crop_sprite(&mut self) -> Res<bool> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.active_mut("command.CropSprite")?;
        let Some(selection) = doc.selection.clone() else { return Ok(false) };
        let width = check_side("command.CropSprite", "width", i64::from(selection.width))?;
        let height = check_side("command.CropSprite", "height", i64::from(selection.height))?;
        let moved = |value: i16, by: i32| {
            i16::try_from(i32::from(value) - by)
                .map_err(|_| "command.CropSprite: a cel would be more than 32767 pixels from the sprite".to_string())
        };
        // Check each cel first, so that an error changes nothing.
        for layer in &doc.sprite.layers {
            for cel in layer.cels.values() {
                moved(cel.x, selection.x)?;
                moved(cel.y, selection.y)?;
            }
        }
        let step = GeometryUndo {
            width: doc.sprite.width,
            height: doc.sprite.height,
            cels: doc.cel_records(false),
            slices: doc.sprite.slices.clone(),
            selection: Some(doc.selection.clone()),
        };
        for layer in &mut doc.sprite.layers {
            for cel in layer.cels.values_mut() {
                cel.x = moved(cel.x, selection.x)?;
                cel.y = moved(cel.y, selection.y)?;
            }
        }
        for key in doc.sprite.slices.iter_mut().flat_map(|slice| &mut slice.keys) {
            key.x = key.x.saturating_sub(selection.x);
            key.y = key.y.saturating_sub(selection.y);
        }
        doc.sprite.width = width;
        doc.sprite.height = height;
        doc.selection = Some(Selection { x: 0, y: 0, ..selection });
        doc.push(Undo::Geometry(Box::new(step)), in_transaction);
        Ok(true)
    }

    /// Changes the size of the sprite and of each picture with the nearest neighbour. 0 keeps a side.
    pub fn sprite_size(&mut self, width: i64, height: i64) -> Res<()> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.active_mut("command.SpriteSize")?;
        let (old_width, old_height) = (i32::from(doc.sprite.width), i32::from(doc.sprite.height));
        let new_width = i32::from(if width == 0 {
            doc.sprite.width
        } else {
            check_side("command.SpriteSize", "width", width)?
        });
        let new_height = i32::from(if height == 0 {
            doc.sprite.height
        } else {
            check_side("command.SpriteSize", "height", height)?
        });
        let scale_x = |value: i32| (i64::from(value) * i64::from(new_width) / i64::from(old_width)) as i32;
        let scale_y = |value: i32| (i64::from(value) * i64::from(new_height) / i64::from(old_height)) as i32;

        // LibreSprite changes the hidden colours of each picture first, and that change stays after an undo.
        for layer in &mut doc.sprite.layers {
            for cel in layer.cels.values_mut() {
                if let CelContent::Image(image) = &mut cel.content {
                    fix_transparent_colors(Arc::make_mut(image));
                }
            }
        }
        let step = GeometryUndo {
            width: doc.sprite.width,
            height: doc.sprite.height,
            cels: doc.cel_records(true),
            slices: doc.sprite.slices.clone(),
            selection: Some(doc.selection.clone()),
        };
        // Make each new picture first, so that an error changes nothing but the hidden colours.
        let mut changes = Vec::new();
        for (index, layer) in doc.sprite.layers.iter().enumerate() {
            for (&frame, cel) in &layer.cels {
                let place = |value: i32| {
                    i16::try_from(value)
                        .map_err(|_| "command.SpriteSize: a cel would be more than 32767 pixels from the sprite".to_string())
                };
                let x = place(scale_x(i32::from(cel.x)))?;
                let y = place(scale_y(i32::from(cel.y)))?;
                let image = match &cel.content {
                    CelContent::Image(image) => {
                        let w = scale_x(image.width() as i32).max(1) as u32;
                        let h = scale_y(image.height() as i32).max(1) as u32;
                        let indexes = cel
                            .indexes
                            .as_ref()
                            .map(|old| resize_indexes(old, (image.width(), image.height()), (w, h)));
                        Some((
                            resize_nearest(image, w, h).map_err(|e| format!("command.SpriteSize: {e}"))?,
                            indexes,
                        ))
                    }
                    CelContent::Link(_) => None,
                };
                changes.push((index, frame, x, y, image));
            }
        }
        for (index, frame, x, y, image) in changes {
            if let Some(cel) = doc.sprite.layers[index].cels.get_mut(&frame) {
                cel.x = x;
                cel.y = y;
                if let Some((image, indexes)) = image {
                    cel.content = CelContent::Image(Arc::new(image));
                    cel.indexes = indexes;
                }
            }
        }
        for key in doc.sprite.slices.iter_mut().flat_map(|slice| &mut slice.keys) {
            (key.x, key.width) = scale_range(key.x, key.width, old_width, new_width);
            (key.y, key.height) = scale_range(key.y, key.height, old_height, new_height);
            if let Some((x, y, width, height)) = &mut key.center {
                (*x, *width) = scale_range(*x, *width, old_width, new_width);
                (*y, *height) = scale_range(*y, *height, old_height, new_height);
            }
            if let Some((x, y)) = &mut key.pivot {
                *x = scale_range(*x, 0, old_width, new_width).0;
                *y = scale_range(*y, 0, old_height, new_height).0;
            }
        }
        if let Some(selection) = doc.selection.take() {
            let across = scale_span(selection.x, selection.width, old_width, new_width);
            let down = scale_span(selection.y, selection.height, old_height, new_height);
            match &selection.bits {
                None => {
                    if let (Some((x, width)), Some((y, height))) = (across, down) {
                        doc.selection = Some(Selection {
                            x,
                            y,
                            width,
                            height,
                            bits: None,
                        });
                    }
                }
                Some(bits) => doc.selection = scale_mask(&selection, bits, (old_width, old_height), (new_width, new_height)),
            }
        }
        doc.sprite.width = new_width as u16;
        doc.sprite.height = new_height as u16;
        doc.push(Undo::Geometry(Box::new(step)), in_transaction);
        Ok(())
    }

    /// 0 is RGB, 1 is grey-scale, 2 is indexed: the numbers of `ColorMode` in a script.
    pub fn color_mode(&self, id: u32) -> Res<u8> {
        Ok(match self.doc(id)?.sprite.color_mode {
            ColorMode::Rgb => 0,
            ColorMode::Greyscale => 1,
            ColorMode::Indexed => 2,
        })
    }

    /// The next save of the active sprite is an RGB file. Returns false when it is an RGB sprite already.
    pub fn to_rgb(&mut self) -> Res<bool> {
        let in_transaction = self.tx_depth > 0;
        let doc = self.active_mut("command.ChangePixelFormat")?;
        if doc.sprite.color_mode == ColorMode::Rgb {
            return Ok(false);
        }
        let old = std::mem::replace(&mut doc.sprite.color_mode, ColorMode::Rgb);
        doc.push(Undo::ColorMode(old), in_transaction);
        Ok(true)
    }

    /// Puts the last step back. Returns false when there is no step.
    pub fn undo(&mut self) -> bool {
        let Some(doc) = self.docs.last_mut() else { return false };
        // Inside a transaction, only the steps of that transaction can go back.
        if doc.tx_mark.is_some_and(|mark| doc.undo.len() <= mark) || (self.tx_depth > 0 && doc.tx_mark.is_none()) {
            return false;
        }
        match doc.pop() {
            Some(step) => {
                doc.revert(step);
                true
            }
            None => false,
        }
    }

    pub fn begin_transaction(&mut self) {
        self.tx_depth += 1;
    }

    /// Ends a transaction. When it is the outer one, its steps become one undo step, or go back after an error.
    pub fn end_transaction(&mut self, keep: bool) {
        self.tx_depth = self.tx_depth.saturating_sub(1);
        if self.tx_depth > 0 {
            return;
        }
        for doc in &mut self.docs {
            let Some(mark) = doc.tx_mark.take() else { continue };
            let mut steps = Vec::new();
            while doc.undo.len() > mark {
                if let Some(step) = doc.pop() {
                    steps.push(step);
                }
            }
            steps.reverse();
            if keep {
                if !steps.is_empty() {
                    doc.push(Undo::Group(steps.into_boxed_slice()), false);
                }
            } else {
                doc.revert(Undo::Group(steps.into_boxed_slice()));
            }
        }
    }

    // --- Files ----------------------------------------------------------------------------------------

    pub fn save(&mut self, id: u32) -> Res<()> {
        let doc = self.doc(id)?;
        if !doc.has_file {
            return Err(format!(
                "save(): this sprite has no file (\"{}\"). Use saveAs(path) with an absolute path.",
                doc.filename
            ));
        }
        let path = doc.filename.clone();
        self.write(id, "save()", &path, false)
    }

    pub fn save_as(&mut self, id: u32, path: &str, copy: bool) -> Res<()> {
        if path.is_empty() {
            if copy {
                return Err("saveAs(path, true): the copy needs a path".into());
            }
            return self.save(id);
        }
        self.write(id, "saveAs()", path, copy)
    }

    fn write(&mut self, id: u32, call: &str, path: &str, copy: bool) -> Res<()> {
        let full = self.resolve(call, path)?;
        let doc = self.doc(id)?;
        let extension = full.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let frames = doc.sprite.frames.len();
        let mut flat = Vec::new();
        // The files to write: a path and its bytes.
        let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
        let mut new_colors = Vec::new();
        match extension.as_str() {
            "png" => {
                let names = if frames == 1 {
                    vec![full.clone()]
                } else {
                    sequence_names(&full, frames)
                };
                for (frame, name) in names.into_iter().enumerate() {
                    let (image, opaque) = flatten_file(&doc.sprite, frame as u16).map_err(|e| format!("{call}: {e}"))?;
                    let bytes = if opaque {
                        png_io::write_png_rgb(&image)
                    } else {
                        png_io::write_png(&image)
                    };
                    files.push((name, bytes.map_err(|e| format!("{call}: {e}"))?));
                    if flat.len() < MAX_VIEW_FRAMES {
                        flat.push(image);
                    }
                }
            }
            "ase" | "aseprite" => {
                let file = ase::write_ase_file(&doc.sprite).map_err(|e| format!("{call}: {e}"))?;
                files.push((full.clone(), file.data));
                new_colors = file.new_colors;
                for frame in 0..frames.min(MAX_VIEW_FRAMES) {
                    flat.push(flatten_file(&doc.sprite, frame as u16).map_err(|e| format!("{call}: {e}"))?.0);
                }
            }
            "" => {
                return Err(format!(
                    "{call}: \"{}\" has no file type. End the name with .png or .ase.",
                    shown(&full)
                ));
            }
            other => {
                return Err(format!(
                    "{call}: the engine writes .png and .ase files, and \"{}\" is a .{other} file",
                    shown(&full)
                ));
            }
        }
        let layers = doc.sprite.layers.len();
        // The picture of the file as it was before this run wrote to it, for the change that the result shows.
        let mut earlier = None;
        for (name, _) in &files {
            let old = self.before.entry(name.clone()).or_insert_with(|| {
                let sprite = name.is_file().then(|| read_sprite_file(call, name).ok()).flatten()?;
                (sprite.frames.len() == 1)
                    .then(|| flatten_file(&sprite, 0).ok())
                    .flatten()
                    .map(|(image, _)| image)
            });
            if frames == 1 && files.len() == 1 {
                earlier = old.clone();
            }
        }
        for (name, bytes) in &files {
            std::fs::write(name, bytes).map_err(|e| format!("{call}: cannot write \"{}\": {}", shown(name), io_cause(&e)))?;
        }
        let first = shown(&files[0].0);
        if !new_colors.is_empty() {
            let doc = self.doc(id)?;
            let old_count = doc.sprite.palette.len();
            let transparent = usize::from(doc.sprite.transparent_index);
            let list: Vec<String> = (old_count..)
                .zip(&new_colors)
                .filter(|&(index, _)| index != transparent)
                .map(|(index, &color)| format!("{} at index {index}", ase::color_text(color)))
                .collect();
            let count = list.len();
            let more = if count > MAX_LISTED_COLORS {
                format!(" and {} more", count - MAX_LISTED_COLORS)
            } else {
                String::new()
            };
            self.notes.push(format!(
                "{first}: the palette has {count} new colour{}: {}{more}.",
                if count == 1 { "" } else { "s" },
                list[..count.min(MAX_LISTED_COLORS)].join(", ")
            ));
        }
        let written: Vec<String> = files.iter().map(|(name, _)| shown(name)).collect();
        if !copy {
            // The sprite now belongs to this file. For a sequence, that is its first file, as in LibreSprite.
            let doc = self.doc_mut(id)?;
            doc.filename = first;
            doc.has_file = true;
            doc.sprite.palette.extend(new_colors);
        }
        self.remember(written, flat, frames, layers, earlier);
        Ok(())
    }

    /// Keeps the picture of a saved sprite for the result of the run. Files with the same picture share one entry.
    fn remember(&mut self, paths: Vec<String>, frames: Vec<Image>, total_frames: usize, layers: usize, before: Option<Image>) {
        for saved in &mut self.saved {
            saved.paths.retain(|path| !paths.contains(path));
        }
        self.saved.retain(|saved| !saved.paths.is_empty());
        match self
            .saved
            .iter_mut()
            .find(|saved| saved.frames == frames && saved.total_frames == total_frames)
        {
            Some(same) => {
                same.paths.extend(paths);
                same.layers = same.layers.max(layers);
                same.before = same.before.take().or(before);
            }
            None => self.saved.push(Saved {
                paths,
                frames,
                total_frames,
                layers,
                before,
            }),
        }
    }

    /// A copy of a sprite, for a picture or a text grid.
    pub fn sprite(&self, id: u32) -> Res<&Sprite> {
        Ok(&self.doc(id)?.sprite)
    }
}

/// Reads a PNG file or an `.ase` file as a sprite. The content says which type the file has, not the name.
pub fn read_sprite_file(call: &str, path: &Path) -> Res<Sprite> {
    let shown = shown(path);
    let bytes = std::fs::read(path).map_err(|e| format!("{call}: cannot read \"{shown}\": {}", io_cause(&e)))?;
    if bytes.starts_with(b"\x89PNG") {
        let (image, has_alpha) = png_io::read_png_alpha(&bytes).map_err(|e| format!("{call}: \"{shown}\": {e}"))?;
        let (width, height) = (image.width() as u16, image.height() as u16);
        let mut sprite = Sprite::new(width, height).map_err(|e| e.to_string())?;
        // LibreSprite opens a picture with no transparency as a background layer.
        let mut layer = Layer::new(if has_alpha { "Layer" } else { "Background" });
        if !has_alpha {
            layer.flags = LAYER_VISIBLE | LAYER_EDITABLE | LAYER_LOCK_MOVE | LAYER_BACKGROUND;
        }
        layer.cels.insert(0, Cel::new(0, 0, image));
        sprite.layers.push(layer);
        Ok(sprite)
    } else if bytes.len() >= 6 && bytes[4..6] == [0xE0, 0xA5] {
        ase::read_ase(&bytes).map_err(|e| format!("{call}: \"{shown}\": {e}"))
    } else {
        Err(format!(
            "{call}: \"{shown}\" is not a PNG file and not an .ase file. The engine opens these two types."
        ))
    }
}

/// The file names of a sprite with frames in a one-picture format, by LibreSprite's rule: the number at the end
/// of the name is the number of the first frame, and its digits give the least width. With no number, the
/// files are `name1`, `name2`, and so on.
pub fn sequence_names(path: &Path, frames: usize) -> Vec<PathBuf> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let digits = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (title, start, width) = if digits == 0 {
        (stem, 1, 1)
    } else {
        let (title, number) = stem.split_at(stem.len() - digits);
        (title, number.parse::<u64>().unwrap_or(1), digits)
    };
    (0..frames as u64)
        .map(|frame| path.with_file_name(format!("{title}{:0width$}.{extension}", start + frame)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_names_follow_the_number_at_the_end() {
        let names = |path: &str, frames| -> Vec<String> { sequence_names(Path::new(path), frames).iter().map(|p| shown(p)).collect() };
        assert_eq!(names("/a/walk.png", 2), ["/a/walk1.png", "/a/walk2.png"]);
        assert_eq!(names("/a/walk_08.png", 3), ["/a/walk_08.png", "/a/walk_09.png", "/a/walk_10.png"]);
        assert_eq!(names("/a/c099.png", 2), ["/a/c099.png", "/a/c100.png"]);
        assert_eq!(names("/a/copy2-3.png", 2), ["/a/copy2-3.png", "/a/copy2-4.png"]);
        assert_eq!(names("/a/z0.png", 2), ["/a/z0.png", "/a/z1.png"]);
    }

    #[test]
    fn strtol_reads_as_c_does() {
        assert_eq!(strtol("7"), 7);
        assert_eq!(strtol(" 12x"), 12);
        assert_eq!(strtol("-3"), -3);
        assert_eq!(strtol("x"), 0);
        assert_eq!(strtol(""), 0);
    }

    #[test]
    fn a_selection_scales_as_libresprite_scales_its_mask() {
        // Measured in LibreSprite: (1, 1, 2, 1) in a 4x3 sprite becomes (2, 2, 4, 2) in an 8x6 sprite.
        assert_eq!(scale_span(1, 2, 4, 8), Some((2, 4)));
        assert_eq!(scale_span(1, 1, 3, 6), Some((2, 2)));
    }

    #[test]
    fn hidden_colours_take_the_mean_of_the_visible_pixels_around() {
        // Measured in LibreSprite: the transparent pixel at (2, 0) of this picture becomes (23, 6, 7, 0).
        let mut image = Image::new(4, 3).unwrap();
        for y in 0..3u32 {
            for x in 0..4u32 {
                if (x + y) % 3 != 2 {
                    image.put(x, y, [(10 * x + 1) as u8, (10 * y + 1) as u8, 7, 255]);
                }
            }
        }
        fix_transparent_colors(&mut image);
        assert_eq!(image.get(2, 0), Some([23, 6, 7, 0]));
        assert_eq!(image.get(1, 1), Some([11, 11, 7, 0]));
        assert_eq!(image.get(0, 2), Some([6, 16, 7, 0]));
        assert_eq!(image.get(3, 2), Some([24, 14, 7, 0]));
    }
}
