//! The command line of the engine. `pixel-engine help` lists the commands.

mod mcp;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use pixel_engine::access::Access;
use pixel_engine::paths;
use pixel_engine::script::{RunOptions, run};
use pixel_engine::show::{docs, saved_sprites, view_file};

const HELP: &str = "pixel-engine: a 2D pixel art engine that runs scripts.

Commands:
  run <script.js> (--allow <folder>... | --allow-all) [--view <folder>] [--time-limit <seconds>]
      Runs a script and prints its text, then one line for each sprite that it saved.
      `-` reads the script from the standard input. A relative path in the script starts at the current folder.
      --allow: the script can read and write files in this folder only. Give it again for each folder.
      --allow-all: the script can read and write each file that the user can. Give --allow or --allow-all.
      --view writes a larger picture of each saved sprite into the folder.
  view <file> [--frame <n>] [--scale <n>] [--out <file.png>]
      Prints the size, the layers and the frames of a PNG file or an .ase file.
      --out writes a larger picture: one frame, or the first frames side by side.
  check <rules.json> [--format text|json]
      Proves that files keep the rules of a JSON file: size, colours, alpha, unchanged, layers.
      Prints pass or fail for each rule. A relative path in the rules starts at the folder of the rules file.
      It reads files and changes nothing. Exit code 0: all rules pass. Exit code 1: a rule fails.
  docs [guide|reference|examples] [section]
      Prints the documentation of the script API.
  mcp (--allow <folder>... | --allow-all) [--time-limit <seconds>]
      Starts the MCP server on the standard input and output, with the tools run_script, view_sprite and get_docs.
      --allow: the tools can read and write files in this folder only. Give it again for each folder.
      --allow-all: the tools can read and write each file that the user can. Give --allow or --allow-all.
  help, version

Exit codes: 0 is success, 1 is an error in the script or the file, 2 is a wrong command line.
";

/// The command line after the command: the plain values, the values of the named options, and the flags.
struct Args {
    plain: Vec<String>,
    named: Vec<(String, String)>,
    flags: Vec<String>,
}

/// `known`: the options that take a value. `flags`: the options that take no value.
fn parse(args: &[String], known: &[&str], flags: &[&str]) -> Result<Args, String> {
    let mut parsed = Args {
        plain: Vec::new(),
        named: Vec::new(),
        flags: Vec::new(),
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg.len() > 2 && arg.starts_with("--") {
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (arg.as_str(), None),
            };
            if flags.contains(&name) {
                if inline.is_some() {
                    return Err(format!("the option {name} takes no value"));
                }
                parsed.flags.push(name.to_string());
                continue;
            }
            if !known.contains(&name) {
                let all: Vec<&str> = known.iter().chain(flags).copied().collect();
                return Err(format!("there is no option {name} here. The options are: {}", all.join(", ")));
            }
            let value = match inline.or_else(|| rest.next().cloned()) {
                Some(value) => value,
                None => return Err(format!("the option {name} needs a value")),
            };
            parsed.named.push((name.to_string(), value));
        } else {
            parsed.plain.push(arg.clone());
        }
    }
    Ok(parsed)
}

impl Args {
    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|flag| flag == name)
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.named
            .iter()
            .rev()
            .find(|(other, _)| other == name)
            .map(|(_, value)| value.as_str())
    }

    /// Each value of an option that can be given more than once.
    fn each(&self, name: &str) -> Vec<String> {
        self.named
            .iter()
            .filter(|(other, _)| other == name)
            .map(|(_, value)| value.clone())
            .collect()
    }

    fn number(&self, name: &str) -> Result<Option<i64>, String> {
        match self.text(name) {
            None => Ok(None),
            Some(value) => value
                .parse()
                .map(Some)
                .map_err(|_| format!("the option {name} needs a whole number, and it is \"{value}\"")),
        }
    }
}

fn time_limit(args: &Args) -> Result<Duration, String> {
    match args.text("--time-limit") {
        None => Ok(pixel_engine::script::DEFAULT_TIME_LIMIT),
        Some(value) => match value.parse::<f64>() {
            Ok(seconds) if seconds > 0.0 && seconds <= 86_400.0 => Ok(Duration::from_secs_f64(seconds)),
            _ => Err(format!(
                "the option --time-limit needs a number of seconds from 0 to 86400, and it is \"{value}\""
            )),
        },
    }
}

/// The folders of `--allow`, or no limit with `--allow-all`. One of the two is necessary, so that a limit is
/// never off by mistake.
fn access(command: &str, args: &Args) -> Result<Access, String> {
    let folders = args.each("--allow");
    match (folders.is_empty(), args.flag("--allow-all")) {
        (true, false) => Err(format!(
            "{command} needs --allow <folder> for each folder that it can read and write, or --allow-all for no limit"
        )),
        (false, true) => Err("give --allow or --allow-all, not both".into()),
        (true, true) => Ok(Access::default()),
        (false, false) => Access::new(&folders).map_err(|error| format!("the option --allow: {error}")),
    }
}

fn usage(text: String) -> ExitCode {
    eprintln!("pixel-engine: {text}. See `pixel-engine help`.");
    ExitCode::from(2)
}

fn failure(text: String) -> ExitCode {
    eprintln!("{text}");
    ExitCode::from(1)
}

fn command_run(args: &[String]) -> ExitCode {
    let args = match parse(args, &["--view", "--time-limit", "--allow"], &["--allow-all"]) {
        Ok(args) => args,
        Err(error) => return usage(error),
    };
    let [path] = args.plain.as_slice() else {
        return usage("run needs the path of one script file".into());
    };
    let limit = match time_limit(&args) {
        Ok(limit) => limit,
        Err(error) => return usage(error),
    };
    let access = match access("run", &args) {
        Ok(access) => access,
        Err(error) => return usage(error),
    };
    let source = if path == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(path)
    };
    let source = match source {
        Ok(source) => source,
        Err(error) => return usage(format!("cannot read the script \"{path}\": {error}")),
    };
    let options = RunOptions {
        base_dir: Some(std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
        time_limit: limit,
        access,
    };
    let result = run(&source, &options);
    let folder = args.text("--view").map(Path::new);
    let mut text = result.output.clone();
    let mut problem = None;
    for (index, shown) in saved_sprites(&result.saved, folder.is_some()).into_iter().enumerate() {
        text.push_str(&shown.caption);
        if let (Some(folder), Some(png)) = (folder, shown.png) {
            let target = folder.join(format!("view-{}.png", index + 1));
            match std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&target, png)) {
                Ok(()) => text.push_str(&format!(" Picture: {}", paths::shown(&target))),
                Err(error) => problem = Some(format!("cannot write {}: {error}", paths::shown(&target))),
            }
        }
        if let (Some(folder), Some((caption, png))) = (folder, shown.change) {
            let target = folder.join(format!("view-{}-change.png", index + 1));
            match std::fs::write(&target, png) {
                Ok(()) => text.push_str(&format!("\n{caption} Picture: {}", paths::shown(&target))),
                Err(error) => problem = Some(format!("cannot write {}: {error}", paths::shown(&target))),
            }
        }
        text.push('\n');
    }
    for note in &result.notes {
        text.push_str(&format!("Note: {note}\n"));
    }
    print!("{text}");
    if let Some(error) = &result.error {
        return failure(error.clone());
    }
    match problem {
        Some(problem) => failure(format!("pixel-engine: {problem}")),
        None => ExitCode::SUCCESS,
    }
}

fn command_view(args: &[String]) -> ExitCode {
    let args = match parse(args, &["--frame", "--scale", "--out"], &[]) {
        Ok(args) => args,
        Err(error) => return usage(error),
    };
    let [path] = args.plain.as_slice() else {
        return usage("view needs the path of one sprite file".into());
    };
    let (frame, scale) = match (args.number("--frame"), args.number("--scale")) {
        (Ok(frame), Ok(scale)) => (frame, scale),
        (Err(error), _) | (_, Err(error)) => return usage(error),
    };
    let view = match view_file(Path::new(path), frame, scale) {
        Ok(view) => view,
        Err(error) => return failure(error),
    };
    println!("{}", view.summary);
    let Some(out) = args.text("--out") else { return ExitCode::SUCCESS };
    // One file for one frame. More frames give numbered files, as a save of a sprite with frames does.
    let out = Path::new(out);
    let names = if view.images.len() == 1 {
        vec![out.to_path_buf()]
    } else {
        pixel_engine::script::session::sequence_names(out, view.images.len())
    };
    for (name, png) in names.iter().zip(&view.images) {
        if let Err(error) = std::fs::write(name, png) {
            return failure(format!("pixel-engine: cannot write {}: {error}", paths::shown(name)));
        }
        println!("Picture: {}", paths::shown(name));
    }
    ExitCode::SUCCESS
}

fn command_check(args: &[String]) -> ExitCode {
    let args = match parse(args, &["--format"], &[]) {
        Ok(args) => args,
        Err(error) => return usage(error),
    };
    let [path] = args.plain.as_slice() else {
        return usage("check needs the path of one rules file".into());
    };
    let as_json = match args.text("--format") {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => return usage(format!("the option --format is text or json, not \"{other}\"")),
    };
    let rules = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => return usage(format!("cannot read the rules file \"{path}\": {error}")),
    };
    let rules: serde_json::Value = match serde_json::from_str(&rules) {
        Ok(rules) => rules,
        Err(error) => return usage(format!("the rules file \"{path}\" is not valid JSON: {error}")),
    };
    let folder = Path::new(path).parent().map(Path::to_path_buf).unwrap_or_default();
    let load = |file: &str| pixel_engine::script::session::read_sprite_file("check", &folder.join(file));
    let source = pixel_engine::check::Source { active: None, load: &load };
    let report = match pixel_engine::check::run(&rules, &source) {
        Ok(report) => report,
        Err(error) => return usage(format!("the rules file \"{path}\": {error}")),
    };
    if as_json {
        println!("{}", report.json());
    } else {
        print!("{}", report.text());
    }
    if report.passed() { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

fn command_docs(args: &[String]) -> ExitCode {
    let topic = args.first().map_or("guide", String::as_str);
    let section = args.get(1).map_or("", String::as_str);
    if args.len() > 2 {
        return usage("docs takes a topic and a section".into());
    }
    match docs(topic, section) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => usage(error.trim_end_matches('.').to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("run") => command_run(rest),
        Some("view") => command_view(rest),
        Some("check") => command_check(rest),
        Some("docs") => command_docs(rest),
        Some("mcp") => {
            let (limit, access) = match parse(rest, &["--time-limit", "--allow"], &["--allow-all"]).and_then(|args| {
                if args.plain.is_empty() {
                    Ok((time_limit(&args)?, access("mcp", &args)?))
                } else {
                    Err("mcp takes no value".into())
                }
            }) {
                Ok(options) => options,
                Err(error) => return usage(error),
            };
            match mcp::serve(limit, access) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => failure(format!("pixel-engine mcp: {error}")),
            }
        }
        Some("help" | "--help" | "-h") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some("version" | "--version" | "-V") => {
            println!("pixel-engine {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some(other) => usage(format!("there is no command \"{other}\"")),
        None => {
            eprint!("{HELP}");
            ExitCode::from(2)
        }
    }
}
