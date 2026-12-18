use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// A user playlist. Stores paths, so it survives rescans.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: u64,
    pub name: String,
    pub tracks: Vec<PathBuf>,
    /// Image chosen by the user; without one, a cover collage is shown.
    pub cover: Option<PlaylistCover>,
}

/// A playlist's custom image with its framing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistCover {
    pub image: PathBuf,
    /// Image point shown at the center of the frame (0–1 on each axis).
    pub focus_x: f32,
    pub focus_y: f32,
    /// 1 = the image fills the frame; higher = closer.
    pub zoom: f32,
}

impl Default for PlaylistCover {
    fn default() -> Self {
        Self { image: PathBuf::new(), focus_x: 0.5, focus_y: 0.5, zoom: 1.0 }
    }
}

impl PlaylistCover {
    pub fn new(image: PathBuf) -> Self {
        Self { image, ..Self::default() }
    }
}
