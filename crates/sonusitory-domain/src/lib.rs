//! Sonusitory's domain core: models, pure rules and ports (traits).
//! Depends on no framework and does no I/O.

pub mod error;
pub mod lyrics;
pub mod playlist;
pub mod ports;
pub mod queue;
pub mod track;

pub use error::{Error, Result};
pub use lyrics::{LyricLine, Lyrics};
pub use playlist::{Playlist, PlaylistCover};
pub use queue::{PlayQueue, RepeatMode};
pub use track::{AudioFormat, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST, UNKNOWN_GENRE};
