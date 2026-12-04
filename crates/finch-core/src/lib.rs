//! Finch's data side: feeds, the podcast and radio directories, the library and settings.
//! No UI and no sound here, so it builds the same on every platform.

pub mod directory;
pub mod feeds;
pub mod model;
pub mod music;
pub mod net;
pub mod settings;
pub mod store;
mod xml;

pub use model::{EpState, Episode, Show, Station};
pub use settings::{Paths, Settings};
pub use store::Library;
