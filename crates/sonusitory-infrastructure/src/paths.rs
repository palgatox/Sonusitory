use directories::{ProjectDirs, UserDirs};
use std::path::PathBuf;

/// The app's own config and cache folders.
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub config: PathBuf,
    pub cache: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Self {
        // Debug only: isolated data for tests without touching the user's.
        if cfg!(debug_assertions)
            && let Some(dir) = std::env::var_os("SONUSITORY_DATA_DIR")
        {
            let dir = PathBuf::from(dir);
            return Self { config: dir.join("config"), cache: dir.join("cache") };
        }
        let (config, cache) = match ProjectDirs::from("", "", "Sonusitory") {
            Some(dirs) => (dirs.config_dir().to_path_buf(), dirs.cache_dir().to_path_buf()),
            None => (PathBuf::from(".sonusitory"), PathBuf::from(".sonusitory/cache")),
        };
        Self { config, cache }
    }

    /// The user's "Music" folder, if the system defines one.
    pub fn music_dir() -> Option<PathBuf> {
        UserDirs::new().and_then(|d| d.audio_dir().map(Into::into))
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    /// User data: goes in config (not in the cache, which may be cleared).
    pub fn playlists_file(&self) -> PathBuf {
        self.config.join("playlists.json")
    }

    pub fn session_file(&self) -> PathBuf {
        self.config.join("session.json")
    }

    /// Covers downloaded from the internet: in config so they last (the cache may be cleared).
    pub fn album_art_dir(&self) -> PathBuf {
        self.config.join("album-art")
    }

    pub fn playlist_covers_dir(&self) -> PathBuf {
        self.config.join("playlist-covers")
    }

    /// Copies of the user's now playing backgrounds.
    pub fn backgrounds_dir(&self) -> PathBuf {
        self.config.join("backgrounds")
    }

    /// The user's own version of the stream widget.
    pub fn widget_dir(&self) -> PathBuf {
        self.config.join("widget")
    }

    pub fn library_file(&self) -> PathBuf {
        self.cache.join("library.json")
    }

    /// Temporary cover for the system media controls.
    pub fn media_cover_file(&self) -> PathBuf {
        self.cache.join("now-playing-cover")
    }

    /// Thumbnails from the last cover search.
    pub fn art_thumbnails_dir(&self) -> PathBuf {
        self.cache.join("art-search")
    }

    pub fn lyrics_dir(&self) -> PathBuf {
        self.cache.join("lyrics")
    }
}
