// pixel-engine: this file follows the behaviour of LibreSprite's script API, `src/app/script` (GPL-2.0-only).
// Aseprite    | Copyright (C) 2001-2016 David Capello
// LibreSprite | Copyright (C) 2021-2026 LibreSprite contributors
// Changed: translated to Rust and changed for pixel-engine, 2026-12. See NOTICE.md.
// SPDX-License-Identifier: GPL-2.0-only
//! The native functions that `prelude.js` calls. Each one is a thin step to the [`Session`].
//!
//! The prelude checks the values that a script gives, except on the two calls that a script makes for each
//! pixel (`getPixel` and `putPixel`): those are checked here, so that the call stays short.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use rquickjs::{Array, Ctx, Exception, Function, IntoJs, Object, Type, TypedArray, Value};

use super::session::{InkKind, PaintJob, PaintTool, Res, SelectJob, SelectKind, SelectMode, Selection, Session};
use crate::base64;
use crate::paths::shown;
use crate::tools::{Brush, BrushType, Pt};
use crate::view::{GridArea, grid_text};

pub type Shared = Rc<RefCell<Session>>;

/// The image handle of the prelude: sprite, layer and frame in one number.
const LAYER_BITS: u32 = 21;
const FRAME_BITS: u32 = 16;

pub fn image_key(doc: u32, layer: u32, frame: u16) -> f64 {
    ((u64::from(doc) << (LAYER_BITS + FRAME_BITS)) | (u64::from(layer) << FRAME_BITS) | u64::from(frame)) as f64
}

fn image_handle(key: f64) -> (u32, u32, u16) {
    let key = key as u64;
    (
        (key >> (LAYER_BITS + FRAME_BITS)) as u32,
        ((key >> FRAME_BITS) & ((1 << LAYER_BITS) - 1)) as u32,
        (key & 0xFFFF) as u16,
    )
}

fn js<T>(ctx: &Ctx<'_>, result: Res<T>) -> rquickjs::Result<T> {
    result.map_err(|message| Exception::throw_message(ctx, &message))
}

fn describe(value: &Value<'_>) -> String {
    match value.type_of() {
        Type::Undefined | Type::Uninitialized => "undefined".into(),
        Type::Null => "null".into(),
        Type::String => {
            let text = value.as_string().and_then(|s| s.to_string().ok()).unwrap_or_default();
            format!("the string {:?}", text.chars().take(40).collect::<String>())
        }
        Type::Int | Type::Float => match value.as_number() {
            Some(n) if n.is_nan() => "NaN".into(),
            Some(n) if n.is_infinite() => "Infinity".into(),
            Some(n) => n.to_string(),
            None => "a number".into(),
        },
        Type::Bool => value.as_bool().map(|b| b.to_string()).unwrap_or_default(),
        Type::Array => "an array".into(),
        Type::Function | Type::Constructor => "a function".into(),
        _ => "an object".into(),
    }
}

fn coordinate(ctx: &Ctx<'_>, call: &str, name: &str, value: &Value<'_>) -> rquickjs::Result<i64> {
    match value.as_number() {
        Some(n) if n.is_finite() => Ok(n.trunc() as i64),
        _ => Err(Exception::throw_type(
            ctx,
            &format!("{call}: {name} must be a number, and it is {}.", describe(value)),
        )),
    }
}

fn color(ctx: &Ctx<'_>, call: &str, value: &Value<'_>) -> rquickjs::Result<u32> {
    const HINT: &str = "Make a colour with app.pixelColor.rgba(red, green, blue, alpha).";
    match value.as_number() {
        Some(n) if n.is_finite() => {
            let n = n.trunc();
            if (0.0..=4_294_967_295.0).contains(&n) {
                Ok(n as u32)
            } else {
                Err(Exception::throw_range(
                    ctx,
                    &format!(
                        "{call}: the colour {n} is not from 0 to 4294967295. {HINT} A colour from bit operators can be negative: add `>>> 0`."
                    ),
                ))
            }
        }
        _ => Err(Exception::throw_type(
            ctx,
            &format!("{call}: the colour must be a number, and it is {}. {HINT}", describe(value)),
        )),
    }
}

fn bytes_of<'a>(array: &'a TypedArray<'_, u8>) -> &'a [u8] {
    // SAFETY: the slice is used before this native function returns, and no JavaScript runs in that time,
    // so the buffer of the array cannot move or go away.
    unsafe { array.as_slice() }
}

fn io_text(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "the file or its folder does not exist".into(),
        std::io::ErrorKind::PermissionDenied => "the system does not permit it".into(),
        _ => error.to_string(),
    }
}

fn seconds(meta: &std::fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0.0, |d| d.as_secs() as f64)
}

fn make_parent(call: &str, path: &Path) -> Res<()> {
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => {
            std::fs::create_dir_all(parent).map_err(|e| format!("{call}: cannot make the folder \"{}\": {}", shown(parent), io_text(&e)))
        }
        _ => Ok(()),
    }
}

fn write_file(call: &str, path: &Path, bytes: &[u8]) -> Res<f64> {
    make_parent(call, path)?;
    std::fs::write(path, bytes).map_err(|e| format!("{call}: cannot write \"{}\": {}", shown(path), io_text(&e)))?;
    Ok(bytes.len() as f64)
}

/// The points of a tool call: x, y and pressure for each point. The `as` of Rust keeps a number that is
/// too large at the limit.
fn stroke_points(numbers: &[f64]) -> Vec<Pt> {
    numbers
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[x, y, pressure]| Pt {
            x: x as i32,
            y: y as i32,
            pressure: pressure as f32,
        })
        .collect()
}

/// Adds one native function to the host object. The body gets the session (`$s`) and the context (`$c`).
macro_rules! native {
    ($ctx:ident, $host:ident, $session:ident, $name:literal, |$s:ident, $c:ident $(, $arg:ident : $ty:ty)*| -> $ret:ty $body:block) => {{
        let $s = $session.clone();
        $host.set(
            $name,
            Function::new($ctx.clone(), move |$c: Ctx<'js>, $($arg: $ty),*| -> rquickjs::Result<$ret> { $body })?,
        )?;
    }};
}

pub fn natives<'js>(ctx: &Ctx<'js>, session: &Shared) -> rquickjs::Result<Object<'js>> {
    let host = Object::new(ctx.clone())?;

    native!(ctx, host, session, "log", |s, _c, text: String| -> () {
        s.borrow_mut().log(&text);
        Ok(())
    });
    native!(ctx, host, session, "version", |_s, _c| -> String {
        Ok(env!("CARGO_PKG_VERSION").to_string())
    });
    native!(ctx, host, session, "platform", |_s, _c| -> String {
        Ok(std::env::consts::OS.to_string())
    });

    native!(ctx, host, session, "check", |s, c, rules: String| -> String {
        js(&c, s.borrow().check(&rules))
    });

    // --- Sprites ---
    native!(ctx, host, session, "open", |s, c, path: String| -> u32 {
        js(&c, s.borrow_mut().open(&path))
    });
    native!(ctx, host, session, "newFile", |s, c, width: f64, height: f64, ground: u8| -> u32 {
        js(&c, s.borrow_mut().new_file(width as i64, height as i64, ground))
    });
    native!(ctx, host, session, "activeDoc", |s, _c| -> f64 {
        Ok(s.borrow().active().map_or(-1.0, f64::from))
    });
    native!(ctx, host, session, "activeImage", |s, _c| -> f64 {
        Ok(s.borrow()
            .active_image()
            .map_or(-1.0, |(doc, layer, frame)| image_key(doc, layer, frame)))
    });
    native!(ctx, host, session, "activeLayer", |s, _c| -> u32 {
        Ok(s.borrow().active_numbers().0 as u32)
    });
    native!(ctx, host, session, "activeFrame", |s, _c| -> u32 {
        Ok(u32::from(s.borrow().active_numbers().1))
    });
    native!(ctx, host, session, "colorMode", |s, c, d: u32| -> u32 {
        js(&c, s.borrow().color_mode(d).map(u32::from))
    });
    native!(ctx, host, session, "width", |s, c, d: u32| -> u32 {
        js(&c, s.borrow().width(d).map(u32::from))
    });
    native!(ctx, host, session, "height", |s, c, d: u32| -> u32 {
        js(&c, s.borrow().height(d).map(u32::from))
    });
    native!(ctx, host, session, "setWidth", |s, c, d: u32, width: f64| -> () {
        js(&c, s.borrow_mut().set_size(d, Some(width as i64), None))
    });
    native!(ctx, host, session, "setHeight", |s, c, d: u32, height: f64| -> () {
        js(&c, s.borrow_mut().set_size(d, None, Some(height as i64)))
    });
    native!(ctx, host, session, "filename", |s, c, d: u32| -> String {
        js(&c, s.borrow().filename(d))
    });
    native!(ctx, host, session, "layerCount", |s, c, d: u32| -> u32 {
        js(&c, s.borrow().layer_count(d).map(|n| n as u32))
    });
    native!(ctx, host, session, "frameCount", |s, c, d: u32| -> u32 {
        js(&c, s.borrow().frame_count(d).map(|n| n as u32))
    });
    native!(ctx, host, session, "frameDuration", |s, c, d: u32, frame: u32| -> u32 {
        js(&c, s.borrow().frame_duration(d, frame as usize).map(u32::from))
    });
    native!(ctx, host, session, "layerUid", |s, c, d: u32, index: f64| -> f64 {
        js(&c, s.borrow().layer_uid(d, index as i64).map(|uid| uid.map_or(-1.0, f64::from)))
    });
    native!(ctx, host, session, "save", |s, c, d: u32| -> () { js(&c, s.borrow_mut().save(d)) });
    native!(ctx, host, session, "saveAs", |s, c, d: u32, path: String, copy: bool| -> () {
        js(&c, s.borrow_mut().save_as(d, &path, copy))
    });
    native!(ctx, host, session, "close", |s, c, d: u32| -> () {
        js(&c, s.borrow_mut().close(d))
    });
    // The area is x, y, width, height, layer and frame. A number below 0 means "not given".
    native!(ctx, host, session, "grid", |s, c, d: u32, area: Vec<f64>| -> String {
        let session = s.borrow();
        let at = |index: usize| area.get(index).copied().unwrap_or(-1.0);
        let size = |value: f64| if value < 0.0 { None } else { Some(value as i64) };
        let area = GridArea {
            x: at(0) as i64,
            y: at(1) as i64,
            width: size(at(2)),
            height: size(at(3)),
            layer: if at(4) < 0.0 { None } else { Some(at(4) as usize) },
            frame: if at(5) < 0.0 {
                js(&c, session.active_frame(d))?
            } else {
                at(5).min(65535.0) as u16
            },
        };
        let sprite = js(&c, session.sprite(d))?;
        js(&c, grid_text(sprite, &area))
    });

    // --- Selection ---
    native!(ctx, host, session, "selBounds", |s, c, d: u32| -> Vec<i32> {
        let session = s.borrow();
        let selection = js(&c, session.selection(d))?;
        Ok(selection.map_or(Vec::new(), |s| vec![s.x, s.y, s.width, s.height]))
    });
    native!(ctx, host, session, "select", |s,
                                           c,
                                           d: u32,
                                           x: f64,
                                           y: f64,
                                           width: f64,
                                           height: f64|
     -> () {
        // The `as` of Rust keeps a number that is too large at the limit.
        let selection = Selection {
            x: x as i32,
            y: y as i32,
            width: width as i32,
            height: height as i32,
            bits: None,
        };
        js(&c, s.borrow_mut().set_selection(d, Some(selection)))
    });
    native!(ctx, host, session, "selectAll", |s, c, d: u32| -> () {
        js(&c, s.borrow_mut().select_all(d))
    });
    native!(ctx, host, session, "deselect", |s, c, d: u32| -> () {
        js(&c, s.borrow_mut().set_selection(d, None))
    });

    // --- Tools ---
    // The prelude checks each value and sends numbers: see `toolNumbers` there for the order.
    native!(ctx, host, session, "paint", |s,
                                          c,
                                          call: String,
                                          n: Vec<f64>,
                                          points: Vec<f64>|
     -> () {
        let at = |index: usize| n.get(index).copied().unwrap_or(-1.0);
        let chosen = |index: usize| if at(index) < 0.0 { None } else { Some(at(index) as i64) };
        let tool = match at(0) as i64 {
            0 => PaintTool::Pencil,
            1 => PaintTool::Eraser,
            2 => PaintTool::Contour,
            3 => PaintTool::Line,
            4 => PaintTool::Rectangle,
            5 => PaintTool::Ellipse,
            _ => PaintTool::Fill,
        };
        let ink = match at(1) as i64 {
            0 => Some(InkKind::Paint),
            1 => Some(InkKind::PaintFg),
            2 => Some(InkKind::PaintBg),
            3 => Some(InkKind::PaintCopy),
            4 => Some(InkKind::PaintLockAlpha),
            5 => Some(InkKind::Eraser),
            6 => Some(InkKind::ReplaceFgWithBg),
            7 => Some(InkKind::ReplaceBgWithFg),
            _ => None,
        };
        let brush_type = match at(6) as i64 {
            1 => BrushType::Square,
            2 => BrushType::Line,
            _ => BrushType::Circle,
        };
        let job = PaintJob {
            tool,
            ink,
            layer: chosen(2),
            frame: chosen(3),
            color: if at(4) < 0.0 { None } else { Some(at(4) as u32) },
            opacity: at(5) as i32,
            brush: Brush::new(brush_type, at(7) as i32, at(8) as i32),
            filled: at(9) > 0.0,
            tolerance: at(10) as i32,
            contiguous: at(11) > 0.0,
            points: stroke_points(&points),
        };
        js(&c, s.borrow_mut().paint(&call, job))
    });
    native!(ctx, host, session, "selectTool", |s,
                                               c,
                                               d: u32,
                                               call: String,
                                               n: Vec<f64>,
                                               points: Vec<f64>|
     -> () {
        let at = |index: usize| n.get(index).copied().unwrap_or(-1.0);
        let chosen = |index: usize| if at(index) < 0.0 { None } else { Some(at(index) as i64) };
        let job = SelectJob {
            kind: match at(0) as i64 {
                0 => SelectKind::Lasso,
                1 => SelectKind::Polygon,
                _ => SelectKind::MagicWand,
            },
            mode: match at(1) as i64 {
                1 => SelectMode::Add,
                2 => SelectMode::Subtract,
                _ => SelectMode::Replace,
            },
            layer: chosen(2),
            frame: chosen(3),
            tolerance: at(4) as i32,
            contiguous: at(5) > 0.0,
            points: stroke_points(&points),
        };
        js(&c, s.borrow_mut().select_tool(d, &call, job))
    });

    // --- Layers and cels ---
    native!(ctx, host, session, "layerName", |s, c, d: u32, u: u32| -> String {
        js(&c, s.borrow().layer_name(d, u))
    });
    native!(ctx, host, session, "setLayerName", |s, c, d: u32, u: u32, name: String| -> () {
        js(&c, s.borrow_mut().set_layer_name(d, u, &name))
    });
    native!(ctx, host, session, "layerVisible", |s, c, d: u32, u: u32| -> bool {
        js(&c, s.borrow().layer_visible(d, u))
    });
    native!(ctx, host, session, "setLayerVisible", |s, c, d: u32, u: u32, visible: bool| -> () {
        js(&c, s.borrow_mut().set_layer_visible(d, u, visible))
    });
    native!(ctx, host, session, "hasCel", |s, c, d: u32, u: u32, frame: f64| -> bool {
        js(&c, s.borrow().has_cel(d, u, frame as i64))
    });
    native!(ctx, host, session, "createCel", |s, c, d: u32, u: u32, frame: f64| -> u32 {
        js(&c, s.borrow_mut().create_cel(d, u, frame as i64).map(u32::from))
    });
    native!(ctx, host, session, "celX", |s, c, d: u32, u: u32, frame: u16| -> i32 {
        js(&c, s.borrow().cel_position(d, u, frame).map(|(x, _)| i32::from(x)))
    });
    native!(ctx, host, session, "celY", |s, c, d: u32, u: u32, frame: u16| -> i32 {
        js(&c, s.borrow().cel_position(d, u, frame).map(|(_, y)| i32::from(y)))
    });
    native!(ctx, host, session, "setCelX", |s, c, d: u32, u: u32, frame: u16, x: f64| -> () {
        js(&c, s.borrow_mut().set_cel_position(d, u, frame, Some(x as i64), None))
    });
    native!(ctx, host, session, "setCelY", |s, c, d: u32, u: u32, frame: u16, y: f64| -> () {
        js(&c, s.borrow_mut().set_cel_position(d, u, frame, None, Some(y as i64)))
    });

    // --- Images ---
    native!(ctx, host, session, "imageWidth", |s, c, key: f64| -> u32 {
        let (d, u, f) = image_handle(key);
        js(&c, s.borrow().image_size(d, u, f).map(|(width, _)| width))
    });
    native!(ctx, host, session, "imageHeight", |s, c, key: f64| -> u32 {
        let (d, u, f) = image_handle(key);
        js(&c, s.borrow().image_size(d, u, f).map(|(_, height)| height))
    });
    native!(ctx, host, session, "getPixel", |s,
                                             c,
                                             key: f64,
                                             x: Value<'js>,
                                             y: Value<'js>|
     -> f64 {
        let (d, u, f) = image_handle(key);
        let x = coordinate(&c, "getPixel(x, y)", "x", &x)?;
        let y = coordinate(&c, "getPixel(x, y)", "y", &y)?;
        js(&c, s.borrow().get_pixel(d, u, f, x, y).map(f64::from))
    });
    native!(ctx, host, session, "putPixel", |s,
                                             c,
                                             key: f64,
                                             x: Value<'js>,
                                             y: Value<'js>,
                                             value: Value<'js>|
     -> () {
        let (d, u, f) = image_handle(key);
        let x = coordinate(&c, "putPixel(x, y, color)", "x", &x)?;
        let y = coordinate(&c, "putPixel(x, y, color)", "y", &y)?;
        let value = color(&c, "putPixel(x, y, color)", &value)?;
        js(&c, s.borrow_mut().put_pixel(d, u, f, x, y, value))
    });
    native!(ctx, host, session, "clear", |s, c, key: f64, value: Value<'js>| -> () {
        let (d, u, f) = image_handle(key);
        let value = color(&c, "clear(color)", &value)?;
        js(&c, s.borrow_mut().clear(d, u, f, value))
    });
    // The area is x, y, width and height in the image. A width or a height below 0 means "to the edge".
    native!(ctx, host, session, "imageGrid", |s, c, key: f64, area: Vec<f64>| -> String {
        let (d, u, f) = image_handle(key);
        let at = |index: usize| area.get(index).copied().unwrap_or(-1.0);
        let size = |value: f64| if value < 0.0 { None } else { Some(value as i64) };
        js(
            &c,
            s.borrow()
                .image_grid(d, u, f, (at(0) as i64, at(1) as i64), (size(at(2)), size(at(3)))),
        )
    });
    native!(ctx, host, session, "getImageData", |s, c, key: f64| -> TypedArray<'js, u8> {
        let (d, u, f) = image_handle(key);
        let data = js(&c, s.borrow().image_data(d, u, f))?;
        TypedArray::<u8>::new(c, data)
    });
    native!(ctx, host, session, "putImageData", |s,
                                                 c,
                                                 key: f64,
                                                 data: TypedArray<'js, u8>|
     -> () {
        let (d, u, f) = image_handle(key);
        js(&c, s.borrow_mut().put_image_data(d, u, f, bytes_of(&data)))
    });

    // --- Commands ---
    native!(ctx, host, session, "newLayer", |s, c, name: String, top: bool| -> () {
        js(&c, s.borrow_mut().new_layer(Some(&name), top))
    });
    native!(ctx, host, session, "newFrame", |s, c| -> () { js(&c, s.borrow_mut().new_frame()) });
    native!(ctx, host, session, "cropSprite", |s, c| -> bool {
        js(&c, s.borrow_mut().crop_sprite())
    });
    native!(ctx, host, session, "spriteSize", |s, c, width: f64, height: f64| -> () {
        js(&c, s.borrow_mut().sprite_size(width as i64, height as i64))
    });
    native!(ctx, host, session, "toRgb", |s, c| -> bool { js(&c, s.borrow_mut().to_rgb()) });
    native!(ctx, host, session, "undo", |s, _c| -> bool { Ok(s.borrow_mut().undo()) });
    native!(ctx, host, session, "transaction", |s, _c, begin: bool, keep: bool| -> () {
        if begin {
            s.borrow_mut().begin_transaction();
        } else {
            s.borrow_mut().end_transaction(keep);
        }
        Ok(())
    });

    // --- Files ---
    native!(ctx, host, session, "fsRead", |s, c, path: String, encoding: u8| -> Value<'js> {
        let full = js(&c, s.borrow().resolve("fs.readFile", &path))?;
        let bytes = js(
            &c,
            std::fs::read(&full).map_err(|e| format!("fs.readFile: cannot read \"{}\": {}", shown(&full), io_text(&e))),
        )?;
        match encoding {
            1 => TypedArray::<u8>::new(c.clone(), bytes)?.into_js(&c),
            2 => base64::encode(&bytes).into_js(&c),
            _ => String::from_utf8_lossy(&bytes).into_owned().into_js(&c),
        }
    });
    native!(ctx, host, session, "fsWriteText", |s,
                                                c,
                                                path: String,
                                                text: String,
                                                is_base64: bool|
     -> f64 {
        let full = js(&c, s.borrow().resolve("fs.writeFile", &path))?;
        let bytes = if is_base64 {
            js(
                &c,
                base64::decode(&text).ok_or_else(|| "fs.writeFile: the content is not base64 text".to_string()),
            )?
        } else {
            text.into_bytes()
        };
        js(&c, write_file("fs.writeFile", &full, &bytes))
    });
    native!(ctx, host, session, "fsWriteBytes", |s,
                                                 c,
                                                 path: String,
                                                 data: TypedArray<'js, u8>|
     -> f64 {
        let full = js(&c, s.borrow().resolve("fs.writeFile", &path))?;
        js(&c, write_file("fs.writeFile", &full, bytes_of(&data)))
    });
    native!(ctx, host, session, "fsStat", |s, c, path: String| -> Object<'js> {
        let full = js(&c, s.borrow().resolve("fs.stat", &path))?;
        let meta = js(
            &c,
            std::fs::metadata(&full).map_err(|e| format!("fs.stat: \"{}\": {}", shown(&full), io_text(&e))),
        )?;
        let entry = Object::new(c.clone())?;
        entry.set("path", shown(&full))?;
        entry.set("lastModified", seconds(&meta))?;
        entry.set("size", if meta.is_file() { meta.len() as f64 } else { 0.0 })?;
        entry.set("isDirectory", meta.is_dir())?;
        entry.set("isFile", meta.is_file())?;
        Ok(entry)
    });
    native!(ctx, host, session, "fsList", |s, c, path: String| -> Array<'js> {
        let full = js(&c, s.borrow().resolve("fs.listDir", &path))?;
        let read = std::fs::read_dir(&full).map_err(|e| {
            let cause = if full.is_file() {
                "it is a file, not a folder".to_string()
            } else {
                io_text(&e)
            };
            format!("fs.listDir: \"{}\": {cause}", shown(&full))
        });
        let mut entries: Vec<_> = js(&c, read)?.filter_map(|entry| entry.ok()).collect();
        // A fixed order: the system gives the names in no order.
        entries.sort_by_key(|entry| entry.file_name());
        let list = Array::new(c.clone())?;
        for (index, entry) in entries.iter().enumerate() {
            let Ok(meta) = entry.metadata() else { continue };
            let item = Object::new(c.clone())?;
            item.set("name", entry.file_name().to_string_lossy().into_owned())?;
            item.set("isFile", meta.is_file())?;
            item.set("isDirectory", meta.is_dir())?;
            item.set("size", if meta.is_file() { meta.len() as f64 } else { 0.0 })?;
            item.set("lastModified", seconds(&meta))?;
            list.set(index, item)?;
        }
        Ok(list)
    });
    native!(ctx, host, session, "fsCopy", |s,
                                           c,
                                           from: String,
                                           to: String,
                                           append: bool|
     -> f64 {
        let source = js(&c, s.borrow().resolve("fs.copyFile", &from))?;
        let target = js(&c, s.borrow().resolve("fs.copyFile", &to))?;
        let bytes = js(
            &c,
            std::fs::read(&source).map_err(|e| format!("fs.copyFile: cannot read \"{}\": {}", shown(&source), io_text(&e))),
        )?;
        if !append {
            return js(&c, write_file("fs.copyFile", &target, &bytes));
        }
        js(&c, make_parent("fs.copyFile", &target))?;
        let added = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&target)
            .and_then(|mut file| std::io::Write::write_all(&mut file, &bytes))
            .map_err(|e| format!("fs.copyFile: cannot write \"{}\": {}", shown(&target), io_text(&e)));
        js(&c, added)?;
        Ok(bytes.len() as f64)
    });
    native!(ctx, host, session, "fsDelete", |s, c, path: String| -> Object<'js> {
        let full = js(&c, s.borrow().resolve("fs.deleteFile", &path))?;
        let removed = if full.is_dir() {
            std::fs::remove_dir(&full)
        } else {
            std::fs::remove_file(&full)
        };
        js(
            &c,
            removed.map_err(|e| format!("fs.deleteFile: cannot delete \"{}\": {}", shown(&full), io_text(&e))),
        )?;
        let entry = Object::new(c.clone())?;
        entry.set("deleted", true)?;
        entry.set("path", shown(&full))?;
        Ok(entry)
    });

    Ok(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_handle_keeps_its_three_numbers() {
        for handle in [(1, 1, 0), (65_000, 2_000_000, 65_535), (7, 0, 12)] {
            let key = image_key(handle.0, handle.1, handle.2);
            assert!(key < 9_007_199_254_740_992.0);
            assert_eq!(image_handle(key), handle);
        }
    }
}
