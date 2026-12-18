use crate::{AUDIO_EXTENSIONS, tags};
use lofty::prelude::*;
use sonusitory_domain::ports::LibraryScanner;
use sonusitory_domain::{AudioFormat, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Scans folders reading tags with lofty, in parallel.
const MAX_SCAN_WORKERS: usize = 4;

#[derive(Default)]
pub struct TagScanner;

impl LibraryScanner for TagScanner {
    fn scan(&self, roots: &[PathBuf], progress: &dyn Fn(usize, usize)) -> Vec<Track> {
        let files: Vec<PathBuf> = roots
            .iter()
            .flat_map(|root| walkdir::WalkDir::new(root).follow_links(true))
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path().to_path_buf())
            .filter(|path| is_audio(path))
            .collect();

        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let tracks = Mutex::new(Vec::with_capacity(files.len()));
        // Few threads: scanning is I/O-bound and must not compete with reading the playing track.
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(MAX_SCAN_WORKERS);

        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                            if let Some(track) = read_track(path) {
                                tracks.lock().unwrap().push(track);
                            }
                            done.fetch_add(1, Ordering::Relaxed);
                        }
                    })
                })
                .collect();
            while !handles.iter().all(|h| h.is_finished()) {
                progress(done.load(Ordering::Relaxed), files.len());
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        progress(files.len(), files.len());
        tracks.into_inner().unwrap()
    }

    fn read(&self, path: &Path) -> Option<Track> {
        is_audio(path).then(|| read_track(path)).flatten()
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(e)))
}

fn read_track(path: &Path) -> Option<Track> {
    Some(track_from(path, &tags::open(path, false)?))
}

/// Track built from an already open file (reused by the cover reader).
pub(crate) fn track_from(path: &Path, file: &lofty::file::TaggedFile) -> Track {
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let props = file.properties();
    let text = |value: Option<std::borrow::Cow<'_, str>>| value.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    Track {
        path: path.to_path_buf(),
        title: text(tag.and_then(|t| t.title())).unwrap_or(stem),
        artist: text(tag.and_then(|t| t.artist())).unwrap_or_else(|| UNKNOWN_ARTIST.into()),
        album: text(tag.and_then(|t| t.album())).unwrap_or_else(|| UNKNOWN_ALBUM.into()),
        album_artist: tag.and_then(|t| t.get_string(ItemKey::AlbumArtist)).map(str::trim).unwrap_or_default().to_string(),
        genre: text(tag.and_then(|t| t.genre())).unwrap_or_default(),
        year: tag.and_then(|t| t.date()).map(|d| d.year as u32),
        track_number: tag.and_then(|t| t.track()),
        disc_number: tag.and_then(|t| t.disk()),
        duration: props.duration(),
        format: AudioFormat {
            sample_rate: props.sample_rate(),
            bit_depth: props.bit_depth(),
            bitrate_kbps: props.audio_bitrate().or(props.overall_bitrate()),
            channels: props.channels(),
        },
        modified: std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_audio_extensions_are_scanned() {
        for audio in ["a.mp3", "b.FLAC", "c.wav", "d.m4a", "e.aac", "f.opus", "g.ogg", "h.aiff"] {
            assert!(is_audio(Path::new(audio)), "{audio}");
        }
        for other in ["video.mp4", "clip.webm", "movie.mkv", "x.mka", "cover.jpg", "letra.lrc", "noext"] {
            assert!(!is_audio(Path::new(other)), "{other}");
        }
    }
}
