//! Sonusitory use cases. Orchestrates the domain through its ports,
//! without knowing concrete implementations (Dependency Inversion).

pub mod artwork;
mod discs;
pub mod library;
pub mod lyrics;
pub mod player;
pub mod playlists;

pub use artwork::{ArtworkService, search_title};
pub use library::{Album, AlbumSort, Artist, ArtistSort, Genre, Library, LibraryService, TrackSort};
pub use lyrics::LyricsService;
pub use player::PlayerService;
pub use playlists::PlaylistService;
