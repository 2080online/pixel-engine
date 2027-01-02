//! The document model: a sprite with layers, frames, tags and a palette, as an `.ase` file has.
//!
//! Each picture in memory is RGBA. An indexed or a grey-scale sprite keeps its [`ColorMode`], and the `.ase` writer
//! puts its pixels back into that mode. The layer list is flat, as in LibreSprite: the first layer is the bottom
//! one, and the groups of a file are in [`Sprite::groups`].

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

/// How an `.ase` file holds a pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    Rgb,
    Greyscale,
    Indexed,
}

/// A note and a colour that a user can attach to a layer or a cel. Empty text and a colour with alpha 0 mean none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserData {
    pub text: String,
    pub color: Rgba,
    /// The property maps that an Aseprite script or extension made, as the bytes of the file. Empty: none.
    pub properties: Vec<u8>,
}

impl UserData {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.color[3] == 0 && self.properties.is_empty()
    }
}

/// A chunk of an `.ase` file that the engine does not read. A save writes it back with the same bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawChunk {
    pub kind: u16,
    pub data: Vec<u8>,
}

/// A raw chunk that belongs to no layer and no cel: a colour profile, a list of external files, a tileset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameChunk {
    pub frame: u16,
    /// The chunk goes in front of the palette of its frame.
    pub first: bool,
    pub chunk: RawChunk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CelContent {
    /// The cel has its own picture. Cels that link to this one share it.
    Image(Arc<Image>),
    /// The cel shows the picture of the cel at this frame of the same layer.
    Link(u16),
}

/// The palette indexes that a cel of an indexed file had. Two palette entries can have the same colour, and the
/// RGBA picture does not say which of them a pixel used. The writer takes the index from here for each pixel
/// whose colour did not change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexes {
    pub width: u32,
    pub height: u32,
    /// The place of the picture's top left pixel in these indexes. A tool can make the picture smaller or larger.
    pub x: i32,
    pub y: i32,
    pub data: Arc<Vec<u8>>,
}

impl Indexes {
    /// The index that the file had for a pixel of the picture.
    pub fn get(&self, x: u32, y: u32) -> Option<u8> {
        let column = u32::try_from(i64::from(self.x) + i64::from(x)).ok().filter(|&c| c < self.width)?;
        let row = u32::try_from(i64::from(self.y) + i64::from(y)).ok().filter(|&r| r < self.height)?;
        self.data.get(row as usize * self.width as usize + column as usize).copied()
    }
}

/// The exact place and size of a cel that Aseprite shows scaled, as 16.16 fixed-point numbers: x, y, width and
/// height. They are about a cel at the position (`x`, `y`) with a picture of `width` x `height` pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreciseBounds {
    pub bounds: [i32; 4],
    pub x: i16,
    pub y: i16,
    pub width: u32,
    pub height: u32,
}

/// The picture of one layer at one frame, with its position in the sprite.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cel {
    pub x: i16,
    pub y: i16,
    pub opacity: u8,
    /// How many layers higher (above 0) or lower (below 0) than its own layer the cel shows.
    pub z_index: i16,
    pub content: CelContent,
    pub user_data: UserData,
    pub indexes: Option<Indexes>,
    pub precise: Option<PreciseBounds>,
    /// The chunks after the cel that the engine does not read.
    pub chunks: Vec<RawChunk>,
}

impl Cel {
    pub fn new(x: i16, y: i16, image: Image) -> Self {
        Cel {
            x,
            y,
            ..Cel::with_content(CelContent::Image(Arc::new(image)))
        }
    }

    /// A cel at (0, 0) with full opacity.
    pub fn with_content(content: CelContent) -> Self {
        Cel {
            x: 0,
            y: 0,
            opacity: 255,
            z_index: 0,
            content,
            user_data: UserData::default(),
            indexes: None,
            precise: None,
            chunks: Vec::new(),
        }
    }
}

/// A group of layers. The layers of a group are in [`Sprite::layers`], with the names of their groups in front.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// The `LAYER_*` bits.
    pub flags: u16,
    pub blend_mode: u16,
    pub opacity: u8,
    /// The number of the group that this one is in. It is smaller than the group's own number.
    pub parent: Option<usize>,
    /// The number of layers below the group: the group starts in front of the layer with this number.
    pub at: usize,
    pub user_data: UserData,
    pub uuid: Option<[u8; 16]>,
    /// The chunks after the group that the engine does not read.
    pub chunks: Vec<RawChunk>,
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
    /// The number of the group that the layer is in.
    pub group: Option<usize>,
    pub uuid: Option<[u8; 16]>,
    /// The chunks after the layer that the engine does not read.
    pub chunks: Vec<RawChunk>,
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
            group: None,
            uuid: None,
            chunks: Vec::new(),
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
    PingPongReverse,
}

/// A named range of frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub from: u16,
    pub to: u16,
    pub direction: AniDir,
    /// How many times the range plays. 0: the file does not say.
    pub repeat: u16,
    pub color: [u8; 3],
    pub user_data: UserData,
}

/// A named rectangle of the sprite. It has one key for each change of its place, from the key's frame on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slice {
    pub name: String,
    /// The file's flags. Bit 1: each key has a centre (a 9-patch). Bit 2: each key has a pivot.
    pub flags: u32,
    pub keys: Vec<SliceKey>,
    pub user_data: UserData,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SliceKey {
    pub frame: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// x, y, width and height of the centre, in the slice.
    pub center: Option<(i32, i32, u32, u32)>,
    /// x and y of the pivot, in the slice.
    pub pivot: Option<(i32, i32)>,
}

/// One line of the layer list of a file: a group or a layer, by its number in the sprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    Group(usize),
    Layer(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub width: u16,
    pub height: u16,
    pub frames: Vec<Frame>,
    /// The bottom layer is first.
    pub layers: Vec<Layer>,
    /// The groups in the order of the file: a group comes after the group that it is in.
    pub groups: Vec<Group>,
    pub tags: Vec<Tag>,
    pub slices: Vec<Slice>,
    pub color_mode: ColorMode,
    pub palette: Vec<Rgba>,
    /// The names of palette entries, by their index.
    pub palette_names: BTreeMap<usize, String>,
    /// The palette index of a transparent pixel, on each layer that is not a background layer.
    pub transparent_index: u8,
    pub user_data: UserData,
    /// The header's pixel ratio and grid, as the bytes of the file.
    pub ratio_and_grid: [u8; 10],
    /// The file says that the blend mode and the opacity of a group count.
    pub group_blend: bool,
    /// The file has a UUID for each layer and each group.
    pub layer_uuids: bool,
    pub chunks: Vec<FrameChunk>,
    /// What a read could not keep, and what a person or an agent must know about the file before a change.
    /// A program that reads a file must show these lines to its user.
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
            groups: Vec::new(),
            tags: Vec::new(),
            slices: Vec::new(),
            color_mode: ColorMode::Rgb,
            palette: vec![[0, 0, 0, 255]],
            palette_names: BTreeMap::new(),
            transparent_index: 0,
            user_data: UserData::default(),
            ratio_and_grid: [0; 10],
            group_blend: false,
            layer_uuids: false,
            chunks: Vec::new(),
            warnings: Vec::new(),
        })
    }

    /// Puts a layer at `at` in the layer list. With `inside`, it is in the group of the layer below it.
    pub fn insert_layer(&mut self, at: usize, mut layer: Layer, inside: bool) {
        layer.group = if inside && at > 0 { self.layers[at - 1].group } else { None };
        // A group that starts at this place comes after the new layer, and a group at the top comes before a
        // layer that goes on top of everything.
        for group in &mut self.groups {
            if group.at > at || (inside && group.at == at) {
                group.at += 1;
            }
        }
        self.layers.insert(at, layer);
    }

    pub fn remove_layer(&mut self, at: usize) -> Layer {
        for group in &mut self.groups {
            if group.at > at {
                group.at -= 1;
            }
        }
        self.layers.remove(at)
    }

    /// A layer shows when it is visible and each group around it is visible.
    pub fn layer_shows(&self, layer: &Layer) -> bool {
        layer.is_visible() && self.groups_of(layer.group).all(|group| group.flags & LAYER_VISIBLE != 0)
    }

    /// The group with this number and the groups around it, from the inside out.
    fn groups_of(&self, group: Option<usize>) -> impl Iterator<Item = &Group> {
        // A parent has a smaller number, so this ends.
        std::iter::successors(
            group.and_then(|number| self.groups.get(number).map(|g| (number, g))),
            |(number, group)| {
                let parent = group.parent.filter(|parent| parent < number)?;
                self.groups.get(parent).map(|g| (parent, g))
            },
        )
        .map(|(_, group)| group)
    }

    /// The names of the groups around a layer with a `-` after each one, as LibreSprite puts them in front of the
    /// layer's name.
    pub fn group_prefix(&self, group: Option<usize>) -> String {
        let mut names: Vec<&str> = self.groups_of(group).map(|group| group.name.as_str()).collect();
        names.reverse();
        names.iter().flat_map(|name| [*name, "-"]).collect()
    }

    /// The layers and the groups in the order of a file, each with its level: 0 is outside each group.
    /// An error when the layers of a group are not next to each other.
    pub fn tree(&self) -> Result<Vec<(Node, usize)>> {
        let mut nodes = Vec::with_capacity(self.layers.len() + self.groups.len());
        let mut open: Vec<usize> = Vec::new();
        let mut place = |node: Node, group: Option<usize>, open: &mut Vec<usize>| -> Result<()> {
            let level = match group {
                None => 0,
                Some(group) => match open.iter().rposition(|&other| other == group) {
                    Some(at) => at + 1,
                    None => {
                        return Err(Error::Invalid(format!(
                            "the layers of group number {group} are not next to each other"
                        )));
                    }
                },
            };
            open.truncate(level);
            nodes.push((node, level));
            Ok(())
        };
        let mut next = 0;
        for number in 0..=self.layers.len() {
            while let Some(group) = self.groups.get(next).filter(|group| group.at == number) {
                place(Node::Group(next), group.parent, &mut open)?;
                open.push(next);
                next += 1;
            }
            if let Some(layer) = self.layers.get(number) {
                place(Node::Layer(number), layer.group, &mut open)?;
            }
        }
        if next != self.groups.len() {
            return Err(Error::Invalid("the groups are not in the order of their layers".into()));
        }
        Ok(nodes)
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
        if self.palette.is_empty() || self.palette.len() > 65535 {
            return Err(Error::Invalid(format!(
                "a palette needs 1 to 65535 colours, and this one has {}",
                self.palette.len()
            )));
        }
        if self.layers.len() + self.groups.len() > usize::from(u16::MAX) {
            return Err(Error::Invalid("the sprite has too many layers and groups".into()));
        }
        self.tree()?;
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
