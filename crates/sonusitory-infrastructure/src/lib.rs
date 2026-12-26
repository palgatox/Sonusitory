//! Concrete adapters for the domain ports: disk, audio and network.

pub mod album_art;
pub mod artwork;
pub mod audio;
pub mod decode_ahead;
pub mod deezer;
pub mod discord;
pub mod imported_files;
pub mod json_file;
pub mod library_store;
pub mod library_watch;
pub mod local_api;
pub mod lrclib;
pub mod lyrics_cache;
pub mod lyrics_local;
pub mod media_session;
pub mod paths;
pub mod prefetch;
pub mod scanner;
mod tags;
pub mod video;

pub use album_art::FileAlbumArtStore;
pub use artwork::{IMAGE_EXTENSIONS, TagArtworkProvider};
pub use audio::RodioOutput;
pub use deezer::DeezerArtwork;
pub use discord::DiscordPresence;
pub use imported_files::ImportedFiles;
pub use library_store::{JsonLibraryStore, JsonPlaylistStore};
pub use local_api::LocalApi;
pub use lrclib::LrclibProvider;
pub use lyrics_cache::FileLyricsCache;
pub use lyrics_local::{EmbeddedLyricsProvider, SidecarLrcProvider};
pub use media_session::SystemMediaSession;
pub use paths::AppPaths;
pub use scanner::TagScanner;
pub use video::VideoReader;

/// Audio formats only. Video containers (mp4, webm, mkv/mka) are excluded even
/// though the decoder supports them: otherwise downloaded videos show up as songs.
/// `m4a` covers AAC and ALAC.
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "aac", "m4a", "ogg", "oga", "opus", "aiff", "aif"];
