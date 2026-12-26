use crate::{AUDIO_EXTENSIONS, tags};
use lofty::prelude::*;
use sonusitory_domain::ports::{LibraryScanner, ScanMode};
use sonusitory_domain::{AudioFormat, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Scans folders reading tags with lofty, in parallel.
const MAX_SCAN_WORKERS: usize = 4;

#[derive(Default)]
pub struct TagScanner;

impl LibraryScanner for TagScanner {
    fn scan(&self, roots: &[PathBuf], mode: ScanMode, cached: Vec<Track>, progress: &dyn Fn(usize, usize)) -> Option<Vec<Track>> {
        let original_len = cached.len();
        let mut old: HashMap<_, _> = cached.into_iter().map(|t| (t.path.clone(), t)).collect();
        let mut tracks = Vec::with_capacity(original_len);
        let mut files = Vec::new();
        let mut seen = HashSet::new();
        let mut unavailable = HashSet::new();
        let mut targets = roots.to_vec();
        if let ScanMode::Changed(paths) = &mode {
            targets = paths.iter().filter(|p| roots.iter().any(|r| p.starts_with(r))).cloned().collect();
            // A deleted child is different from a disconnected music drive.
            unavailable.extend(roots.iter().filter(|r| !r.is_dir()).cloned());
        }
        for target in targets {
            for result in walkdir::WalkDir::new(&target).follow_links(true) {
                let entry = match result {
                    Ok(entry) => entry,
                    Err(error) => {
                        let path = error.path().unwrap_or(&target);
                        let missing = error.io_error().is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound);
                        if !missing || roots.iter().any(|r| r == path) {
                            unavailable.insert(path.to_owned());
                        }
                        continue;
                    }
                };
                if !entry.file_type().is_file() || !is_audio(entry.path()) || !seen.insert(entry.path().to_owned()) {
                    continue;
                }
                let path = entry.path();
                let metadata = entry.metadata().ok();
                // An empty file may still be waiting for its first write.
                let empty = metadata.as_ref().is_some_and(|m| m.len() == 0);
                let unchanged = !matches!(mode, ScanMode::Full)
                    && old.get(path).is_some_and(|t| {
                        t.file_size.is_some()
                            && metadata.is_some_and(|m| stamp(m.modified(), m.len()) == (t.modified, t.modified_nanos, t.file_size))
                    });
                if empty || unchanged {
                    if let Some(track) = old.remove(path) {
                        tracks.push(track);
                    }
                } else {
                    files.push(entry.into_path());
                }
            }
        }
        old.retain(|path, track| {
            if seen.contains(path) {
                return true;
            }
            let untouched = matches!(&mode, ScanMode::Changed(paths) if !path.ancestors().any(|p| paths.contains(p)));
            if untouched || path.ancestors().any(|p| unavailable.contains(p)) {
                tracks.push(std::mem::take(track));
            }
            false
        });
        if files.is_empty() {
            return (tracks.len() != original_len || matches!(mode, ScanMode::Full)).then_some(tracks);
        }
        progress(0, files.len());
        let next = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let tracks = Mutex::new(tracks);
        // Few threads: scanning is I/O-bound and must not compete with reading the playing track.
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).min(MAX_SCAN_WORKERS);

        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                            if let Some(track) = read_track(path).or_else(|| old.get(path).cloned()) {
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
        Some(tracks.into_inner().unwrap())
    }

    fn read(&self, path: &Path) -> Option<Track> {
        is_audio(path).then(|| read_track(path)).flatten()
    }
}

pub(crate) fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(e)))
}

fn stamp(modified: std::io::Result<std::time::SystemTime>, len: u64) -> (u64, u32, Option<u64>) {
    modified
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0, None), |d| (d.as_secs(), d.subsec_nanos(), Some(len)))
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

    let (modified, modified_nanos, file_size) = std::fs::metadata(path).map(|m| stamp(m.modified(), m.len())).unwrap_or_default();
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
        modified,
        modified_nanos,
        file_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_scan_tracks_changes_and_keeps_offline_roots() {
        let root = std::env::temp_dir().join(format!("sonusitory-scan-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let roots = std::slice::from_ref(&root);
        let a = root.join("first.wav");
        let b = root.join("second.wav");
        let c = root.join("renamed.wav");
        let wav = [
            82, 73, 70, 70, 44, 0, 0, 0, 87, 65, 86, 69, 102, 109, 116, 32, 16, 0, 0, 0, 1, 0, 1, 0, 64, 31, 0, 0, 64, 31, 0, 0, 1, 0, 8,
            0, 100, 97, 116, 97, 8, 0, 0, 0, 128, 128, 128, 128, 128, 128, 128, 128,
        ];
        let scan = |mode, cached, expected| {
            let total = std::cell::Cell::new(0);
            let result = TagScanner.scan(roots, mode, cached, &|_, n| total.set(n));
            assert_eq!(total.get(), expected);
            result
        };
        std::fs::write(&a, wav).unwrap();
        let tracks = scan(ScanMode::Check, vec![], 1).unwrap();
        assert_eq!(tracks.len(), 1);
        assert!(scan(ScanMode::Check, tracks.clone(), 0).is_none());
        std::fs::write(&b, []).unwrap();
        assert!(scan(ScanMode::Check, tracks.clone(), 0).is_none());
        std::fs::write(&b, wav).unwrap();
        let mut tracks = scan(ScanMode::Check, tracks, 1).unwrap();
        assert_eq!(tracks.len(), 2);
        tracks[0].modified_nanos ^= 1;
        let mut tracks = scan(ScanMode::Check, tracks, 1).unwrap();
        tracks[0].file_size = None;
        let tracks = scan(ScanMode::Check, tracks, 1).unwrap();
        std::fs::rename(&b, &c).unwrap();
        let tracks = scan(ScanMode::Changed(HashSet::from([b, c.clone()])), tracks, 1).unwrap();
        assert!(tracks.iter().any(|t| t.title == "renamed"));
        let tracks = scan(ScanMode::Full, tracks, 2).unwrap();
        std::fs::remove_file(&c).unwrap();
        let tracks = scan(ScanMode::Changed(HashSet::from([c])), tracks, 0).unwrap();
        assert_eq!(tracks.len(), 1);
        std::fs::remove_file(a).unwrap();
        std::fs::remove_dir(&root).unwrap();
        assert!(scan(ScanMode::Check, tracks.clone(), 0).is_none());
        assert!(TagScanner.scan(&[], ScanMode::Check, tracks, &|_, _| {}).unwrap().is_empty());
    }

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
