//! `pixel-engine check` and `app.check`: rules as data, and pass or fail for each rule.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::scratch;
use pixel_engine::access::Access;
use pixel_engine::check::{Report, Source, run as run_rules};
use pixel_engine::script::session::read_sprite_file;
use pixel_engine::script::{RunOptions, run};
use serde_json::{Value, json};

const BINARY: &str = env!("CARGO_BIN_EXE_pixel-engine");

/// The files of the tests: a sheet of two 16x16 cells, the same sheet with a change in cell 1, a picture
/// with one partly transparent pixel, and a file with two layers.
fn fixtures(name: &str) -> PathBuf {
    let folder = scratch(name);
    let script = r"
const col = app.pixelColor;
const red = col.rgba(200, 40, 40, 255), blue = col.rgba(40, 60, 200, 255), ink = col.rgba(20, 24, 36, 255);
const sheet = command.NewFile({width: 32, height: 16});
for (let y = 2; y < 14; y++) for (let x = 2; x < 14; x++) app.activeImage.putPixel(x, y, x === 2 || y === 2 ? ink : red);
sheet.saveAs('before.png');
for (let y = 4; y < 10; y++) for (let x = 20; x < 28; x++) app.activeImage.putPixel(x, y, blue);
sheet.saveAs('after.png');
app.activeImage.putPixel(1, 1, blue);
sheet.saveAs('after-and-more.png');
const soft = command.NewFile({width: 8, height: 8});
app.activeImage.putPixel(3, 3, col.rgba(200, 40, 40, 128));
app.activeImage.putPixel(4, 4, red);
soft.saveAs('soft.png');
const two = command.NewFile({width: 8, height: 8});
two.layer(0).name = 'fill';
app.activeImage.putPixel(2, 2, red);
command.NewLayer({name: 'line'});
two.layer(app.activeLayerNumber).createCel(app.activeFrameNumber);
app.activeImage.putPixel(1, 1, ink);
two.saveAs('two.ase');
";
    let result = run(
        script,
        &RunOptions {
            base_dir: Some(folder.clone()),
            ..RunOptions::default()
        },
    );
    assert_eq!(result.error, None);
    folder
}

fn report(folder: &Path, rules: Value) -> Result<Report, String> {
    let load = |file: &str| read_sprite_file("check", &folder.join(file));
    run_rules(&rules, &Source { active: None, load: &load })
}

/// The problem of the one rule, or an empty text when it passes.
fn problem(folder: &Path, file: &str, rule: Value) -> String {
    let report = report(folder, json!({"file": file, "rules": [rule]})).expect("the rules are valid");
    assert_eq!(report.total(), 1);
    report.files[0].outcomes[0].problem.clone().unwrap_or_default()
}

#[test]
fn each_rule_passes_on_a_file_that_keeps_it_and_fails_on_one_that_does_not() {
    let f = fixtures("check-rules");
    let cases: Vec<(&str, Value, &str)> = vec![
        ("before.png", json!({"rule": "size", "width": 32, "height": 16}), ""),
        ("before.png", json!({"rule": "size", "cell": [16, 16]}), ""),
        ("before.png", json!({"rule": "size", "width": 16}), "the size is 32x16, not 16xany"),
        (
            "soft.png",
            json!({"rule": "size", "cell": [16, 16]}),
            "the size 8x8 is not a whole number of 16x16 cells",
        ),
        ("before.png", json!({"rule": "colours", "min": 2, "max": 2}), ""),
        (
            "after.png",
            json!({"rule": "colours", "max": 2}),
            "3 colours, and the rule permits 2 or fewer",
        ),
        (
            "after.png",
            json!({"rule": "colours", "max": 2, "area": {"cell": [0, 0], "size": [16, 16]}}),
            "",
        ),
        (
            "after.png",
            json!({"rule": "colours", "min": 4}),
            "3 colours, and the rule permits 4 or more",
        ),
        ("before.png", json!({"rule": "colours", "only": ["#c82828", "#141824"]}), ""),
        ("before.png", json!({"rule": "colours", "only": ["#c82828ff", "#141824"]}), ""),
        (
            "after.png",
            json!({"rule": "colours", "only": ["#c82828", "#141824"]}),
            "#283cc8 is not a permitted colour, at (20,4), (21,4), (22,4) and 45 more",
        ),
        (
            "after.png",
            json!({"rule": "colours", "from": "before.png", "area": {"x": 0, "y": 0, "width": 16, "height": 16}}),
            "",
        ),
        (
            "after.png",
            json!({"rule": "colours", "from": "before.png"}),
            "#283cc8 is not a permitted colour, at (20,4), (21,4), (22,4) and 45 more",
        ),
        // `only` and `from` together: a colour of either is permitted.
        (
            "after.png",
            json!({"rule": "colours", "from": "before.png", "only": ["#283cc8"]}),
            "",
        ),
        ("before.png", json!({"rule": "alpha"}), ""),
        ("soft.png", json!({"rule": "alpha"}), "1 partly transparent pixels, at (3,3)"),
        (
            "soft.png",
            json!({"rule": "alpha", "area": {"x": 4, "y": 4, "width": 4, "height": 4}}),
            "",
        ),
        (
            "soft.png",
            json!({"rule": "colours", "only": ["#c82828"]}),
            "#c8282880 is not a permitted colour, at (3,3)",
        ),
        ("before.png", json!({"rule": "unchanged", "base": "before.png"}), ""),
        (
            "after.png",
            json!({"rule": "unchanged", "base": "before.png", "except": [{"cell": [1, 0], "size": [16, 16]}]}),
            "",
        ),
        (
            "after.png",
            json!({"rule": "unchanged", "base": "before.png"}),
            "48 pixels differ from \"before.png\" outside the permitted areas, at (20,4), (21,4), (22,4) and 45 more",
        ),
        (
            "after-and-more.png",
            json!({"rule": "unchanged", "base": "before.png", "except": [{"x": 16, "y": 0, "width": 16, "height": 16}]}),
            "1 pixels differ from \"before.png\" outside the permitted areas, at (1,1)",
        ),
        (
            "soft.png",
            json!({"rule": "unchanged", "base": "before.png"}),
            "the size is 8x8, and \"before.png\" is 32x16",
        ),
        ("two.ase", json!({"rule": "layers", "names": ["fill", "line"]}), ""),
        (
            "two.ase",
            json!({"rule": "layers", "names": ["line", "fill"]}),
            "the layers are [\"fill\", \"line\"] from bottom to top, not [\"line\", \"fill\"]",
        ),
        // A flat picture of the two layers.
        ("two.ase", json!({"rule": "colours", "min": 2, "max": 2}), ""),
    ];
    for (file, rule, want) in cases {
        assert_eq!(problem(&f, file, rule.clone()), want, "{file}: {rule}");
    }
}

#[test]
fn a_file_or_a_base_that_is_not_there_fails_and_is_not_an_error_of_the_rules() {
    let f = fixtures("check-missing");
    let gone = report(
        &f,
        json!({"file": "none.png", "rules": [{"rule": "alpha"}, {"rule": "size", "width": 1}]}),
    )
    .unwrap();
    assert_eq!(gone.total(), 1);
    assert_eq!(gone.files[0].outcomes[0].rule, "file");
    assert!(
        gone.files[0].outcomes[0].problem.as_deref().unwrap().contains("cannot read"),
        "{gone:?}"
    );
    assert!(problem(&f, "before.png", json!({"rule": "unchanged", "base": "none.png"})).contains("cannot read"));
    assert!(problem(&f, "before.png", json!({"rule": "colours", "from": "none.png"})).contains("cannot read"));
    assert_eq!(
        problem(&f, "before.png", json!({"rule": "alpha", "name": "hard edges"})),
        "",
        "a rule can have a name"
    );
    let frames = report(&f, json!({"file": "before.png", "frame": 3, "rules": [{"rule": "alpha"}]})).unwrap();
    assert_eq!(
        frames.files[0].outcomes[0].problem.as_deref(),
        Some("frame 3 does not exist: the file has frames 0 to 0")
    );
}

#[test]
fn wrong_rules_are_an_error_and_no_file_is_judged() {
    let f = fixtures("check-wrong");
    let wrong: Vec<(Value, &str)> = vec![
        (
            json!("alpha"),
            "the rules must be an object with \"rules\", or a list of such objects",
        ),
        (json!({"file": "before.png"}), "\"rules\" must be a list with one rule or more"),
        (
            json!({"file": "before.png", "rules": []}),
            "\"rules\" must be a list with one rule or more",
        ),
        (
            json!({"rules": [{"rule": "alpha"}]}),
            "the rules name no \"file\", and there is no active sprite",
        ),
        (
            json!({"file": "before.png", "rule": []}),
            "a set of rules has no \"rule\". It has: file, frame, rules.",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "alpha"}, {"rule": "palette"}]}),
            "rule 2: there is no rule \"palette\". The rules are size, colours, alpha, unchanged and layers.",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "colours", "maximum": 3}]}),
            "rule 1: the rule colours has no \"maximum\". It has: rule, name, area, min, max, only, from.",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "colours"}]}),
            "rule 1: the rule colours needs \"min\", \"max\", \"only\" or \"from\"",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "colours", "only": ["red"]}]}),
            "rule 1: a colour must be a text such as \"#1a2b3c\" or \"#1a2b3c80\", and it is \"red\"",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "size"}]}),
            "rule 1: the rule size needs \"width\", \"height\" or \"cell\"",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "size", "width": 0}]}),
            "rule 1: \"width\" must be a whole number from 1 to 65535, and it is 0",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "alpha", "area": {"x": 0, "y": 0}}]}),
            "rule 1: an area needs x, y, width and height, or cell and size",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "unchanged"}]}),
            "rule 1: the rule unchanged needs \"base\": the path of the file from before the change",
        ),
        (
            json!({"file": "before.png", "rules": [{"rule": "layers"}]}),
            "rule 1: the rule layers needs \"names\": the layer names from bottom to top",
        ),
        // The wrong rule comes after a set that is right: still nothing is judged.
        (
            json!([{"file": "before.png", "rules": [{"rule": "alpha"}]}, {"file": "after.png", "rules": [{"rule": "x"}]}]),
            "rule 1: there is no rule \"x\". The rules are size, colours, alpha, unchanged and layers.",
        ),
    ];
    for (rules, want) in wrong {
        assert_eq!(report(&f, rules.clone()).unwrap_err(), want, "{rules}");
    }
}

fn command(folder: &Path, rules: &Value, more: &[&str]) -> (i32, String, String) {
    let path = folder.join("rules.json");
    std::fs::write(&path, rules.to_string()).unwrap();
    // The current folder is another folder: a path in the rules starts at the folder of the rules file.
    let out = Command::new(BINARY)
        .arg("check")
        .arg(&path)
        .args(more)
        .current_dir(std::env::temp_dir())
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_command_gives_an_exit_code_and_one_line_for_each_rule() {
    let f = fixtures("check-command");
    let before: Vec<Vec<u8>> = ["before.png", "after.png"]
        .iter()
        .map(|n| std::fs::read(f.join(n)).unwrap())
        .collect();
    let good = json!([
        {"file": "after.png", "rules": [
            {"rule": "size", "cell": [16, 16]},
            {"rule": "unchanged", "base": "before.png", "except": [{"cell": [1, 0], "size": [16, 16]}], "name": "only cell 1 changes"}]},
        {"file": "two.ase", "rules": [{"rule": "layers", "names": ["fill", "line"]}]}
    ]);
    let (code, out, err) = command(&f, &good, &[]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        "after.png\n  pass  size\n  pass  only cell 1 changes\ntwo.ase\n  pass  layers\nAll 3 rules pass.\n"
    );

    let bad = json!({"file": "after.png", "rules": [{"rule": "alpha"}, {"rule": "colours", "max": 2}]});
    let (code, out, _) = command(&f, &bad, &[]);
    assert_eq!(code, 1);
    assert_eq!(
        out,
        "after.png\n  pass  alpha\n  FAIL  colours: 3 colours, and the rule permits 2 or fewer\n1 of 2 rules fail.\n"
    );

    let (code, out, _) = command(&f, &bad, &["--format", "json"]);
    assert_eq!(code, 1);
    let parsed: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(parsed["pass"], false);
    assert_eq!((parsed["failed"].as_i64(), parsed["rules"].as_i64()), (Some(1), Some(2)));
    assert_eq!(
        parsed["files"][0]["results"][1]["problem"],
        "3 colours, and the rule permits 2 or fewer"
    );
    assert_eq!(parsed["files"][0]["results"][0]["pass"], true);

    // Wrong rules, a wrong option and a missing rules file are a wrong command line: code 2, nothing judged.
    let (code, out, err) = command(&f, &json!({"file": "after.png", "rules": [{"rule": "nope"}]}), &[]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.contains("there is no rule \"nope\""), "{err}");
    assert_eq!(command(&f, &good, &["--format", "xml"]).0, 2);
    std::fs::write(f.join("rules.json"), "{ not json").unwrap();
    let out = Command::new(BINARY).arg("check").arg(f.join("rules.json")).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        Command::new(BINARY)
            .arg("check")
            .arg(f.join("none.json"))
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(Command::new(BINARY).arg("check").output().unwrap().status.code(), Some(2));

    // A missing file fails with code 1.
    assert_eq!(command(&f, &json!({"file": "none.png", "rules": [{"rule": "alpha"}]}), &[]).0, 1);

    // A check changes no file.
    let after: Vec<Vec<u8>> = ["before.png", "after.png"]
        .iter()
        .map(|n| std::fs::read(f.join(n)).unwrap())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn a_script_checks_its_active_sprite_before_it_saves_and_files_inside_its_folders() {
    let f = fixtures("check-script");
    let outside = fixtures("check-script-outside");
    let options = RunOptions {
        base_dir: Some(f.clone()),
        access: Access::new(&[f.display().to_string()]).unwrap(),
        ..RunOptions::default()
    };
    let script = format!(
        r#"
const sprite = app.open('before.png');
app.activeImage.putPixel(20, 5, app.pixelColor.rgba(40, 60, 200, 128));
// The sprite is not saved: the check is about the sprite in memory.
const now = app.check({{rules: [
  {{rule: 'alpha'}},
  {{rule: 'unchanged', base: 'before.png', except: [{{cell: [1, 0], size: [16, 16]}}]}},
  {{rule: 'size', width: 32, height: 16}}]}});
console.log(now.pass, now.failed, now.rules, now.files[0].file);
console.log(now.files[0].results.map(function (r) {{ return r.name + '=' + r.pass + (r.problem ? ' ' + r.problem : ''); }}).join('; '));
const file = app.check({{file: 'after.png', rules: [{{rule: 'colours', max: 3}}]}});
console.log(file.pass, file.files[0].file);
for (const rules of [{{file: '{outside}/before.png', rules: [{{rule: 'alpha'}}]}},
                     {{rules: [{{rule: 'unchanged', base: '{outside}/before.png'}}]}}]) {{
  const refused = app.check(rules);
  console.log(refused.pass, refused.files[0].results[0].problem);
}}
for (const wrong of ['alpha', {{rules: [{{rule: 'alfa'}}]}}]) {{
  try {{ app.check(wrong); }} catch (e) {{ console.log(e.message); }}
}}
"#,
        outside = outside.display()
    );
    let result = run(&script, &options);
    assert_eq!(result.error, None);
    let lines: Vec<&str> = result.output.lines().collect();
    assert_eq!(lines[0], "false 1 3 the active sprite");
    assert_eq!(
        lines[1],
        "alpha=false 1 partly transparent pixels, at (20,5); unchanged=true; size=true"
    );
    assert_eq!(lines[2], "true after.png");
    for line in &lines[3..5] {
        assert!(
            line.starts_with("false app.check: ") && line.contains("is outside the folders of this server"),
            "{line}"
        );
    }
    assert_eq!(
        lines[5],
        "app.check(rules): rules must be an object with \"rules\", or a list of such objects, and it is \"alpha\"."
    );
    assert_eq!(
        lines[6],
        "app.check: rule 1: there is no rule \"alfa\". The rules are size, colours, alpha, unchanged and layers."
    );
    assert_eq!(result.saved.len(), 0, "a check saves nothing");
}
