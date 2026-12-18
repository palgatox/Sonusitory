use crate::json_file;
use sonusitory_domain::ports::{LibraryStore, PlaylistStore};
use sonusitory_domain::{Playlist, Result, Track};
use std::path::PathBuf;

pub struct JsonLibraryStore {
    path: PathBuf,
}

impl JsonLibraryStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl LibraryStore for JsonLibraryStore {
    fn load(&self) -> Vec<Track> {
        json_file::read(&self.path).unwrap_or_default()
    }

    fn save(&self, tracks: &[Track]) -> Result<()> {
        json_file::write(&self.path, &tracks)
    }
}

pub struct JsonPlaylistStore {
    path: PathBuf,
}

impl JsonPlaylistStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl PlaylistStore for JsonPlaylistStore {
    fn load(&self) -> Vec<Playlist> {
        json_file::read(&self.path).unwrap_or_default()
    }

    fn save(&self, playlists: &[Playlist]) -> Result<()> {
        json_file::write(&self.path, &playlists)
    }
}
