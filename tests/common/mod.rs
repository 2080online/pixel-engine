//! Shared parts of the tests: a random generator that gives the same numbers on every machine, random
//! sprites, scratch folders, and a way to run a script in the LibreSprite binary.

#![allow(dead_code)]

pub mod today;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use pixel_engine::paths::shown;
use pixel_engine::sprite::{LAYER_EDITABLE, LAYER_VISIBLE};
use pixel_engine::{AniDir, Cel, CelContent, Frame, Image, Layer, Sprite, Tag, UserData};

pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng((seed.wrapping_mul(7919).wrapping_add(17) & 0x7FFF_FFFF).max(1))
    }

    pub fn below(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1103515245).wrapping_add(12345) & 0x7FFF_FFFF;
        (self.0 >> 8) % n
    }

    pub fn chance(&mut self, per_cent: u32) -> bool {
        self.below(100) < per_cent
    }

    pub fn between(&mut self, low: i32, high: i32) -> i32 {
        low + self.below((high - low + 1) as u32) as i32
    }
}

/// A picture with fully transparent, fully opaque and partly transparent pixels.
pub fn random_image(rng: &mut Rng, width: u32, height: u32) -> Image {
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        let alpha = match rng.below(10) {
            0..=2 => 0,
            3..=6 => 255,
            _ => rng.below(256) as u8,
        };
        data.extend_from_slice(&[rng.below(256) as u8, rng.below(256) as u8, rng.below(256) as u8, alpha]);
    }
    Image::from_rgba(width, height, data).unwrap()
}

const NAMES: [&str; 8] = ["ink", "fill", "Layer 1", "guide lines", "shade-2", "línea", "a", "Background copy"];

/// A sprite that uses each part of the model: layers with opacity, cels inside and outside the sprite,
/// linked cels, frames, tags, user data and a palette. Each layer has the normal blend mode.
pub fn random_sprite(seed: u32) -> Sprite {
    let mut rng = Rng::new(seed);
    let width = rng.between(1, 40) as u16;
    let height = rng.between(1, 40) as u16;
    let mut sprite = Sprite::new(width, height).unwrap();
    let frames = rng.between(1, 4) as u16;
    sprite.frames = (0..frames)
        .map(|_| Frame {
            duration_ms: rng.between(20, 500) as u16,
        })
        .collect();
    let palette_size = [1usize, 4, 16, 32, 256, 300][rng.below(6) as usize];
    let with_alpha = rng.chance(30);
    sprite.palette = (0..palette_size)
        .map(|_| {
            let alpha = if with_alpha { rng.below(256) as u8 } else { 255 };
            [rng.below(256) as u8, rng.below(256) as u8, rng.below(256) as u8, alpha]
        })
        .collect();
    for number in 0..rng.between(1, 5) {
        let mut layer = Layer::new(&format!("{} {number}", NAMES[rng.below(8) as usize]));
        layer.flags = LAYER_EDITABLE | if rng.chance(80) { LAYER_VISIBLE } else { 0 };
        layer.opacity = if rng.chance(60) { 255 } else { rng.below(256) as u8 };
        if rng.chance(25) {
            layer.user_data = UserData {
                text: format!("note {number}"),
                color: [rng.below(256) as u8, 9, 200, 255],
            };
        }
        for frame in 0..frames {
            if !rng.chance(85) {
                continue;
            }
            // A link to an earlier cel of this layer that has its own picture.
            let earlier: Vec<u16> = layer
                .cels
                .iter()
                .filter(|(_, cel)| matches!(cel.content, CelContent::Image(_)))
                .map(|(&at, _)| at)
                .collect();
            if !earlier.is_empty() && rng.chance(20) {
                let target = earlier[rng.below(earlier.len() as u32) as usize];
                let other = layer.cels[&target].clone();
                layer.cels.insert(
                    frame,
                    Cel {
                        x: other.x,
                        y: other.y,
                        opacity: other.opacity,
                        content: CelContent::Link(target),
                        user_data: UserData::default(),
                    },
                );
                continue;
            }
            let w = rng.between(1, i32::from(width) + 6) as u32;
            let h = rng.between(1, i32::from(height) + 6) as u32;
            let mut cel = Cel::new(
                rng.between(-8, i32::from(width)) as i16,
                rng.between(-8, i32::from(height)) as i16,
                random_image(&mut rng, w, h),
            );
            cel.opacity = if rng.chance(60) { 255 } else { rng.below(256) as u8 };
            if rng.chance(15) {
                cel.user_data = UserData {
                    text: "cel note".into(),
                    color: [0, 0, 0, 0],
                };
            }
            layer.cels.insert(frame, cel);
        }
        sprite.layers.push(layer);
    }
    for number in 0..rng.below(3) {
        let from = rng.below(u32::from(frames)) as u16;
        let to = from + rng.below(u32::from(frames - from)) as u16;
        let direction = [AniDir::Forward, AniDir::Reverse, AniDir::PingPong][rng.below(3) as usize];
        sprite.add_tag(Tag {
            name: format!("tag {number}"),
            from,
            to,
            direction,
            color: [rng.below(256) as u8, 1, 2],
        });
    }
    sprite.validate().unwrap();
    sprite
}

/// True when two pictures show the same thing: equal sizes, and for each pixel either both are fully
/// transparent or all four values are equal.
pub fn same_picture(a: &Image, b: &Image) -> Result<(), String> {
    if (a.width(), a.height()) != (b.width(), b.height()) {
        return Err(format!(
            "sizes differ: {}x{} and {}x{}",
            a.width(),
            a.height(),
            b.width(),
            b.height()
        ));
    }
    for y in 0..a.height() {
        for x in 0..a.width() {
            let (p, q) = (a.get(x, y).unwrap(), b.get(x, y).unwrap());
            if !(p == q || (p[3] == 0 && q[3] == 0)) {
                return Err(format!("pixel ({x}, {y}) is {p:?} in the first and {q:?} in the second"));
            }
        }
    }
    Ok(())
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A new empty folder for one test. The caller removes it.
pub fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "pixel-engine-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    // LibreSprite prints and compares real paths: on macOS the temp folder is behind a link. On Windows the
    // path has `/`, as the engine prints it, so that a test can put it into a script.
    PathBuf::from(shown(&folder.canonicalize().unwrap()))
}

/// The LibreSprite binary for the tests that compare the engine with it: the path in
/// `PIXEL_ENGINE_LIBRESPRITE`. With `PIXEL_ENGINE_REQUIRE_LIBRESPRITE=1` a missing binary is a failure.
pub fn libresprite() -> Option<PathBuf> {
    let path = std::env::var_os("PIXEL_ENGINE_LIBRESPRITE")
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    if path.is_none() && std::env::var_os("PIXEL_ENGINE_REQUIRE_LIBRESPRITE").is_some() {
        panic!("PIXEL_ENGINE_LIBRESPRITE does not name the LibreSprite binary");
    }
    if path.is_none() {
        eprintln!("skipped: set PIXEL_ENGINE_LIBRESPRITE to the LibreSprite binary to run this test");
    }
    path
}

/// Runs one script in a one-shot LibreSprite with its own home folder. Returns the text after `@@` of each
/// line that the script printed with that mark. The script must print `@@END` as its last line.
pub fn run_script(binary: &Path, folder: &Path, script: &str) -> Vec<String> {
    let home = folder.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let path = folder.join("script.js");
    std::fs::write(&path, script).unwrap();
    let output = Command::new(binary)
        .args(["--batch", "--script"])
        .arg(&path)
        .current_dir(folder)
        .env("HOME", &home)
        .env("CFFIXED_USER_HOME", &home)
        .output()
        .expect("LibreSprite did not start");
    let text = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
    let mut lines: Vec<String> = text
        .lines()
        .filter_map(|line| line.strip_prefix("@@"))
        .map(str::to_string)
        .collect();
    assert_eq!(lines.pop().as_deref(), Some("END"), "the LibreSprite script did not end:\n{text}");
    lines
}

pub fn js(path: &Path) -> String {
    format!("{:?}", path.to_str().unwrap())
}

pub fn shared(image: Image) -> CelContent {
    CelContent::Image(Arc::new(image))
}
