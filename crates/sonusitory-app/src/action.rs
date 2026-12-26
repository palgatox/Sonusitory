use crate::i18n::tr;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use sonusitory_domain::ports::ArtworkCandidate;
use sonusitory_domain::{PlaylistCover, Track};
use std::path::PathBuf;
use std::time::Duration;

/// Library tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Tab {
    #[default]
    Albums,
    Tracks,
    Artists,
    Genres,
    Playlists,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Albums, Tab::Tracks, Tab::Artists, Tab::Genres, Tab::Playlists];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Albums => tr("ALBUMS", "ÁLBUMES"),
            Tab::Tracks => tr("SONGS", "CANCIONES"),
            Tab::Artists => tr("ARTISTS", "ARTISTAS"),
            Tab::Genres => tr("GENRES", "GÉNEROS"),
            Tab::Playlists => "PLAYLISTS",
        }
    }
}

/// Navigable screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Library(Tab),
    Album(usize),
    Artist(usize),
    Genre(usize),
    Playlist(u64),
    NowPlaying,
    Settings,
}

/// Modal dialogs.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    NewPlaylist {
        name: String,
        tracks: Vec<Track>,
    },
    RenamePlaylist {
        id: u64,
        name: String,
    },
    DeletePlaylist {
        id: u64,
        name: String,
    },
    /// Cover editor: `cover.image` may still be the original file that was picked.
    PlaylistCover {
        id: u64,
        cover: PlaylistCover,
        has_saved_cover: bool,
    },
    /// Find an album cover online (index in the library).
    AlbumArt {
        album: usize,
        /// Title to search (editable): by default the album's, without edition suffixes.
        query: String,
        state: ArtSearch,
        has_downloaded: bool,
    },
}

/// State of the dialog's cover search.
#[derive(Debug, Clone, PartialEq)]
pub enum ArtSearch {
    Searching,
    /// Candidates with their thumbnail already downloaded to disk.
    Results(Vec<(ArtworkCandidate, PathBuf)>),
    Saving,
    Failed(String),
}

/// User intents. Views only emit actions (Command);
/// `SonusitoryApp::dispatch` is the only place that mutates state.
#[derive(Debug, Clone)]
pub enum Action {
    // Playback
    /// `playlist`: when a playlist is playing, songs added to it later
    /// join the current queue.
    Play {
        tracks: Vec<Track>,
        start: usize,
        playlist: Option<u64>,
    },
    Shuffle {
        tracks: Vec<Track>,
        playlist: Option<u64>,
    },
    PlayNext(Vec<Track>),
    Enqueue(Vec<Track>),
    JumpInQueue(usize),
    RemoveFromQueue(usize),
    TogglePlay,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    ToggleMute,
    SetSpeed(f32),
    ToggleShuffle,
    CycleRepeat,
    // Navigation
    Navigate(Route),
    Back,
    GoToAlbumOf(PathBuf),
    GoToArtist(String),
    ShowInFolder(PathBuf),
    OpenFile,
    /// Files chosen in the Open dialog.
    PlayFiles(Vec<PathBuf>),
    ToggleQueue,
    ToggleFullscreen,
    // Playlists
    OpenDialog(Dialog),
    CloseDialog,
    CreatePlaylist {
        name: String,
        tracks: Vec<Track>,
    },
    AddToPlaylist {
        id: u64,
        tracks: Vec<Track>,
    },
    /// Drag and drop: the track at `from` moves to position `to`.
    MovePlaylistTrack {
        id: u64,
        from: usize,
        to: usize,
    },
    RemoveFromPlaylist {
        id: u64,
        position: usize,
    },
    RenamePlaylist {
        id: u64,
        name: String,
    },
    DeletePlaylist(u64),
    /// Opens the cover editor (asks for an image if the playlist has none).
    EditPlaylistCover(u64),
    /// Inside the editor: pick another image.
    PickCoverImage,
    /// Image chosen for the cover editor of playlist `id` (opens it if it isn't open).
    CoverImageChosen {
        id: u64,
        image: PathBuf,
    },
    SetPlaylistCover {
        id: u64,
        cover: Option<PlaylistCover>,
    },
    // Album covers
    /// `query`: title to search; `None` = the album's, normalized.
    SearchAlbumArt {
        album: usize,
        query: Option<String>,
    },
    ChooseAlbumArt {
        album: usize,
        candidate: ArtworkCandidate,
    },
    ResetAlbumArt(usize),
    // Library and settings
    AddFolder,
    /// Folder chosen in the Add folder dialog.
    FolderChosen(PathBuf),
    RemoveFolder(usize),
    Rescan,
    Refresh,
    UpdateSettings(Box<Settings>),
    AddBackgrounds,
    /// Images and videos chosen in the Add background dialog.
    BackgroundsChosen(Vec<PathBuf>),
    RemoveBackground(PathBuf),
    CopyToClipboard(String),
    /// Copies the stream widget to the user's folder (if it isn't there) and shows it.
    CustomizeWidget,
    RefreshLyrics,
    ShiftLyrics(i64),
}
