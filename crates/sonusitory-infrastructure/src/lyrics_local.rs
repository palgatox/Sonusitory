use crate::tags;
use lofty::prelude::*;
use sonusitory_domain::ports::LyricsProvider;
use sonusitory_domain::{Lyrics, Result, Track};

/// `.lrc` file with the same name as the track, in the same folder.
#[derive(Default)]
pub struct SidecarLrcProvider;

impl LyricsProvider for SidecarLrcProvider {
    fn name(&self) -> &'static str {
        "LRC local"
    }

    fn find(&self, track: &Track) -> Result<Option<Lyrics>> {
        for ext in ["lrc", "LRC", "txt"] {
            let candidate = track.path.with_extension(ext);
            if let Ok(bytes) = std::fs::read(&candidate) {
                // Some .lrc files come in Latin-1/Windows-1252: lossy avoids losing the whole file.
                let text = String::from_utf8_lossy(&bytes);
                return Ok(Lyrics::parse(text.trim_start_matches('\u{feff}')));
            }
        }
        Ok(None)
    }
}

/// Lyrics embedded in the file's tags (USLT, LYRICS, ©lyr...).
#[derive(Default)]
pub struct EmbeddedLyricsProvider;

impl LyricsProvider for EmbeddedLyricsProvider {
    fn name(&self) -> &'static str {
        "Tags"
    }

    fn find(&self, track: &Track) -> Result<Option<Lyrics>> {
        let Some(file) = tags::open(&track.path, false) else {
            return Ok(None);
        };
        Ok(file
            .tags()
            .iter()
            .find_map(|t| t.get_string(ItemKey::Lyrics).or_else(|| t.get_string(ItemKey::UnsyncLyrics)))
            .and_then(Lyrics::parse))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sidecar_lrc_with_bom() {
        let dir = std::env::temp_dir().join(format!("sonusitory-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("song.mp3");
        std::fs::write(dir.join("song.lrc"), "\u{feff}[00:02.00]hola").unwrap();
        let track = Track { path: audio, ..Default::default() };
        let lyrics = SidecarLrcProvider.find(&track).unwrap().unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(lyrics.to_lrc(), "[00:02.00]hola");
    }
}
