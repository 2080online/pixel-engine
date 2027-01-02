//! The MCP server: the tools `run_script`, `view_sprite` and `get_docs` on the standard input and output.
//!
//! The tools have the names and the parameters of today's LibreSprite server, so that a prompt that names a
//! tool still works. A script error and a file error set the error flag of the result.
//!
//! The server is written here, with `serde_json` only, and not with the Rust MCP SDK: the SDK has the
//! Apache-2.0 licence, which the FSF says is not compatible with GPLv2.
//!
//! The protocol: JSON-RPC 2.0, one message on each line. The revisions with the `initialize` handshake, from
//! 2024-11-05 to 2025-11-25. A client of a later revision gets "method not found" for `server/discover`, and
//! then uses `initialize`. Each `tools/call` runs on its own thread, so that the server can answer `ping`
//! while a script runs. A request that the client cancels gets no answer. At the end of the input the server
//! waits for the calls that still run, then stops.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use pixel_engine::access::Access;
use pixel_engine::base64;
use pixel_engine::paths;
use pixel_engine::script::{RunOptions, run};
use pixel_engine::show::{docs, saved_sprites, view_file};
use serde_json::{Map, Value, json};

/// The revisions of the protocol that this server speaks, oldest first. The last is the default.
const PROTOCOL_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

const INSTRUCTIONS: &str = "A 2D pixel art engine. `run_script` runs a JavaScript script that makes or changes PNG and .ase files, and returns a picture of each sprite that the script saved. `view_sprite` shows a file. `get_docs` has the documentation.";

const RUN_SCRIPT: &str = "Run a JavaScript script that makes or changes pixel art. Returns what the script printed, then a picture of each sprite that the script saved (made larger, with a grey checker pattern for transparent pixels).

Each call is a new run: no sprite is open at the start. Give each path in full. The files are PNG and .ase (layers and frames). Each colour is RGBA, in an indexed or grey-scale .ase file too, and a save keeps the mode of that file.

The core calls:
- `const sprite = app.open(path)` opens a file. `const sprite = command.NewFile({width: 16, height: 16})` makes a sprite; `app.activeSprite` is that sprite too.
- `sprite.width`, `sprite.height`, `sprite.layers`, `sprite.layerCount`, `sprite.totalFrames`, `sprite.layer(i)`, `sprite.save()`, `sprite.saveAs(path)`, `sprite.saveAs(path, true)` (a copy).
- `const image = app.activeImage`: `image.width`, `image.height`, `image.getPixel(x, y)`, `image.putPixel(x, y, colour)`, `image.clear()`, `image.getImageData()` and `image.putImageData(bytes)` (a Uint8Array, 4 bytes for each pixel: red, green, blue, alpha).
- A colour is one number: `app.pixelColor.rgba(red, green, blue, alpha)`; its parts: `app.pixelColor.rgbaR(colour)`, `rgbaG`, `rgbaB`, `rgbaA`.
- Layers: `command.NewLayer({name: 'ink'})` (it becomes the active layer, with an empty image), `layer.name`, `layer.isVisible`, `layer.cel(frame)` (`null` when the layer is empty there), `layer.createCel(frame)`, `cel.x`, `cel.y`, `cel.image`. `app.activeImage` is the image of the active layer at the active frame (`app.activeLayerNumber`, `app.activeFrameNumber`: read-only); for another layer use `sprite.layer(i).cel(0).image`. Frames: `command.NewFrame()`.
- Drawing tools, in positions of the sprite: `tools.line({x1, y1, x2, y2, color})`, `tools.rectangle({x1, y1, x2, y2, color, filled: true})`, `tools.ellipse` (the same values), `tools.stroke({points: [[x, y], ...], color, brush: {size: 2}})`, `tools.fill({x, y, color})`. Each takes `layer`. A tool makes the image of the cel as small as its visible pixels, at `cel.x`, `cel.y`: positions in the image change.
- `sprite.selection.select(x, y, width, height)` then `command.CropSprite()`. `sprite.selection.magicWand(x, y)` selects by colour; a selection limits the tools. `command.SpriteSize({width, height})`. `command.Undo()`.
- `console.log(...)` prints. `sprite.grid()` returns the pixels as text. `await fs.readFile(path)`, `await fs.writeFile(path, text)`.

A wrong name or a wrong value is an error with the line and the valid names. Save the sprite before the script ends. These calls are enough for most scripts, layered files included: write the script first. `get_docs` has the rest.";

const VIEW_SPRITE: &str = "Show a sprite file as an image. Use it for a file that the last script did not save: `run_script` already returns a picture of each sprite that its script saved.

The image has all the visible layers. It is made larger with no smoothing, and transparent pixels show as a grey checker pattern. A sprite with frames gives one image for each frame (the first 12). The file does not change. Returns a text about the sprite (size, layers, frames, scale), then the images.";

const GET_DOCS: &str = "Return the documentation of the script API. The description of `run_script` has the core calls: read this when a script needs more, for example the values of a drawing tool (topic `reference`, section `tools`).";

/// The tools, in the order of `tools/list`, with their input schemas.
fn tools() -> Value {
    let schema = "https://json-schema.org/draft/2020-12/schema";
    json!([
        {
            "name": "get_docs",
            "description": GET_DOCS,
            "inputSchema": {
                "$schema": schema,
                "type": "object",
                "properties": {
                    "topic": {
                        "type": ["string", "null"],
                        "description": "`guide` (how a script runs, with the common recipes), `reference` (every object and call) or `examples` (complete scripts). Leave it out for `guide`."
                    },
                    "section": {
                        "type": ["string", "null"],
                        "description": "For `reference` only: one part (`app`, `Sprite`, `Layer`, `Cel`, `Image`, `Selection`, `command`, `fs`, `console`, `tools` or `Errors`). Leave it out to get the whole reference."
                    }
                }
            }
        },
        {
            "name": "run_script",
            "description": RUN_SCRIPT,
            "inputSchema": {
                "$schema": schema,
                "type": "object",
                "properties": {
                    "script": {
                        "type": "string",
                        "description": "The JavaScript to run. It is the body of an async function: `await` and `return` work at the top level."
                    },
                    "view": {
                        "type": ["boolean", "null"],
                        "description": "`false`: the result has no pictures, only text. Leave it out to get a picture of each sprite that the script saved."
                    }
                },
                "required": ["script"]
            }
        },
        {
            "name": "view_sprite",
            "description": VIEW_SPRITE,
            "inputSchema": {
                "$schema": schema,
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "The absolute path of a PNG file or an .ase file."
                    },
                    "frame": {
                        "type": ["integer", "null"],
                        "format": "int64",
                        "description": "One frame to show, from 0. Leave it out to get every frame (the first 12)."
                    },
                    "scale": {
                        "type": ["integer", "null"],
                        "format": "int64",
                        "description": "The size of one sprite pixel in the image, from 1 to 64. Leave it out for a size that is easy to see."
                    }
                },
                "required": ["path"]
            }
        }
    ])
}

// --- Tool results ------------------------------------------------------------------------------------------

fn text(text: impl Into<String>) -> Value {
    json!({"type": "text", "text": text.into()})
}

fn image(png: &[u8]) -> Value {
    json!({"type": "image", "data": base64::encode(png), "mimeType": "image/png"})
}

fn outcome(blocks: Vec<Value>, failed: bool) -> Value {
    json!({"content": blocks, "isError": failed})
}

/// A tool result with the error flag and one text.
fn tool_error(message: String) -> Value {
    outcome(vec![text(message)], true)
}

// --- Arguments ---------------------------------------------------------------------------------------------

/// The arguments of one call. A name that the tool does not have is not read, as in the MCP SDK before.
struct Arguments<'a> {
    tool: &'a str,
    map: &'a Map<String, Value>,
}

impl Arguments<'_> {
    /// A value that is absent or `null` is `None`.
    fn get(&self, name: &str) -> Option<&Value> {
        self.map.get(name).filter(|value| !value.is_null())
    }

    fn string(&self, name: &str) -> Result<Option<String>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::String(value)) => Ok(Some(value.clone())),
            Some(other) => Err(format!(
                "{}: the argument \"{name}\" must be a string, and it is {other}.",
                self.tool
            )),
        }
    }

    fn required_string(&self, name: &str, what: &str) -> Result<String, String> {
        self.string(name)?
            .ok_or_else(|| format!("{}: the argument \"{name}\" is missing. It is {what}, as a string.", self.tool))
    }

    fn boolean(&self, name: &str) -> Result<Option<bool>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::Bool(value)) => Ok(Some(*value)),
            Some(other) => Err(format!(
                "{}: the argument \"{name}\" must be true or false, and it is {other}.",
                self.tool
            )),
        }
    }

    fn integer(&self, name: &str) -> Result<Option<i64>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(value) => value
                .as_i64()
                .map(Some)
                .ok_or_else(|| format!("{}: the argument \"{name}\" must be a whole number, and it is {value}.", self.tool)),
        }
    }
}

// --- The tools ---------------------------------------------------------------------------------------------

#[derive(Clone)]
struct Engine {
    time_limit: Duration,
    access: Access,
}

impl Engine {
    fn run_script(&self, args: &Arguments) -> Result<Value, String> {
        let script = args.required_string("script", "the JavaScript to run")?;
        let pictures = args.boolean("view")?.unwrap_or(true);
        let options = RunOptions {
            base_dir: None,
            time_limit: self.time_limit,
            access: self.access.clone(),
        };
        let result = run(&script, &options);
        // After an error the result is text only: a client can drop the pictures of an error result.
        let shown = saved_sprites(&result.saved, pictures && result.error.is_none());
        let mut message = result.output.clone();
        for note in &result.notes {
            message.push_str(&format!("Note: {note}\n"));
        }
        let mut blocks = Vec::new();
        for entry in &shown {
            match &entry.png {
                Some(png) => {
                    blocks.push(text(entry.caption.clone()));
                    blocks.push(image(png));
                }
                None => message.push_str(&format!("{}\n", entry.caption)),
            }
            if let Some((caption, png)) = &entry.change {
                blocks.push(text(caption.clone()));
                blocks.push(image(png));
            }
        }
        if let Some(error) = &result.error {
            message.push_str(error);
            message.push('\n');
        }
        if message.is_empty() && blocks.is_empty() {
            message.push_str("The script printed nothing and saved no sprite.\n");
        }
        if !message.is_empty() {
            blocks.insert(0, text(message));
        }
        Ok(outcome(blocks, result.error.is_some()))
    }

    fn view_sprite(&self, args: &Arguments) -> Result<Value, String> {
        let path = args.required_string("path", "the absolute path of a PNG file or an .ase file")?;
        let (frame, scale) = (args.integer("frame")?, args.integer("scale")?);
        if !Path::new(&path).is_absolute() {
            return Err(format!(
                "view_sprite: \"{path}\" is not an absolute path. Give the full path of the file."
            ));
        }
        let file = paths::full("view_sprite", &path, None)?;
        self.access.check("view_sprite", &file)?;
        let view = view_file(&file, frame, scale).map_err(|error| error.replacen("view: ", "view_sprite: ", 1))?;
        let mut blocks = vec![text(view.summary)];
        blocks.extend(view.images.iter().map(|png| image(png)));
        Ok(outcome(blocks, false))
    }

    fn get_docs(&self, args: &Arguments) -> Result<Value, String> {
        let topic = args.string("topic")?;
        let section = args.string("section")?;
        let found = docs(topic.as_deref().unwrap_or("guide"), section.as_deref().unwrap_or(""))?;
        Ok(outcome(vec![text(found)], false))
    }

    /// The result of `tools/call` for a tool that exists. An error of the arguments or of the tool is a
    /// result with the error flag, so that the agent reads it and can correct the call.
    fn call(&self, tool: &str, arguments: Option<&Value>) -> Value {
        let empty = Map::new();
        let map = match arguments {
            None | Some(Value::Null) => &empty,
            Some(Value::Object(map)) => map,
            Some(other) => return tool_error(format!("{tool}: the arguments must be an object, and they are {other}.")),
        };
        let args = Arguments { tool, map };
        let result = match tool {
            "run_script" => self.run_script(&args),
            "view_sprite" => self.view_sprite(&args),
            _ => self.get_docs(&args),
        };
        result.unwrap_or_else(tool_error)
    }
}

// --- JSON-RPC ----------------------------------------------------------------------------------------------

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;

/// The standard output, shared by the threads. One message is one line.
#[derive(Clone)]
struct Output(Arc<Mutex<std::io::Stdout>>);

impl Output {
    fn send(&self, message: &Value) {
        let line = message.to_string();
        let mut out = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // A client that has gone cannot read the answer: the error has no use.
        let _ = writeln!(out, "{line}").and_then(|()| out.flush());
    }

    fn result(&self, id: &Value, result: Value) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    fn error(&self, id: &Value, code: i64, message: impl Into<String>) {
        self.send(&json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}}));
    }
}

fn initialize_result(params: Option<&Value>) -> Value {
    let asked = params.and_then(|params| params.get("protocolVersion")).and_then(Value::as_str);
    let version = asked
        .filter(|asked| PROTOCOL_VERSIONS.contains(asked))
        .unwrap_or(PROTOCOL_VERSIONS[PROTOCOL_VERSIONS.len() - 1]);
    json!({
        "protocolVersion": version,
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "pixel-engine", "version": env!("CARGO_PKG_VERSION")},
        "instructions": INSTRUCTIONS,
    })
}

/// The ids (as JSON text) of the calls that run, and of those among them that the client cancelled.
#[derive(Default)]
struct Calls {
    running: HashSet<String>,
    cancelled: HashSet<String>,
}

struct Server {
    engine: Engine,
    output: Output,
    calls: Arc<Mutex<Calls>>,
    threads: Vec<JoinHandle<()>>,
}

fn lock(calls: &Mutex<Calls>) -> std::sync::MutexGuard<'_, Calls> {
    calls.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Server {
    fn message(&mut self, line: &str) {
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => {
                return self
                    .output
                    .error(&Value::Null, PARSE_ERROR, format!("the message is not JSON: {error}"));
            }
        };
        let Value::Object(message) = message else {
            return self.output.error(
                &Value::Null,
                INVALID_REQUEST,
                "a message must be one JSON object on one line. This server does not take a batch",
            );
        };
        let id = message.get("id");
        let valid_id = matches!(id, Some(Value::String(_) | Value::Number(_)));
        let Some(method) = message.get("method") else {
            // A response from the client: this server sends no request, so it has nothing to do with it.
            if (message.contains_key("result") || message.contains_key("error")) && id.is_some() {
                return;
            }
            return self.output.error(
                id.filter(|_| valid_id).unwrap_or(&Value::Null),
                INVALID_REQUEST,
                "a request needs \"method\"",
            );
        };
        if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return self.output.error(
                id.filter(|_| valid_id).unwrap_or(&Value::Null),
                INVALID_REQUEST,
                "a message needs \"jsonrpc\": \"2.0\"",
            );
        }
        let Some(method) = method.as_str() else {
            return self.output.error(
                id.filter(|_| valid_id).unwrap_or(&Value::Null),
                INVALID_REQUEST,
                "\"method\" must be a string",
            );
        };
        let params = message.get("params");
        match id {
            None => self.notification(method, params),
            Some(id) if valid_id => self.request(id, method, params),
            Some(_) => self
                .output
                .error(&Value::Null, INVALID_REQUEST, "\"id\" must be a string or a number"),
        }
    }

    fn notification(&mut self, method: &str, params: Option<&Value>) {
        if method == "notifications/cancelled"
            && let Some(id) = params.and_then(|params| params.get("requestId"))
        {
            let mut calls = lock(&self.calls);
            // Only a call that still runs: an id can come again later in a new request.
            if calls.running.contains(&id.to_string()) {
                calls.cancelled.insert(id.to_string());
            }
        }
        // `notifications/initialized` and the others need no action.
    }

    fn request(&mut self, id: &Value, method: &str, params: Option<&Value>) {
        match method {
            "initialize" => self.output.result(id, initialize_result(params)),
            "ping" => self.output.result(id, json!({})),
            "tools/list" => self.output.result(id, json!({"tools": tools()})),
            "tools/call" => self.call(id, params),
            _ => self
                .output
                .error(id, METHOD_NOT_FOUND, format!("there is no method \"{method}\" on this server")),
        }
    }

    fn call(&mut self, id: &Value, params: Option<&Value>) {
        let Some(tool) = params.and_then(|params| params.get("name")).and_then(Value::as_str) else {
            return self
                .output
                .error(id, INVALID_PARAMS, "tools/call needs \"name\": the name of a tool");
        };
        if !["get_docs", "run_script", "view_sprite"].contains(&tool) {
            return self.output.error(
                id,
                INVALID_PARAMS,
                format!("there is no tool \"{tool}\". The tools are: get_docs, run_script, view_sprite"),
            );
        }
        let (tool, arguments) = (tool.to_string(), params.and_then(|params| params.get("arguments")).cloned());
        let (engine, output, calls, id) = (self.engine.clone(), self.output.clone(), self.calls.clone(), id.clone());
        lock(&calls).running.insert(id.to_string());
        self.threads.retain(|thread| !thread.is_finished());
        self.threads.push(std::thread::spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| engine.call(&tool, arguments.as_ref())));
            let key = id.to_string();
            let cancelled = {
                let mut calls = lock(&calls);
                calls.running.remove(&key);
                calls.cancelled.remove(&key)
            };
            if cancelled {
                return;
            }
            match result {
                Ok(result) => output.result(&id, result),
                Err(_) => output.error(&id, INTERNAL_ERROR, format!("{tool}: the engine stopped with an internal fault")),
            }
        }));
    }
}

/// The longest message that the server reads. A longer line is read past and dropped, so that a client that
/// sends no line end cannot make the server keep all the input in memory.
const MAX_LINE: usize = 64 << 20;

/// One line of the input.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Text(String),
    /// The line is not UTF-8. A JSON message is always UTF-8, so the line is a parse error.
    NotText,
    /// The line is longer than the limit. Its bytes are not kept.
    TooLong,
}

/// Reads one line, without its line end. `None`: the input has ended. A wrong line does not stop the server:
/// only an error of the input itself does.
fn read_line(input: &mut impl BufRead, limit: usize) -> std::io::Result<Option<Line>> {
    let mut line = Vec::new();
    let (mut too_long, mut any) = (false, false);
    loop {
        let buffer = match input.fill_buf() {
            Ok(buffer) => buffer,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if buffer.is_empty() {
            if !any {
                return Ok(None);
            }
            break;
        }
        any = true;
        let (part, end) = match buffer.iter().position(|&b| b == b'\n') {
            Some(at) => (&buffer[..at], Some(at + 1)),
            None => (buffer, None),
        };
        if !too_long {
            if line.len() + part.len() > limit {
                too_long = true;
                line = Vec::new();
            } else {
                line.extend_from_slice(part);
            }
        }
        let used = end.unwrap_or(buffer.len());
        input.consume(used);
        if end.is_some() {
            break;
        }
    }
    if too_long {
        return Ok(Some(Line::TooLong));
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Ok(Some(String::from_utf8(line).map_or(Line::NotText, Line::Text)))
}

/// Runs the server until the client closes the input, then waits for the calls that still run.
pub fn serve(time_limit: Duration, access: Access) -> Result<(), Box<dyn std::error::Error>> {
    let mut server = Server {
        engine: Engine { time_limit, access },
        output: Output(Arc::new(Mutex::new(std::io::stdout()))),
        calls: Arc::new(Mutex::new(Calls::default())),
        threads: Vec::new(),
    };
    let mut input = std::io::stdin().lock();
    while let Some(line) = read_line(&mut input, MAX_LINE)? {
        match line {
            Line::Text(line) if line.trim().is_empty() => {}
            Line::Text(line) => server.message(&line),
            Line::NotText => server.output.error(&Value::Null, PARSE_ERROR, "the message is not UTF-8 text"),
            Line::TooLong => server.output.error(
                &Value::Null,
                PARSE_ERROR,
                format!("the message is longer than {MAX_LINE} bytes. The server read past it"),
            ),
        }
    }
    for thread in server.threads.drain(..) {
        let _ = thread.join();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(bytes: &[u8], limit: usize) -> Vec<Line> {
        // A small buffer, so that a line comes in more than one part.
        let mut input = std::io::BufReader::with_capacity(4, bytes);
        std::iter::from_fn(|| read_line(&mut input, limit).unwrap()).collect()
    }

    /// Found by the fuzz run of 2026-12-12: one line that was not UTF-8 stopped the server, and a line with
    /// no end grew in memory with no limit.
    #[test]
    fn a_wrong_line_is_one_error_and_the_server_reads_on() {
        let text = |t: &str| Line::Text(t.to_string());
        assert_eq!(
            lines(b"{\"a\": 1}\r\n\xff\xfe\n\nnext", 64),
            [text("{\"a\": 1}"), Line::NotText, text(""), text("next")]
        );
        assert_eq!(lines(b"0123456789\nabc\n", 8), [Line::TooLong, text("abc")]);
        assert_eq!(lines(b"01234567\n", 8), [text("01234567")]);
        assert_eq!(lines(b"", 8), []);
    }
}
