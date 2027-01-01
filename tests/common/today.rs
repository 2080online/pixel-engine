//! One script in today's LibreSprite MCP wrapper and in the engine: the two runs must print the same text and
//! leave the same files.
//!
//! The reference is the wrapper of today's server (`headless.py`), not the bare binary: the wrapper replaces
//! `console.log`, `save` and `saveAs`, and that is what an agent's script meets today.
//!
//! The tests need `PIXEL_ENGINE_LIBRESPRITE` (the binary), `PIXEL_ENGINE_LIBRESPRITE_MCP` (the folder of the
//! server's source) and `python3`. Without them they print "skipped" and pass. With
//! `PIXEL_ENGINE_REQUIRE_LIBRESPRITE=1` a missing part is a failure.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use pixel_engine::ase::read_ase;
use pixel_engine::png_io::read_png_alpha;
use pixel_engine::script::{RunOptions, run};
use pixel_engine::{Image, Sprite};

use super::{libresprite, same_picture, scratch};

/// The parts that the tests need, or `None` after a "skipped" line.
pub fn reference() -> Option<(PathBuf, PathBuf)> {
    let binary = libresprite()?;
    let server = std::env::var_os("PIXEL_ENGINE_LIBRESPRITE_MCP")
        .map(PathBuf::from)
        .filter(|p| p.is_dir());
    if server.is_none() {
        if std::env::var_os("PIXEL_ENGINE_REQUIRE_LIBRESPRITE").is_some() {
            panic!("PIXEL_ENGINE_LIBRESPRITE_MCP does not name the folder of the LibreSprite MCP server");
        }
        eprintln!("skipped: set PIXEL_ENGINE_LIBRESPRITE_MCP to the folder of the LibreSprite MCP server");
    }
    Some((binary, server?))
}

#[derive(Debug)]
enum Content {
    /// The pixels, and whether the file has transparency.
    Png(Image, bool),
    Ase(Box<Sprite>),
    Other(Vec<u8>),
}

impl PartialEq for Content {
    fn eq(&self, other: &Content) -> bool {
        match (self, other) {
            // The colour of a fully transparent pixel does not show.
            (Content::Png(a, x), Content::Png(b, y)) => x == y && same_picture(a, b).is_ok(),
            (Content::Ase(a), Content::Ase(b)) => a == b,
            (Content::Other(a), Content::Other(b)) => a == b,
            _ => false,
        }
    }
}

fn collect(folder: &Path, at: &Path, out: &mut BTreeMap<String, Content>) {
    let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|entry| entry.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = path.strip_prefix(folder).unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            out.insert(name + "/", Content::Other(Vec::new()));
            collect(folder, &path, out);
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let content = match path.extension().and_then(|e| e.to_str()) {
            Some("png") => {
                let (image, alpha) = read_png_alpha(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
                Content::Png(image, alpha)
            }
            Some("ase") => {
                let mut sprite = read_ase(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
                sprite.warnings.clear();
                // LibreSprite gives a new RGB sprite its default palette of 32 colours. No pixel uses it.
                sprite.palette.clear();
                Content::Ase(Box::new(sprite))
            }
            _ => Content::Other(bytes),
        };
        out.insert(name, content);
    }
}

fn files(folder: &Path) -> BTreeMap<String, Content> {
    let mut out = BTreeMap::new();
    collect(folder, folder, &mut out);
    out
}

/// Runs one script in both programs, each time in the same new folder, and compares the text and the files.
pub fn compare(name: &str, setup: &dyn Fn(&Path), helpers: &str, body: &str) {
    let Some((binary, server)) = reference() else { return };
    let folder = scratch(name);
    let work = folder.join("w");
    let script = format!(
        "///permission fs.read\n///permission fs.write\nvar W = {:?};\n{helpers}\n{body}\n",
        format!("{}/", work.display()),
        helpers = helpers,
        body = body
    );
    let script_path = folder.join("script.js");
    std::fs::write(&script_path, &script).unwrap();
    let helper = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference/run_today.py");

    std::fs::create_dir_all(&work).unwrap();
    setup(&work);
    let output = Command::new("python3")
        .arg(&helper)
        .arg(&server)
        .arg(&binary)
        .arg(&script_path)
        .output()
        .expect("python3 did not start");
    let today = String::from_utf8_lossy(&output.stdout).into_owned();
    // The server adds the lines that the binary printed itself, after an empty line.
    let today = today.split("\n\nLibreSprite printed:\n").next().unwrap_or_default().to_string();
    assert!(
        output.status.success(),
        "{name}: the reference run failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let today_files = files(&work);

    std::fs::remove_dir_all(&work).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    setup(&work);
    let engine = run(&script, &RunOptions::default()).text();
    let engine_files = files(&work);
    let _ = std::fs::remove_dir_all(&folder);

    if std::env::var_os("PIXEL_ENGINE_SHOW").is_some() {
        eprintln!("--- {name}: today\n{today}\n--- {name}: engine\n{engine}");
    }
    let mut problems = Vec::new();
    let (a, b): (Vec<&str>, Vec<&str>) = (today.lines().collect(), engine.lines().collect());
    for index in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(index).copied().unwrap_or("<no line>"),
            b.get(index).copied().unwrap_or("<no line>"),
        );
        if x != y {
            problems.push(format!("line {}:\n    today:  {x}\n    engine: {y}", index + 1));
        }
    }
    let names: std::collections::BTreeSet<&String> = today_files.keys().chain(engine_files.keys()).collect();
    for file in names {
        match (today_files.get(file), engine_files.get(file)) {
            (Some(x), Some(y)) if x == y => {}
            (Some(x), Some(y)) => problems.push(format!("file {file} differs:\n    today:  {}\n    engine: {}", brief(x), brief(y))),
            (Some(_), None) => problems.push(format!("file {file}: only today's stack wrote it")),
            (None, Some(_)) => problems.push(format!("file {file}: only the engine wrote it")),
            (None, None) => {}
        }
    }
    assert!(
        problems.is_empty(),
        "{name}: {} differences\n{}",
        problems.len(),
        problems.join("\n")
    );
}

fn brief(content: &Content) -> String {
    let text = format!("{content:?}");
    text.chars().take(6000).collect()
}
