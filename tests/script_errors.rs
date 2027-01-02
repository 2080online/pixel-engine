//! One test for each error case of the script API: the place, the cause, and the form of the message.
//!
//! The form: `Error at line L, column C: <cause>`, then the source line as `  L | <source>`.

mod common;

use std::time::Duration;

use common::scratch;
use pixel_engine::paths::shown;
use pixel_engine::script::{Run, RunOptions, run};

/// The tests write a full path as `/tmp/x` or `/nonexistent/x`. On Windows a full path starts with a drive.
fn of_the_system(text: &str) -> String {
    if cfg!(windows) {
        text.replace("/tmp/", "C:/tmp/").replace("/nonexistent", "C:/nonexistent")
    } else {
        text.to_string()
    }
}

fn go(script: &str) -> Run {
    run(&of_the_system(script), &RunOptions::default())
}

/// The error of a script must be at this line and have this text. Returns the run for more checks.
fn fails_at(script: &str, line: usize, cause: &str) -> Run {
    let result = go(script);
    let (script, cause) = (of_the_system(script), of_the_system(cause));
    let error = result
        .error
        .clone()
        .unwrap_or_else(|| panic!("no error for:\n{script}\noutput: {}", result.output));
    let start = format!("Error at line {line}, column ");
    assert!(error.starts_with(&start), "wrong place for:\n{script}\n{error}");
    assert!(error.contains(&cause), "wrong cause for:\n{script}\n{error}\nwanted: {cause}");
    let source = script.lines().nth(line - 1).unwrap().trim_end();
    assert!(
        error.ends_with(&format!("\n  {line} | {source}")),
        "no source line for:\n{script}\n{error}"
    );
    result
}

/// An error with no place in the script.
fn fails(script: &str, text: &str) -> Run {
    let result = go(script);
    let error = result.error.clone().unwrap_or_else(|| panic!("no error for:\n{script}"));
    assert!(
        error.starts_with("Error: ") && error.contains(text),
        "for:\n{script}\n{error}\nwanted: {text}"
    );
    result
}

const NEW: &str = "command.NewFile({width: 4, height: 4});\n";

#[test]
fn the_message_has_the_approved_form() {
    let result = go("command.NewFile({width: 4, height: 4});\nconst s = app.activeSprit;\nconsole.log('not reached');");
    assert_eq!(
        result.error.as_deref(),
        Some(
            "Error at line 2, column 11: TypeError: app has no property \"activeSprit\". It has: open, activeSprite, activeDocument, activeImage, activeLayerNumber, activeFrameNumber, check, pixelColor, version, platform, transaction.\n  2 | const s = app.activeSprit;"
        )
    );
    assert_eq!(result.output, "");
}

#[test]
fn a_name_that_does_not_exist_is_an_error_on_each_object() {
    let cases = [
        ("app.nope;", "app has no property \"nope\". It has: open, "),
        ("app.nope = 1;", "app has no property \"nope\""),
        (
            "command.Redo();",
            "command has no property \"Redo\". It has: NewFile, NewLayer, NewFrame, CropSprite, SpriteSize, ChangePixelFormat, Undo. The other commands of LibreSprite are not in the engine.",
        ),
        (
            "fs.readFil('/x');",
            "fs has no property \"readFil\". It has: readFile, writeFile, stat, listDir, copyFile, deleteFile.",
        ),
        ("console.warn('x');", "console has no property \"warn\". It has: log, assert."),
        (
            "app.pixelColor.rgb(1, 2, 3);",
            "pixelColor has no property \"rgb\". It has: rgba, rgbaR, rgbaG, rgbaB, rgbaA.",
        ),
        (
            "app.activeSprite.layres;",
            "Sprite has no property \"layres\". It has: width, height, filename, ",
        ),
        ("app.activeSprite.layres = 3;", "Sprite has no property \"layres\""),
        (
            "app.activeSprite.layer(0).visible;",
            "Layer has no property \"visible\". It has: name, isVisible, cel, createCel.",
        ),
        (
            "app.activeSprite.layer(0).cel(0).position;",
            "Cel has no property \"position\". It has: x, y, setPosition, image.",
        ),
        (
            "app.activeImage.setPixel(0, 0, 0);",
            "Image has no property \"setPixel\". It has: width, height, format, stride, getPixel, putPixel, clear, getImageData, putImageData, grid.",
        ),
        (
            "app.activeSprite.selection.rect;",
            "Selection has no property \"rect\". It has: bounds, select, selectAll, deselect, lasso, polygon, magicWand.",
        ),
        (
            "app.activeSprite.frames[0].time;",
            "Frame has no property \"time\". It has: number, duration.",
        ),
        (
            "ColorMode.RGBA;",
            "ColorMode has no property \"RGBA\". It has: RGB, GRAYSCALE, INDEXED, BITMAP.",
        ),
    ];
    for (line, cause) in cases {
        fails_at(&format!("{NEW}{line}"), 2, cause);
    }
}

#[test]
fn a_name_of_libresprite_that_the_engine_does_not_have_says_why() {
    let cases = [
        (
            "app.createDialog('x');",
            "app.createDialog is not in the engine: the engine has no windows.",
        ),
        (
            "app.launch('ls');",
            "app.launch is not in the engine: the engine starts no other program.",
        ),
        (
            "app.activeSprite.palette;",
            "Sprite.palette is not in the engine: draw with rgba colours. A save to an indexed file finds the index of each colour, and adds a new colour to the palette.",
        ),
        (
            "tools.curve({});",
            "tools.curve is not in the engine: the engine has the tools stroke, line, rectangle, ellipse and fill.",
        ),
        ("tools.text({});", "tools.text is not in the engine: the engine has no text tool."),
        (
            "tools.stroke({tool: 'spray', points: [[1, 1]]});",
            "the tool \"spray\" is not in the engine. tools.stroke has the tools \"pencil\", \"eraser\", \"contour\".",
        ),
        (
            "tools.stroke({ink: 'blur', points: [[1, 1]]});",
            "the ink \"blur\" is not in the engine. It has the inks \"paint\", \"paint_fg\", \"paint_bg\", \"paint_copy\", \"paint_lock_alpha\", \"eraser\", \"replace_fg_with_bg\", \"replace_bg_with_fg\".",
        ),
        (
            "tools.stroke({brush: {type: 'image'}, points: [[1, 1]]});",
            "an image brush is not in the engine. It has the brush types \"circle\", \"square\", \"line\".",
        ),
        (
            "app.pixelColor.graya(1, 2);",
            "pixelColor.graya is not in the engine: a colour is red, green, blue and alpha in each sprite, a grey-scale one too. Use rgba(v, v, v, alpha).",
        ),
        (
            "fs.getCurrentPath();",
            "fs.getCurrentPath is not in the engine: a script gives each path in full.",
        ),
        (
            "command.NewFile({width: 4, height: 4, 'color-mode': 'indexed'});",
            "the color-mode \"indexed\" is not in the engine. A new sprite is RGB.",
        ),
        (
            "command.NewFile({width: 4, height: 4}); command.ChangePixelFormat({format: 'indexed'});",
            "command.ChangePixelFormat: the engine changes a sprite to \"rgb\" only, and the format is \"indexed\".",
        ),
        (
            "command.NewFile({width: 4, height: 4}); command.ChangePixelFormat();",
            "command.ChangePixelFormat: the format must be 'rgb', and it is undefined.",
        ),
        (
            "command.SpriteSize({width: 8, 'resize-method': 'bilinear'});",
            "the resize-method \"bilinear\" is not in the engine. The engine has \"nearest-neighbor\".",
        ),
        (
            "command.NewLayer({ask: true});",
            "needs the window \"New Layer\", and the engine has no windows.",
        ),
        (
            "app.activeSprite.saveAs('/tmp/pixel-engine-x.gif');",
            "the engine writes .png and .ase files, and \"/tmp/pixel-engine-x.gif\" is a .gif file",
        ),
    ];
    for (line, cause) in cases {
        fails_at(&format!("{NEW}{line}"), 2, cause);
    }
    fails_at(
        "command.NewFile();",
        1,
        "command.NewFile needs width and height: command.NewFile({width: 16, height: 16}). Without them LibreSprite shows the window \"New Sprite\", and the engine has no windows.",
    );
}

#[test]
fn a_wrong_value_is_an_error() {
    let cases = [
        (
            "app.activeImage.getPixel(9, 0);",
            "getPixel(9, 0) is outside the image: x is from 0 to 3, y is from 0 to 3",
        ),
        (
            "app.activeImage.getPixel('a', 0);",
            "getPixel(x, y): x must be a number, and it is the string \"a\".",
        ),
        (
            "app.activeImage.putPixel(0, undefined, 0);",
            "putPixel(x, y, color): y must be a number, and it is undefined.",
        ),
        (
            "app.activeImage.putPixel(0, 0, (255 << 24) | 5);",
            "the colour -16777211 is not from 0 to 4294967295. Make a colour with app.pixelColor.rgba(red, green, blue, alpha). A colour from bit operators can be negative: add `>>> 0`.",
        ),
        (
            "app.activeImage.putPixel(0, 0, '#ff0000');",
            "the colour must be a number, and it is the string \"#ff0000\".",
        ),
        (
            "app.activeImage.putPixel(0, 0, [255, 0, 0, 255]);",
            "the colour must be a number, and it is an array.",
        ),
        (
            "app.activeImage.clear(-1);",
            "clear(color): the colour -1 is not from 0 to 4294967295.",
        ),
        (
            "app.activeImage.putImageData([1, 2, 3]);",
            "putImageData(data): the data must be a Uint8Array, and it is an array. Use new Uint8Array(array).",
        ),
        (
            "app.activeImage.putImageData(new Uint8Array(5));",
            "putImageData: the array has 5 bytes. The image is 4x4 pixels, so it needs 64 bytes (4 for each pixel: red, green, blue, alpha).",
        ),
        (
            "command.NewFile({w: 4, h: 4});",
            "command.NewFile has no parameter \"w\". It has: width, height, color-mode, background.",
        ),
        (
            "command.NewFile({width: 0, height: 4});",
            "command.NewFile: the width is 0. A sprite has a width from 1 to 65535 pixels.",
        ),
        (
            "command.NewFile({width: 4, height: 70000});",
            "command.NewFile: the height is 70000. A sprite has a height from 1 to 65535 pixels.",
        ),
        (
            "command.NewFile({width: 4, height: 4, background: 'red'});",
            "the background must be \"transparent\", \"white\" or \"black\", and it is \"red\".",
        ),
        (
            "command.NewFile(16, 16);",
            "command.NewFile takes one object with named values, and it got 16.",
        ),
        (
            "command.SpriteSize({scale: 2});",
            "command.SpriteSize has no parameter \"scale\". It has: width, height, use-ui, resize-method.",
        ),
        ("command.Undo(1);", "command.Undo takes one object with named values, and it got 1."),
        (
            "app.activeSprite.layer('ink');",
            "sprite.layer(i): i must be a number, and it is \"ink\".",
        ),
        (
            "app.activeSprite.layer(0).createCel(7);",
            "createCel: frame 7 does not exist. The sprite has frames 0 to 0.",
        ),
        (
            "app.activeSprite.layer(0).name = 5;",
            "layer.name: the name must be a string, and it is 5.",
        ),
        (
            "app.activeSprite.width = 0;",
            "sprite.width: the width is 0. A sprite has a width from 1 to 65535 pixels.",
        ),
        (
            "app.activeSprite.selection.select(0, 0, 4);",
            "selection.select(x, y, width, height): height must be a number, and it is undefined.",
        ),
        (
            "app.activeSprite.grid({x: 3, width: 4});",
            "grid: the area x 3, y 0, width 4, height 4 is not inside the sprite of 4x4 pixels",
        ),
        (
            "app.activeSprite.grid({layer: 3});",
            "grid: layer 3 does not exist. The sprite has layers 0 to 0.",
        ),
        (
            "app.activeSprite.grid({zoom: 2});",
            "sprite.grid has no parameter \"zoom\". It has: x, y, width, height, layer, frame.",
        ),
        (
            "app.activeImage.grid({y: 2, height: 3});",
            "grid: the area x 0, y 2, width 4, height 3 is not inside the image of 4x4 pixels",
        ),
        (
            "app.activeImage.grid({layer: 0});",
            "image.grid has no parameter \"layer\". It has: x, y, width, height.",
        ),
        ("app.open(5);", "app.open(path): the path must be a string, and it is 5."),
        (
            "app.transaction(5);",
            "app.transaction(work): work must be a function, and it is 5.",
        ),
        (
            "app.activeSprite.saveAs('/tmp/pixel-engine-no-type');",
            "has no file type. End the name with .png or .ase.",
        ),
        ("app.activeSprite.saveAs('', true);", "saveAs(path, true): the copy needs a path"),
        (
            "app.activeSprite.save();",
            "save(): this sprite has no file (\"Sprite-0001\"). Use saveAs(path) with an absolute path.",
        ),
        (
            "app.activeSprite.saveAs('/nonexistent-folder/x.png');",
            "cannot write \"/nonexistent-folder/x.png\": the file or its folder does not exist",
        ),
        (
            "app.activeSprite.saveAs('rel.png');",
            "\"rel.png\" is a relative path. Give an absolute path: this server has no folder of its own.",
        ),
    ];
    for (line, cause) in cases {
        fails_at(&format!("{NEW}{line}"), 2, cause);
    }
}

#[test]
fn a_value_that_cannot_change_is_an_error() {
    let cases = [
        (
            "app.activeLayerNumber = 2;",
            "app.activeLayerNumber is read-only: use sprite.layer(i).cel(frame).image to work on another layer.",
        ),
        ("app.activeSprite = null;", "app.activeSprite is read-only"),
        (
            "app.activeSprite.filename = '/x.png';",
            "Sprite.filename is read-only: saveAs(path) gives the sprite a file.",
        ),
        (
            "app.activeSprite.layerCount = 2;",
            "Sprite.layerCount is read-only: command.NewLayer() adds a layer.",
        ),
        (
            "app.activeImage.width = 8;",
            "Image.width is read-only: command.SpriteSize({width, height}) changes the size.",
        ),
        (
            "app.activeSprite.layer(0).cel(0).image = null;",
            "Cel.image is read-only: use cel.image.putImageData(bytes).",
        ),
        (
            "app.activeSprite.selection.bounds = null;",
            "Selection.bounds is read-only: use select(x, y, width, height).",
        ),
    ];
    for (line, cause) in cases {
        fails_at(&format!("{NEW}{line}"), 2, cause);
    }
    // A global of the engine cannot be replaced by accident.
    let result = go("app = 5; command = 6; console.log(typeof app.open, typeof command.NewFile);");
    assert_eq!((result.output.as_str(), result.error), ("function function\n", None));
}

#[test]
fn a_command_with_no_open_sprite_is_an_error() {
    for (line, name) in [
        ("command.NewLayer();", "NewLayer"),
        ("command.NewFrame();", "NewFrame"),
        ("command.CropSprite();", "CropSprite"),
        ("command.SpriteSize({width: 2});", "SpriteSize"),
    ] {
        fails_at(
            line,
            1,
            &format!(
                "command.{name}: no sprite is open. Open one with app.open(path), or make one with command.NewFile({{width, height}})."
            ),
        );
    }
    let result = go("console.log(app.activeSprite, app.activeDocument, app.activeImage, command.Undo());");
    assert_eq!((result.output.as_str(), result.error), ("null null null 0\n", None));
}

#[test]
fn a_file_that_cannot_open_is_an_error() {
    let folder = scratch("errors-open");
    let text = folder.join("notes.png");
    std::fs::write(&text, "this is text").unwrap();
    let cut = folder.join("cut.png");
    let png = pixel_engine::png_io::write_png(&pixel_engine::Image::new(8, 8).unwrap()).unwrap();
    std::fs::write(&cut, &png[..png.len() / 2]).unwrap();
    let missing = folder.join("none.png");
    fails_at(
        &format!("app.open({:?});", missing),
        1,
        &format!(
            "app.open: cannot read \"{}\": the file or its folder does not exist",
            shown(&missing)
        ),
    );
    fails_at(
        &format!("app.open({:?});", text),
        1,
        "is not a PNG file and not an .ase file. The engine opens these two types.",
    );
    fails_at(&format!("app.open({:?});", cut), 1, &format!("app.open: \"{}\": ", shown(&cut)));
    fails_at("app.open('art.ase');", 1, "\"art.ase\" is a relative path. Give an absolute path");
    fails_at("app.open('');", 1, "app.open: the path is empty");
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn an_error_in_a_function_gives_the_line_of_the_call_that_failed() {
    let script = "command.NewFile({width: 4, height: 4});\nfunction deep(img) {\n  return img.getPixel(9, 0);\n}\ndeep(app.activeImage);";
    let result = fails_at(script, 3, "getPixel(9, 0) is outside the image");
    assert!(result.error.unwrap().starts_with("Error at line 3, column 14: "));
    // Code from `new Function` has no line of its own: the error is at the line that called it.
    fails_at(
        "const f = new Function('a', 'return a.nope.x');\nf({});",
        2,
        "TypeError: cannot read property 'x' of undefined",
    );
}

#[test]
fn a_syntax_error_and_a_thrown_value() {
    fails_at("const x = 1;\nif (x) {\n  console.log('a'\n}", 4, "SyntaxError: ");
    fails_at("console.log('one');\nthrow new Error('my own');", 2, "Error: my own");
    fails_at("null.x;", 1, "TypeError: cannot read property 'x' of null");
    fails_at("undefinedName + 1;", 1, "ReferenceError: undefinedName is not defined");
    fails(
        "throw 'plain text';",
        "the script threw the value \"plain text\". Throw an Error to get the line: throw new Error(\"...\")",
    );
    fails("throw {code: 7};", "the script threw the value {\"code\":7}.");
    fails_at(
        "function f() { return f(); }\nf();",
        1,
        "RangeError: Maximum call stack size exceeded",
    );
}

#[test]
fn a_promise_that_fails_is_an_error_also_with_no_await() {
    let result = fails_at(
        "fs.readFile('/nonexistent/file.txt');\nconsole.log('goes on');",
        1,
        "fs.readFile: cannot read \"/nonexistent/file.txt\": the file or its folder does not exist (in a Promise that the script did not await)",
    );
    assert_eq!(result.output, "goes on\n");
    fails_at("await fs.readFile('/nonexistent/file.txt');", 1, "fs.readFile: cannot read");
    fails_at(
        "await fs.writeFile('/tmp/pixel-engine-x.txt', 5);",
        1,
        "fs.writeFile(path, content): the content must be a string or a Uint8Array, and it is 5.",
    );
    fails_at(
        "await fs.readFile('notes.txt');",
        1,
        "fs.readFile: \"notes.txt\" is a relative path.",
    );
    fails(
        "Promise.reject(7);",
        "a Promise failed with a value that is not an Error, and the script did not await it",
    );
    fails(
        "await new Promise(function () {});",
        "the script waits for a Promise that never settles",
    );
    // A script that handles the failure has no error.
    let caught = go("try { await fs.readFile('/nonexistent/file.txt'); } catch (e) { console.log('caught', e instanceof Error); }");
    assert_eq!((caught.output.as_str(), caught.error), ("caught true\n", None));
    let later = go("const p = fs.stat('/nonexistent/file.txt'); await null; p.catch(function () { console.log('handled'); });");
    assert_eq!((later.output.as_str(), later.error), ("handled\n", None));
}

#[test]
fn a_closed_sprite_and_a_removed_layer() {
    let result = fails_at(
        "command.NewFile({width: 2, height: 2});\nconst s = app.activeSprite;\ns.close();\nconsole.log(String(s));\ns.width;",
        5,
        "this sprite is closed",
    );
    assert_eq!(result.output, "Sprite (closed)\n");
    fails_at(
        "command.NewFile({width: 2, height: 2});\ncommand.NewLayer();\nconst top = app.activeSprite.layer(1);\ncommand.Undo();\ntop.name;",
        5,
        "this layer is no longer in the sprite",
    );
}

#[test]
fn the_time_limit_stops_a_loop() {
    let options = RunOptions {
        base_dir: None,
        time_limit: Duration::from_millis(300),
        ..RunOptions::default()
    };
    let start = std::time::Instant::now();
    let result = run("console.log('start');\nlet n = 0;\nwhile (true) { n++; }", &options);
    assert!(start.elapsed() < Duration::from_secs(5), "the run took {:?}", start.elapsed());
    assert_eq!(result.output, "start\n");
    assert_eq!(
        result.error.as_deref(),
        Some("Error: the script did not finish within 0.3 s, and the engine stopped it. The usual cause is a loop that does not end.")
    );
    // A script cannot catch the stop.
    let caught = run(
        "try { while (true) {} } catch (e) { console.log('caught'); }\nconsole.log('after');",
        &options,
    );
    assert!(caught.error.unwrap().contains("did not finish within 0.3 s"));
    assert_eq!(caught.output, "");
    // Work that the script did not await is inside the limit too.
    let job = run("Promise.resolve().then(function () { while (true) {} });", &options);
    assert!(job.error.unwrap().contains("did not finish within 0.3 s"));
}

#[test]
fn the_output_limit_cuts_the_text_and_says_so() {
    let result = go("const line = 'x'.repeat(999);\nfor (let i = 0; i < 300; i++) console.log(line);");
    assert_eq!(result.error, None);
    assert!(result.output.len() <= 200_200, "{}", result.output.len());
    assert!(
        result
            .output
            .ends_with("(The output limit is 200000 characters: 100 more console.log calls are not shown.)\n"),
        "{}",
        &result.output[result.output.len() - 120..]
    );
}

#[test]
fn an_error_keeps_the_text_and_the_files_from_before() {
    let folder = scratch("errors-keep");
    let path = folder.join("kept.png");
    let script =
        format!("command.NewFile({{width: 2, height: 2}});\napp.activeSprite.saveAs({path:?});\nconsole.log('saved');\napp.nope();");
    let result = fails_at(&script, 4, "app has no property \"nope\"");
    assert_eq!(result.output, "saved\n");
    assert_eq!(result.saved.len(), 1);
    assert!(path.is_file());
    assert!(result.text().starts_with("saved\nError at line 4, column "));
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_transaction_that_fails_puts_its_changes_back() {
    let script = "command.NewFile({width: 2, height: 1});\nconst img = app.activeImage, c = app.pixelColor.rgba(9, 9, 9, 255);\nimg.putPixel(0, 0, c);\ntry { app.transaction(function () { img.putPixel(1, 0, c); command.NewLayer(); throw new Error('stop'); }); } catch (e) { console.log(e.message); }\nconsole.log(app.activeSprite.layerCount, img.getPixel(0, 0) === c, img.getPixel(1, 0));\nreturn 'end';";
    let result = go(script);
    assert_eq!((result.output.as_str(), result.error), ("stop\n1 true 0\nend\n", None));
}

#[test]
fn a_wrong_value_for_a_drawing_tool_is_an_error_with_the_valid_values() {
    let cases = [
        (
            "tools.stroke();",
            "tools.stroke needs one object with named values: tools.stroke({tool, points}).",
        ),
        (
            "tools.stroke({});",
            "tools.stroke needs points: an array of [x, y] or [x, y, pressure].",
        ),
        ("tools.stroke({points: []});", "points needs 1 point or more, and it has 0."),
        ("tools.stroke({points: [[1]]});", "point 0 needs x and y, and it has 1 value(s)."),
        (
            "tools.stroke({points: [[1, 'a']]});",
            "y of point 0 must be a number, and it is \"a\".",
        ),
        (
            "tools.stroke({points: [[1, 2, 2]]});",
            "the pressure of point 0 must be a number from 0 to 1, and it is 2.",
        ),
        (
            "tools.stroke({points: [[1, 2], [3, 4, undefined]]});",
            "the pressure of point 1 must be a number from 0 to 1, and it is undefined.",
        ),
        (
            "tools.stroke({points: [[1, 2]], tool: 'brush'});",
            "the tool must be one of \"pencil\", \"eraser\", \"contour\", and it is \"brush\".",
        ),
        (
            "tools.stroke({points: [[1, 2]], colour: 5});",
            "tools.stroke has no parameter \"colour\". It has: tool, ink, brush, color, opacity, layer, frame, points, filled.",
        ),
        (
            "tools.stroke({points: [[1, 2]], color: 'red'});",
            "the color must be a number, and it is \"red\". Make a colour with app.pixelColor.rgba(red, green, blue, alpha).",
        ),
        (
            "tools.stroke({points: [[1, 2]], opacity: 256});",
            "opacity must be from 0 to 255, and it is 256.",
        ),
        (
            "tools.stroke({points: [[1, 2]], ink: 'nope'});",
            "the ink must be one of \"paint\", \"paint_fg\", \"paint_bg\", \"paint_copy\", \"paint_lock_alpha\", \"eraser\", \"replace_fg_with_bg\", \"replace_bg_with_fg\", and it is \"nope\".",
        ),
        (
            "tools.stroke({points: [[1, 2]], brush: {type: 'round'}});",
            "the brush type must be one of \"circle\", \"square\", \"line\", and it is \"round\".",
        ),
        (
            "tools.stroke({points: [[1, 2]], brush: {size: 0}});",
            "the brush size must be from 1 to 256, and it is 0.",
        ),
        (
            "tools.stroke({points: [[1, 2]], brush: {angle: 400}});",
            "the brush angle must be from 0 to 359, and it is 400.",
        ),
        (
            "tools.stroke({points: [[1, 2]], brush: {width: 3}});",
            "brush has no parameter \"width\". It has: type, size, angle, pattern, image.",
        ),
        (
            "tools.stroke({points: [[1, 2]], brush: 3});",
            "brush takes one object with named values, and it got 3.",
        ),
        (
            "tools.stroke({points: [[1, 2]], layer: 3});",
            "layer 3 does not exist. The sprite has layers 0 to 0.",
        ),
        (
            "tools.stroke({points: [[1, 2]], layer: -1});",
            "layer -1 does not exist. The first layer is 0.",
        ),
        (
            "tools.stroke({points: [[1, 2]], frame: 2});",
            "frame 2 does not exist. The sprite has frames 0 to 0.",
        ),
        (
            "tools.line({x1: 0, y1: 0, x2: 3});",
            "tools.line needs x1, y1, x2 and y2, and y2 is not given.",
        ),
        (
            "tools.line({x1: 0, y1: 0, x2: 3, y2: 'a'});",
            "y2 must be a number, and it is \"a\".",
        ),
        (
            "tools.line({x1: 0, y1: 0, x2: 3, y2: 3, tool: 'pencil'});",
            "tools.line is the tool \"line\", and the tool is \"pencil\". Leave `tool` out.",
        ),
        (
            "tools.rectangle({x1: 0, y1: 0, x2: 3, y2: 3, filled: 1});",
            "filled must be true or false, and it is 1.",
        ),
        (
            "tools.ellipse({x: 0, y: 0});",
            "tools.ellipse has no parameter \"x\". It has: tool, ink, brush, color, opacity, layer, frame, x1, y1, x2, y2, filled.",
        ),
        ("tools.fill({x: 1});", "tools.fill needs x and y."),
        (
            "tools.fill({x: 1, y: 1, tolerance: 256});",
            "tolerance must be from 0 to 255, and it is 256.",
        ),
        (
            "tools.fill({x: 1, y: 1, contiguous: 'yes'});",
            "contiguous must be true or false, and it is \"yes\".",
        ),
        (
            "tools.spray({});",
            "tools has no property \"spray\". It has: stroke, line, rectangle, ellipse, fill.",
        ),
        (
            "app.activeSprite.layer(0).isVisible = false; tools.stroke({points: [[1, 2]]});",
            "layer 0 (\"Layer 1\") is hidden, and a tool does not work on a hidden layer. Set its isVisible to true first.",
        ),
    ];
    for (line, cause) in cases {
        let result = fails_at(&format!("{NEW}{line}"), 2, cause);
        assert_eq!(result.output, "", "{line}");
    }
}

#[test]
fn a_wrong_value_for_a_selection_tool_is_an_error_with_the_valid_values() {
    let cases = [
        ("sel.lasso();", "points must be an array of [x, y], and it is undefined."),
        ("sel.lasso([]);", "points needs 1 point or more, and it has 0."),
        (
            "sel.lasso([[1, 2]], {mode: 'xor'});",
            "the mode must be one of \"replace\", \"add\", \"subtract\", and it is \"xor\".",
        ),
        (
            "sel.lasso([[1, 2]], {layer: 0});",
            "has no parameter \"layer\". It has: mode, frame.",
        ),
        ("sel.polygon([[1, 2], [3, 4]]);", "points needs 3 points or more, and it has 2."),
        (
            "sel.polygon([[1, 2], [3, 4], [5]]);",
            "point 2 needs x and y, and it has 1 value(s).",
        ),
        ("sel.magicWand(1);", "y must be a number, and it is undefined."),
        (
            "sel.magicWand(1, 1, {tolerance: -1});",
            "tolerance must be from 0 to 255, and it is -1.",
        ),
        (
            "sel.magicWand(1, 1, {layer: 9});",
            "layer 9 does not exist. The sprite has layers 0 to 0.",
        ),
        (
            "sel.magicWand(1, 1, {fill: true});",
            "has no parameter \"fill\". It has: mode, tolerance, contiguous, layer, frame.",
        ),
    ];
    for (line, cause) in cases {
        let script = format!("{NEW}var sel = app.activeSprite.selection;\n{line}");
        fails_at(&script, 3, cause);
    }
}

#[test]
fn an_error_in_a_tool_changes_nothing() {
    let result = go("command.NewFile({width: 4, height: 4});\n\
         tools.rectangle({x1: 0, y1: 0, x2: 3, y2: 3, filled: true});\n\
         try { tools.stroke({points: [[1, 1], [2, 'x']]}); } catch (e) { console.log('caught'); }\n\
         try { app.activeSprite.selection.polygon([[0, 0], [3, 0]]); } catch (e) { console.log('caught'); }\n\
         console.log(command.Undo(), app.activeSprite.layer(0).cel(0).image.getPixel(0, 0), app.activeSprite.selection.bounds);");
    assert_eq!(result.error, None);
    assert_eq!(result.output.trim_end(), "caught\ncaught\n1 0 null");
}

/// Stage 3 of the plan: 10 of the 12 tool errors of Haiku 5.5 came from `const sprite = command.NewFile(...)`.
#[test]
fn new_file_returns_the_sprite_that_it_made() {
    let result = go("const first = command.NewFile({width: 4, height: 2});\n\
         const second = command.NewFile({width: 7, height: 5});\n\
         console.log(first.width, first.height, second.width, second.height, second === app.activeSprite, first === second);\n\
         console.log(command.NewLayer(), command.NewFrame(), second.layerCount, first.layerCount);");
    assert_eq!(result.error, None);
    assert_eq!(result.output, "4 2 7 5 true false\n1 1 2 1\n");
}
