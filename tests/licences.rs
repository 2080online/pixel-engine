//! Each package in the binary has a licence that is compatible with the GPL version 2, the licence of the
//! engine. A new dependency with only Apache-2.0, or with a GPLv3 licence, fails this test.
//!
//! The test reads `cargo metadata` and evaluates the SPDX expression of each package: `OR` needs one
//! compatible part, `AND` needs each part. The list of compatible licences is short on purpose. Add a licence
//! to it only after a check of the FSF's list: https://www.gnu.org/licenses/license-list.html

use std::process::Command;

use serde_json::Value;

/// Licences that the FSF lists as compatible with the GPL version 2.
const COMPATIBLE: [&str; 13] = [
    "MIT",
    "MIT-0",
    "Zlib",
    "Unlicense",
    "0BSD",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "BSL-1.0",
    "CC0-1.0",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "LGPL-2.1-or-later",
];

/// True when the SPDX expression allows a use under the GPL version 2. `/` is the old form of `OR`.
fn compatible(expression: &str) -> bool {
    let spaced = expression.replace('(', " ( ").replace(')', " ) ").replace('/', " OR ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut at = 0;
    let result = or(&tokens, &mut at);
    assert_eq!(at, tokens.len(), "cannot read the licence expression \"{expression}\"");
    result
}

fn or(tokens: &[&str], at: &mut usize) -> bool {
    let mut any = and(tokens, at);
    while tokens.get(*at) == Some(&"OR") {
        *at += 1;
        any |= and(tokens, at);
    }
    any
}

fn and(tokens: &[&str], at: &mut usize) -> bool {
    let mut all = one(tokens, at);
    while tokens.get(*at) == Some(&"AND") {
        *at += 1;
        all &= one(tokens, at);
    }
    all
}

fn one(tokens: &[&str], at: &mut usize) -> bool {
    let token = tokens.get(*at).copied().unwrap_or("");
    *at += 1;
    if token == "(" {
        let inside = or(tokens, at);
        assert_eq!(tokens.get(*at), Some(&")"), "a licence expression has no closing bracket");
        *at += 1;
        return inside;
    }
    // A licence with an exception is not on the list: "X WITH Y" counts as not compatible.
    if tokens.get(*at) == Some(&"WITH") {
        *at += 2;
        return false;
    }
    COMPATIBLE.contains(&token)
}

#[test]
fn the_expressions_are_read_as_spdx_says() {
    assert!(compatible("MIT OR Apache-2.0"));
    assert!(compatible("Apache-2.0 OR MIT"));
    assert!(compatible("MIT/Apache-2.0"));
    assert!(compatible("(MIT OR Apache-2.0) AND Unicode-3.0"));
    assert!(compatible("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT"));
    assert!(!compatible("Apache-2.0"));
    assert!(!compatible("GPL-3.0-only"));
    assert!(!compatible("MIT AND Apache-2.0"));
    assert!(!compatible("(MIT OR Apache-2.0) AND MPL-2.0"));
}

#[test]
fn each_dependency_has_a_licence_that_is_compatible_with_gplv2() {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    // Only the packages of the resolved graph: those that a build can use.
    let resolved: Vec<&str> = metadata["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|node| node["id"].as_str().unwrap())
        .collect();
    let mut wrong = Vec::new();
    let mut count = 0;
    for package in metadata["packages"].as_array().unwrap() {
        let (name, version) = (package["name"].as_str().unwrap(), package["version"].as_str().unwrap());
        if !resolved.contains(&package["id"].as_str().unwrap()) {
            continue;
        }
        let licence = package["license"].as_str().unwrap_or("");
        if name == "pixel-engine" {
            assert_eq!(licence, "GPL-2.0-only");
            continue;
        }
        count += 1;
        if !compatible(licence) {
            wrong.push(format!("{name} {version}: \"{licence}\""));
        }
    }
    assert!(count > 0);
    assert!(
        wrong.is_empty(),
        "these packages have no licence that is compatible with the GPL version 2:\n{}",
        wrong.join("\n")
    );
}
