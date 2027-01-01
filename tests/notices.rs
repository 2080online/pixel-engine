//! `THIRD-PARTY-NOTICES.md` holds the licence text of each package that the binary contains. A binary
//! release must ship it beside `LICENSE` and `NOTICE.md`: the MIT, Zlib and BSD licences of the packages
//! require their notices in each copy.
//!
//! This test makes the file from `cargo metadata` and the sources of the packages, and fails when the file
//! in the repository differs. After a change of `Cargo.lock`, write the file again:
//!
//! ```text
//! PIXEL_ENGINE_WRITE_NOTICES=1 cargo test --release --locked --test notices
//! ```
//!
//! The packages are those that a normal build links on any platform: the normal dependencies of
//! `pixel-engine`, and theirs. Build scripts, procedural macros and their dependencies run only during the
//! build, so they are not in the binary and not in the file. The test reads `cargo metadata --offline`, so
//! the packages must be on disk (`cargo fetch --locked` puts them there).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const FILE: &str = "THIRD-PARTY-NOTICES.md";
const WRITE: &str = "PIXEL_ENGINE_WRITE_NOTICES";

/// For a licence expression with `OR`, the first licence of this list that the expression allows is the one
/// that the file gives. Each is compatible with the GPL version 2 (`tests/licences.rs`).
const PREFERENCE: [&str; 9] = [
    "MIT",
    "Zlib",
    "BSD-3-Clause",
    "BSD-2-Clause",
    "ISC",
    "BSL-1.0",
    "0BSD",
    "Unlicense",
    "Unicode-3.0",
];

/// The files that can hold the text of a licence, in the order that they are tried.
fn candidates(licence: &str) -> &'static [&'static str] {
    match licence {
        "MIT" => &[
            "LICENSE-MIT",
            "LICENSE-MIT.md",
            "LICENSE-MIT.txt",
            "LICENSE.md",
            "LICENSE",
            "LICENSE.txt",
        ],
        "Zlib" => &["LICENSE-ZLIB", "LICENSE-ZLIB.md", "LICENSE", "LICENSE.md"],
        "0BSD" => &["LICENSE-0BSD", "LICENSE"],
        "Unlicense" => &["UNLICENSE", "LICENSE"],
        "Unicode-3.0" => &["LICENSE-UNICODE"],
        _ => &["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"],
    }
}

/// A sentence that each text of the licence contains. It stops a wrong file (an Apache-2.0 text, a note
/// about two licences) from going into the notices.
fn marker(licence: &str) -> &'static str {
    match licence {
        "MIT" => "Permission is hereby granted, free of charge",
        "Zlib" => "This notice may not be removed or altered",
        "0BSD" => "Permission to use, copy, modify, and/or distribute this software",
        "Unlicense" => "This is free and unencumbered software",
        "Unicode-3.0" => "UNICODE LICENSE V3",
        _ => "",
    }
}

/// Code in a package that has its own licence text, apart from the package's text: C source that the
/// package compiles into the binary. (Package, path in the package, what the code is.)
const BUNDLED: [(&str, &str, &str); 1] = [("rquickjs-sys", "quickjs/LICENSE", "QuickJS-NG, the C source of the script engine")];

/// Copyright holders that a licence text in the file does not name. The MIT licence requires "the above
/// copyright notice" in each copy, but some packages ship the text with no copyright line, or with years and no
/// name. Each entry was checked by hand against the upstream repository on 2026-12-12. The Cargo authors are
/// metadata, not a statement of the holders: an entry uses them only where upstream names nobody, and says so.
/// A package that is a port or a copy of other code also names the holders of that code.
/// (Package, copyright lines, what upstream says.)
const HOLDERS: [(&str, &str, &str); 10] = [
    (
        "adler2",
        "Copyright (C) Jonas Schievink <jonasschievink@gmail.com>",
        "The line of adler2's own `LICENSE-0BSD`. adler2 is a fork of the archived `adler` crate, whose \
         `LICENSE-0BSD` has the same line. The changes since the fork are by oyvindln (Cargo authors), who adds \
         no copyright line.",
    ),
    (
        "allocator-api2",
        "Copyright (c) Zakarum and the allocator-api2 contributors\nCopyright (c) The Rust Project Contributors",
        "Upstream names no holder; the first line uses the Cargo authors. The crate mirrors the unstable \
         allocator API of Rust's standard library, and its `Box` and `Vec` modules carry the standard \
         library's text, so the second line is that of Rust's `COPYRIGHT` file.",
    ),
    (
        "equivalent",
        "Copyright (c) 2016--2023 the contributors of indexmap-rs/equivalent",
        "The licence text has the years and no name. Upstream names no holder and the Cargo manifest has no \
         authors. The holders are the contributors of the repository.",
    ),
    (
        "fdeflate",
        "Copyright (c) The image-rs Developers",
        "Upstream names no holder; this is the Cargo authors field.",
    ),
    (
        "itoa",
        "Copyright (c) David Tolnay\nCopyright (c) The Rust Project Contributors",
        "Upstream names no holder; the first line uses the Cargo authors. The README says that the code comes \
         from Rust's libcore (`core/src/fmt/num.rs`), so the second line is that of Rust's `COPYRIGHT` file.",
    ),
    (
        "serde",
        "Copyright (c) Erick Tryzelaar, David Tolnay and the serde contributors",
        "Upstream names no holder; this uses the Cargo authors.",
    ),
    (
        "serde_core",
        "Copyright (c) Erick Tryzelaar, David Tolnay and the serde contributors",
        "Upstream names no holder; this uses the Cargo authors of serde, from whose repository it comes.",
    ),
    (
        "serde_json",
        "Copyright (c) Erick Tryzelaar, David Tolnay and the serde_json contributors",
        "Upstream names no holder. The package's Cargo authors are empty; this uses the authors in the \
         repository's `Cargo.toml`.",
    ),
    (
        "zlib-rs",
        "(C) 2024 Trifecta Tech Foundation\n(C) 1995-2024 Jean-loup Gailly and Mark Adler",
        "The licence text names Trifecta Tech Foundation. The README says that zlib-rs is heavily based on \
         zlib and zlib-ng (both Zlib licence); the second line is that of zlib-ng's `LICENSE.md`. The Zlib \
         licence requires its notice in source copies only; this line is an acknowledgement.",
    ),
    (
        "zmij",
        "Copyright (c) 2025 Victor Zverovich\nCopyright (c) David Tolnay",
        "Upstream's `LICENSE-MIT` has no copyright line. The README says that the crate is a line-by-line port \
         of Victor Zverovich's C++ zmij, whose MIT `LICENSE` has the first line. The second line is the author \
         of the port (Cargo authors).",
    ),
];

/// True when the text has a copyright line with a name in it: `Copyright (c) 2016--2023` names nobody.
fn names_holder(text: &str) -> bool {
    text.lines().any(|line| {
        let lower = line.trim().to_lowercase();
        let rest = match lower.strip_prefix("copyright") {
            Some(rest) => rest.to_string(),
            None if lower.starts_with("(c)") || lower.starts_with('©') => lower.clone(),
            None => return false,
        };
        !lower.ends_with(':') && rest.replace("(c)", "").chars().any(|c| c.is_alphabetic() && c != '©')
    })
}

#[test]
fn a_copyright_line_must_have_a_name() {
    assert!(names_holder("Copyright (c) 2015 Andrew Gallant\n\nPermission is hereby granted"));
    assert!(names_holder("(C) 2024 Trifecta Tech Foundation \n"));
    assert!(!names_holder("Copyright (c) 2016--2023\n\nPermission is hereby granted"));
    assert!(!names_holder(
        "Permission is hereby granted\nThe above copyright notice and this permission notice"
    ));
    assert!(!names_holder("Copyright notice:\n"));
}

/// The expression as a list of choices: the package can be used under each licence of any one choice.
fn choices(expression: &str) -> Vec<Vec<String>> {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ").replace('/', " OR ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    let result = or(&tokens, &mut at);
    assert_eq!(at, tokens.len(), "cannot read the licence expression \"{expression}\"");
    result
}

fn or(tokens: &[&str], at: &mut usize) -> Vec<Vec<String>> {
    let mut all = and(tokens, at);
    while tokens.get(*at) == Some(&"OR") {
        *at += 1;
        all.extend(and(tokens, at));
    }
    all
}

fn and(tokens: &[&str], at: &mut usize) -> Vec<Vec<String>> {
    let mut all = one(tokens, at);
    while tokens.get(*at) == Some(&"AND") {
        *at += 1;
        let right = one(tokens, at);
        all = all
            .iter()
            .flat_map(|left| right.iter().map(move |r| [left.clone(), r.clone()].concat()))
            .collect();
    }
    all
}

fn one(tokens: &[&str], at: &mut usize) -> Vec<Vec<String>> {
    let token = tokens.get(*at).copied().unwrap_or("");
    *at += 1;
    if token == "(" {
        let inside = or(tokens, at);
        assert_eq!(tokens.get(*at), Some(&")"), "a licence expression has no closing bracket");
        *at += 1;
        return inside;
    }
    if tokens.get(*at) == Some(&"WITH") {
        let exception = tokens.get(*at + 1).copied().unwrap_or("");
        *at += 2;
        return vec![vec![format!("{token} WITH {exception}")]];
    }
    vec![vec![token.to_string()]]
}

/// The choice that the file uses: each licence in it is on the preference list, and its worst rank is the
/// best of all choices.
fn chosen(expression: &str) -> Vec<String> {
    let rank = |licence: &String| PREFERENCE.iter().position(|p| p == licence);
    choices(expression)
        .into_iter()
        .filter(|choice| choice.iter().all(|licence| rank(licence).is_some()))
        .min_by_key(|choice| choice.iter().map(|licence| rank(licence).unwrap()).max())
        .unwrap_or_else(|| panic!("the licence expression \"{expression}\" has no choice in the preference list"))
}

#[test]
fn the_choice_is_the_first_licence_that_the_list_prefers() {
    assert_eq!(chosen("MIT OR Apache-2.0"), ["MIT"]);
    assert_eq!(chosen("Apache-2.0 OR MIT"), ["MIT"]);
    assert_eq!(chosen("0BSD OR MIT OR Apache-2.0"), ["MIT"]);
    assert_eq!(chosen("Unlicense OR MIT"), ["MIT"]);
    assert_eq!(chosen("MIT OR Zlib OR Apache-2.0"), ["MIT"]);
    assert_eq!(chosen("Zlib"), ["Zlib"]);
    assert_eq!(chosen("(MIT OR Apache-2.0) AND Unicode-3.0"), ["MIT", "Unicode-3.0"]);
    assert_eq!(chosen("MIT/Apache-2.0"), ["MIT"]);
}

struct Package {
    name: String,
    version: String,
    expression: String,
    authors: Vec<String>,
    repository: String,
    folder: PathBuf,
}

fn metadata() -> Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The packages that a normal build links into the binary, on any platform, without `pixel-engine`.
fn linked(metadata: &Value) -> Vec<Package> {
    let packages: BTreeMap<&str, &Value> = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p))
        .collect();
    let nodes: BTreeMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    let is_macro = |id: &str| {
        packages[id]["targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["kind"].as_array().unwrap().iter().any(|k| k == "proc-macro"))
    };
    let root = metadata["resolve"]["root"].as_str().unwrap();
    let mut seen = BTreeSet::new();
    let mut open = vec![root];
    while let Some(id) = open.pop() {
        if !seen.insert(id) {
            continue;
        }
        for dep in nodes[id]["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"].as_array().unwrap().iter().any(|k| k["kind"].is_null());
            let target = dep["pkg"].as_str().unwrap();
            if normal && !is_macro(target) {
                open.push(target);
            }
        }
    }
    seen.remove(root);
    let mut list: Vec<Package> = seen
        .into_iter()
        .map(|id| {
            let p = packages[id];
            let text = |key: &str| p[key].as_str().unwrap_or("").to_string();
            Package {
                name: text("name"),
                version: text("version"),
                expression: text("license"),
                authors: p["authors"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a.as_str().unwrap().to_string())
                    .collect(),
                repository: text("repository"),
                folder: Path::new(p["manifest_path"].as_str().unwrap()).parent().unwrap().to_path_buf(),
            }
        })
        .collect();
    list.sort_by(|a, b| (&a.name, &a.version).cmp(&(&b.name, &b.version)));
    list
}

/// The text of one licence of a package. A package with no file of its own takes the file of a package
/// from the same repository with the same licence, as `rquickjs-core` and `rquickjs-sys` must.
fn licence_text(package: &Package, licence: &str, all: &[Package]) -> (String, String) {
    let from = |p: &Package| -> Option<(String, String)> {
        candidates(licence).iter().find_map(|file| {
            let text = std::fs::read_to_string(p.folder.join(file)).ok()?;
            text.contains(marker(licence))
                .then(|| (format!("{} {}, `{file}`", p.name, p.version), text))
        })
    };
    from(package)
        .or_else(|| {
            all.iter()
                .filter(|p| !p.repository.is_empty() && p.repository == package.repository && p.expression == package.expression)
                .find_map(from)
        })
        .unwrap_or_else(|| {
            panic!(
                "no {licence} text for {} {} in {}",
                package.name,
                package.version,
                package.folder.display()
            )
        })
}

fn notices() -> String {
    let metadata = metadata();
    let packages = linked(&metadata);
    assert!(!packages.is_empty());
    // Each text once, with the packages that use it.
    let mut texts: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut add = |title: String, text: String, user: String| {
        let text = text.replace("\r\n", "\n").trim().to_string();
        match texts.iter_mut().find(|(_, t, _)| *t == text) {
            Some((_, _, users)) => users.push(user),
            None => texts.push((title, text, vec![user])),
        }
    };
    let mut table = String::new();
    for package in &packages {
        let used = chosen(&package.expression);
        let authors = if package.authors.is_empty() {
            "-".to_string()
        } else {
            package.authors.join(", ")
        };
        let authors = authors.replace('|', "\\|");
        table += &format!(
            "| {} | {} | `{}` | {} | {} | {} |\n",
            package.name,
            package.version,
            package.expression,
            used.join(" and "),
            authors,
            if package.repository.is_empty() { "-" } else { &package.repository }
        );
        let entry = HOLDERS.iter().find(|(name, _, _)| *name == package.name);
        for licence in &used {
            let (source, text) = licence_text(package, licence, &packages);
            assert!(
                names_holder(&text) || entry.is_some(),
                "the {licence} text of {} {} names no copyright holder. Find the holder upstream and add it to \
                 HOLDERS in tests/notices.rs",
                package.name,
                package.version
            );
            add(
                format!("{licence}, from {source}"),
                text,
                format!("{} {}", package.name, package.version),
            );
        }
        for (name, path, what) in BUNDLED {
            if package.name == name {
                let text = std::fs::read_to_string(package.folder.join(path))
                    .unwrap_or_else(|e| panic!("{name} {}: cannot read {path}: {e}", package.version));
                add(
                    format!("{what}, from {name} {}, `{path}`", package.version),
                    text,
                    format!("{name} {}", package.version),
                );
            }
        }
    }
    for (name, _, _) in HOLDERS {
        assert!(
            packages.iter().any(|p| p.name == name),
            "HOLDERS in tests/notices.rs names {name}, which the binary does not contain: remove it"
        );
    }
    let mut out = String::new();
    out += "# Third-party notices\n\n";
    out += "pixel-engine is under the GPL version 2 only (`LICENSE`, `NOTICE.md`). The binary also contains the Rust \
            packages below, and the C source that one of them bundles. Their licences are compatible with the GPL \
            version 2. Each requires that its notice goes with each copy of the binary: ship this file with `LICENSE` \
            and `NOTICE.md`.\n\n";
    out += &format!(
        "`tests/notices.rs` makes this file from `Cargo.lock` and fails when it is out of date. To write it again: \
         `{WRITE}=1 cargo test --release --locked --test notices`. Do not edit it by hand.\n\n"
    );
    out += "A package with more than one licence (`MIT OR Apache-2.0`) is used under the licence in the column \"Used under\". \
            The column \"Authors\" is the `authors` field of the package's Cargo manifest: metadata, not a statement of \
            the copyright holders. Where a licence text names no holder, the section \"Copyright holders\" gives the holders \
            that the upstream sources name.\n\n";
    out += &format!("## Packages ({})\n\n", packages.len());
    out += "| Package | Version | Licence | Used under | Authors | Source |\n| - | - | - | - | - | - |\n";
    out += &table;
    out += "\n## Copyright holders\n\n";
    out += "These packages ship a licence text that names no copyright holder, or are ports of other code. The lines \
            below go with their licence texts. They were checked against the upstream repositories on 2026-12-12.\n";
    for (name, lines, why) in HOLDERS {
        let versions: Vec<String> = packages.iter().filter(|p| p.name == name).map(|p| p.version.clone()).collect();
        out += &format!("\n### {name} {}\n\n```text\n{lines}\n```\n\n{why}\n", versions.join(", "));
    }
    out += "\n## Licence texts\n";
    for (number, (title, text, users)) in texts.iter().enumerate() {
        out += &format!(
            "\n### {}. {title}\n\nUsed by: {}.\n\n```text\n{text}\n```\n",
            number + 1,
            users.join(", ")
        );
    }
    out
}

#[test]
fn the_notices_file_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let made = notices();
    if std::env::var_os(WRITE).is_some() {
        std::fs::write(&path, &made).unwrap();
        return;
    }
    let present = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        present == made,
        "{FILE} is out of date. Write it again: {WRITE}=1 cargo test --release --locked --test notices"
    );
}
