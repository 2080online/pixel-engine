//! The limit on the folders that a script can read and write (`--allow`).

mod common;

use std::path::Path;
use std::process::Command;

use common::scratch;
use pixel_engine::access::Access;
use pixel_engine::script::{RunOptions, run};

const BINARY: &str = env!("CARGO_BIN_EXE_pixel-engine");

fn limited(folders: &[&Path]) -> RunOptions {
    let folders: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
    RunOptions {
        access: Access::new(&folders).unwrap(),
        ..RunOptions::default()
    }
}

/// Runs one call in a `try`, and prints `ok` or the message of the error.
fn attempt(call: &str, options: &RunOptions) -> String {
    let script = format!(
        "command.NewFile({{width: 2, height: 2}});\nconst sprite = app.activeSprite;\n\
         try {{ {call}; console.log('ok'); }} catch (e) {{ console.log(e.message); }}"
    );
    let result = run(&script, options);
    assert_eq!(result.error, None, "{call}");
    result.output.trim_end().to_string()
}

#[test]
fn each_file_call_is_refused_outside_the_folders_and_works_inside() {
    let inside = scratch("access-in");
    let other = scratch("access-other");
    let outside = scratch("access-out");
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::fs::write(inside.join("note.txt"), "note").unwrap();
    let options = limited(&[&inside, &other]);
    let (i, o, x) = (inside.display(), other.display(), outside.display());

    let refused = [
        format!("app.open('{x}/secret.txt')"),
        format!("sprite.saveAs('{x}/a.png')"),
        format!("sprite.saveAs('{x}/a.ase', true)"),
        format!("await fs.readFile('{x}/secret.txt')"),
        format!("await fs.writeFile('{x}/b.txt', 'b')"),
        format!("await fs.stat('{x}/secret.txt')"),
        format!("await fs.listDir('{x}')"),
        format!("await fs.copyFile('{i}/note.txt', '{x}/c.txt')"),
        format!("await fs.copyFile('{x}/secret.txt', '{i}/stolen.txt')"),
        format!("await fs.deleteFile('{x}/secret.txt')"),
        // `..` leaves the folder.
        format!(
            "await fs.readFile('{i}/../{}/secret.txt')",
            outside.file_name().unwrap().to_str().unwrap()
        ),
        // A folder with the same start of its name is another folder.
        format!("await fs.writeFile('{i}-more/d.txt', 'd')"),
        format!(
            "await fs.readFile('{}')",
            if cfg!(windows) { "C:/Windows/win.ini" } else { "/etc/hosts" }
        ),
    ];
    for call in &refused {
        let text = attempt(call, &options);
        assert!(
            text.contains("is outside the folders of this server. A script can read and write files in \"")
                && text.contains(&format!("\"{i}\", \"{o}\" only.")),
            "{call}\n{text}"
        );
    }
    assert_eq!(std::fs::read_to_string(outside.join("secret.txt")).unwrap(), "secret");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1, "a refused call wrote a file");
    assert!(!inside.join("stolen.txt").exists());

    let allowed = [
        format!("sprite.saveAs('{i}/a.png')"),
        format!("app.open('{i}/a.png')"),
        // A path whose folders do not exist yet.
        format!("await fs.writeFile('{i}/new/deep/a.txt', 'a')"),
        format!("await fs.writeFile('{o}/b.txt', 'b')"),
        format!("await fs.copyFile('{i}/note.txt', '{o}/note.txt')"),
        format!("await fs.listDir('{i}')"),
        format!("await fs.readFile('{i}/new/../note.txt')"),
        format!("await fs.deleteFile('{o}/b.txt')"),
    ];
    for call in &allowed {
        assert_eq!(attempt(call, &options), "ok", "{call}");
    }
    assert!(inside.join("new/deep/a.txt").is_file());

    // With no limit, the same call outside works.
    assert_eq!(
        attempt(&format!("await fs.readFile('{x}/secret.txt')"), &RunOptions::default()),
        "ok"
    );
    for folder in [inside, other, outside] {
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out_of_the_folders() {
    use std::os::unix::fs::symlink;
    let inside = scratch("access-link-in");
    let outside = scratch("access-link-out");
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::fs::write(inside.join("real.txt"), "real").unwrap();
    std::fs::create_dir(outside.join("deep")).unwrap();
    symlink(&outside, inside.join("door")).unwrap();
    symlink(outside.join("deep"), inside.join("deep-door")).unwrap();
    symlink(outside.join("secret.txt"), inside.join("file-link")).unwrap();
    symlink(outside.join("not-there.png"), inside.join("to-nothing.png")).unwrap();
    symlink(inside.join("real.txt"), inside.join("near")).unwrap();
    let options = limited(&[&inside]);
    let i = inside.display();

    for call in [
        format!("await fs.readFile('{i}/door/secret.txt')"),
        format!("await fs.writeFile('{i}/door/new.txt', 'n')"),
        format!("await fs.writeFile('{i}/door/sub/new.txt', 'n')"),
        format!("await fs.readFile('{i}/file-link')"),
        format!("await fs.writeFile('{i}/file-link', 'changed')"),
        // A link to a file that does not exist: a write would make the file outside.
        format!("sprite.saveAs('{i}/to-nothing.png')"),
        // `..` after a link is the folder above the place that the link leads to.
        format!("await fs.readFile('{i}/deep-door/../secret.txt')"),
        format!("await fs.writeFile('{i}/deep-door/../new.txt', 'n')"),
        format!("await fs.readFile('{i}/deep-door/none/../../secret.txt')"),
    ] {
        let text = attempt(&call, &options);
        assert!(text.contains("is outside the folders of this server"), "{call}\n{text}");
    }
    assert_eq!(std::fs::read_to_string(outside.join("secret.txt")).unwrap(), "secret");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 2, "a refused call wrote a file");
    assert_eq!(
        std::fs::read_dir(outside.join("deep")).unwrap().count(),
        0,
        "a refused call wrote a file"
    );
    // A link that stays inside works.
    assert_eq!(attempt(&format!("await fs.readFile('{i}/near')"), &options), "ok");

    // The folder itself can be given through a link.
    let through = scratch("access-link-name");
    symlink(&inside, through.join("alias")).unwrap();
    let options = limited(&[&through.join("alias")]);
    assert_eq!(attempt(&format!("await fs.readFile('{i}/real.txt')"), &options), "ok");
    assert_eq!(
        attempt(&format!("await fs.readFile('{}/alias/real.txt')", through.display()), &options),
        "ok"
    );
    for folder in [inside, outside, through] {
        std::fs::remove_dir_all(folder).unwrap();
    }
}

/// One file has many names on Windows. Each name is checked at the place that Windows opens.
#[cfg(windows)]
#[test]
fn a_windows_path_is_checked_at_the_place_that_windows_opens() {
    let inside = scratch("access-windows-in");
    let outside = scratch("access-windows-out");
    std::fs::write(inside.join("note.txt"), "note").unwrap();
    std::fs::write(outside.join("note.txt"), "secret").unwrap();
    // A junction is a link to a folder that each user can make.
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(inside.join("door").display().to_string().replace('/', "\\"))
        .arg(outside.display().to_string().replace('/', "\\"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(inside.join("door/note.txt")).unwrap(),
        "secret",
        "{output:?}"
    );
    let options = RunOptions {
        base_dir: Some(inside.clone()),
        ..limited(&[&inside])
    };
    let (i, x) = (inside.display().to_string(), outside.display().to_string());
    let name = outside.file_name().unwrap().to_str().unwrap();
    // The path with `\`, as a script writes it.
    let back = |path: &str| path.replace('/', r"\\");

    for path in [
        "note.txt".to_string(),
        format!("{i}/note.txt"),
        back(&format!("{i}/note.txt")),
        i.to_uppercase() + "/NOTE.TXT",
        format!(r"\\\\?\\{}", back(&format!("{i}/note.txt"))),
        format!("{i}/new/../note.txt"),
        // Windows removes `..` before it follows a link.
        format!("{i}/door/../note.txt"),
        // Windows removes dots and spaces at the end of a name.
        format!("{i}/note.txt. "),
    ] {
        let script = format!("console.log(await fs.readFile('{path}'));");
        let result = run(&script, &options);
        assert_eq!((result.output.as_str(), result.error), ("note\n", None), "{path}");
    }
    for (path, cause) in [
        (format!("{x}/note.txt"), "is outside the folders of this server"),
        (back(&format!("{x}/note.txt")), "is outside the folders of this server"),
        (format!("../{name}/note.txt"), "is outside the folders of this server"),
        (back(&format!("{i}/../{name}/note.txt")), "is outside the folders of this server"),
        (format!("{i}/door/note.txt"), "is outside the folders of this server"),
        (format!("{i}/door/new/note.txt"), "is outside the folders of this server"),
        (
            format!(r"\\\\?\\{}", back(&format!("{x}/note.txt"))),
            "is outside the folders of this server",
        ),
        ("/Windows/win.ini".to_string(), "is outside the folders of this server"),
        (
            "//localhost/C$/Windows/win.ini".to_string(),
            "is outside the folders of this server",
        ),
        (
            r"\\\\?\\UNC\\localhost\\C$\\Windows\\win.ini".to_string(),
            "is outside the folders of this server",
        ),
        (format!(r"C:..\\{name}\\note.txt"), "has no / after the drive"),
        ("//./C:/Windows/win.ini".to_string(), "is the name of a device"),
        (format!("{i}/note.txt:more"), "has a : in a name"),
    ] {
        for call in [format!("await fs.readFile('{path}')"), format!("await fs.writeFile('{path}', 'n')")] {
            let text = attempt(&call, &options);
            assert!(text.contains(cause), "{call}\n{text}");
        }
    }
    assert_eq!(std::fs::read_to_string(outside.join("note.txt")).unwrap(), "secret");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1, "a refused call wrote a file");

    // A path that the engine gives works in the next call, and it has no `\`.
    let script = format!(
        "const a = await fs.stat('{}'); console.log(a.path); await fs.stat(a.path);",
        back(&format!("{i}/note.txt"))
    );
    let result = run(&script, &options);
    assert_eq!((result.output, result.error), (format!("{i}/note.txt\n"), None));
    for folder in [inside, outside] {
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[test]
fn a_wrong_folder_is_refused_at_the_start() {
    let folder = scratch("access-start");
    std::fs::write(folder.join("file.txt"), "x").unwrap();
    let f = folder.display();
    for (given, cause) in [
        (
            "relative/folder".to_string(),
            "the folder \"relative/folder\" is not an absolute path",
        ),
        (format!("{f}/none"), "does not exist"),
        (format!("{f}/file.txt"), "is not a folder"),
    ] {
        assert!(Access::new(std::slice::from_ref(&given)).unwrap_err().contains(cause), "{given}");
        for command in ["mcp", "run"] {
            let mut args = vec![command];
            if command == "run" {
                args.push("-");
            }
            args.extend(["--allow", given.as_str()]);
            let output = Command::new(BINARY)
                .args(&args)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert_eq!(output.status.code(), Some(2), "{command} {given}");
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(
                text.contains("the option --allow: ") && text.contains(cause),
                "{command} {given}\n{text}"
            );
        }
    }
    assert!(!Access::default().is_limited());
    assert!(Access::new(&[f.to_string()]).unwrap().is_limited());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_command_line_takes_each_allowed_folder() {
    let first = scratch("access-cli-a");
    let second = scratch("access-cli-b");
    let outside = scratch("access-cli-out");
    let script = first.join("script.js");
    let (a, b, x) = (first.display(), second.display(), outside.display());
    std::fs::write(
        &script,
        format!(
            "command.NewFile({{width: 2, height: 2}});\napp.activeSprite.saveAs('{a}/one.png');\n\
             app.activeSprite.saveAs('{b}/two.png');\napp.activeSprite.saveAs('{x}/three.png');"
        ),
    )
    .unwrap();
    let output = Command::new(BINARY)
        .args(["run", script.to_str().unwrap(), "--allow", first.to_str().unwrap(), "--allow"])
        .arg(&second)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stderr);
    assert!(
        text.contains("Error at line 4") && text.contains("three.png\" is outside the folders of this server"),
        "{text}"
    );
    assert!(first.join("one.png").is_file() && second.join("two.png").is_file() && !outside.join("three.png").exists());
    for folder in [first, second, outside] {
        std::fs::remove_dir_all(folder).unwrap();
    }
}
