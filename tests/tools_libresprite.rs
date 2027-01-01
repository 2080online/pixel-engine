//! The drawing tools and the selection tools against today's stack: random strokes, fills and selections run
//! in today's LibreSprite MCP wrapper and in the engine, and the two runs must print the same text and leave
//! the same files.
//!
//! Each script makes its own random calls from a seed, so both programs get the same calls. After each call
//! it prints the place, the size and a checksum of each cel's raw bytes, and the rectangle of the selection.
//! Every few calls it fills the selection on a layer of its own, so that the checksum shows each selected pixel.
//!
//! The tests need the same parts as `script_libresprite.rs`. Without them they print "skipped" and pass.
//!
//! The scripts keep away from the deliberate differences of the engine: each `command.NewLayer()` is followed
//! by a tool call or by `createCel` before the next print, and each value is one that both programs take.

mod common;

use std::path::Path;

const HELPERS: &str = r#"
var col = app.pixelColor;
var R = (function (seed) { var a = seed >>> 0; return function () { a = (a + 0x6D2B79F5) | 0; var t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; })(SEED);
function ri(a, b) { return a + Math.floor(R() * (b - a + 1)); }
function pick(list) { return list[ri(0, list.length - 1)]; }
function chance(p) { return R() < p; }
function hash(img) { var d = img.getImageData(), h = 2166136261; for (var i = 0; i < d.length; i++) h = Math.imul(h ^ d[i], 16777619); return (h >>> 0).toString(16); }
function celText(c) { return c ? "@" + c.x + "," + c.y + " " + c.image.width + "x" + c.image.height + " " + hash(c.image) : " -"; }
function state() {
  var s = app.activeSprite, out = [];
  for (var i = 0; i < s.layerCount; i++) for (var f = 0; f < s.totalFrames; f++) out.push(i + "/" + f + celText(s.layer(i).cel(f)));
  return s.width + "x" + s.height + " active " + app.activeLayerNumber + "/" + app.activeFrameNumber + " sel " + JSON.stringify(s.selection.bounds) + " | " + out.join(" | ");
}
function probeLayer() { var s = app.activeSprite; for (var i = 0; i < s.layerCount; i++) if (s.layer(i).name === "probe") return i; return -1; }
// Fills the selection on the probe layer, reads the result, and puts the layer back.
function maskProbe() {
  var s = app.activeSprite, P = probeLayer();
  tools.rectangle({ layer: P, x1: -2, y1: -2, x2: s.width + 1, y2: s.height + 1, filled: true, color: col.rgba(1, 2, 3, 255) });
  var text = celText(s.layer(P).cel(app.activeFrameNumber));
  command.Undo();
  return text;
}
var COLOURS = [col.rgba(200, 30, 30, 255), col.rgba(30, 160, 60, 255), col.rgba(40, 60, 220, 255), col.rgba(250, 240, 90, 255), col.rgba(10, 20, 30, 128), col.rgba(90, 90, 90, 0), col.rgba(255, 255, 255, 255), col.rgba(0, 0, 0, 255)];
var INKS = ["paint", "paint_fg", "paint_bg", "paint_copy", "paint_lock_alpha", "eraser", "replace_fg_with_bg", "replace_bg_with_fg"];
function W_() { return app.activeSprite.width; }
function H_() { return app.activeSprite.height; }
function pt() { return [ri(-5, W_() + 4), ri(-5, H_() + 4)]; }
function pts(n, pressure) { var out = []; for (var i = 0; i < n; i++) { var p = pt(); if (pressure) p.push(Math.round(R() * 100) / 100); out.push(p); } return out; }
function anyLayer() { return ri(0, app.activeSprite.layerCount - 1); }
function shared(o) {
  if (!chance(0.1)) o.layer = anyLayer();
  if (app.activeSprite.totalFrames > 1 && chance(0.5)) o.frame = ri(0, app.activeSprite.totalFrames - 1);
  if (!chance(0.15)) o.color = pick(COLOURS);
  if (chance(0.2)) o.opacity = pick([0, 1, 100, 254, 255]);
  if (chance(0.15)) o.ink = pick(INKS);
  if (chance(0.7)) {
    o.brush = { type: pick(["circle", "circle", "square", "line"]), size: pick([1, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 17]) };
    if (o.brush.type !== "circle" && chance(0.6)) o.brush.angle = ri(0, 359);
  } else if (chance(0.3)) o.brush = { size: ri(1, 6) };
  return o;
}
function strokeOp() {
  var tool = pick(["pencil", "pencil", "pencil", "pencil", "eraser", "eraser", "contour", "contour"]);
  var o = shared({ tool: tool, points: pts(tool === "contour" ? ri(1, 7) : ri(1, 5), chance(0.3)) });
  if (chance(0.1)) delete o.tool;
  tools.stroke(o);
  return "stroke " + JSON.stringify(o);
}
function shapeOp() {
  var name = pick(["line", "rectangle", "ellipse"]), a = pt(), b = chance(0.1) ? a.slice() : pt();
  var o = shared({ x1: a[0], y1: a[1], x2: b[0], y2: b[1] });
  if (name !== "line" && chance(0.5)) o.filled = chance(0.7);
  tools[name](o);
  return name + " " + JSON.stringify(o);
}
function fillOp() {
  // Not a start at the right or below the sprite: on a cel that is larger than the sprite, today's stack
  // reads a part of its working picture that it did not fill in.
  var o = shared({ x: ri(-1, W_() - 1), y: ri(-1, H_() - 1) });
  delete o.brush;
  if (chance(0.6)) o.tolerance = pick([0, 0, 0, 10, 60, 255]);
  if (chance(0.6)) o.contiguous = chance(0.6);
  tools.fill(o);
  return "fill " + JSON.stringify(o);
}
// `tool` true: only the selection tools. Today's stack does not put back a `select`, `selectAll` or `deselect`
// that ran in `app.transaction` when the step is undone; the engine puts it back.
function selOp(tool) {
  var sel = app.activeSprite.selection, kind = tool === true ? ri(4, 9) : ri(0, 9), o = {};
  if (chance(0.7)) o.mode = pick(["replace", "add", "add", "subtract"]);
  if (kind === 0) { sel.deselect(); return "deselect"; }
  if (kind === 1) { sel.selectAll(); return "selectAll"; }
  if (kind <= 3) { var a = [ri(-4, W_()), ri(-4, H_()), ri(0, W_() + 6), ri(0, H_() + 6)]; sel.select(a[0], a[1], a[2], a[3]); return "select " + a; }
  if (kind <= 5) { var l = pts(ri(1, 7)); sel.lasso(l, o); return "lasso " + JSON.stringify(l) + JSON.stringify(o); }
  if (kind <= 7) {
    var g = pts(ri(3, 8));
    if (chance(0.15)) g[ri(1, g.length - 1)] = g[0].slice();
    if (chance(0.1)) { var at = ri(0, g.length - 2); g[at + 1] = g[at].slice(); }
    sel.polygon(g, o);
    return "polygon " + JSON.stringify(g) + JSON.stringify(o);
  }
  if (chance(0.7)) o.tolerance = pick([0, 0, 0, 10, 60, 255]);
  if (chance(0.7)) o.contiguous = chance(0.5);
  if (chance(0.8)) o.layer = anyLayer();
  var x = ri(-1, W_() - 1), y = ri(-1, H_() - 1);
  sel.magicWand(x, y, o);
  return "magicWand " + x + "," + y + JSON.stringify(o);
}
// Raw pixels inside a cel that exists: the cel's picture is then not as small as its visible pixels.
function pixelOp() {
  var s = app.activeSprite, i = anyLayer(), c = s.layer(i).cel(app.activeFrameNumber);
  if (!c) return "no cel on " + i;
  var n = ri(1, 12);
  for (var k = 0; k < n; k++) c.image.putPixel(ri(0, c.image.width - 1), ri(0, c.image.height - 1), pick(COLOURS));
  if (chance(0.2) && s.layer(i).name !== "Background") { c.setPosition(c.x + ri(-3, 3), c.y + ri(-3, 3)); return "pixels and move " + i; }
  return "pixels " + i;
}
function layerOp() {
  var s = app.activeSprite;
  if (s.layerCount >= 5) return strokeOp();
  command.NewLayer(chance(0.5) ? { name: "extra" + s.layerCount, top: chance(0.5) } : {});
  if (chance(0.5)) { s.layer(app.activeLayerNumber).createCel(app.activeFrameNumber); return "new layer with cel"; }
  var o = { tool: "pencil", points: pts(ri(1, 3)), color: pick(COLOURS), brush: { size: ri(1, 4) } };
  tools.stroke(o);
  return "new layer and stroke " + JSON.stringify(o);
}
function frameOp() {
  if (app.activeSprite.totalFrames >= 3) return shapeOp();
  command.NewFrame();
  return "new frame";
}
function sizeOp() {
  var w = ri(4, 34), h = ri(4, 30);
  command.SpriteSize({ width: w, height: h });
  return "sprite size " + w + "x" + h;
}
function groupOp() {
  var texts = [];
  app.transaction(function () { texts.push(strokeOp()); texts.push(selOp(true)); texts.push(shapeOp()); });
  return "transaction " + texts.join(" ; ");
}
function undoOp() { return "undo " + command.Undo(); }
var OPS = [strokeOp, strokeOp, strokeOp, strokeOp, strokeOp, shapeOp, shapeOp, shapeOp, fillOp, fillOp, selOp, selOp, selOp, selOp, pixelOp, undoOp, undoOp];
var RARE = [layerOp, frameOp, sizeOp, groupOp];
"#;

const BODY: &str = r#"
command.NewFile(chance(0.25) ? { width: ri(6, 28), height: ri(6, 24), background: "white" } : { width: ri(6, 28), height: ri(6, 24) });
var s0 = app.activeSprite, img0 = app.activeImage;
// Blocks of colour, so that a fill and a magic wand have areas to find.
for (var b = 0; b < ri(2, 6); b++) {
  var bx = ri(0, s0.width - 1), by = ri(0, s0.height - 1), bw = ri(1, 9), bh = ri(1, 9), bc = pick(COLOURS);
  for (var yy = by; yy < Math.min(s0.height, by + bh); yy++) for (var xx = bx; xx < Math.min(s0.width, bx + bw); xx++) img0.putPixel(xx, yy, bc);
}
command.NewLayer({ name: "probe", top: true });
s0.layer(app.activeLayerNumber).createCel(0);
console.log("start => " + state());
for (var n = 0; n < COUNT; n++) {
  var what = "?";
  try { what = (chance(0.08) ? pick(RARE) : pick(OPS))(); } catch (e) { what = "THROWS"; }
  console.log(n + " " + what + " => " + state());
  if (n % 5 === 4) { try { console.log("   mask " + maskProbe()); } catch (e) { console.log("   mask THROWS"); } }
}
app.activeSprite.selection.deselect();
app.activeSprite.saveAs(W + "t.ase");
app.activeSprite.saveAs(W + "t.png", true);
console.log("saved => " + state());
"#;

fn none(_: &Path) {}

fn random_tools(seeds: std::ops::RangeInclusive<u32>) {
    for seed in seeds {
        let helpers = format!("var SEED = {seed}, COUNT = 60;\n{HELPERS}");
        common::today::compare(&format!("tools-{seed}"), &none, &helpers, BODY);
    }
}

#[test]
fn random_tools_1() {
    random_tools(1..=10);
}

#[test]
fn random_tools_2() {
    random_tools(11..=20);
}

#[test]
fn random_tools_3() {
    random_tools(21..=30);
}

#[test]
fn random_tools_4() {
    random_tools(31..=40);
}

/// More seeds, for a long check: `PIXEL_ENGINE_SEEDS=41-1000 cargo test --release --test tools_libresprite -- --ignored`.
#[test]
#[ignore = "a long check: set PIXEL_ENGINE_SEEDS to the first and the last seed, as in 41-1000"]
fn random_tools_more() {
    let range = std::env::var("PIXEL_ENGINE_SEEDS").unwrap_or_else(|_| "41-200".into());
    let (first, last) = range.split_once('-').expect("PIXEL_ENGINE_SEEDS: first-last");
    let (first, last): (u32, u32) = (first.parse().expect("first seed"), last.parse().expect("last seed"));
    let workers: Vec<_> = (0..4u32)
        .map(|worker| {
            std::thread::spawn(move || {
                let mut failed = Vec::new();
                for seed in (first..=last).filter(|seed| seed % 4 == worker) {
                    if std::panic::catch_unwind(|| random_tools(seed..=seed)).is_err() {
                        failed.push(seed);
                    }
                }
                failed
            })
        })
        .collect();
    let mut failed: Vec<u32> = workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect();
    failed.sort_unstable();
    assert!(failed.is_empty(), "seeds with differences: {failed:?}");
}

/// The calls of a drawing kit (a script library for a game's art), in the forms that the kit makes them.
#[test]
fn the_calls_of_a_drawing_kit() {
    common::today::compare(
        "kit-calls",
        &none,
        "var SEED = 7, COUNT = 0;\n",
        r##"
var col = app.pixelColor;
function hash(img) { var d = img.getImageData(), h = 2166136261; for (var i = 0; i < d.length; i++) h = Math.imul(h ^ d[i], 16777619); return (h >>> 0).toString(16); }
function P(name) { var s = app.activeSprite, out = []; for (var i = 0; i < s.layerCount; i++) { var c = s.layer(i).cel(0); out.push(s.layer(i).name + (c ? "@" + c.x + "," + c.y + " " + c.image.width + "x" + c.image.height + " " + hash(c.image) : " -")); } console.log(name + " | sel " + JSON.stringify(s.selection.bounds) + " | " + out.join(" | ")); }
command.NewFile({ width: 48, height: 40, 'color-mode': 'rgb', background: 'transparent' });
var s = app.activeSprite, sel = s.selection;
s.layer(0).name = "base";
var dark = col.rgba(40, 30, 20, 255), mid = col.rgba(140, 100, 60, 255), light = col.rgba(220, 190, 140, 255);
tools.stroke({ tool: 'contour', layer: 0, color: mid, points: [[6, 8], [20, 4], [38, 7], [42, 22], [36, 34], [18, 36], [7, 30], [4, 18]] });
P("blob");
tools.stroke({ tool: 'pencil', layer: 0, color: dark, brush: { type: 'circle', size: 3 }, points: [[8, 10, 0.2], [14, 9, 0.6], [22, 8, 1], [30, 9, 0.6], [38, 12, 0.2]] });
P("stroke with pressure");
tools.stroke({ tool: 'pencil', layer: 0, color: dark, brush: { type: 'square', size: 2 }, points: [[10, 30], [20, 33], [30, 31]] });
P("square stroke");
command.NewLayer({ name: "ink", top: true });
tools.stroke({ tool: 'pencil', layer: 1, color: dark, brush: { type: 'circle', size: 1 }, points: [[6, 8], [7, 8], [8, 7], [9, 7], [10, 6], [11, 6]] });
P("line1 on a new layer");
for (var i = 0; i < 6; i++) tools.stroke({ tool: 'pencil', layer: 1, color: light, brush: { type: 'circle', size: 1 }, points: [[12 + i * 3, 14 + (i % 2)]] });
P("single pixels");
tools.stroke({ tool: 'pencil', layer: 1, color: light, brush: { type: 'circle', size: 5 }, points: [[24, 20]] });
P("dab");
tools.fill({ x: 24, y: 28, layer: 0, color: light, contiguous: true, tolerance: 0 });
P("fill contiguous");
tools.fill({ x: 9, y: 10, layer: 0, color: mid, contiguous: false, tolerance: 0 });
P("fill all");
tools.stroke({ tool: 'eraser', layer: 0, brush: { type: 'circle', size: 4 }, points: [[4, 18], [10, 20], [16, 19]] });
P("erase");
sel.deselect();
sel.magicWand(24, 28, { mode: 'replace', tolerance: 0, contiguous: false, layer: 0 });
P("mask one colour");
sel.magicWand(22, 8, { mode: 'add', tolerance: 0, contiguous: false, layer: 0 });
P("mask two colours");
tools.stroke({ tool: 'pencil', layer: 0, color: dark, brush: { type: 'circle', size: 6 }, points: [[20, 20], [30, 26]] });
P("stroke inside the mask");
sel.polygon([[10, 10], [30, 12], [28, 30], [12, 28]], { mode: 'replace' });
P("mask region");
sel.polygon([[30, 4], [44, 6], [40, 16]], { mode: 'add' });
P("mask region add");
tools.stroke({ tool: 'eraser', layer: 1, brush: { type: 'circle', size: 1 }, points: [[24, 20]] });
P("erase one pixel in the mask");
sel.deselect();
tools.stroke({ tool: 'eraser', layer: 1, brush: { type: 'circle', size: 40 }, points: [[24, 20], [24, 21]] });
P("erase the whole layer");
tools.stroke({ tool: 'pencil', layer: 1, color: dark, brush: { type: 'circle', size: 1 }, points: [[3, 3]] });
P("draw again");
s.saveAs(W + "kit.ase"); s.saveAs(W + "kit.png", true);
command.SpriteSize({ 'use-ui': false, width: 96, height: 80, 'resize-method': 'nearest-neighbor' });
s.saveAs(W + "kit@2x.png", true); command.Undo();
P("after the scaled copy");
"##,
    );
}
