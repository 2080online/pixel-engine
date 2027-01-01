// pixel-engine: this file follows LibreSprite's `src/app/tools` (GPL-2.0-only), and `src/doc`, `src/base` and `src/gfx` (MIT).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// The line, ellipse and flood fill code came to LibreSprite from Allegro 4 (gift-ware), and the polygon fill
// from the GD library. Their credits and the GD notice are in NOTICE.md.
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only

//! The drawing tools and the selection tools of LibreSprite, for RGB pictures.
//!
//! Each function here follows the same function of LibreSprite, with its integer and floating-point
//! arithmetic, so that both programs change the same pixels. The tests in `tests/tools_libresprite.rs` run
//! random strokes, fills and selections in both programs and compare the results.
//!
//! A tool does its work in three parts, as in LibreSprite:
//! - a controller makes a stroke (a list of points) from the pointer events of a gesture;
//! - an intertwiner joins or fills the points of the stroke, and gives single points to a point shape;
//! - a point shape (one pixel, a brush, a flood fill) gives horizontal lines to an ink;
//! - an ink ([`Painter`]) changes the pixels of a line, or a [`MaskBuilder`] adds the line to a selection.
//!
//! A colour is a `u32` with red in the lowest byte and alpha in the highest, as in LibreSprite.

use std::f64::consts::PI;

/// The largest number of pixels in the working picture of a selection tool.
const MAX_MASK_PIXELS: i64 = 1 << 28;

/// One point of a stroke. The pressure is from 0 to 1, and it sets the size of the brush at the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: i32,
    pub y: i32,
    pub pressure: f32,
}

impl Pt {
    pub fn new(x: i32, y: i32) -> Self {
        Pt { x, y, pressure: 1.0 }
    }
}

/// A rectangle: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn is_empty(&self) -> bool {
        self.w < 1 || self.h < 1
    }

    /// The smallest rectangle that has both. An empty rectangle adds nothing.
    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (i64::from(self.x) + i64::from(self.w)).max(i64::from(other.x) + i64::from(other.w));
        let bottom = (i64::from(self.y) + i64::from(self.h)).max(i64::from(other.y) + i64::from(other.h));
        Rect {
            x,
            y,
            w: (right - i64::from(x)).min(i64::from(i32::MAX)) as i32,
            h: (bottom - i64::from(y)).min(i64::from(i32::MAX)) as i32,
        }
    }

    pub fn intersect(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = (i64::from(self.x) + i64::from(self.w)).min(i64::from(other.x) + i64::from(other.w));
        let bottom = (i64::from(self.y) + i64::from(self.h)).min(i64::from(other.y) + i64::from(other.h));
        Rect {
            x,
            y,
            w: (right - i64::from(x)).clamp(0, i64::from(i32::MAX)) as i32,
            h: (bottom - i64::from(y)).clamp(0, i64::from(i32::MAX)) as i32,
        }
    }
}

/// The selected pixels of a sprite. The rectangle can be larger than the sprite, as in LibreSprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// One byte for each pixel of the rectangle, row by row: 0 is not selected. `None`: the whole rectangle.
    pub bits: Option<Vec<u8>>,
}

impl Selection {
    pub fn bounds(&self) -> Rect {
        Rect {
            x: self.x,
            y: self.y,
            w: self.width,
            h: self.height,
        }
    }

    /// Whether the pixel at a sprite position is selected.
    pub fn has(&self, x: i32, y: i32) -> bool {
        let (u, v) = (i64::from(x) - i64::from(self.x), i64::from(y) - i64::from(self.y));
        if u < 0 || v < 0 || u >= i64::from(self.width) || v >= i64::from(self.height) {
            return false;
        }
        match &self.bits {
            Some(bits) => bits[(v * i64::from(self.width) + u) as usize] != 0,
            None => true,
        }
    }
}

/// What gets the horizontal lines of a tool: an ink or a selection. The positions are sprite positions.
pub trait Sink {
    fn hline(&mut self, x1: i32, y: i32, x2: i32);

    /// A step of a gesture starts, with these points. LibreSprite keeps the pixels of a step only in the
    /// rectangle of the step's points, made larger by the brush.
    fn step(&mut self, _points: &[Pt]) {}
}

// --- Lines, ellipses and polygons ----------------------------------------------------------------------

/// LibreSprite's line (`algo_line_float`): each pixel from the first point to the second, with the part of
/// the way as the third value. The part starts one step after 0, as in LibreSprite.
pub fn line_float(x1: i32, y1: i32, x2: i32, y2: i32, mut proc: impl FnMut(i32, i32, f32)) {
    let dx = i64::from(x2) - i64::from(x1);
    let dy = i64::from(y2) - i64::from(y1);
    // The main axis, its direction, and the direction of the other axis.
    let (main_is_x, main_sign, other_sign) = if dx >= 0 {
        if dy >= 0 {
            if dx >= dy { (true, 1, 1) } else { (false, 1, 1) }
        } else if dx >= -dy {
            (true, 1, -1)
        } else {
            (false, -1, 1)
        }
    } else if dy >= 0 {
        if -dx >= dy { (true, -1, 1) } else { (false, 1, -1) }
    } else if -dx >= -dy {
        (true, -1, -1)
    } else {
        (false, -1, -1)
    };
    let (d_main, d_other) = if main_is_x { (dx, dy) } else { (dy, dx) };
    let mut f = 0.0f32;
    if d_main == 0 {
        proc(x1, y1, f);
        return;
    }
    let step = main_sign as f32 / d_main as f32;
    let term = i64::from(other_sign) * (i64::from(main_sign) * d_main);
    let i1 = 2 * d_other;
    let mut dd = i1 - term;
    let i2 = dd - term;
    let (mut main, mut other) = if main_is_x { (x1, y1) } else { (y1, x1) };
    let end = if main_is_x { x2 } else { y2 };
    loop {
        if (main_sign > 0 && main > end) || (main_sign < 0 && main < end) {
            break;
        }
        f += step;
        if main_is_x {
            proc(main, other, f);
        } else {
            proc(other, main, f);
        }
        if (other_sign > 0 && dd >= 0) || (other_sign < 0 && dd <= 0) {
            other = other.wrapping_add(other_sign);
            dd += i2;
        } else {
            dd += i1;
        }
        let Some(next) = main.checked_add(main_sign) else { break };
        main = next;
    }
}

/// LibreSprite's line (`algo_line`): each pixel from the first point to the second.
pub fn line(x1: i32, y1: i32, x2: i32, y2: i32, mut proc: impl FnMut(i32, i32)) {
    line_float(x1, y1, x2, y2, |x, y, _| proc(x, y));
}

/// The numbers that the outline and the fill of an ellipse share.
struct EllipseFrame {
    mx: i64,
    my: i64,
    mx2: i64,
    my2: i64,
    rx: i64,
    ry: i64,
}

/// The two arcs of LibreSprite's ellipse. `quad` gets the offsets (x, y) of one point in each quarter.
fn ellipse_arcs(
    frame: &EllipseFrame,
    thin: bool,
    mut quad: impl FnMut(i64, i64),
    mut thin_x: impl FnMut(i64),
    mut thin_y: impl FnMut(i64),
) {
    let (rx, ry) = (frame.rx, frame.ry);
    let xx = rx * rx;
    let yy = ry * ry;

    // The part of the arc where x changes faster.
    let (mut x, mut y) = (0i64, ry);
    let mut xa = 0i64;
    let mut ya = xx * 2 * ry;
    let mut err = xx / 4 - xx * ry;
    loop {
        err += xa + yy;
        if err >= 0 {
            ya -= xx * 2;
            err -= ya;
            y -= 1;
        }
        xa += yy * 2;
        x += 1;
        if xa >= ya {
            break;
        }
        quad(x, y);
    }
    // The pixels that a very thin ellipse would not get.
    if y == 0 {
        while x < rx {
            if thin {
                thin_x(x);
            }
            x += 1;
        }
    }

    // The part of the arc where y changes faster.
    let (mut x, mut y) = (rx, 0i64);
    let mut xa = yy * 2 * rx;
    let mut ya = 0i64;
    let mut err = yy / 4 - yy * rx;
    loop {
        err += ya + xx;
        if err >= 0 {
            xa -= yy * 2;
            err -= xa;
            x -= 1;
        }
        ya += xx * 2;
        y += 1;
        if ya > xa {
            break;
        }
        quad(x, y);
    }
    if x == 0 {
        while y < ry {
            if thin {
                thin_y(y);
            }
            y += 1;
        }
    }
}

fn ellipse_frame(x1: i32, y1: i32, x2: i32, y2: i32) -> EllipseFrame {
    let (x1, y1, x2, y2) = (i64::from(x1), i64::from(y1), i64::from(x2), i64::from(y2));
    EllipseFrame {
        mx: (x1 + x2) / 2,
        mx2: (x1 + x2 + 1) / 2,
        my: (y1 + y2) / 2,
        my2: (y1 + y2 + 1) / 2,
        rx: (x1 - x2).abs(),
        ry: (y1 - y2).abs(),
    }
}

/// LibreSprite's ellipse outline (`algo_ellipse`) in the rectangle from (x1, y1) to (x2, y2).
pub fn ellipse(x1: i32, y1: i32, x2: i32, y2: i32, proc: &mut dyn FnMut(i32, i32)) {
    let mut frame = ellipse_frame(x1, y1, x2, y2);
    if frame.rx == 1 {
        line(x2, y1, x2, y2, &mut *proc);
        frame.rx -= 1;
    }
    if frame.rx == 0 {
        line(x1, y1, x1, y2, &mut *proc);
        return;
    }
    if frame.ry == 1 {
        line(x1, y2, x2, y2, &mut *proc);
        frame.ry -= 1;
    }
    if frame.ry == 0 {
        line(x1, y1, x2, y1, &mut *proc);
        return;
    }
    frame.rx /= 2;
    frame.ry /= 2;
    let EllipseFrame { mx, my, mx2, my2, rx, ry } = frame;
    let proc = std::cell::RefCell::new(proc);
    let put = |x: i64, y: i64| (proc.borrow_mut())(x as i32, y as i32);

    // The four ends. An axis with an even number of pixels has two pixels at each end.
    put(mx, my2 + ry);
    put(mx, my - ry);
    put(mx2 + rx, my);
    put(mx - rx, my);
    if mx != mx2 {
        put(mx2, my2 + ry);
        put(mx2, my - ry);
    }
    if my != my2 {
        put(mx2 + rx, my2);
        put(mx - rx, my2);
    }
    ellipse_arcs(
        &frame,
        true,
        |x, y| {
            put(mx2 + x, my - y);
            put(mx - x, my - y);
            put(mx2 + x, my2 + y);
            put(mx - x, my2 + y);
        },
        |x| {
            put(mx2 + x, my - 1);
            put(mx2 + x, my2 + 1);
            put(mx - x, my - 1);
            put(mx - x, my2 + 1);
        },
        |y| {
            put(mx - 1, my - y);
            put(mx2 + 1, my - y);
            put(mx - 1, my2 + y);
            put(mx2 + 1, my2 + y);
        },
    );
}

/// LibreSprite's filled ellipse (`algo_ellipsefill`): horizontal lines (x1, y, x2).
pub fn ellipse_fill(x1: i32, y1: i32, x2: i32, y2: i32, proc: &mut dyn FnMut(i32, i32, i32)) {
    let mut frame = ellipse_frame(x1, y1, x2, y2);
    if frame.rx == 1 {
        for c in y1..=y2 {
            proc(x2, c, x2);
        }
        frame.rx -= 1;
    }
    if frame.rx == 0 {
        for c in y1..=y2 {
            proc(x1, c, x1);
        }
        return;
    }
    if frame.ry == 1 {
        proc(x1, y2, x2);
        frame.ry -= 1;
    }
    if frame.ry == 0 {
        proc(x1, y1, x2);
        return;
    }
    frame.rx /= 2;
    frame.ry /= 2;
    let EllipseFrame { mx, my, mx2, my2, rx, ry } = frame;
    let proc = std::cell::RefCell::new(proc);
    let put = |x: i64, y: i64, x2: i64| (proc.borrow_mut())(x as i32, y as i32, x2 as i32);

    put(mx, my2 + ry, mx);
    put(mx, my - ry, mx);
    put(mx - rx, my, mx2 + rx);
    if mx != mx2 {
        put(mx2, my2 + ry, mx2);
        put(mx2, my - ry, mx2);
    }
    if my != my2 {
        put(mx - rx, my2, mx2 + rx);
    }
    ellipse_arcs(
        &frame,
        false,
        |x, y| {
            put(mx - x, my - y, mx2 + x);
            put(mx - x, my2 + y, mx2 + x);
        },
        |_| {},
        |_| {},
    );
}

/// LibreSprite's polygon fill (`algorithm::polygon`): horizontal lines (x1, y, x2) between the edges.
pub fn polygon(points: &[(i32, i32)], proc: &mut dyn FnMut(i32, i32, i32)) {
    let n = points.len();
    if n == 0 {
        return;
    }
    let min_y = points.iter().map(|p| p.1).min().unwrap_or(0);
    let max_y = points.iter().map(|p| p.1).max().unwrap_or(0);
    // LibreSprite keeps this list from one row to the next: a row with an odd number of crossings
    // reads the value that an earlier row left.
    let mut crossings = vec![0i32; n];
    for y in min_y..=max_y {
        let mut count = 0;
        for i in 0..n {
            let (a, b) = if i == 0 { (n - 1, 0) } else { (i - 1, i) };
            let (mut x1, mut y1) = (i64::from(points[a].0), i64::from(points[a].1));
            let (mut x2, mut y2) = (i64::from(points[b].0), i64::from(points[b].1));
            if y1 > y2 {
                std::mem::swap(&mut x1, &mut x2);
                std::mem::swap(&mut y1, &mut y2);
            } else if y1 == y2 {
                continue;
            }
            let y = i64::from(y);
            let at_row = (y >= y1 && y < y2) || (y == i64::from(max_y) && y > y1 && y <= y2);
            if at_row {
                // The division is in single precision, as in LibreSprite.
                let part = ((y - y1) * (x2 - x1)) as f32 / (y2 - y1) as f32;
                crossings[count] = (f64::from(part) + 0.5 + x1 as f64) as i32;
                count += 1;
            }
        }
        crossings[..count].sort_unstable();
        let mut i = 0;
        while i < count {
            // With an odd number of crossings, the last line ends at the value of an earlier row.
            let Some(&end) = crossings.get(i + 1) else { break };
            proc(crossings[i], y, end);
            i += 2;
        }
    }
}

// --- Brushes -------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushType {
    Circle,
    Square,
    Line,
}

/// The picture of a brush as runs of pixels, with the place of its top left pixel from the point.
#[derive(Clone, Debug)]
struct Stamp {
    size: i32,
    origin: i32,
    /// x, y and width of each run, from the top left pixel of the brush picture.
    runs: Vec<(i32, i32, i32)>,
}

/// A brush of LibreSprite: a circle, a square or a line, with a size from 1 to 256 and an angle.
#[derive(Clone, Debug)]
pub struct Brush {
    kind: BrushType,
    size: i32,
    angle: i32,
    stamp: Option<Stamp>,
}

pub const MIN_BRUSH_SIZE: i32 = 1;
pub const MAX_BRUSH_SIZE: i32 = 256;

impl Brush {
    pub fn new(kind: BrushType, size: i32, angle: i32) -> Self {
        Brush {
            kind,
            size: size.clamp(MIN_BRUSH_SIZE, MAX_BRUSH_SIZE),
            angle,
            stamp: None,
        }
    }

    /// The rectangle of the full brush around a point at (0, 0).
    pub fn bounds(&self) -> Rect {
        let side = self.side(self.size);
        Rect {
            x: -(side / 2),
            y: -(side / 2),
            w: side,
            h: side,
        }
    }

    /// The side of the brush picture for a size.
    fn side(&self, size: i32) -> i32 {
        if self.kind == BrushType::Square && self.angle != 0 && size > 2 {
            f64::from(2 * size * size).sqrt() as i32 + 2
        } else {
            size
        }
    }

    fn make(&self, size: i32) -> Stamp {
        let side = self.side(size);
        let mut bits = vec![0u8; (side * side) as usize];
        let mut hline = |x1: i32, y: i32, x2: i32| {
            let (x1, x2) = (x1.min(x2), x1.max(x2));
            if y < 0 || y >= side || x2 < 0 || x1 >= side {
                return;
            }
            for x in x1.max(0)..=x2.min(side - 1) {
                bits[(y * side + x) as usize] = 1;
            }
        };
        if side == 1 {
            hline(0, 0, 0);
        } else {
            match self.kind {
                BrushType::Circle => ellipse_fill(0, 0, side - 1, side - 1, &mut hline),
                BrushType::Square => {
                    if self.angle == 0 || side <= 2 {
                        for y in 0..side {
                            hline(0, y, side - 1);
                        }
                    } else {
                        let c = side / 2;
                        let r = f64::from(size / 2);
                        let turn = f64::from(self.angle) * (PI / 180.0);
                        let sa = (r * turn.sin() + 0.5) as i32;
                        let ca = (r * turn.cos() + 0.5) as i32;
                        let corners = [
                            (-ca + sa + c, -sa - ca + c),
                            (-ca - sa + c, -sa + ca + c),
                            (ca - sa + c, ca + sa + c),
                            (ca + sa + c, sa - ca + c),
                        ];
                        polygon(&corners, &mut hline);
                    }
                }
                BrushType::Line => {
                    let r = size / 2;
                    let turn = f64::from(self.angle) * (PI / 180.0);
                    let sa = (f64::from(r) * turn.sin() + 0.5) as i32;
                    let ca = (f64::from(r) * turn.cos() + 0.5) as i32;
                    line(-ca + r, -sa + r, ca + r, sa + r, |x, y| hline(x, y, x));
                }
            }
        }
        let mut runs = Vec::new();
        for y in 0..side {
            let mut x = 0;
            while x < side {
                if bits[(y * side + x) as usize] == 0 {
                    x += 1;
                    continue;
                }
                let start = x;
                while x < side && bits[(y * side + x) as usize] != 0 {
                    x += 1;
                }
                runs.push((start, y, x - start));
            }
        }
        Stamp {
            size,
            origin: -(side / 2),
            runs,
        }
    }

    /// The brush picture for a pressure. LibreSprite makes the size smaller with the pressure.
    fn stamp(&mut self, pressure: f32) -> &Stamp {
        let scaled = (self.size as f32).mul_add(pressure, 0.5f32) as i32;
        let size = if scaled <= 0 { 1 } else { scaled.min(self.size) };
        if self.stamp.as_ref().is_none_or(|stamp| stamp.size != size) {
            self.stamp = Some(self.make(size));
        }
        self.stamp.as_ref().expect("the stamp was made in the line before")
    }
}

/// What a tool puts at each point: one pixel (the selection tools) or a brush.
pub enum Shape<'a> {
    Pixel,
    Brush(&'a mut Brush),
}

impl Shape<'_> {
    fn point(&mut self, sink: &mut dyn Sink, x: i32, y: i32, pressure: f32) {
        match self {
            Shape::Pixel => sink.hline(x, y, x),
            Shape::Brush(brush) => {
                let stamp = brush.stamp(pressure);
                let (left, top) = (x.wrapping_add(stamp.origin), y.wrapping_add(stamp.origin));
                for &(run_x, run_y, width) in &stamp.runs {
                    let u = left.wrapping_add(run_x);
                    sink.hline(u, top.wrapping_add(run_y), u.wrapping_add(width - 1));
                }
            }
        }
    }

    fn line(&mut self, sink: &mut dyn Sink, x1: i32, y1: i32, x2: i32, y2: i32, pressure: f32) {
        line(x1, y1, x2, y2, |x, y| self.point(sink, x, y, pressure));
    }
}

// --- Intertwiners --------------------------------------------------------------------------------------

/// The pressure at a part `f` of the way between two points. LibreSprite's binary for this processor does
/// the first product and the sum as one step with one rounding, and this function does the same.
fn between(p1: f32, p2: f32, f: f32) -> f32 {
    p1.mul_add(1.0 - f, p2 * f)
}

/// Joins the points of a stroke with lines (`IntertwineAsLines::joinStroke`). With `closed`, a line from
/// the first point to the last point closes the shape.
pub fn join_lines(sink: &mut dyn Sink, shape: &mut Shape, stroke: &[Pt], closed: bool) {
    let (Some(first), Some(last)) = (stroke.first(), stroke.last()) else {
        return;
    };
    if stroke.len() == 1 {
        shape.point(sink, first.x, first.y, first.pressure);
    } else {
        for pair in stroke.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            line_float(a.x, a.y, b.x, b.y, |x, y, f| {
                shape.point(sink, x, y, between(a.pressure, b.pressure, f));
            });
        }
    }
    if closed {
        line_float(first.x, first.y, last.x, last.y, |x, y, f| {
            shape.point(sink, x, y, between(first.pressure, last.pressure, f));
        });
    }
}

/// The outline of a closed stroke and its inside (`IntertwineAsLines::fillStroke`).
pub fn fill_lines(sink: &mut dyn Sink, shape: &mut Shape, stroke: &[Pt]) {
    join_lines(sink, shape, stroke, true);
    if stroke.len() < 3 {
        return;
    }
    let corners: Vec<(i32, i32)> = stroke.iter().map(|p| (p.x, p.y)).collect();
    let pressure = stroke[0].pressure;
    polygon(&corners, &mut |x1, y, x2| shape.line(sink, x1, y, x2, y, pressure));
}

/// A gesture of a freehand tool (pencil, eraser, contour): a point at the press, a line for each movement,
/// and the filled shape at the release when the tool fills.
pub fn freehand(sink: &mut dyn Sink, shape: &mut Shape, points: &[Pt], filled: bool) {
    let Some(first) = points.first() else { return };
    sink.step(&[*first]);
    join_lines(sink, shape, &[*first], filled);
    for pair in points.windows(2) {
        sink.step(pair);
        join_lines(sink, shape, pair, filled);
    }
    if filled {
        sink.step(points);
        fill_lines(sink, shape, points);
    }
}

/// The corners of a rectangle or an ellipse from two points, in order.
fn ordered(a: Pt, b: Pt) -> (i32, i32, i32, i32) {
    (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y))
}

/// The rectangle tool (`IntertwineAsRectangles`).
pub fn rectangle(sink: &mut dyn Sink, shape: &mut Shape, a: Pt, b: Pt, filled: bool) {
    sink.step(&[a, b]);
    let (x1, y1, x2, y2) = ordered(a, b);
    let pressure = a.pressure;
    if filled {
        for y in y1..=y2 {
            shape.line(sink, x1, y, x2, y, pressure);
        }
        return;
    }
    shape.line(sink, x1, y1, x2, y1, pressure);
    shape.line(sink, x1, y2, x2, y2, pressure);
    for y in y1..=y2 {
        shape.point(sink, x1, y, pressure);
        shape.point(sink, x2, y, pressure);
    }
}

/// The ellipse tool (`IntertwineAsEllipses`).
pub fn ellipse_tool(sink: &mut dyn Sink, shape: &mut Shape, a: Pt, b: Pt, filled: bool) {
    sink.step(&[a, b]);
    let (x1, y1, x2, y2) = ordered(a, b);
    let pressure = a.pressure;
    if filled {
        ellipse_fill(x1, y1, x2, y2, &mut |x, y, x2| shape.line(sink, x, y, x2, y, pressure));
    } else {
        ellipse(x1, y1, x2, y2, &mut |x, y| shape.point(sink, x, y, pressure));
    }
}

/// The stroke that the polygon selection makes from the points of a script. LibreSprite sends the points
/// as clicks with a drag between each pair: the last point is in the stroke more than once, and a pair of
/// two equal points ends the gesture early.
pub fn polygon_stroke(points: &[Pt]) -> Vec<Pt> {
    let mut stroke: Vec<Pt> = Vec::with_capacity(points.len() + 2);
    let same = |a: &Pt, b: &Pt| a.x == b.x && a.y == b.y;
    let mut i = 0;
    while i + 1 < points.len() {
        let (press, release) = (points[i], points[i + 1]);
        stroke.push(press);
        stroke.push(release);
        if same(&press, &release) {
            return stroke;
        }
        i += 2;
    }
    if let Some(last) = points.last() {
        stroke.push(*last);
        stroke.push(*last);
    }
    stroke
}

// --- Flood fill ----------------------------------------------------------------------------------------

/// A picture for the flood fill, in sprite positions: its top left pixel is at (0, 0).
pub struct FloodSource<'a> {
    pub width: i32,
    pub height: i32,
    pub pixels: &'a [u32],
}

fn alpha(color: u32) -> i32 {
    (color >> 24) as i32
}

fn same_color(a: u32, b: u32, tolerance: i32) -> bool {
    if a == b || (alpha(a) == 0 && alpha(b) == 0) {
        return true;
    }
    if tolerance == 0 {
        return false;
    }
    (0..4).all(|channel| {
        let shift = channel * 8;
        (((a >> shift) & 255) as i32 - ((b >> shift) & 255) as i32).abs() <= tolerance
    })
}

struct FloodLine {
    flags: u8,
    left: i32,
    right: i32,
    y: i32,
    next: usize,
}

const FLOOD_IN_USE: u8 = 1;
const FLOOD_TODO_ABOVE: u8 = 2;
const FLOOD_TODO_BELOW: u8 = 4;

struct Flood<'a, 'b> {
    source: &'a FloodSource<'a>,
    mask: Option<&'a Selection>,
    bounds: Rect,
    color: u32,
    tolerance: i32,
    lines: Vec<FloodLine>,
    sink: &'b mut dyn Sink,
}

impl Flood<'_, '_> {
    fn fits(&self, x: i32, y: i32) -> bool {
        let pixel = self.source.pixels[(y * self.source.width + x) as usize];
        same_color(pixel, self.color, self.tolerance) && self.mask.is_none_or(|mask| mask.has(x, y))
    }

    /// Fills the run of pixels around a position. Returns the first x after the part that it did.
    fn flooder(&mut self, x: i32, y: i32) -> i32 {
        if !self.fits(x, y) {
            return x + 1;
        }
        let right_end = self.bounds.x + self.bounds.w;
        let mut left = x - 1;
        while left >= self.bounds.x && self.fits(left, y) {
            left -= 1;
        }
        let mut right = x + 1;
        while right < right_end && self.fits(right, y) {
            right += 1;
        }
        left += 1;
        right -= 1;
        self.sink.hline(left, y, right);

        let mut at = y as usize;
        if self.lines[at].flags != 0 {
            while self.lines[at].next != 0 {
                at = self.lines[at].next;
            }
            let new = self.lines.len();
            self.lines[at].next = new;
            self.lines.push(FloodLine {
                flags: 0,
                left: 0,
                right: 0,
                y,
                next: 0,
            });
            at = new;
        }
        let entry = &mut self.lines[at];
        entry.flags = FLOOD_IN_USE;
        entry.left = left;
        entry.right = right;
        entry.y = y;
        entry.next = 0;
        if y > self.bounds.y {
            entry.flags |= FLOOD_TODO_ABOVE;
        }
        if y + 1 < self.bounds.y + self.bounds.h {
            entry.flags |= FLOOD_TODO_BELOW;
        }
        right + 2
    }

    /// Looks at the row `y` from `left` to `right` for parts that are not filled yet.
    fn check_line(&mut self, y: i32, mut left: i32, right: i32) -> bool {
        let mut found = false;
        while left <= right {
            let mut at = y as usize;
            loop {
                let entry = &self.lines[at];
                if left >= entry.left && left <= entry.right {
                    left = entry.right + 2;
                    break;
                }
                at = entry.next;
                if at == 0 {
                    left = self.flooder(left, y);
                    found = true;
                    break;
                }
            }
        }
        found
    }
}

/// LibreSprite's flood fill. With `contiguous`, it fills the pixels that touch the start pixel side by
/// side and have its colour. Without, it takes each pixel of that colour in `bounds`.
pub fn flood_fill(
    source: &FloodSource,
    mask: Option<&Selection>,
    start: (i32, i32),
    bounds: Rect,
    tolerance: i32,
    contiguous: bool,
    sink: &mut dyn Sink,
) {
    let (x, y) = start;
    if x < 0 || y < 0 || x >= source.width || y >= source.height {
        return;
    }
    // A start outside the sprite, on a cel that is larger than the sprite: LibreSprite reads a part of
    // its working picture that it did not fill in, so its result is not defined. The engine does nothing.
    if x < bounds.x || y < bounds.y || x >= bounds.x + bounds.w || y >= bounds.y + bounds.h {
        return;
    }
    let color = source.pixels[(y * source.width + x) as usize];
    if !contiguous {
        // The selection does not limit this search: the ink does that.
        for row in bounds.y..bounds.y + bounds.h {
            let at = |column: i32| source.pixels[(row * source.width + column) as usize];
            let end = bounds.x + bounds.w;
            let mut column = bounds.x;
            while column < end {
                if same_color(at(column), color, tolerance) {
                    let mut right = column + 1;
                    while right < end && same_color(at(right), color, tolerance) {
                        right += 1;
                    }
                    sink.hline(column, row, right - 1);
                    column = right;
                }
                column += 1;
            }
        }
        return;
    }
    let lines = (0..source.height)
        .map(|_| FloodLine {
            flags: 0,
            left: i32::MAX,
            right: i32::MIN,
            y,
            next: 0,
        })
        .collect();
    let mut flood = Flood {
        source,
        mask,
        bounds,
        color,
        tolerance,
        lines,
        sink,
    };
    flood.flooder(x, y);
    loop {
        let mut done = true;
        let mut c: i64 = 0;
        while (c as usize) < flood.lines.len() {
            let at = c as usize;
            if flood.lines[at].flags & FLOOD_TODO_BELOW != 0 {
                flood.lines[at].flags &= !FLOOD_TODO_BELOW;
                let (row, left, right) = (flood.lines[at].y + 1, flood.lines[at].left, flood.lines[at].right);
                if flood.check_line(row, left, right) {
                    done = false;
                }
            }
            if flood.lines[at].flags & FLOOD_TODO_ABOVE != 0 {
                flood.lines[at].flags &= !FLOOD_TODO_ABOVE;
                let (row, left, right) = (flood.lines[at].y - 1, flood.lines[at].left, flood.lines[at].right);
                if flood.check_line(row, left, right) {
                    done = false;
                    // LibreSprite goes one row back here, so that the fill goes up fast.
                    if c > i64::from(bounds.y) && c < i64::from(bounds.y + bounds.h) {
                        c -= 2;
                    }
                }
            }
            c += 1;
        }
        if done {
            break;
        }
    }
}

// --- Inks ----------------------------------------------------------------------------------------------

/// `MUL_UN8` of LibreSprite: a times b over 255, with rounding.
fn mul_un8(a: i32, b: i32) -> i32 {
    let t = a * b + 0x80;
    ((t >> 8) + t) >> 8
}

fn channels(color: u32) -> (i32, i32, i32, i32) {
    (
        (color & 255) as i32,
        ((color >> 8) & 255) as i32,
        ((color >> 16) & 255) as i32,
        (color >> 24) as i32,
    )
}

fn rgba(r: i32, g: i32, b: i32, a: i32) -> u32 {
    (r as u32 & 255) | ((g as u32 & 255) << 8) | ((b as u32 & 255) << 16) | ((a as u32 & 255) << 24)
}

/// `rgba_blender_normal` of LibreSprite: the colour over the backdrop.
pub fn blend_normal(backdrop: u32, color: u32, opacity: i32) -> u32 {
    if alpha(backdrop) == 0 {
        return (color & 0x00FF_FFFF) | ((mul_un8(alpha(color), opacity) as u32) << 24);
    }
    if alpha(color) == 0 {
        return backdrop;
    }
    let (br, bg, bb, ba) = channels(backdrop);
    let (sr, sg, sb, sa) = channels(color);
    let sa = mul_un8(sa, opacity);
    let ra = ba + sa - mul_un8(ba, sa);
    rgba(br + (sr - br) * sa / ra, bg + (sg - bg) * sa / ra, bb + (sb - bb) * sa / ra, ra)
}

/// `rgba_blender_merge` of LibreSprite: a part of the way from the backdrop to the colour, alpha included.
pub fn blend_merge(backdrop: u32, color: u32, opacity: i32) -> u32 {
    let (br, bg, bb, ba) = channels(backdrop);
    let (sr, sg, sb, sa) = channels(color);
    let (mut r, mut g, mut b) = if ba == 0 {
        (sr, sg, sb)
    } else if sa == 0 {
        (br, bg, bb)
    } else {
        (
            br + mul_un8(sr - br, opacity),
            bg + mul_un8(sg - bg, opacity),
            bb + mul_un8(sb - bb, opacity),
        )
    };
    let a = ba + mul_un8(sa - ba, opacity);
    if a == 0 {
        (r, g, b) = (0, 0, 0);
    }
    rgba(r, g, b, a)
}

/// How an ink changes one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InkProc {
    /// The colour replaces the pixel.
    Copy,
    /// The colour goes over the pixel.
    Transparent,
    /// As `Transparent`, and the pixel keeps its alpha.
    LockAlpha,
    /// The pixel goes a part of the way to the colour.
    Merge,
    /// A pixel of the first colour goes a part of the way to the second colour.
    Replace,
}

/// The working picture of a paint tool: the cel's picture and the sprite's area together.
#[derive(Clone, Debug)]
pub struct Canvas {
    /// The sprite position of the top left pixel.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

/// An ink that paints: it reads the picture as it was before the gesture, and writes the result.
pub struct Painter<'a> {
    pub source: &'a Canvas,
    pub target: &'a mut [u32],
    pub mask: Option<&'a Selection>,
    pub proc: InkProc,
    pub color: u32,
    pub second: u32,
    pub opacity: i32,
    /// The rectangle of the brush around a point at (0, 0).
    pub brush: Rect,
    /// The pixels of the working picture that the steps so far can change. Start with all `false`.
    pub valid: Vec<bool>,
}

impl Painter<'_> {
    /// Lets the tool change the pixels of a rectangle, in sprite positions.
    pub fn validate(&mut self, area: Rect) {
        let canvas = self.source;
        let area = area.intersect(&Rect {
            x: canvas.x,
            y: canvas.y,
            w: canvas.width,
            h: canvas.height,
        });
        if area.is_empty() {
            return;
        }
        for y in area.y - canvas.y..area.y - canvas.y + area.h {
            let start = (y * canvas.width + area.x - canvas.x) as usize;
            self.valid[start..start + area.w as usize].fill(true);
        }
    }

    fn pixel(&mut self, at: usize) {
        if !self.valid[at] {
            return;
        }
        let source = self.source.pixels[at];
        self.target[at] = match self.proc {
            InkProc::Copy => self.color,
            InkProc::Transparent => blend_normal(source, self.color, self.opacity),
            InkProc::LockAlpha => (blend_normal(source, self.color, self.opacity) & 0x00FF_FFFF) | (source & 0xFF00_0000),
            InkProc::Merge => blend_merge(source, self.color, self.opacity),
            InkProc::Replace => {
                let both_clear = alpha(source) == 0 && alpha(self.color) == 0;
                let same = alpha(source) > 0 && alpha(self.color) > 0 && (source & 0x00FF_FFFF) == (self.color & 0x00FF_FFFF);
                if !(both_clear || same) {
                    return;
                }
                blend_merge(source, self.second, self.opacity)
            }
        };
    }
}

impl Sink for Painter<'_> {
    fn step(&mut self, points: &[Pt]) {
        let Some(first) = points.first() else { return };
        let (mut left, mut top, mut right, mut bottom) = (first.x, first.y, first.x, first.y);
        for point in points {
            left = left.min(point.x);
            top = top.min(point.y);
            right = right.max(point.x);
            bottom = bottom.max(point.y);
        }
        let brush = self.brush;
        self.validate(Rect {
            x: left.saturating_add(brush.x),
            y: top.saturating_add(brush.y),
            w: right.saturating_sub(left).saturating_add(brush.w),
            h: bottom.saturating_sub(top).saturating_add(brush.h),
        });
    }

    fn hline(&mut self, x1: i32, y: i32, x2: i32) {
        let canvas = self.source;
        let (mut x1, mut x2) = (i64::from(x1) - i64::from(canvas.x), i64::from(x2) - i64::from(canvas.x));
        let y = i64::from(y) - i64::from(canvas.y);
        if y < 0 || y >= i64::from(canvas.height) {
            return;
        }
        x1 = x1.max(0);
        x2 = x2.min(i64::from(canvas.width) - 1);
        if let Some(mask) = self.mask {
            let (left, top) = (i64::from(mask.x) - i64::from(canvas.x), i64::from(mask.y) - i64::from(canvas.y));
            if y < top || y >= top + i64::from(mask.height) {
                return;
            }
            x1 = x1.max(left);
            x2 = x2.min(left + i64::from(mask.width) - 1);
            if let Some(bits) = &mask.bits {
                let row = ((y - top) * i64::from(mask.width)) as usize;
                for x in x1..=x2 {
                    if bits[row + (x - left) as usize] != 0 {
                        self.pixel((y * i64::from(canvas.width) + x) as usize);
                    }
                }
                return;
            }
        }
        for x in x1..=x2 {
            self.pixel((y * i64::from(canvas.width) + x) as usize);
        }
    }
}

/// The ink of the selection tools: each line adds pixels to the selection, or takes them away.
pub struct MaskBuilder {
    area: Rect,
    bits: Vec<u8>,
    /// The lines are cut to this size, as LibreSprite cuts them to its working picture.
    limit: (i32, i32),
    subtract: bool,
}

impl MaskBuilder {
    /// `old` is the selection that the tool changes. `sprite` is the size of the sprite, and `limit` the
    /// size of the working picture.
    pub fn new(old: Option<&Selection>, sprite: (i32, i32), limit: (i32, i32), subtract: bool) -> Result<Self, String> {
        let sprite_area = Rect {
            x: 0,
            y: 0,
            w: sprite.0,
            h: sprite.1,
        };
        let area = old.map_or(sprite_area, |old| old.bounds().union(&sprite_area));
        if i64::from(area.w) * i64::from(area.h) > MAX_MASK_PIXELS {
            return Err(format!(
                "the selection and the sprite together are {}x{} pixels, and that is too large for a selection tool. Use selection.deselect() first.",
                area.w, area.h
            ));
        }
        let mut bits = vec![0u8; area.w as usize * area.h as usize];
        if let Some(old) = old {
            let left = (old.x - area.x) as usize;
            for row in 0..old.height as usize {
                let start = (row + (old.y - area.y) as usize) * area.w as usize + left;
                let target = &mut bits[start..start + old.width as usize];
                match &old.bits {
                    Some(old_bits) => target.copy_from_slice(&old_bits[row * old.width as usize..(row + 1) * old.width as usize]),
                    None => target.fill(1),
                }
            }
        }
        Ok(MaskBuilder {
            area,
            bits,
            limit,
            subtract,
        })
    }

    /// The new selection, with the smallest rectangle that has each selected pixel. `None`: no pixel.
    pub fn finish(self) -> Option<Selection> {
        let width = self.area.w as usize;
        let mut rows = self
            .bits
            .chunks_exact(width.max(1))
            .enumerate()
            .filter(|(_, row)| row.iter().any(|&b| b != 0));
        let first = rows.next()?.0;
        let last = rows.next_back().map_or(first, |(index, _)| index);
        let used = &self.bits[first * width..(last + 1) * width];
        let column = |x: usize| used.iter().skip(x).step_by(width).any(|&b| b != 0);
        let left = (0..width).find(|&x| column(x))?;
        let right = (0..width).rev().find(|&x| column(x))?;
        let mut bits = Vec::with_capacity((right - left + 1) * (last - first + 1));
        for row in used.chunks_exact(width) {
            bits.extend_from_slice(&row[left..=right]);
        }
        let whole = bits.iter().all(|&b| b != 0);
        Some(Selection {
            x: self.area.x + left as i32,
            y: self.area.y + first as i32,
            width: (right - left + 1) as i32,
            height: (last - first + 1) as i32,
            bits: if whole { None } else { Some(bits) },
        })
    }
}

impl Sink for MaskBuilder {
    fn hline(&mut self, x1: i32, y: i32, x2: i32) {
        if y < 0 || y >= self.limit.1 {
            return;
        }
        let (x1, x2) = (x1.max(0), x2.min(self.limit.0 - 1));
        let (left, right) = (x1.max(self.area.x), x2.min(self.area.x + self.area.w - 1));
        if y < self.area.y || y >= self.area.y + self.area.h || left > right {
            return;
        }
        let row = (y - self.area.y) as usize * self.area.w as usize;
        let value = u8::from(!self.subtract);
        self.bits[row + (left - self.area.x) as usize..=row + (right - self.area.x) as usize].fill(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Marks(Vec<(i32, i32)>);

    impl Sink for Marks {
        fn hline(&mut self, x1: i32, y: i32, x2: i32) {
            for x in x1..=x2 {
                self.0.push((x, y));
            }
        }
    }

    #[test]
    fn a_line_has_each_pixel_once_and_the_part_of_the_way() {
        let mut seen = Vec::new();
        line_float(0, 0, 4, 2, |x, y, f| seen.push((x, y, f)));
        let places: Vec<(i32, i32)> = seen.iter().map(|&(x, y, _)| (x, y)).collect();
        assert_eq!(places, [(0, 0), (1, 1), (2, 1), (3, 2), (4, 2)]);
        // The part starts one step after 0, as in LibreSprite.
        assert_eq!(seen[0].2, 0.25);
        let mut back = Vec::new();
        line(3, 5, 3, 2, |x, y| back.push((x, y)));
        assert_eq!(back, [(3, 5), (3, 4), (3, 3), (3, 2)]);
        let mut one = Vec::new();
        line_float(7, 7, 7, 7, |x, y, f| one.push((x, y, f)));
        assert_eq!(one, [(7, 7, 0.0)]);
    }

    #[test]
    fn a_circle_brush_of_size_4_has_no_corners() {
        let mut brush = Brush::new(BrushType::Circle, 4, 0);
        let mut marks = Marks(Vec::new());
        Shape::Brush(&mut brush).point(&mut marks, 10, 10, 1.0);
        marks.0.sort_unstable();
        let mut expected = Vec::new();
        for y in 8..12 {
            for x in 8..12 {
                let corner = (x == 8 || x == 11) && (y == 8 || y == 11);
                if !corner {
                    expected.push((x, y));
                }
            }
        }
        expected.sort_unstable();
        assert_eq!(marks.0, expected);
    }

    #[test]
    fn the_pressure_makes_the_brush_smaller() {
        let mut brush = Brush::new(BrushType::Square, 6, 0);
        let mut marks = Marks(Vec::new());
        Shape::Brush(&mut brush).point(&mut marks, 0, 0, 0.5);
        assert_eq!(marks.0.len(), 9);
        let mut least = Marks(Vec::new());
        Shape::Brush(&mut brush).point(&mut least, 0, 0, 0.0);
        assert_eq!(least.0, [(0, 0)]);
    }

    #[test]
    fn a_polygon_fill_has_the_rows_between_its_edges() {
        let mut rows = Vec::new();
        polygon(&[(0, 0), (4, 0), (4, 4), (0, 4)], &mut |x1, y, x2| rows.push((x1, y, x2)));
        assert_eq!(rows, [(0, 0, 4), (0, 1, 4), (0, 2, 4), (0, 3, 4), (0, 4, 4)]);
    }

    #[test]
    fn a_flood_fill_stops_at_another_colour_and_at_the_selection() {
        // A wall in column 2 of a 5x3 picture.
        let mut pixels = vec![0u32; 15];
        for y in 0..3 {
            pixels[y * 5 + 2] = 0xFF00_00FF;
        }
        let source = FloodSource {
            width: 5,
            height: 3,
            pixels: &pixels,
        };
        let bounds = Rect { x: 0, y: 0, w: 5, h: 3 };
        let mut marks = Marks(Vec::new());
        flood_fill(&source, None, (0, 1), bounds, 0, true, &mut marks);
        marks.0.sort_unstable();
        assert_eq!(marks.0, [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2)]);

        let mut all = Marks(Vec::new());
        flood_fill(&source, None, (0, 1), bounds, 0, false, &mut all);
        assert_eq!(all.0.len(), 12);

        let mask = Selection {
            x: 0,
            y: 0,
            width: 1,
            height: 3,
            bits: None,
        };
        let mut inside = Marks(Vec::new());
        flood_fill(&source, Some(&mask), (0, 1), bounds, 0, true, &mut inside);
        assert_eq!(inside.0.len(), 3);
    }

    #[test]
    fn the_blend_of_a_colour_over_a_clear_pixel_keeps_the_colour() {
        assert_eq!(blend_normal(0, 0xFF10_2030, 255), 0xFF10_2030);
        assert_eq!(blend_normal(0x0012_3456, 0xFF10_2030, 128), 0x8010_2030);
        // Measured in LibreSprite: (10, 20, 30) with alpha 100 over white gives (159, 163, 167).
        assert_eq!(blend_normal(0xFFFF_FFFF, rgba(10, 20, 30, 100), 255), rgba(159, 163, 167, 255));
    }

    #[test]
    fn a_selection_tool_gives_the_smallest_rectangle() {
        let mut builder = MaskBuilder::new(None, (8, 8), (8, 8), false).unwrap();
        builder.hline(2, 3, 4);
        builder.hline(3, 4, 3);
        builder.hline(-5, 5, 100);
        let made = builder.finish().unwrap();
        assert_eq!((made.x, made.y, made.width, made.height), (0, 3, 8, 3));
        assert!(made.has(2, 3) && !made.has(1, 3) && made.has(7, 5) && !made.has(2, 4));

        let mut take = MaskBuilder::new(Some(&made), (8, 8), (8, 8), true).unwrap();
        take.hline(0, 5, 7);
        take.hline(2, 3, 2);
        let rest = take.finish().unwrap();
        assert_eq!((rest.x, rest.y, rest.width, rest.height), (3, 3, 2, 2));
        let mut none = MaskBuilder::new(Some(&rest), (8, 8), (8, 8), true).unwrap();
        none.hline(0, 3, 7);
        none.hline(0, 4, 7);
        assert!(none.finish().is_none());
    }

    #[test]
    fn the_polygon_stroke_has_the_last_point_again() {
        let p = Pt::new;
        assert_eq!(polygon_stroke(&[p(0, 0), p(4, 0), p(4, 4)]), [p(0, 0), p(4, 0), p(4, 4), p(4, 4)]);
        assert_eq!(
            polygon_stroke(&[p(0, 0), p(4, 0), p(4, 4), p(0, 4)]),
            [p(0, 0), p(4, 0), p(4, 4), p(0, 4), p(0, 4), p(0, 4)]
        );
        // Two equal points as a pair end the gesture.
        assert_eq!(polygon_stroke(&[p(1, 1), p(1, 1), p(4, 4)]), [p(1, 1), p(1, 1)]);
    }
}
