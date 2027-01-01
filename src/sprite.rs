//! The document model: a sprite with layers, frames, tags and a palette, as an `.ase` file has.
//!
//! The model holds RGB sprites. The layer list is flat, as in LibreSprite: the first layer is the bottom one.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::error::{Error, Result};
use crate::image::{Image, Rgba};

pub const LAYER_VISIBLE: u16 = 1;
pub const LAYER_EDITABLE: u16 = 2;
pub const LAYER_LOCK_MOVE: u16 = 4;
pub const LAYER_BACKGROUND: u16 = 8;
pub const LAYER_CONTINUOUS: u16 = 16;

pub const BLEND_NORMAL: u16 = 0;

/// A note and a colour that a user can attach to a layer or a cel. Empty text and a colour with alpha 0 mean none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserData {
    pub text: String,
    pub color: Rgba,
}

impl UserData {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.color[3] == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CelContent {
    /// The cel has its own picture. Cels that link to this one share it.
    Image(Arc<Image>),
    /// The cel shows the picture of the cel at this frame of the same layer.
    Link(u16),
}

/// The picture of one layer at one frame, with its position in the sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cel {
    pub x: i16,
    pub y: i16,
    pub opacity: u8,
    pub content: CelContent,
    pub user_data: UserData,
}

impl Cel {
    pub fn new(x: i16, y: i16, image: Image) -> Self {
        Cel {
            x,
            y,
            opacity: 255,
            content: CelContent::Image(Arc::new(image)),
            user_data: UserData::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    /// The `LAYER_*` bits.
    pub flags: u16,
    /// 0 is normal. The other numbers are the blend modes of the `.ase` format.
    pub blend_mode: u16,
    pub opacity: u8,
    /// Frame number to cel. A frame with no entry is empty in this layer.
    pub cels: BTreeMap<u16, Cel>,
    pub user_data: UserData,
}

impl Layer {
    pub fn new(name: &str) -> Self {
        Layer {
            name: name.to_string(),
            flags: LAYER_VISIBLE | LAYER_EDITABLE,
            blend_mode: BLEND_NORMAL,
            opacity: 255,
            cels: BTreeMap::new(),
            user_data: UserData::default(),
        }
    }

    pub fn is_visible(&self) -> bool {
        self.flags & LAYER_VISIBLE != 0
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible {
            self.flags |= LAYER_VISIBLE;
        } else {
            self.flags &= !LAYER_VISIBLE;
        }
    }

    pub fn is_background(&self) -> bool {
        self.flags & LAYER_BACKGROUND != 0
    }

    /// The cel at a frame with its picture. A link gives the picture of the cel that it points to.
    pub fn cel_image(&self, frame: u16) -> Option<(&Cel, &Image)> {
        let cel = self.cels.get(&frame)?;
        let mut content = &cel.content;
        // A link points to an earlier frame, so this loop ends.
        for _ in 0..=u16::MAX {
            match content {
                CelContent::Image(image) => return Some((cel, image)),
                CelContent::Link(target) => content = &self.cels.get(target)?.content,
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub duration_ms: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AniDir {
    Forward,
    Reverse,
    PingPong,
}

/// A named range of frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub from: u16,
    pub to: u16,
    pub direction: AniDir,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub width: u16,
    pub height: u16,
    pub frames: Vec<Frame>,
    /// The bottom layer is first.
    pub layers: Vec<Layer>,
    pub tags: Vec<Tag>,
    pub palette: Vec<Rgba>,
    pub transparent_index: u8,
    /// What a read could not keep. A program that reads a file must show these lines to its user.
    pub warnings: Vec<String>,
}

impl Sprite {
    /// A sprite with one frame of 100 ms, no layer and a palette of one colour.
    pub fn new(width: u16, height: u16) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::Invalid(format!("a sprite of {width}x{height} pixels has no pixels")));
        }
        Ok(Sprite {
            width,
            height,
            frames: vec![Frame { duration_ms: 100 }],
            layers: Vec::new(),
            tags: Vec::new(),
            palette: vec![[0, 0, 0, 255]],
            transparent_index: 0,
            warnings: Vec::new(),
        })
    }

    /// Adds a tag at the place where LibreSprite keeps it: the tags are in the order of their first frame,
    /// and a new tag goes after the tags that start at the same frame.
    pub fn add_tag(&mut self, tag: Tag) {
        let at = self.tags.iter().position(|other| other.from > tag.from).unwrap_or(self.tags.len());
        self.tags.insert(at, tag);
    }

    /// Checks the rules that a file needs. A sprite that passes can be written.
    pub fn validate(&self) -> Result<()> {
        let frames = self.frames.len();
        if self.width == 0 || self.height == 0 {
            return Err(Error::Invalid("the sprite has no pixels".into()));
        }
        if frames == 0 || frames > usize::from(u16::MAX) {
            return Err(Error::Invalid(format!(
                "a sprite needs 1 to 65535 frames, and this one has {frames}"
            )));
        }
        if self.layers.len() > usize::from(u16::MAX) {
            return Err(Error::Invalid("the sprite has too many layers".into()));
        }
        if self.palette.is_empty() || self.palette.len() > 65535 {
            return Err(Error::Invalid(format!(
                "a palette needs 1 to 65535 colours, and this one has {}",
                self.palette.len()
            )));
        }
        for layer in &self.layers {
            let name = &layer.name;
            if name.len() > usize::from(u16::MAX) {
                return Err(Error::Invalid("a layer name is too long".into()));
            }
            for (&frame, cel) in &layer.cels {
                if usize::from(frame) >= frames {
                    return Err(Error::Invalid(format!(
                        "layer \"{name}\" has a cel at frame {frame}, and the sprite has frames 0 to {}",
                        frames - 1
                    )));
                }
                if let CelContent::Link(target) = cel.content {
                    let Some(other) = layer.cels.get(&target) else {
                        return Err(Error::Invalid(format!(
                            "layer \"{name}\": the cel at frame {frame} links to frame {target}, which has no cel"
                        )));
                    };
                    if target >= frame {
                        return Err(Error::Invalid(format!(
                            "layer \"{name}\": the cel at frame {frame} links to frame {target}. A link must point to an earlier frame"
                        )));
                    }
                    if (other.x, other.y, other.opacity) != (cel.x, cel.y, cel.opacity) {
                        return Err(Error::Invalid(format!(
                            "layer \"{name}\": the linked cel at frame {frame} must have the position and the opacity of the cel at frame {target}"
                        )));
                    }
                }
            }
        }
        if self.tags.windows(2).any(|pair| pair[0].from > pair[1].from) {
            return Err(Error::Invalid(
                "the tags must be in the order of their first frame, as LibreSprite keeps them: add each tag with add_tag".into(),
            ));
        }
        for tag in &self.tags {
            if tag.from > tag.to || usize::from(tag.to) >= frames {
                return Err(Error::Invalid(format!(
                    "tag \"{}\" covers frames {} to {}, and the sprite has frames 0 to {}",
                    tag.name,
                    tag.from,
                    tag.to,
                    frames - 1
                )));
            }
        }
        Ok(())
    }
}
