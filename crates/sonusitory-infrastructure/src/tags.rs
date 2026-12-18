use lofty::config::ParseOptions;
use lofty::file::TaggedFile;
use lofty::probe::Probe;
use std::path::Path;

/// Opens a file with lofty. `cover_art = false` speeds up scanning.
pub fn open(path: &Path, cover_art: bool) -> Option<TaggedFile> {
    Probe::open(path).ok()?.options(ParseOptions::new().read_cover_art(cover_art)).guess_file_type().ok()?.read().ok()
}
