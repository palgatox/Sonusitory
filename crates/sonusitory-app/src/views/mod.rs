//! Screens. They read state through `Env` and emit `Action`s; they never mutate services.

pub mod app_bar;
pub mod detail;
pub mod dialogs;
pub mod library;
pub mod now_playing;
pub mod now_playing_bar;
pub mod overlays;
pub mod queue;
pub mod settings;

use crate::settings::Settings;
use sonusitory_application::Library;
use sonusitory_domain::{Playlist, Track};

/// Read-only state shared by the views.
pub struct Env<'a> {
    pub library: &'a Library,
    pub playlists: &'a [Playlist],
    pub settings: &'a Settings,
    pub current: Option<&'a Track>,
    pub playing: bool,
}

impl Env<'_> {
    pub fn table_env(&self) -> crate::components::table::TableEnv<'_> {
        crate::components::table::TableEnv {
            current: self.current.map(|t| t.path.as_path()),
            playing: self.playing,
            playlists: self.playlists,
        }
    }
}
