//! Rules for a sprite file, and the proof that a file keeps them.
//!
//! The rules are data (JSON), so a project keeps them in its own files and each tool can read them. A check
//! reads files and changes nothing. Each rule gives pass or fail, with the first pixels that fail.
//!
//! ```json
//! { "file": "icons.png",
//!   "rules": [
//!     { "rule": "size", "cell": [16, 16] },
//!     { "rule": "colours", "max": 12, "from": "palette.png" },
//!     { "rule": "alpha" },
//!     { "rule": "unchanged", "base": "icons-before.png", "except": [{ "cell": [3, 1], "size": [16, 16] }] },
//!     { "rule": "layers", "names": ["fill", "line"] } ] }
//! ```
//!
//! A check looks at one frame of the file as a flat picture: the visible layers, as a PNG copy shows them.
//! Two fully transparent pixels are the same pixel, whatever their hidden red, green and blue are.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::flatten::flatten_file;
use crate::image::{Image, Rgba};
use crate::sprite::Sprite;

type Res<T> = std::result::Result<T, String>;

/// The result of one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// The type of the rule, for example `colours`.
    pub rule: String,
    /// The name that the rules file gives to the rule, or its type.
    pub name: String,
    /// `None` when the file keeps the rule, else what is wrong.
    pub problem: Option<String>,
}

/// The results for one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileReport {
    pub file: String,
    pub outcomes: Vec<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub files: Vec<FileReport>,
}

impl Report {
    pub fn failed(&self) -> usize {
        self.files
            .iter()
            .flat_map(|file| &file.outcomes)
            .filter(|o| o.problem.is_some())
            .count()
    }

    pub fn total(&self) -> usize {
        self.files.iter().map(|file| file.outcomes.len()).sum()
    }

    pub fn passed(&self) -> bool {
        self.failed() == 0
    }

    /// The report for a person: one line for each rule, then one line with the counts.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for file in &self.files {
            out.push_str(&format!("{}\n", file.file));
            for outcome in &file.outcomes {
                match &outcome.problem {
                    None => out.push_str(&format!("  pass  {}\n", outcome.name)),
                    Some(problem) => out.push_str(&format!("  FAIL  {}: {problem}\n", outcome.name)),
                }
            }
        }
        let (failed, total) = (self.failed(), self.total());
        if failed == 0 {
            out.push_str(&format!("All {total} rules pass.\n"));
        } else {
            out.push_str(&format!("{failed} of {total} rules fail.\n"));
        }
        out
    }

    /// The report for a program.
    pub fn json(&self) -> Value {
        let files: Vec<Value> = self
            .files
            .iter()
            .map(|file| {
                let results: Vec<Value> = file
                    .outcomes
                    .iter()
                    .map(|o| json!({"rule": o.rule, "name": o.name, "pass": o.problem.is_none(), "problem": o.problem}))
                    .collect();
                json!({"file": file.file, "pass": file.outcomes.iter().all(|o| o.problem.is_none()), "results": results})
            })
            .collect();
        json!({"pass": self.passed(), "failed": self.failed(), "rules": self.total(), "files": files})
    }
}

/// How a check gets its files. `load` reads a sprite file by the path that the rules give.
pub struct Source<'a> {
    /// The sprite that a set of rules with no `file` is about: the active sprite of a script.
    pub active: Option<&'a Sprite>,
    pub load: &'a dyn Fn(&str) -> Res<Sprite>,
}

/// Runs the rules. `Err` means that the rules themselves are wrong: no file was judged.
pub fn run(rules: &Value, source: &Source<'_>) -> Res<Report> {
    let sets: Vec<&Value> = match rules {
        Value::Array(sets) if !sets.is_empty() => sets.iter().collect(),
        Value::Object(_) => vec![rules],
        _ => return Err("the rules must be an object with \"rules\", or a list of such objects".into()),
    };
    let mut report = Report::default();
    for set in sets {
        report.files.push(run_set(set, source)?);
    }
    Ok(report)
}

fn run_set(set: &Value, source: &Source<'_>) -> Res<FileReport> {
    let set = object(set, "a set of rules")?;
    known(set, "a set of rules", &["file", "frame", "rules"])?;
    let frame = match set.get("frame") {
        None => 0,
        Some(value) => whole(value, "\"frame\"", 0, 65534)? as u16,
    };
    let rules = match set.get("rules") {
        Some(Value::Array(rules)) if !rules.is_empty() => rules,
        _ => return Err("\"rules\" must be a list with one rule or more".into()),
    };
    // Each rule is read before a file is read, so that a wrong rule is reported and nothing is judged.
    let mut parsed = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        parsed.push(parse_rule(rule).map_err(|e| format!("rule {}: {e}", index + 1))?);
    }
    let loaded;
    let (name, sprite) = match set.get("file") {
        Some(Value::String(path)) if !path.is_empty() => match (source.load)(path) {
            Ok(sprite) => {
                loaded = sprite;
                (path.clone(), &loaded)
            }
            Err(error) => {
                return Ok(FileReport {
                    file: path.clone(),
                    outcomes: vec![Outcome {
                        rule: "file".into(),
                        name: "file".into(),
                        problem: Some(error),
                    }],
                });
            }
        },
        Some(_) => return Err("\"file\" must be a path".into()),
        None => match source.active {
            Some(sprite) => ("the active sprite".to_string(), sprite),
            None => return Err("the rules name no \"file\", and there is no active sprite".into()),
        },
    };
    let picture = if usize::from(frame) < sprite.frames.len() {
        flatten_file(sprite, frame).map(|(image, _)| image).map_err(|e| e.to_string())
    } else {
        Err(format!(
            "frame {frame} does not exist: the file has frames 0 to {}",
            sprite.frames.len() - 1
        ))
    };
    let outcomes = parsed
        .into_iter()
        .map(|rule| {
            let problem = match &picture {
                Ok(picture) => rule.kind.judge(sprite, picture, source),
                Err(error) => Some(error.clone()),
            };
            Outcome {
                rule: rule.kind.type_name().into(),
                name: rule.name,
                problem,
            }
        })
        .collect();
    Ok(FileReport { file: name, outcomes })
}

// --- The rules ------------------------------------------------------------------------------------------

/// A rectangle of the picture. It can reach outside the picture: only the part inside is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
}

impl Area {
    fn has(&self, x: i64, y: i64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

struct Rule {
    name: String,
    kind: Kind,
}

enum Kind {
    Size {
        width: Option<i64>,
        height: Option<i64>,
        cell: Option<(i64, i64)>,
    },
    Colours {
        area: Option<Area>,
        min: Option<i64>,
        max: Option<i64>,
        only: Option<Vec<Rgba>>,
        from: Option<String>,
    },
    Alpha {
        area: Option<Area>,
    },
    Unchanged {
        base: String,
        except: Vec<Area>,
    },
    Layers {
        names: Vec<String>,
    },
}

fn parse_rule(rule: &Value) -> Res<Rule> {
    let map = object(rule, "a rule")?;
    let kind_name = match map.get("rule") {
        Some(Value::String(name)) => name.as_str(),
        _ => return Err("a rule needs \"rule\": one of size, colours, alpha, unchanged, layers".into()),
    };
    let kind = match kind_name {
        "size" => {
            known(map, "the rule size", &["rule", "name", "width", "height", "cell"])?;
            let side = |key: &str| map.get(key).map(|v| whole(v, &format!("\"{key}\""), 1, 65535)).transpose();
            let cell = map.get("cell").map(|v| pair(v, "\"cell\"", 1)).transpose()?;
            let (width, height) = (side("width")?, side("height")?);
            if width.is_none() && height.is_none() && cell.is_none() {
                return Err("the rule size needs \"width\", \"height\" or \"cell\"".into());
            }
            Kind::Size { width, height, cell }
        }
        "colours" | "colors" => {
            known(map, "the rule colours", &["rule", "name", "area", "min", "max", "only", "from"])?;
            let count = |key: &str| map.get(key).map(|v| whole(v, &format!("\"{key}\""), 0, 1 << 32)).transpose();
            let only = match map.get("only") {
                None => None,
                Some(Value::Array(list)) if !list.is_empty() => Some(list.iter().map(colour).collect::<Res<Vec<Rgba>>>()?),
                Some(_) => return Err("\"only\" must be a list of colours such as \"#1a2b3c\"".into()),
            };
            let from = match map.get("from") {
                None => None,
                Some(Value::String(path)) if !path.is_empty() => Some(path.clone()),
                Some(_) => return Err("\"from\" must be the path of a file that has the permitted colours".into()),
            };
            let (min, max) = (count("min")?, count("max")?);
            if min.is_none() && max.is_none() && only.is_none() && from.is_none() {
                return Err("the rule colours needs \"min\", \"max\", \"only\" or \"from\"".into());
            }
            Kind::Colours {
                area: area_of(map)?,
                min,
                max,
                only,
                from,
            }
        }
        "alpha" => {
            known(map, "the rule alpha", &["rule", "name", "area"])?;
            Kind::Alpha { area: area_of(map)? }
        }
        "unchanged" => {
            known(map, "the rule unchanged", &["rule", "name", "base", "except"])?;
            let base = match map.get("base") {
                Some(Value::String(path)) if !path.is_empty() => path.clone(),
                _ => return Err("the rule unchanged needs \"base\": the path of the file from before the change".into()),
            };
            let except = match map.get("except") {
                None => Vec::new(),
                Some(Value::Array(list)) => list.iter().map(area).collect::<Res<Vec<Area>>>()?,
                Some(_) => return Err("\"except\" must be a list of areas".into()),
            };
            Kind::Unchanged { base, except }
        }
        "layers" => {
            known(map, "the rule layers", &["rule", "name", "names"])?;
            let names = match map.get("names") {
                Some(Value::Array(list)) if !list.is_empty() => list
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .ok_or("\"names\" must be a list of layer names".to_string())
                    })
                    .collect::<Res<Vec<String>>>()?,
                _ => return Err("the rule layers needs \"names\": the layer names from bottom to top".into()),
            };
            Kind::Layers { names }
        }
        other => {
            return Err(format!(
                "there is no rule \"{other}\". The rules are size, colours, alpha, unchanged and layers."
            ));
        }
    };
    let name = match map.get("name") {
        None => kind.type_name().to_string(),
        Some(Value::String(name)) if !name.is_empty() => name.clone(),
        Some(_) => return Err("\"name\" must be a text".into()),
    };
    Ok(Rule { name, kind })
}

impl Kind {
    fn type_name(&self) -> &'static str {
        match self {
            Kind::Size { .. } => "size",
            Kind::Colours { .. } => "colours",
            Kind::Alpha { .. } => "alpha",
            Kind::Unchanged { .. } => "unchanged",
            Kind::Layers { .. } => "layers",
        }
    }

    fn judge(&self, sprite: &Sprite, picture: &Image, source: &Source<'_>) -> Option<String> {
        let (width, height) = (i64::from(picture.width()), i64::from(picture.height()));
        match self {
            Kind::Size {
                width: want_w,
                height: want_h,
                cell,
            } => {
                if want_w.is_some_and(|w| w != width) || want_h.is_some_and(|h| h != height) {
                    let show = |side: &Option<i64>| side.map_or("any".to_string(), |n| n.to_string());
                    return Some(format!("the size is {width}x{height}, not {}x{}", show(want_w), show(want_h)));
                }
                match cell {
                    Some((w, h)) if width % w != 0 || height % h != 0 => {
                        Some(format!("the size {width}x{height} is not a whole number of {w}x{h} cells"))
                    }
                    _ => None,
                }
            }
            Kind::Colours {
                area,
                min,
                max,
                only,
                from,
            } => {
                let mut permitted: Option<BTreeSet<Rgba>> = only.as_ref().map(|list| list.iter().copied().collect());
                if let Some(path) = from {
                    match flat(source, path) {
                        Ok(other) => permitted.get_or_insert_with(BTreeSet::new).extend(colours(&other, None).0),
                        Err(error) => return Some(error),
                    }
                }
                let (used, _) = colours(picture, *area);
                if let Some(permitted) = &permitted {
                    let bad: Vec<(i64, i64)> = pixels(picture, *area)
                        .filter(|&(x, y)| {
                            let p = picture.get(x as u32, y as u32).unwrap_or([0; 4]);
                            p[3] != 0 && !permitted.contains(&p)
                        })
                        .collect();
                    if let Some(&(x, y)) = bad.first() {
                        let p = picture.get(x as u32, y as u32).unwrap_or([0; 4]);
                        return Some(format!("{} is not a permitted colour, at {}", hex(p), places(&bad)));
                    }
                }
                let n = used.len() as i64;
                if min.is_some_and(|m| n < m) || max.is_some_and(|m| n > m) {
                    let range = match (min, max) {
                        (Some(a), Some(b)) => format!("{a} to {b}"),
                        (Some(a), None) => format!("{a} or more"),
                        (None, Some(b)) => format!("{b} or fewer"),
                        (None, None) => String::new(),
                    };
                    return Some(format!("{n} colours, and the rule permits {range}"));
                }
                None
            }
            Kind::Alpha { area } => {
                let bad: Vec<(i64, i64)> = pixels(picture, *area)
                    .filter(|&(x, y)| !matches!(picture.get(x as u32, y as u32).unwrap_or([0; 4])[3], 0 | 255))
                    .collect();
                (!bad.is_empty()).then(|| format!("{} partly transparent pixels, at {}", bad.len(), places(&bad)))
            }
            Kind::Unchanged { base, except } => {
                let before = match flat(source, base) {
                    Ok(before) => before,
                    Err(error) => return Some(error),
                };
                if (before.width(), before.height()) != (picture.width(), picture.height()) {
                    return Some(format!(
                        "the size is {width}x{height}, and \"{base}\" is {}x{}",
                        before.width(),
                        before.height()
                    ));
                }
                let bad: Vec<(i64, i64)> = pixels(picture, None)
                    .filter(|&(x, y)| !except.iter().any(|area| area.has(x, y)))
                    .filter(|&(x, y)| !same(picture.get(x as u32, y as u32), before.get(x as u32, y as u32)))
                    .collect();
                (!bad.is_empty()).then(|| {
                    format!(
                        "{} pixels differ from \"{base}\" outside the permitted areas, at {}",
                        bad.len(),
                        places(&bad)
                    )
                })
            }
            Kind::Layers { names } => {
                let got: Vec<&str> = sprite.layers.iter().map(|layer| layer.name.as_str()).collect();
                (got != names.iter().map(String::as_str).collect::<Vec<_>>())
                    .then(|| format!("the layers are {got:?} from bottom to top, not {names:?}"))
            }
        }
    }
}

// --- Pictures -------------------------------------------------------------------------------------------

fn flat(source: &Source<'_>, path: &str) -> Res<Image> {
    let sprite = (source.load)(path)?;
    flatten_file(&sprite, 0)
        .map(|(image, _)| image)
        .map_err(|e| format!("\"{path}\": {e}"))
}

fn same(a: Option<Rgba>, b: Option<Rgba>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a[3] == 0 && b[3] == 0) || a == b,
        _ => false,
    }
}

/// The places of an area that are inside the picture, row by row. No area: the whole picture.
fn pixels(picture: &Image, area: Option<Area>) -> impl Iterator<Item = (i64, i64)> {
    let (width, height) = (i64::from(picture.width()), i64::from(picture.height()));
    let area = area.unwrap_or(Area { x: 0, y: 0, width, height });
    let (x0, y0) = (area.x.max(0), area.y.max(0));
    let (x1, y1) = ((area.x + area.width).min(width), (area.y + area.height).min(height));
    (y0..y1.max(y0)).flat_map(move |y| (x0..x1.max(x0)).map(move |x| (x, y)))
}

/// The colours of the pixels that are not fully transparent, and the number of those pixels.
fn colours(picture: &Image, area: Option<Area>) -> (BTreeSet<Rgba>, usize) {
    let mut set = BTreeSet::new();
    let mut count = 0;
    for (x, y) in pixels(picture, area) {
        let p = picture.get(x as u32, y as u32).unwrap_or([0; 4]);
        if p[3] != 0 {
            set.insert(p);
            count += 1;
        }
    }
    (set, count)
}

fn hex(p: Rgba) -> String {
    if p[3] == 255 {
        format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2])
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", p[0], p[1], p[2], p[3])
    }
}

fn places(list: &[(i64, i64)]) -> String {
    let shown: Vec<String> = list.iter().take(3).map(|(x, y)| format!("({x},{y})")).collect();
    let more = if list.len() > 3 {
        format!(" and {} more", list.len() - 3)
    } else {
        String::new()
    };
    format!("{}{more}", shown.join(", "))
}

// --- Values of the rules file ---------------------------------------------------------------------------

fn object<'a>(value: &'a Value, what: &str) -> Res<&'a Map<String, Value>> {
    value.as_object().ok_or_else(|| format!("{what} must be an object"))
}

/// A wrong key is an error, so that a rule with a writing mistake does not pass without a check.
fn known(map: &Map<String, Value>, what: &str, keys: &[&str]) -> Res<()> {
    match map.keys().find(|key| !keys.contains(&key.as_str())) {
        Some(key) => Err(format!("{what} has no \"{key}\". It has: {}.", keys.join(", "))),
        None => Ok(()),
    }
}

fn whole(value: &Value, what: &str, low: i64, high: i64) -> Res<i64> {
    match value.as_i64() {
        Some(n) if n >= low && n <= high => Ok(n),
        _ => Err(format!("{what} must be a whole number from {low} to {high}, and it is {value}")),
    }
}

fn pair(value: &Value, what: &str, low: i64) -> Res<(i64, i64)> {
    match value.as_array().map(Vec::as_slice) {
        Some([a, b]) => Ok((whole(a, what, low, 65535)?, whole(b, what, low, 65535)?)),
        _ => Err(format!("{what} must be two whole numbers, such as [16, 16]")),
    }
}

fn area_of(map: &Map<String, Value>) -> Res<Option<Area>> {
    map.get("area").map(area).transpose()
}

/// `{x, y, width, height}`, or `{cell: [column, row], size: [width, height]}` for one cell of a sheet.
fn area(value: &Value) -> Res<Area> {
    let map = object(value, "an area")?;
    if map.contains_key("cell") {
        known(map, "an area of one cell", &["cell", "size"])?;
        let (column, row) = pair(map.get("cell").unwrap_or(&Value::Null), "\"cell\"", 0)?;
        let (width, height) = pair(map.get("size").unwrap_or(&Value::Null), "\"size\" (the size of one cell)", 1)?;
        return Ok(Area {
            x: column * width,
            y: row * height,
            width,
            height,
        });
    }
    known(map, "an area", &["x", "y", "width", "height"])?;
    let number = |key: &str, low: i64| match map.get(key) {
        Some(value) => whole(value, &format!("\"{key}\""), low, 65535),
        None => Err("an area needs x, y, width and height, or cell and size".to_string()),
    };
    Ok(Area {
        x: number("x", 0)?,
        y: number("y", 0)?,
        width: number("width", 1)?,
        height: number("height", 1)?,
    })
}

/// `#rrggbb` (fully opaque) or `#rrggbbaa`.
fn colour(value: &Value) -> Res<Rgba> {
    let wrong = || format!("a colour must be a text such as \"#1a2b3c\" or \"#1a2b3c80\", and it is {value}");
    let text = value.as_str().ok_or_else(wrong)?;
    let digits = text.strip_prefix('#').ok_or_else(wrong)?;
    if !(digits.len() == 6 || digits.len() == 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(wrong());
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap_or(0);
    Ok([byte(0), byte(2), byte(4), if digits.len() == 8 { byte(6) } else { 255 }])
}
