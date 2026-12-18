//! Last playback session: restored on launch (paused, from the start).

use serde::{Deserialize, Serialize};
use sonusitory_domain::Track;
use sonusitory_infrastructure::json_file;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Queue in playback order.
    pub queue: Vec<PathBuf>,
    /// Position of the current track within `queue`.
    pub cursor: usize,
    /// Playlist that was playing (stays "live" after restoring).
    pub playlist: Option<u64>,
}

impl Session {
    pub fn load(path: &Path) -> Self {
        json_file::read(path).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Err(e) = json_file::write(path, self) {
            eprintln!("couldn't save the session: {e}");
        }
    }

    /// Resolves the queue to tracks (skipping files that no longer exist) and the current one's position.
    /// `None` if there is nothing to restore.
    pub fn resolve(&self, find: impl Fn(&Path) -> Option<Track>) -> Option<(Vec<Track>, usize)> {
        let mut tracks = Vec::with_capacity(self.queue.len());
        let mut cursor = None;
        for (i, path) in self.queue.iter().enumerate() {
            if let Some(track) = find(path) {
                if i >= self.cursor && cursor.is_none() {
                    // The current one, or the next available one if it no longer exists.
                    cursor = Some(tracks.len());
                }
                tracks.push(track);
            }
        }
        if tracks.is_empty() {
            return None;
        }
        let cursor = cursor.unwrap_or(tracks.len() - 1);
        Some((tracks, cursor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(paths: &[&str], cursor: usize) -> Session {
        Session { queue: paths.iter().map(PathBuf::from).collect(), cursor, playlist: Some(3) }
    }

    fn finder(existing: &'static [&'static str]) -> impl Fn(&Path) -> Option<Track> {
        move |p| existing.iter().any(|e| Path::new(e) == p).then(|| Track { path: p.into(), ..Default::default() })
    }

    #[test]
    fn keeps_current_track_and_skips_missing_files() {
        let s = session(&["a", "gone", "b", "c"], 2);
        let (tracks, cursor) = s.resolve(finder(&["a", "b", "c"])).unwrap();
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[cursor].path, PathBuf::from("b"), "still the same song");
    }

    #[test]
    fn missing_current_falls_to_next_available() {
        let s = session(&["a", "gone", "c"], 1);
        let (tracks, cursor) = s.resolve(finder(&["a", "c"])).unwrap();
        assert_eq!(tracks[cursor].path, PathBuf::from("c"));
        assert!(session(&["gone"], 0).resolve(finder(&["a"])).is_none());
        assert!(Session::default().resolve(finder(&["a"])).is_none());
    }
}
