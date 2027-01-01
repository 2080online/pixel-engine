//! A path of a script, as the system opens it, and a path as the engine shows it.
//!
//! On Windows one file has many names: `C:\art\a.png`, `C:/art/a.png`, `\\?\C:\art\a.png`, `C:\art\x\..\a.png`.
//! [`full`] gives the one path that the system opens, so that the check of the folders and the use of the file
//! are about the same place. [`shown`] writes each path with `/`. A path that the engine printed can then go
//! into a script as it is: in a JavaScript text, the `\` of `C:\new` starts an escape.

use std::path::{Path, PathBuf};

/// What an error about a path adds on Windows.
#[cfg(windows)]
const HOW: &str = " In a script, write a Windows path with /, for example C:/art/potion.png.";
#[cfg(not(windows))]
const HOW: &str = "";

/// The absolute path of `given`. `base` is the folder for a relative path. With `None`, a relative path is an
/// error.
pub fn full(call: &str, given: &str, base: Option<&Path>) -> Result<PathBuf, String> {
    if given.is_empty() {
        return Err(format!("{call}: the path is empty"));
    }
    let path = Path::new(given);
    // `C:a.png` is a name in the current folder of the drive. In a script it is almost always a full path that
    // lost each `\`: 'C:\art\a.png' is the text `C:arta.png`.
    #[cfg(windows)]
    if !path.has_root() && matches!(path.components().next(), Some(std::path::Component::Prefix(_))) {
        return Err(format!("{call}: \"{given}\" has no / after the drive.{HOW}"));
    }
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match base {
            Some(base) => base.join(path),
            None => {
                return Err(format!(
                    "{call}: \"{given}\" is a relative path. Give an absolute path: this server has no folder of its own.{HOW}"
                ));
            }
        }
    };
    #[cfg(windows)]
    let path = system(call, given, &path)?;
    Ok(path)
}

/// The path that Windows opens for `path`: with the drive, with `\`, with no `.` and `..`, and with no dots and
/// spaces at the end.
#[cfg(windows)]
fn system(call: &str, given: &str, path: &Path) -> Result<PathBuf, String> {
    use std::path::{Component, Prefix};
    let path = std::path::absolute(path).map_err(|error| format!("{call}: \"{given}\" is not a path: {error}"))?;
    for part in path.components() {
        match part {
            // `NUL`, `COM1` and some other names are devices in each folder.
            Component::Prefix(prefix) if matches!(prefix.kind(), Prefix::DeviceNS(_)) => {
                return Err(format!("{call}: \"{given}\" is the name of a device on Windows, not of a file"));
            }
            // `a.png:b` is a second, hidden content of the file `a.png`. A save to it shows an empty file.
            Component::Normal(name) if name.to_string_lossy().contains(':') => {
                return Err(format!("{call}: \"{given}\" has a : in a name, and Windows does not permit it"));
            }
            _ => {}
        }
    }
    Ok(path)
}

/// The path as text for a person or a script.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) { with_slashes(&text) } else { text }
}

/// `\\?\C:\art` is `C:/art`, and `\\?\UNC\server\art` is `//server/art`. `\\?\` is the long form that Windows
/// gives for the real place of a file.
fn with_slashes(text: &str) -> String {
    let plain = match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => match text.strip_prefix(r"\\?\") {
            Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
            _ => text.to_string(),
        },
    };
    plain.replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_path_is_shown_with_slashes_and_without_its_long_form() {
        for (text, want) in [
            (r"C:\art\potion.png", "C:/art/potion.png"),
            (r"\\?\C:\art", "C:/art"),
            (r"\\?\UNC\server\share\art", "//server/share/art"),
            (r"\\server\share", "//server/share"),
            (r"out/a\b.png", "out/a/b.png"),
            (r"\\?\Volume{1}\a", "//?/Volume{1}/a"),
        ] {
            assert_eq!(with_slashes(text), want);
        }
    }

    #[test]
    fn a_relative_path_needs_a_folder() {
        let base = std::env::temp_dir();
        assert_eq!(full("app.open", "", None).unwrap_err(), "app.open: the path is empty");
        let error = full("app.open", "a.png", None).unwrap_err();
        assert!(
            error.starts_with("app.open: \"a.png\" is a relative path. Give an absolute path"),
            "{error}"
        );
        assert_eq!(full("app.open", "a.png", Some(&base)).unwrap(), base.join("a.png"));
    }

    #[cfg(windows)]
    #[test]
    fn a_path_is_the_one_that_windows_opens() {
        let of = |given: &str| full("x", given, None).map(|path| path.display().to_string());
        for (given, want) in [
            ("C:/art/a.png", r"C:\art\a.png"),
            (r"C:\art\new\..\a.png", r"C:\art\a.png"),
            ("C:/art/./x/../../other/a.png", r"C:\other\a.png"),
            ("C:/art/a.png. ", r"C:\art\a.png"),
            ("//server/share/a.png", r"\\server\share\a.png"),
            (r"\\?\C:\art\a.png", r"\\?\C:\art\a.png"),
        ] {
            assert_eq!(of(given).as_deref(), Ok(want), "{given}");
        }
        for (given, cause) in [
            // 'C:\art\new.png' in a script.
            (
                "C:art\new.png",
                "has no / after the drive. In a script, write a Windows path with /",
            ),
            (r"C:..\secret.txt", "has no / after the drive"),
            ("/art/a.png", "is a relative path"),
            ("C:/art/a.png:b.png", "has a : in a name"),
            ("C:/art::$INDEX_ALLOCATION/a.png", "has a : in a name"),
            (r"\\.\C:\art\a.png", "is the name of a device"),
            ("C:/art/a\0.png", "is not a path"),
        ] {
            let error = of(given).unwrap_err();
            assert!(error.contains(cause), "{given}: {error}");
        }
    }
}
