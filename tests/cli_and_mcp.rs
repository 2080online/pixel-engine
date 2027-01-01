//! The binary from outside: the command line, the MCP server over its standard input and output, and the
//! scripts of the documentation.
//!
//! The MCP test speaks the protocol by hand (one JSON message for each line). `tests/mcp_client.py` does the
//! same calls with the Python MCP client that the benchmark uses.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use common::{Rng, random_image, scratch};
use pixel_engine::png_io::{read_png, write_png};
use pixel_engine::script::{RunOptions, run};
use pixel_engine::{Image, base64};
use serde_json::{Value, json};

const BINARY: &str = env!("CARGO_BIN_EXE_pixel-engine");

fn engine(args: &[&str], folder: &Path) -> (i32, String, String) {
    let output = Command::new(BINARY).args(args).current_dir(folder).output().unwrap();
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn the_command_line_runs_a_script_and_shows_a_file() {
    let folder = scratch("cli");
    std::fs::write(
        folder.join("draw.js"),
        "command.NewFile({width: 4, height: 2});\napp.activeImage.putPixel(1, 0, app.pixelColor.rgba(255, 0, 0, 255));\ncommand.NewFrame();\napp.activeSprite.saveAs('out/art.ase');\napp.activeSprite.saveAs('flat.png', true);\nconsole.log('done', app.activeSprite.totalFrames);",
    )
    .unwrap();
    std::fs::create_dir_all(folder.join("out")).unwrap();
    let (code, out, err) = engine(&["run", "draw.js", "--allow-all", "--view", "views"], &folder);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    let shown = folder.display();
    assert_eq!(
        out,
        format!(
            "done 2\nSaved {shown}/out/art.ase and {shown}/flat1.png and {shown}/flat2.png: 4x2 pixels, 1 layer, 2 frames. The picture shows it at scale 32, frames 0 to 1 from left to right. Picture: views/view-1.png\n"
        )
    );
    let strip = read_png(&std::fs::read(folder.join("views/view-1.png")).unwrap()).unwrap();
    assert_eq!((strip.width(), strip.height()), (9 * 32, 2 * 32));
    assert_eq!(strip.get(32, 0), Some([255, 0, 0, 255]));
    assert_eq!(strip.get(0, 0), Some([192, 192, 192, 255]));

    // Without --view there is the line only.
    let (code, out, _) = engine(&["run", "draw.js", "--allow-all"], &folder);
    assert_eq!(code, 0);
    assert!(out.ends_with("4x2 pixels, 1 layer, 2 frames.\n"), "{out}");

    let (code, out, err) = engine(&["view", "out/art.ase", "--out", "big.png", "--scale", "3"], &folder);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        "art.ase: 4x2 pixels, rgb, 1 layer, 2 frames.\nScale 3: one sprite pixel is 3x3 image pixels. (0, 0) is the top left pixel.\nTransparent pixels show as a grey checker pattern.\nOne image for each frame, in order: frames 0 to 1.\nPicture: big1.png\nPicture: big2.png\n"
    );
    let big = read_png(&std::fs::read(folder.join("big2.png")).unwrap()).unwrap();
    assert_eq!((big.width(), big.height(), big.get(3, 0)), (12, 6, Some([255, 0, 0, 255])));
    let (code, out, _) = engine(&["view", "flat1.png", "--frame", "0"], &folder);
    assert_eq!(code, 0);
    assert!(
        out.starts_with("flat1.png: 4x2 pixels, rgb, 1 layer, 1 frame.\nScale 32: "),
        "{out}"
    );

    // A script from the standard input, with an error: the text goes out, the error goes to the error output.
    let mut child = Command::new(BINARY)
        .args(["run", "-", "--allow-all"])
        .current_dir(&folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"console.log('one');\napp.nope;").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "one\n");
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("Error at line 2, column 1: TypeError: app has no property \"nope\"."));

    for (args, code, text) in [
        (vec!["view", "none.png"], 1, "view: no file at none.png"),
        (
            vec!["view", "flat1.png", "--frame", "4"],
            1,
            "view: frame 4 does not exist. The sprite has frames 0 to 0.",
        ),
        (
            vec!["view", "flat1.png", "--scale", "99"],
            1,
            "view: scale is 99. Give a whole number from 1 to 64",
        ),
        (vec!["view", "draw.js"], 1, "is not a PNG file and not an .ase file"),
        (vec!["run"], 2, "run needs the path of one script file"),
        (vec!["run", "none.js", "--allow-all"], 2, "cannot read the script \"none.js\""),
        (
            vec!["run", "draw.js"],
            2,
            "run needs --allow <folder> for each folder that it can read and write, or --allow-all for no limit",
        ),
        (
            vec!["run", "draw.js", "--allow-all", "--allow", "/"],
            2,
            "give --allow or --allow-all, not both",
        ),
        (
            vec!["run", "draw.js", "--allow-all=yes"],
            2,
            "the option --allow-all takes no value",
        ),
        (vec!["run", "draw.js", "--fast"], 2, "there is no option --fast here"),
        (
            vec!["run", "draw.js", "--time-limit", "soon"],
            2,
            "--time-limit needs a number of seconds",
        ),
        (vec!["paint"], 2, "there is no command \"paint\""),
        (
            vec!["docs", "manual"],
            2,
            "There is no topic \"manual\". The topics are: guide, reference, examples",
        ),
    ] {
        let (got, _, err) = engine(&args, &folder);
        assert_eq!(got, code, "{args:?}: {err}");
        assert!(err.contains(text), "{args:?}: {err}");
    }
    let (code, out, _) = engine(&["docs", "reference", "Image"], &folder);
    assert!(code == 0 && out.starts_with("# Image\n") && !out.contains("# Selection"), "{out}");
    let (code, out, _) = engine(&["help"], &folder);
    assert!(code == 0 && out.contains("run <script.js>") && out.contains("mcp"));
    let (code, out, _) = engine(&["version"], &folder);
    assert_eq!((code, out.as_str()), (0, concat!("pixel-engine ", env!("CARGO_PKG_VERSION"), "\n")));
    let (code, _, err) = engine(&["run", "loop.js", "--allow-all", "--time-limit", "0.2"], &{
        std::fs::write(folder.join("loop.js"), "while (true) {}").unwrap();
        folder.clone()
    });
    assert!(code == 1 && err.contains("did not finish within 0.2 s"), "{err}");
    let _ = std::fs::remove_dir_all(folder);
}

struct Server {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
}

impl Server {
    fn start(args: &[&str]) -> Server {
        let mut child = Command::new(BINARY)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut server = Server {
            child,
            input,
            output,
            next: 1,
        };
        let hello = server.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert_eq!(hello["serverInfo"]["name"], "pixel-engine");
        assert_eq!(hello["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
        assert!(hello["instructions"].as_str().unwrap().contains("run_script"));
        server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        server
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.input, "{message}").unwrap();
        self.input.flush().unwrap();
    }

    /// Sends a request and returns its result. A protocol error is a panic.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(self.output.read_line(&mut line).unwrap() > 0, "the server closed its output");
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["id"] == id {
                assert!(message.get("error").is_none(), "{method}: {message}");
                return message["result"].clone();
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": arguments}))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn texts(result: &Value) -> Vec<String> {
    result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "text")
        .map(|b| b["text"].as_str().unwrap().to_string())
        .collect()
}

fn images(result: &Value) -> Vec<Image> {
    result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["type"] == "image")
        .map(|b| {
            assert_eq!(b["mimeType"], "image/png");
            read_png(&base64::decode(b["data"].as_str().unwrap()).unwrap()).unwrap()
        })
        .collect()
}

fn failed(result: &Value) -> bool {
    result["isError"].as_bool().unwrap_or(false)
}

#[test]
fn the_mcp_server_has_three_tools_and_shows_what_a_script_saved() {
    let folder = scratch("mcp");
    let shown = folder.display().to_string();
    let mut server = Server::start(&["mcp", "--allow-all"]);

    let tools = server.request("tools/list", json!({}));
    let tools = tools["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["get_docs", "run_script", "view_sprite"]);
    let run_tool = &tools[1];
    assert_eq!(run_tool["inputSchema"]["required"], json!(["script"]));
    assert!(run_tool["inputSchema"]["properties"]["view"].is_object());
    assert!(
        run_tool["description"]
            .as_str()
            .unwrap()
            .contains("app.pixelColor.rgba(red, green, blue, alpha)")
    );
    assert_eq!(tools[2]["inputSchema"]["required"], json!(["path"]));
    assert!(tools[0]["inputSchema"].get("required").is_none_or(|r| r == &json!([])));

    // Text only: no sprite was saved.
    let plain = server.call("run_script", json!({"script": "console.log('a', 1 + 1); return 'end';"}));
    assert!(!failed(&plain));
    assert_eq!(texts(&plain), ["a 2\nend\n"]);
    assert!(images(&plain).is_empty());
    let silent = server.call("run_script", json!({"script": "const x = 1;"}));
    assert_eq!(texts(&silent), ["The script printed nothing and saved no sprite.\n"]);

    // A saved sprite: the text, then a line and a picture.
    let draw = format!(
        "command.NewFile({{width: 4, height: 2}});\napp.activeImage.putPixel(1, 0, app.pixelColor.rgba(255, 0, 0, 255));\napp.activeSprite.saveAs('{shown}/one.png');\nconsole.log('saved');"
    );
    let saved = server.call("run_script", json!({"script": draw}));
    assert!(!failed(&saved));
    assert_eq!(
        texts(&saved),
        [
            "saved\n".to_string(),
            format!("Saved {shown}/one.png: 4x2 pixels, 1 layer, 1 frame. The picture shows it at scale 32.")
        ]
    );
    let pictures = images(&saved);
    assert_eq!(pictures.len(), 1);
    assert_eq!((pictures[0].width(), pictures[0].height()), (128, 64));
    assert_eq!(pictures[0].get(32, 0), Some([255, 0, 0, 255]));
    assert_eq!(pictures[0].get(0, 0), Some([192, 192, 192, 255]));
    assert_eq!(pictures[0].get(64, 0), Some([192, 192, 192, 255]));
    assert_eq!(pictures[0].get(96, 0), Some([128, 128, 128, 255]));
    let file = read_png(&std::fs::read(folder.join("one.png")).unwrap()).unwrap();
    assert_eq!(file.get(1, 0), Some([255, 0, 0, 255]));

    // `view: false`: the line and no picture.
    let quiet = server.call("run_script", json!({"script": draw, "view": false}));
    assert_eq!(
        texts(&quiet),
        [format!(
            "saved\nSaved {shown}/one.png: 4x2 pixels, 1 layer, 1 frame. No pixel differs from the file before the run.\n"
        )]
    );
    assert!(images(&quiet).is_empty());

    // A change of a file that was there before the run: the count, the place, and a second picture of that
    // area in three parts (before, now, the changed pixels in magenta).
    let edit =
        format!("const s = app.open('{shown}/one.png');\napp.activeImage.putPixel(3, 1, app.pixelColor.rgba(0, 0, 255, 255));\ns.save();");
    let changed = server.call("run_script", json!({"script": edit}));
    assert_eq!(
        texts(&changed),
        [
            format!(
                "Saved {shown}/one.png: 4x2 pixels, 1 layer, 1 frame. 1 pixel of 8 differs from the file before the run, from (3, 1) to (3, 1). The picture shows it at scale 32."
            ),
            "The change from (1, 0) to (3, 1) at scale 32: before the run, now, and the changed pixels in magenta.".to_string()
        ]
    );
    let pictures = images(&changed);
    assert_eq!(pictures.len(), 2);
    // Three parts of 3x2 sprite pixels, with one dark column between two parts.
    assert_eq!((pictures[1].width(), pictures[1].height()), (11 * 32, 2 * 32));
    assert_eq!(pictures[1].get(0, 0), Some([255, 0, 0, 255]), "before: the red pixel at (1, 0)");
    assert_eq!(
        pictures[1].get(2 * 32, 32),
        Some([128, 128, 128, 255]),
        "before: (3, 1) is transparent"
    );
    assert_eq!(pictures[1].get(6 * 32, 32), Some([0, 0, 255, 255]), "now: (3, 1) is blue");
    assert_eq!(pictures[1].get(10 * 32, 32), Some([255, 0, 255, 255]), "the mark at (3, 1)");
    assert_eq!(
        pictures[1].get(8 * 32, 0),
        Some([61, 61, 61, 255]),
        "no mark at (1, 0): a dim copy of the red pixel"
    );
    assert_eq!(
        pictures[1].get(9 * 32, 0),
        Some([24, 24, 24, 255]),
        "no mark at (2, 0): transparent"
    );
    let quiet_change = server.call(
        "run_script",
        json!({"script": edit.replace("0, 0, 255", "0, 255, 0"), "view": false}),
    );
    assert_eq!(
        texts(&quiet_change),
        [format!(
            "Saved {shown}/one.png: 4x2 pixels, 1 layer, 1 frame. 1 pixel of 8 differs from the file before the run, from (3, 1) to (3, 1).\n"
        )]
    );
    assert!(images(&quiet_change).is_empty());

    // Each run is new: the sprite of the run before is not open.
    let fresh = server.call("run_script", json!({"script": "console.log(app.activeSprite);"}));
    assert_eq!(texts(&fresh), ["null\n"]);

    // Six saved sprites: the last four have a picture. Two files with one picture share a line.
    let many = format!(
        "for (let i = 1; i <= 6; i++) {{ command.NewFile({{width: i, height: 1}}); app.activeSprite.saveAs('{shown}/m' + i + '.png'); }}\napp.activeSprite.saveAs('{shown}/m6.ase', true);"
    );
    let result = server.call("run_script", json!({"script": many}));
    let lines = texts(&result);
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert_eq!(
        lines[0],
        format!(
            "Saved {shown}/m1.png: 1x1 pixels, 1 layer, 1 frame. No picture: a run shows its last 4 saved sprites.\nSaved {shown}/m2.png: 2x1 pixels, 1 layer, 1 frame. No picture: a run shows its last 4 saved sprites.\n"
        )
    );
    assert_eq!(
        lines[4],
        format!("Saved {shown}/m6.png and {shown}/m6.ase: 6x1 pixels, 1 layer, 1 frame. The picture shows it at scale 32.")
    );
    assert_eq!(
        images(&result).iter().map(|p| p.width()).collect::<Vec<_>>(),
        [3 * 32, 4 * 32, 5 * 32, 6 * 32]
    );

    // A script error: the error flag, the text from before, the error, the saved file as a line, no picture.
    let broken = format!(
        "command.NewFile({{width: 2, height: 2}});\napp.activeSprite.saveAs('{shown}/kept.png');\nconsole.log('before');\napp.activeSprit;"
    );
    let result = server.call("run_script", json!({"script": broken}));
    assert!(failed(&result));
    assert_eq!(
        texts(&result),
        [format!(
            "before\nSaved {shown}/kept.png: 2x2 pixels, 1 layer, 1 frame.\nError at line 4, column 1: TypeError: app has no property \"activeSprit\". It has: open, activeSprite, activeDocument, activeImage, activeLayerNumber, activeFrameNumber, check, pixelColor, version, platform, transaction.\n  4 | app.activeSprit;\n"
        )]
    );
    assert!(images(&result).is_empty());
    let relative = server.call("run_script", json!({"script": "app.open('art.png');"}));
    assert!(failed(&relative) && texts(&relative)[0].contains("\"art.png\" is a relative path. Give an absolute path"));

    // view_sprite: a text, then one image for each frame.
    let frames = format!(
        "command.NewFile({{width: 3, height: 3}});\ncommand.NewFrame();\napp.activeImage.putPixel(0, 0, app.pixelColor.rgba(0, 0, 255, 255));\napp.activeSprite.saveAs('{shown}/two.ase');"
    );
    assert!(!failed(&server.call("run_script", json!({"script": frames, "view": false}))));
    let view = server.call("view_sprite", json!({"path": format!("{shown}/two.ase")}));
    assert!(!failed(&view));
    assert_eq!(
        texts(&view),
        [
            "two.ase: 3x3 pixels, rgb, 1 layer, 2 frames.\nScale 32: one sprite pixel is 32x32 image pixels. (0, 0) is the top left pixel.\nTransparent pixels show as a grey checker pattern, one square for each sprite pixel.\nOne image for each frame, in order: frames 0 to 1."
        ]
    );
    let pictures = images(&view);
    assert_eq!(pictures.len(), 2);
    assert_eq!(
        (pictures[0].get(0, 0), pictures[1].get(0, 0)),
        (Some([192, 192, 192, 255]), Some([0, 0, 255, 255]))
    );
    let one = server.call("view_sprite", json!({"path": format!("{shown}/two.ase"), "frame": 1, "scale": 2}));
    assert_eq!(images(&one).iter().map(|p| (p.width(), p.height())).collect::<Vec<_>>(), [(6, 6)]);
    assert!(texts(&one)[0].ends_with("This is frame 1 of frames 0 to 1."));
    for (arguments, text) in [
        (
            json!({"path": "two.ase"}),
            "view_sprite: \"two.ase\" is not an absolute path. Give the full path of the file.",
        ),
        (json!({"path": format!("{shown}/none.png")}), "view_sprite: no file at "),
        (
            json!({"path": format!("{shown}/two.ase"), "frame": 2}),
            "view_sprite: frame 2 does not exist. The sprite has frames 0 to 1.",
        ),
        (
            json!({"path": format!("{shown}/two.ase"), "scale": 0}),
            "view_sprite: scale is 0. Give a whole number from 1 to 64, or leave it out.",
        ),
    ] {
        let result = server.call("view_sprite", arguments);
        assert!(failed(&result) && texts(&result)[0].starts_with(text), "{:?}", texts(&result));
    }

    // get_docs.
    let guide = server.call("get_docs", json!({}));
    assert!(!failed(&guide) && texts(&guide)[0].starts_with("# How a script runs"));
    let part = server.call("get_docs", json!({"topic": "reference", "section": "fs"}));
    assert!(texts(&part)[0].starts_with("# fs\n") && !texts(&part)[0].contains("# console"));
    let examples = server.call("get_docs", json!({"topic": "examples"}));
    assert!(texts(&examples)[0].starts_with("# Examples"));
    let wrong = server.call("get_docs", json!({"topic": "commands"}));
    assert!(failed(&wrong) && texts(&wrong)[0].contains("The topics are: guide, reference, examples."));

    // A call with no script is an error result, and the server still answers after it.
    let none = server.call("run_script", json!({}));
    assert!(
        failed(&none) && texts(&none)[0] == "run_script: the argument \"script\" is missing. It is the JavaScript to run, as a string.",
        "{:?}",
        texts(&none)
    );
    assert_eq!(
        texts(&server.call("run_script", json!({"script": "console.log('still here');"}))),
        ["still here\n"]
    );
    drop(server);

    // The time limit of the server.
    let mut short = Server::start(&["mcp", "--allow-all", "--time-limit", "0.3"]);
    let stopped = short.call("run_script", json!({"script": "while (true) {}"}));
    assert!(failed(&stopped) && texts(&stopped)[0].contains("did not finish within 0.3 s"));
    assert_eq!(texts(&short.call("run_script", json!({"script": "console.log(2);"}))), ["2\n"]);
    let _ = std::fs::remove_dir_all(folder);
}

/// The `js` blocks of a documentation text.
fn blocks(text: &str) -> Vec<String> {
    text.split("```js\n")
        .skip(1)
        .map(|part| part.split("```").next().unwrap().to_string())
        .collect()
}

#[test]
fn each_script_of_the_documentation_runs() {
    let folder = scratch("docs");
    let shown = folder.display().to_string();
    let mut rng = Rng::new(5);
    let mut icon = random_image(&mut rng, 8, 8);
    icon.put(2, 2, [190, 60, 70, 255]);
    icon.put(3, 2, [190, 60, 70, 255]);
    for (name, image) in [
        ("icon.png", icon),
        ("sheet.png", random_image(&mut rng, 64, 32)),
        ("a.png", random_image(&mut rng, 5, 4)),
        ("b.png", random_image(&mut rng, 3, 6)),
    ] {
        std::fs::write(folder.join(name), write_png(&image).unwrap()).unwrap();
    }
    let guide = pixel_engine::show::docs("guide", "").unwrap();
    let examples = pixel_engine::show::docs("examples", "").unwrap();
    let scripts: Vec<String> = blocks(&guide).into_iter().chain(blocks(&examples)).collect();
    assert_eq!(scripts.len(), 17);
    let mut output = String::new();
    for script in scripts {
        let script = script.replace("/full/path", &shown).replace("/work", &shown);
        let result = run(&script, &RunOptions::default());
        assert_eq!(result.error, None, "{script}");
        output.push_str(&result.output);
    }
    assert!(output.contains("2 pixels changed\n"), "{output}");
    assert!(output.contains("2 rules pass\n"), "{output}");
    assert!(output.contains("base true 0,0 16x16\nink true 0,0 16x16\n"), "{output}");
    assert!(output.contains("#141824\n"), "{output}");
    let size = |name: &str| {
        let image = read_png(&std::fs::read(folder.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap();
        (image.width(), image.height())
    };
    assert_eq!(size("line.png"), (16, 16));
    assert_eq!(size("face.png"), (32, 32));
    assert_eq!(size("plank.png"), (48, 32));
    assert_eq!(size("icon-blue.png"), (8, 8));
    assert!(output.contains("selection: null\n"), "{output}");
    assert_eq!(size("gem.png"), (5, 4));
    assert_eq!(size("cell.png"), (16, 16));
    assert_eq!(size("sheet.png"), (64, 32));
    assert_eq!(size("icon-4x.png"), (32, 32));
    assert_eq!(size("both.png"), (8, 6));
    assert_eq!(size("dot4.png"), (8, 8));
    assert_eq!(size("art.png"), (16, 16));
    // The reference names each member that the engine objects have, and the tool description names real calls.
    let reference = pixel_engine::show::docs("reference", "").unwrap();
    for name in [
        "setPosition",
        "activeDocument",
        "transaction",
        "totalFrames",
        "selectAll",
        "putImageData",
        "copyFile",
        "CropSprite",
        "tools.stroke",
        "tools.line",
        "tools.rectangle",
        "tools.ellipse",
        "tools.fill",
        "magicWand",
        "lasso",
        "polygon",
        "paint_lock_alpha",
    ] {
        assert!(reference.contains(name), "the reference does not have {name}");
    }
    let _ = std::fs::remove_dir_all(folder);
}

/// The members of each engine object, from the error that a wrong name gives.
fn members() -> std::collections::BTreeMap<String, Vec<String>> {
    let script = "command.NewFile({width: 4, height: 4});
const s = app.activeSprite;
const objects = {app, sprite: s, layer: s.layer(0), cel: s.layer(0).cel(0), image: app.activeImage, selection: s.selection, pixelColor: app.pixelColor, command, tools, fs, console, frame: s.frames[0]};
for (const k in objects) { try { objects[k].zzz; } catch (e) { console.log(k + ': ' + String(e).replace(/^.*It has: /, '')); } }";
    let result = run(script, &RunOptions::default());
    assert_eq!(result.error, None);
    let mut out = std::collections::BTreeMap::new();
    for line in result.output.lines() {
        let (object, names) = line.split_once(": ").unwrap();
        let names = names.split('.').next().unwrap();
        out.insert(object.to_string(), names.split(", ").map(str::to_string).collect());
    }
    assert_eq!(out.len(), 12, "{out:?}");
    out
}

/// Each `object.member` in the code parts of a text, for the objects of the engine.
fn named_members(text: &str, objects: &[&str]) -> Vec<(String, String)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut found = Vec::new();
    for code in text.split('`').skip(1).step_by(2) {
        let chars: Vec<char> = code.chars().collect();
        let mut i = 0;
        let mut before = String::new();
        while i < chars.len() {
            if word(chars[i]) {
                let start = i;
                while i < chars.len() && word(chars[i]) {
                    i += 1;
                }
                let name: String = chars[start..i].iter().collect();
                let after_dot = start > 0 && chars[start - 1] == '.';
                if after_dot && objects.contains(&before.as_str()) {
                    found.push((before.clone(), name.clone()));
                }
                before = name;
            } else {
                if chars[i] != '.' {
                    before.clear();
                }
                i += 1;
            }
        }
    }
    found
}

#[test]
fn the_description_and_the_reference_name_what_the_engine_has() {
    let members = members();
    let objects: Vec<&str> = members.keys().map(String::as_str).collect();

    // The reference has each member of each object.
    let reference = pixel_engine::show::docs("reference", "").unwrap();
    for (object, names) in &members {
        for name in names {
            let forms = [
                format!("`{name}"),
                format!(".{name}"),
                format!("{name}("),
                format!("{{{name}"),
                format!(", {name}}}"),
            ];
            assert!(
                forms.iter().any(|form| reference.contains(form)),
                "the reference does not have {object}.{name}"
            );
        }
    }

    // Each `object.member` in the documentation and in the tool descriptions is a real member.
    let mut server = Server::start(&["mcp", "--allow-all"]);
    let tools = server.request("tools/list", json!({}));
    let mut texts = vec![
        ("guide".to_string(), pixel_engine::show::docs("guide", "").unwrap()),
        ("reference".to_string(), reference.clone()),
        ("examples".to_string(), pixel_engine::show::docs("examples", "").unwrap()),
    ];
    for tool in tools["tools"].as_array().unwrap() {
        texts.push((
            format!("description of {}", tool["name"].as_str().unwrap()),
            tool["description"].as_str().unwrap().to_string(),
        ));
    }
    for (place, text) in &texts {
        for (object, name) in named_members(text, &objects) {
            // The wrong name of the error example, and the tools that the texts name as not in the engine.
            let gone = ["activeSprit", "curve", "text"];
            assert!(
                members[&object].contains(&name) || gone.contains(&name.as_str()),
                "{place}: {object}.{name} is not in the engine"
            );
        }
    }

    // The description of run_script has the calls that the agents of the benchmark baseline used in 8 scripts
    // or more (171 scripts), and the drawing tools. Its size is a cost of each run: a larger text needs a reason.
    let description = tools["tools"][1]["description"].as_str().unwrap();
    for name in [
        "app.open",
        "app.activeSprite",
        "app.activeImage",
        "getImageData",
        "putImageData",
        "saveAs",
        "save()",
        "app.pixelColor.rgba",
        "sprite.layer(i)",
        "layer.cel(frame)",
        "command.NewFile",
        "putPixel",
        "getPixel",
        "rgbaA",
        "command.NewLayer",
        "createCel",
        "layerCount",
        "totalFrames",
        "activeLayerNumber",
        "activeFrameNumber",
        "console.log",
        "tools.stroke",
        "tools.fill",
        "magicWand",
    ] {
        assert!(description.contains(name), "the description of run_script does not have {name}");
    }
    assert!(!description.contains("before your first script"));
    assert!(
        description.len() <= 2700,
        "the description of run_script has {} characters",
        description.len()
    );
}

#[test]
fn the_mcp_server_keeps_each_tool_inside_the_allowed_folders() {
    let inside = scratch("mcp-allow-in");
    let outside = scratch("mcp-allow-out");
    std::fs::write(outside.join("there.png"), write_png(&random_image(&mut Rng::new(5), 4, 4)).unwrap()).unwrap();
    let (i, x) = (inside.display(), outside.display());
    let mut server = Server::start(&["mcp", "--allow", inside.to_str().unwrap()]);

    let make = |path: &str| format!("command.NewFile({{width: 4, height: 2}});\napp.activeSprite.saveAs('{path}');\nconsole.log('saved');");
    let saved = server.call("run_script", json!({"script": make(&format!("{i}/one.png"))}));
    assert!(!failed(&saved), "{saved}");
    assert_eq!(images(&saved).len(), 1);

    let refused = server.call("run_script", json!({"script": make(&format!("{x}/two.png"))}));
    assert!(failed(&refused));
    let text = texts(&refused).join("");
    assert!(
        text.contains(&format!(
            "saveAs(): \"{x}/two.png\" is outside the folders of this server. A script can read and write files in \"{i}\" only."
        )),
        "{text}"
    );
    assert!(!outside.join("two.png").exists());

    let read = server.call("run_script", json!({"script": format!("app.open('{x}/there.png');")}));
    assert!(failed(&read) && texts(&read).join("").contains("app.open: "), "{read}");

    let view = server.call("view_sprite", json!({"path": format!("{x}/there.png")}));
    assert!(failed(&view));
    assert!(
        texts(&view)
            .join("")
            .starts_with(&format!("view_sprite: \"{x}/there.png\" is outside the folders of this server.")),
        "{view}"
    );
    assert!(images(&view).is_empty());
    let view = server.call("view_sprite", json!({"path": format!("{i}/one.png")}));
    assert!(!failed(&view) && images(&view).len() == 1, "{view}");

    // A server with --allow-all has no limit.
    let mut open = Server::start(&["mcp", "--allow-all"]);
    let view = open.call("view_sprite", json!({"path": format!("{x}/there.png")}));
    assert!(!failed(&view), "{view}");
    drop(open);

    // A server with no --allow and no --allow-all does not start.
    let output = Command::new(BINARY).arg("mcp").stdin(Stdio::null()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("mcp needs --allow <folder> for each folder"),
        "{output:?}"
    );
    for folder in [inside, outside] {
        std::fs::remove_dir_all(folder).unwrap();
    }
}

/// Sends one line to the server and returns the next answer.
fn exchange(input: &mut ChildStdin, output: &mut BufReader<ChildStdout>, line: &str) -> Value {
    writeln!(input, "{line}").unwrap();
    input.flush().unwrap();
    let mut answer = String::new();
    assert!(output.read_line(&mut answer).unwrap() > 0, "no answer to {line}");
    serde_json::from_str(&answer).unwrap()
}

/// The server's own protocol code: each answer to a message that is not a plain tool call. The messages go
/// in as lines, with no client library, and the answers come out in order.
#[test]
fn the_mcp_server_answers_the_protocol_with_the_right_codes() {
    let folder = scratch("mcp-protocol");
    let mut child = Command::new(BINARY)
        .args(["mcp", "--allow", folder.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let hello = |version: &str| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}}).to_string()
    };

    // The revision: the client's when the server has it, else the newest that the server has.
    for (asked, given) in [
        ("2024-11-05", "2024-11-05"),
        ("2025-06-18", "2025-06-18"),
        ("2025-11-25", "2025-11-25"),
        ("2026-07-28", "2025-11-25"),
    ] {
        let answer = exchange(&mut input, &mut output, &hello(asked));
        assert_eq!(answer["result"]["protocolVersion"], given, "{asked}");
        assert_eq!(answer["result"]["capabilities"], json!({"tools": {}}));
    }
    let code = |answer: &Value| answer["error"]["code"].as_i64();

    // A client of a later revision asks for discovery first: "method not found" sends it to `initialize`.
    let discover = exchange(
        &mut input,
        &mut output,
        r#"{"jsonrpc": "2.0", "id": "d", "method": "server/discover", "params": {}}"#,
    );
    assert_eq!((code(&discover), &discover["id"]), (Some(-32601), &json!("d")));
    assert_eq!(
        exchange(&mut input, &mut output, r#"{"jsonrpc": "2.0", "id": 2, "method": "ping"}"#)["result"],
        json!({})
    );

    // Wrong messages: each has its code, and the server goes on.
    for (line, expected, message) in [
        ("not json", -32700, "the message is not JSON"),
        (
            r#"[{"jsonrpc": "2.0", "id": 3, "method": "ping"}]"#,
            -32600,
            "does not take a batch",
        ),
        (r#"{"id": 4, "method": "ping"}"#, -32600, "\"jsonrpc\": \"2.0\""),
        (
            r#"{"jsonrpc": "2.0", "id": null, "method": "ping"}"#,
            -32600,
            "\"id\" must be a string or a number",
        ),
        (
            r#"{"jsonrpc": "2.0", "id": 5, "method": "resources/list"}"#,
            -32601,
            "there is no method \"resources/list\"",
        ),
        (
            r#"{"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"arguments": {}}}"#,
            -32602,
            "tools/call needs \"name\"",
        ),
        (
            r#"{"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "draw", "arguments": {}}}"#,
            -32602,
            "there is no tool \"draw\". The tools are: get_docs, run_script, view_sprite",
        ),
    ] {
        let answer = exchange(&mut input, &mut output, line);
        assert_eq!(code(&answer), Some(expected), "{line}: {answer}");
        assert!(answer["error"]["message"].as_str().unwrap().contains(message), "{line}: {answer}");
    }
    // A line that is not UTF-8 is a parse error, and the server goes on (it stopped before the fuzz run of
    // 2026-12-12).
    input
        .write_all(b"{\"jsonrpc\": \"2.0\", \"id\": 3, \"method\": \"p\xffing\"}\n")
        .unwrap();
    let answer = exchange(&mut input, &mut output, r#"{"jsonrpc": "2.0", "id": 3, "method": "ping"}"#);
    assert_eq!((code(&answer), &answer["id"]), (Some(-32700), &Value::Null), "{answer}");
    let mut next = String::new();
    output.read_line(&mut next).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&next).unwrap()["result"], json!({}), "{next}");

    // A wrong argument is a tool result with the error flag, so that the agent reads it.
    for (arguments, message) in [
        (
            json!({"script": 5}),
            "run_script: the argument \"script\" must be a string, and it is 5.",
        ),
        (
            json!({"script": "1", "view": "no"}),
            "run_script: the argument \"view\" must be true or false, and it is \"no\".",
        ),
        (json!([1]), "run_script: the arguments must be an object, and they are [1]."),
    ] {
        let line = json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "run_script", "arguments": arguments}});
        let answer = exchange(&mut input, &mut output, &line.to_string());
        assert_eq!(answer["result"]["isError"], true, "{answer}");
        assert_eq!(answer["result"]["content"][0]["text"], message);
    }
    let frame = json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "view_sprite", "arguments": {"path": "/x.png", "frame": 1.5}}});
    assert_eq!(
        exchange(&mut input, &mut output, &frame.to_string())["result"]["content"][0]["text"],
        "view_sprite: the argument \"frame\" must be a whole number, and it is 1.5."
    );

    // A long call does not stop the server: `ping` has its answer first. A cancelled call gets no answer.
    let long = |id: u32| {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": "run_script", "arguments": {"script": "const end = Date.now() + 600; while (Date.now() < end) {} console.log('done');"}}}).to_string()
    };
    writeln!(input, "{}", long(10)).unwrap();
    writeln!(input, "{}", long(11)).unwrap();
    writeln!(
        input,
        r#"{{"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {{"requestId": 10}}}}"#
    )
    .unwrap();
    let ping = exchange(&mut input, &mut output, r#"{"jsonrpc": "2.0", "id": 12, "method": "ping"}"#);
    assert_eq!(ping["id"], 12, "{ping}");
    let mut answer = String::new();
    output.read_line(&mut answer).unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        (&answer["id"], &answer["result"]["content"][0]["text"]),
        (&json!(11), &json!("done\n"))
    );

    // At the end of the input, a call that still runs gives its answer before the server stops.
    writeln!(input, "{}", long(13)).unwrap();
    drop(input);
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut output, &mut rest).unwrap();
    let last: Value = serde_json::from_str(rest.trim()).unwrap();
    assert_eq!(last["id"], 13, "{rest}");
    assert!(child.wait().unwrap().success());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_grid_of_an_image_has_positions_in_the_image_and_names_its_place() {
    let script = "command.NewFile({width: 6, height: 4});
command.NewLayer({name: 'ink'});
const cel = app.activeSprite.layer(1).cel(0);
cel.image.putPixel(1, 1, app.pixelColor.rgba(255, 0, 0, 255));
console.log(cel.image.grid() === app.activeSprite.grid({layer: 1}).replace('layer 1 \"ink\"', 'the image of layer 1 \"ink\" (the image is at (0, 0) in the sprite)'));
cel.setPosition(2, 1);
console.log(cel.image.grid({x: 1, y: 1, width: 1, height: 1}));";
    let result = run(script, &RunOptions::default());
    assert_eq!(result.error, None);
    assert_eq!(
        result.output,
        "true\nGrid of 1x1 pixels from (1, 1), frame 0, the image of layer 1 \"ink\" (the image is at (2, 1) in the sprite). One character is one pixel.\n  1\n1 0\nLegend:\n  . transparent\n  0 #ff0000\n\n"
    );
}
