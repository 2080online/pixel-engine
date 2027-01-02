//! The engine: a document model, its file formats, and a script API for agents.
//!
//! A [`Sprite`] has layers, frames, tags and a palette, as an `.ase` file has. [`ase`] reads and writes that
//! file. [`png_io`] reads and writes PNG pictures. [`flatten`] makes one picture from the visible layers
//! of a frame, with the same arithmetic as LibreSprite, so that both programs show the same pixels.
//! [`script`] runs a JavaScript script on that model, with the calls of LibreSprite's script API.
//! [`tools`] has LibreSprite's drawing tools and selection tools, with the same pixels.
//! [`access`] limits the folders that a script can read and write.
//! [`paths`] reads a path of a script and shows a path, on Windows too.
//! [`check`] proves that a file keeps a set of rules, with no agent and no person.
//! [`view`] makes the larger picture and the text grid that show a sprite to an agent.
//! [`show`] has what the command line and the MCP server give back: pictures, file views and documentation.

pub mod access;
pub mod ase;
pub mod base64;
pub mod blend;
pub mod check;
pub mod error;
pub mod flatten;
pub mod image;
pub mod paths;
pub mod png_io;
pub mod script;
pub mod show;
pub mod sprite;
pub mod tools;
pub mod view;

pub use error::{Error, Result};
pub use image::{Image, Rgba};
pub use sprite::{AniDir, Cel, CelContent, ColorMode, Frame, Layer, Sprite, Tag, UserData};
