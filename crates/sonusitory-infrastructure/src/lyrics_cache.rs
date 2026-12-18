use crate::json_file;
use sonusitory_domain::ports::LyricsCache;
use sonusitory_domain::{Lyrics, Result, Track};
use std::path::PathBuf;

/// Disk cache: one readable `.lrc` per downloaded song.
pub struct FileLyricsCache {
    dir: PathBuf,
}

impl FileLyricsCache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, track: &Track) -> PathBuf {
        self.dir.join(format!("{:016x}.lrc", fnv1a(track.key().as_bytes())))
    }
}

impl LyricsCache for FileLyricsCache {
    fn get(&self, track: &Track) -> Option<Lyrics> {
        Lyrics::parse(&std::fs::read_to_string(self.file(track)).ok()?)
    }

    fn put(&self, track: &Track, lyrics: &Lyrics) -> Result<()> {
        json_file::write_bytes(&self.file(track), lyrics.to_lrc().as_bytes())
    }

    fn remove(&self, track: &Track) {
        let _ = std::fs::remove_file(self.file(track));
    }
}

/// Hash that is stable across Rust versions (unlike `DefaultHasher`).
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
