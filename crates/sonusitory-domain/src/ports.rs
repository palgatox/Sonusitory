//! Ports (Dependency Inversion): the domain and application depend on these
//! contracts; the infrastructure implements them.

use crate::{Lyrics, Playlist, Result, Track};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub enum ScanMode {
    Check,
    Full,
    Changed(std::collections::HashSet<PathBuf>),
}

/// Discovers audio tracks on disk.
pub trait LibraryScanner: Send + Sync {
    /// Returns None when the cached library is still current.
    fn scan(&self, roots: &[PathBuf], mode: ScanMode, cached: Vec<Track>, progress: &dyn Fn(usize, usize)) -> Option<Vec<Track>>;
    /// Reads a single file (e.g. "Open file" outside the library).
    fn read(&self, path: &Path) -> Option<Track>;
}

/// Persists the user's playlists.
pub trait PlaylistStore: Send + Sync {
    fn load(&self) -> Vec<Playlist>;
    fn save(&self, playlists: &[Playlist]) -> Result<()>;
}

/// Persists the scanned library for fast startups.
pub trait LibraryStore: Send + Sync {
    fn load(&self) -> Vec<Track>;
    fn save(&self, tracks: &[Track]) -> Result<()>;
}

/// Lyrics source (.lrc file, tags, online API...).
pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn find(&self, track: &Track) -> Result<Option<Lyrics>>;
}

/// Persistent cache of lyrics fetched from remote sources.
pub trait LyricsCache: Send + Sync {
    fn get(&self, track: &Track) -> Option<Lyrics>;
    fn put(&self, track: &Track, lyrics: &Lyrics) -> Result<()>;
    fn remove(&self, track: &Track);
}

/// Extracts a track's cover (encoded image bytes).
pub trait ArtworkProvider: Send + Sync {
    fn artwork(&self, track_path: &Path) -> Option<Vec<u8>>;
}

/// One online cover search result.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtworkCandidate {
    /// Stable identifier in the service (thumbnail file name).
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub thumbnail_url: String,
    pub image_url: String,
}

/// Online album cover service.
pub trait ArtworkSearch: Send + Sync {
    fn search(&self, artist: &str, album: &str) -> Result<Vec<ArtworkCandidate>>;
    fn download(&self, url: &str) -> Result<Vec<u8>>;
}

/// Downloaded covers, by `Track::album_key`. They take priority over the file's own.
pub trait AlbumArtStore: Send + Sync {
    fn get(&self, album_key: &str) -> Option<Vec<u8>>;
    fn put(&self, album_key: &str, image: &[u8]) -> Result<()>;
    fn remove(&self, album_key: &str);
    /// Remembers there is no online cover (don't search automatically again).
    fn mark_not_found(&self, album_key: &str);
    /// The user removed the downloaded cover: never search for it automatically again.
    fn decline(&self, album_key: &str);
    /// Already searched: there is a saved cover or it was marked as not found.
    fn searched(&self, album_key: &str) -> bool;
}

/// Controllable audio output.
pub trait AudioOutput {
    fn load(&mut self, path: &Path) -> Result<()>;
    fn play(&mut self);
    fn pause(&mut self);
    fn stop(&mut self);
    fn seek(&mut self, position: Duration) -> Result<()>;
    fn position(&self) -> Duration;
    fn is_paused(&self) -> bool;
    /// `true` when the loaded track has finished playing.
    fn is_finished(&self) -> bool;
    fn set_volume(&mut self, volume: f32);
    /// Playback speed (1.0 = normal).
    fn set_speed(&mut self, speed: f32);
}

/// Commands coming from the system media controls (keys, overlay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekTo(Duration),
    /// Relative offset in milliseconds (negative = backwards).
    SeekBy(i64),
}

/// Integration with the operating system's media controls.
pub trait MediaSession {
    /// Publishes the current state (implementations avoid repeated work).
    fn update(&mut self, track: Option<&Track>, playing: bool, position: Duration);
    /// Commands received since the last call.
    fn poll(&mut self) -> Vec<MediaCommand>;
}
