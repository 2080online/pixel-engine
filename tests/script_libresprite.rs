//! The script API against today's stack: one script runs in today's LibreSprite MCP wrapper and in the engine,
//! and the two runs must print the same text and leave the same files.
//!
//! The reference is the wrapper of today's server (`headless.py`), not the bare binary: the wrapper replaces
//! `console.log`, `save` and `saveAs`, and that is what an agent's script meets today.
//!
//! The tests need `PIXEL_ENGINE_LIBRESPRITE` (the binary), `PIXEL_ENGINE_LIBRESPRITE_MCP` (the folder of the
//! server's source) and `python3`. Without them they print "skipped" and pass. With
//! `PIXEL_ENGINE_REQUIRE_LIBRESPRITE=1` a missing part is a failure.
//!
//! The scripts keep away from the deliberate differences from LibreSprite (docs/libresprite-compatibility.md): each `command.NewLayer()`
//! is followed by `createCel`, no script reads a name that does not exist, and no script opens a missing file.
//! No script writes a pixel at a negative position: today's binary stops with a memory error after
//! `putPixel(-1, 0, colour)` (measured 2026-12-08), and the engine does nothing.

mod common;

use std::path::Path;

use common::{Rng, random_image};
use pixel_engine::ase::write_ase;
use pixel_engine::png_io::{write_png, write_png_rgb};
use pixel_engine::{Cel, Frame, Layer, Sprite};

const HELPERS: &str = r#"
function P() { console.log(Array.prototype.join.call(arguments, " | ")); }
function T(name, f) { try { P(name, f()); } catch (e) { P(name, "THROWS"); } }
var col = app.pixelColor;
function fresh(w, h, extra) { var a = { width: w, height: h }; for (var k in (extra || {})) a[k] = extra[k]; command.NewFile(a); return app.activeSprite; }
function px(img) { if (!img) return "no image"; var d = img.getImageData(), out = []; for (var i = 0; i < d.length; i += 4) out.push(d[i] + "," + d[i+1] + "," + d[i+2] + "," + d[i+3]); return img.width + "x" + img.height + ": " + out.join(" "); }
function desc() {
  var s = app.activeSprite, out = [];
  for (var i = 0; i < s.layerCount; i++) {
    var L = s.layer(i), c = L.cel(app.activeFrameNumber);
    out.push(i + ":" + L.name + (L.isVisible ? "" : " hidden") + (c ? " cel@" + c.x + "," + c.y + " " + c.image.width + "x" + c.image.height : " nocel"));
  }
  return s.width + "x" + s.height + " frames " + s.totalFrames + " active " + app.activeLayerNumber + "/" + app.activeFrameNumber +
    " sel " + JSON.stringify(s.selection.bounds) + " ; " + out.join(" ; ");
}
function paint(img, seed) { for (var y = 0; y < img.height; y++) for (var x = 0; x < img.width; x++) if ((x * 7 + y * 3 + seed) % 4 !== 0) img.putPixel(x, y, col.rgba((x * 40 + seed) & 255, (y * 50 + seed * 3) & 255, (seed * 20) & 255, (x + y + seed) % 5 === 0 ? 128 : 255)); }
"#;

fn none(_: &Path) {}

fn compare(name: &str, setup: &dyn Fn(&Path), body: &str) {
    common::today::compare(name, setup, HELPERS, body);
}

#[test]
fn colours_and_pixel_calls() {
    compare(
        "pixels",
        &none,
        r#"
P("rgba", col.rgba(1, 2, 3, 4), col.rgba(255, 255, 255), col.rgba(300, -1, 2.7, 255), col.rgba(0, 0, 0, 0));
P("parts", col.rgbaR(4278387201), col.rgbaG(4278387201), col.rgbaB(4278387201), col.rgbaA(4278387201), col.rgbaA(-5), col.rgbaR(1e12), col.rgbaG(2.9));
var s = fresh(4, 3), img = app.activeImage;
P("new", s.width, s.height, s.layerCount, s.totalFrames, s.colorMode === ColorMode.RGB, img.width, img.height, img.format, img.stride, s.filename);
paint(img, 3);
P("painted", px(img));
img.putPixel(1.9, 1.2, col.rgba(7, 8, 9, 255));
img.putPixel(4, 0, col.rgba(9, 9, 9, 255)); img.putPixel(0, 3, col.rgba(9, 9, 9, 255));
P("outside and fraction", px(img));
P("getPixel", img.getPixel(0, 0), img.getPixel(1, 1), img.getPixel(3, 2), img.getPixel(2.7, 0.2));
var d = img.getImageData();
P("data", d.length, d instanceof Uint8Array);
for (var i = 0; i < d.length; i += 4) { d[i] = 255 - d[i]; }
P("the copy does not write", px(img));
img.putImageData(d);
P("putImageData", px(img));
img.clear();
P("clear", px(img));
img.clear(col.rgba(1, 2, 3, 200));
P("clear colour", px(img));
P("identity", s.layer(0) === s.layer(0), s.layer(0).cel(0) === s.layer(0).cel(0), s.layer(5) === null, s.layer(0).cel(3) === null);
P("names", s.layer(0).name, s.layer(0).isVisible, app.activeLayerNumber, app.activeFrameNumber);
"#,
    );
}

#[test]
fn saves_and_file_names() {
    compare(
        "saves",
        &none,
        r#"
var s = fresh(3, 2); paint(app.activeImage, 1);
P("A", s.filename);
T("A save with no file", function () { s.save(); return "saved"; });
s.saveAs(W + "a1.ase"); P("A", s.filename);
s.save(); P("A", s.filename);
s.saveAs(W + "a2.png"); P("A", s.filename);
s.saveAs(W + "a3.png", true); P("A", s.filename);
app.activeImage.putPixel(0, 0, col.rgba(1, 1, 1, 255));
s.save(); P("A", s.filename);
s.saveAs(); P("A", s.filename);
T("A copy with no name", function () { s.saveAs("", true); return "saved"; });
T("A missing folder", function () { s.saveAs(W + "none/x.png"); return "saved"; });
T("A unknown type", function () { s.saveAs(W + "x.zzz"); return "saved"; });
T("A no type", function () { s.saveAs(W + "x"); return "saved"; });
P("A", s.filename);

var b = fresh(3, 2); paint(app.activeImage, 2);
command.NewFrame(); app.activeImage.putPixel(0, 0, col.rgba(200, 0, 0, 255));
command.NewFrame(); app.activeImage.putPixel(1, 0, col.rgba(0, 200, 0, 255));
P("B", desc());
b.saveAs(W + "b1.ase"); P("B", b.filename);
b.saveAs(W + "walk.png"); P("B", b.filename);
b.save(); P("B", b.filename);
b.saveAs(W + "b2.png", true); P("B", b.filename);
b.saveAs(W + "walk_08.png", true);
b.saveAs(W + "c099.png", true);
b.saveAs(W + "copy2-3.png", true);
b.saveAs(W + "copyz0.png", true);
b.saveAs(W + "b3.ase"); P("B", b.filename);
"#,
    );
}

fn pictures(work: &Path) {
    let mut rng = Rng::new(31);
    let image = random_image(&mut rng, 5, 4);
    std::fs::write(work.join("rgba.png"), write_png(&image).unwrap()).unwrap();
    std::fs::write(work.join("rgb.png"), write_png_rgb(&image).unwrap()).unwrap();
}

#[test]
fn background_layers_and_png_types() {
    compare(
        "background",
        &pictures,
        r#"
app.open(W + "rgba.png"); P("rgba", desc(), px(app.activeImage), app.activeSprite.filename === W + "rgba.png");
app.open(W + "rgb.png"); P("rgb", desc(), px(app.activeImage));
app.activeImage.putPixel(0, 0, col.rgba(10, 20, 30, 128)); app.activeImage.putPixel(1, 0, 0);
P("rgb written", px(app.activeImage));
app.activeSprite.saveAs(W + "bg1.png", true);
command.NewLayer(); app.activeSprite.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
app.activeImage.putPixel(0, 0, col.rgba(200, 100, 50, 128)); app.activeImage.putPixel(1, 0, col.rgba(200, 100, 50, 128)); app.activeImage.putPixel(2, 1, col.rgba(200, 100, 50, 128));
P("two layers", desc());
app.activeSprite.saveAs(W + "bg2.png", true);
app.activeSprite.saveAs(W + "bg2.ase", true);
app.activeSprite.layer(0).isVisible = false;
app.activeSprite.saveAs(W + "bg3.png", true);
app.activeSprite.layer(0).isVisible = true;
app.activeSprite.save();

fresh(3, 2, { background: "white" }); P("white", desc(), px(app.activeImage)); app.activeSprite.saveAs(W + "white.png");
fresh(3, 2, { background: "black" }); P("black", desc(), px(app.activeImage)); app.activeSprite.saveAs(W + "black.ase");
fresh(3, 2, { background: "transparent", "color-mode": "rgb" }); P("clear", desc(), px(app.activeImage));
fresh(2.9, 3.2); P("fractions", desc());
fresh("4", "5"); P("strings", desc());
"#,
    );
}

fn layered(work: &Path) {
    let mut rng = Rng::new(77);
    let mut sprite = Sprite::new(6, 5).unwrap();
    sprite.frames = vec![Frame { duration_ms: 100 }, Frame { duration_ms: 250 }];
    for (index, name) in ["base", "Layer 4", "ink", "Layer 2x"].iter().enumerate() {
        let mut layer = Layer::new(name);
        if index == 2 {
            layer.set_visible(false);
        }
        if index == 1 {
            layer.opacity = 140;
        }
        for frame in 0..2u16 {
            if index == 3 && frame == 1 {
                continue;
            }
            let (w, h) = (rng.between(1, 7) as u32, rng.between(1, 6) as u32);
            layer.cels.insert(
                frame,
                Cel::new(rng.between(-2, 3) as i16, rng.between(-2, 3) as i16, random_image(&mut rng, w, h)),
            );
        }
        sprite.layers.push(layer);
    }
    std::fs::write(work.join("multi.ase"), write_ase(&sprite).unwrap()).unwrap();
}

#[test]
fn layers_cels_and_new_layers() {
    compare(
        "layers",
        &layered,
        r#"
app.open(W + "multi.ase");
var s = app.activeSprite;
P("open", desc());
for (var i = 0; i < s.layerCount; i++) for (var f = 0; f < s.totalFrames; f++) { var c = s.layer(i).cel(f); P("cel", i, f, c ? c.x + "," + c.y + " " + px(c.image) : "none"); }
command.NewLayer(); s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
P("new above the active layer", desc(), px(app.activeImage));
command.NewLayer({ name: "T", top: true }); s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
P("new at the top", desc());
command.NewLayer({ name: "" }); s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
P("empty name", desc());
app.activeImage.putPixel(2, 2, col.rgba(250, 0, 250, 255));
s.layer(0).name = "ground"; s.layer(2).isVisible = false; s.layer(3).isVisible = true;
s.layer(0).cel(0).setPosition(1, -1);
var c1 = s.layer(1).createCel(1);
P("changed", desc(), s.layer(0).cel(0).x, s.layer(0).cel(0).y);
s.saveAs(W + "out.ase"); s.saveAs(W + "out.png", true);
"#,
    );
}

#[test]
fn sprite_size() {
    compare(
        "size",
        &none,
        r#"
var s = fresh(4, 3), img = app.activeImage;
for (var y = 0; y < 3; y++) for (var x = 0; x < 4; x++) if ((x + y) % 3 !== 2) img.putPixel(x, y, col.rgba(10 * x + 1, 10 * y + 1, 7, 255));
P("source", px(img));
P("8x6", command.SpriteSize({ width: 8, height: 6 }), desc(), px(app.activeImage));
P("undo", command.Undo(), desc(), px(app.activeImage));
P("6x5", command.SpriteSize({ "use-ui": false, width: 6, height: 5, "resize-method": "nearest-neighbor" }), desc(), px(app.activeImage));
command.Undo();
s.layer(0).cel(0).setPosition(-1, 2);
P("2x2 with a moved cel", command.SpriteSize({ width: 2, height: 2 }), desc(), px(app.activeImage));
command.Undo();
P("width only", command.SpriteSize({ width: 7 }), desc());
command.Undo();
P("height as text", command.SpriteSize({ height: "9" }), desc());
command.Undo();
P("nothing", command.SpriteSize(), desc());
s.selection.select(1, 1, 2, 1);
P("selection", command.SpriteSize({ width: 8, height: 6 }), desc());
P("selection back", command.Undo(), desc());
P("3x1", command.SpriteSize({ width: 3, height: 1 }), desc(), px(app.activeImage));
P("13x7", command.SpriteSize({ width: 13, height: 7 }), desc(), px(app.activeImage));
s.saveAs(W + "sized.png");
"#,
    );
}

#[test]
fn crop_sprite() {
    compare(
        "crop",
        &none,
        r#"
var s = fresh(6, 5); paint(app.activeImage, 4);
P("no selection", command.CropSprite(), desc());
s.selection.select(1, 1, 3, 2);
P("inside", command.CropSprite(), desc(), px(app.activeImage));
s.saveAs(W + "crop1.png", true);
P("undo", command.Undo(), desc());
s.selection.select(2, 1, 9, 9);
P("past the edge", command.CropSprite(), desc());
s.saveAs(W + "crop2.png", true);
P("undo", command.Undo(), desc());
s.selection.select(-2, -1, 4, 3);
P("before the origin", command.CropSprite(), desc());
s.saveAs(W + "crop3.png", true);
command.Undo();
s.selection.select(10, 10, 2, 2);
P("outside", command.CropSprite(), desc());
s.saveAs(W + "crop4.png", true);
command.Undo();
s.selection.selectAll(); P("all", desc());
s.selection.deselect(); P("none", desc());
s.selection.select(1, 1, 0, 3); P("no width", desc());
s.selection.select(2, 2, 2, 2); s.selection.select(0, 1, 1, 1); P("second replaces first", desc());
"#,
    );
}

#[test]
fn undo_steps() {
    compare(
        "undo",
        &none,
        r#"
var s = fresh(4, 3), img = app.activeImage;
P("nothing to undo", command.Undo());
img.putPixel(0, 0, col.rgba(1, 1, 1, 255)); img.putPixel(1, 0, col.rgba(2, 2, 2, 255));
P("one pixel back", command.Undo(), px(app.activeImage));
img.clear(col.rgba(5, 5, 5, 255)); P("clear back", command.Undo(), px(app.activeImage));
var d = img.getImageData(); d[4] = 99; d[7] = 255; img.putImageData(d); P("data back", command.Undo(), px(app.activeImage));
command.NewLayer(); s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
P("layer", desc());
P("cel back", command.Undo(), s.layerCount, app.activeLayerNumber);
P("layer back", command.Undo(), desc());
command.NewFrame(); P("frame", desc()); P("frame back", command.Undo(), desc());
s.selection.select(1, 1, 2, 2); P("selection back", command.Undo(), desc());
img.putPixel(3, 2, col.rgba(8, 8, 8, 255));
s.layer(0).name = "renamed"; s.layer(0).isVisible = false; s.layer(0).cel(0).setPosition(2, 1);
P("these three are no steps", command.Undo(), desc(), px(app.activeImage));
app.transaction(function () { img.putPixel(0, 1, col.rgba(3, 3, 3, 255)); img.putPixel(1, 1, col.rgba(4, 4, 4, 255)); app.transaction(function () { img.putPixel(2, 1, col.rgba(6, 6, 6, 255)); }); });
P("transaction", px(app.activeImage));
P("transaction back", command.Undo(), px(app.activeImage));
P("the step before", command.Undo(), px(app.activeImage));
"#,
    );
}

#[test]
fn frames() {
    compare(
        "frames",
        &layered,
        r#"
app.open(W + "multi.ase");
var s = app.activeSprite;
command.NewFrame(); P("after frame 0", desc());
app.activeImage.putPixel(0, 0, col.rgba(1, 2, 3, 255));
for (var i = 0; i < s.layerCount; i++) for (var f = 0; f < s.totalFrames; f++) { var c = s.layer(i).cel(f); P("cel", i, f, c ? c.x + "," + c.y + " " + px(c.image) : "none"); }
command.NewFrame(); command.NewFrame(); P("two more", desc());
P("undo", command.Undo(), desc());
s.saveAs(W + "frames.ase"); s.saveAs(W + "f.png", true);
"#,
    );
}

#[test]
fn several_sprites() {
    compare(
        "several",
        &pictures,
        r#"
fresh(2, 2); app.activeImage.putPixel(0, 0, col.rgba(1, 1, 1, 255)); app.activeSprite.saveAs(W + "one.png");
app.open(W + "rgba.png"); P("opened", app.activeSprite.width, app.activeSprite.height);
fresh(7, 1); P("made", app.activeSprite.width);
P("close", app.activeDocument.close(), app.activeSprite.width, app.activeSprite.height);
P("close", app.activeDocument.close(), app.activeSprite.width, app.activeSprite.filename === W + "one.png");
P("close", app.activeDocument.close(), app.activeSprite === null, app.activeImage === null);
"#,
    );
}

#[test]
fn files_of_the_fs_object() {
    compare(
        "fs",
        &none,
        r#"
P("write", await fs.writeFile(W + "sub/a.txt", "héllo\nworld"));
P("read", await fs.readFile(W + "sub/a.txt"));
var b = await fs.readFile(W + "sub/a.txt", { encoding: "binary" }); P("bytes", b instanceof Uint8Array, b.length, b[1], b[2]);
P("base64", await fs.readFile(W + "sub/a.txt", { encoding: "base64" }));
P("write base64", await fs.writeFile(W + "b.bin", "AQID", { encoding: "base64" }));
var st = await fs.stat(W + "b.bin"); P("stat", st.path === W + "b.bin", st.size, st.isFile, st.isDirectory, typeof st.lastModified);
var sd = await fs.stat(W + "sub"); P("stat folder", sd.isFile, sd.isDirectory);
P("copy", await fs.copyFile(W + "b.bin", W + "deep/er/c.bin"));
P("append", await fs.copyFile(W + "b.bin", W + "deep/er/c.bin", true));
var list = (await fs.listDir(W)).sort(function (x, y) { return x.name < y.name ? -1 : 1; });
P("list", list.map(function (e) { return e.name + ":" + e.isFile + ":" + e.isDirectory + ":" + e.size; }).join(" "));
var gone = await fs.deleteFile(W + "b.bin"); P("delete", gone.deleted, gone.path === W + "b.bin");
try { await fs.readFile(W + "b.bin"); P("no error"); } catch (e) { P("read of a missing file", e instanceof Error); }
try { await fs.deleteFile(W + "deep"); P("no error"); } catch (e) { P("delete of a full folder", e instanceof Error); }
try { await fs.stat(W + "nothing"); P("no error"); } catch (e) { P("stat of a missing file", e instanceof Error); }
try { await fs.listDir(W + "sub/a.txt"); P("no error"); } catch (e) { P("list of a file", e instanceof Error); }
"#,
    );
}

#[test]
fn the_canvas_size_and_the_console() {
    compare(
        "canvas",
        &none,
        r#"
var s = fresh(4, 3); paint(app.activeImage, 6);
s.width = 6; s.height = 2; P("canvas", desc(), px(app.activeImage));
s.saveAs(W + "canvas.png", true);
P("undo", command.Undo(), desc());
P("undo", command.Undo(), desc());
console.log(1, "a", null, undefined, NaN, -0, 1e21, [1, 2, [3]], true, new Error("x"), new Uint8Array([1, 2]));
console.log();
console.log("two\nlines");
return;
"#,
    );
}
