use crate::album_art::FileAlbumArtStore;
use crate::{scanner, tags};
use lofty::picture::PictureType;
use lofty::prelude::*;
use sonusitory_domain::ports::{AlbumArtStore, ArtworkProvider};
use std::path::{Path, PathBuf};

/// Folder image names, by priority (any case, any image extension).
const FOLDER_IMAGES: &[&str] = &["cover", "folder", "front", "albumart", "album"];

/// Downloaded cover (chosen by the user or found online); otherwise the one embedded
/// in the tags; otherwise an image from the folder.
pub struct TagArtworkProvider {
    downloaded: FileAlbumArtStore,
}

impl TagArtworkProvider {
    pub fn new(downloaded: FileAlbumArtStore) -> Self {
        Self { downloaded }
    }
}

impl ArtworkProvider for TagArtworkProvider {
    fn artwork(&self, track_path: &Path) -> Option<Vec<u8>> {
        // Loose images (custom playlist covers) are read as they are.
        if is_image(track_path) {
            return std::fs::read(track_path).ok();
        }
        let file = tags::open(track_path, true);
        let downloaded = file.as_ref().and_then(|f| self.downloaded.get(&scanner::track_from(track_path, f).album_key()));
        downloaded.or_else(|| file.as_ref().and_then(embedded)).or_else(|| {
            let entries = std::fs::read_dir(track_path.parent()?).ok()?;
            std::fs::read(folder_cover(entries.filter_map(|e| e.ok()).map(|e| e.path()))?).ok()
        })
    }
}

/// Image extensions accepted as covers.
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];

pub fn is_image(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|k| k.eq_ignore_ascii_case(e)))
}

/// Best cover among a folder's files: a known name, or Windows Media Player's `AlbumArt_{…}_Large`.
fn folder_cover(files: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let rank = |path: &PathBuf| {
        let stem = path.file_stem()?.to_str()?.to_lowercase();
        FOLDER_IMAGES
            .iter()
            .position(|name| stem == *name)
            .or_else(|| (stem.starts_with("albumart_") && stem.ends_with("_large")).then_some(FOLDER_IMAGES.len()))
    };
    files.filter(|p| is_image(p)).filter_map(|p| Some((rank(&p)?, p))).min_by_key(|(r, _)| *r).map(|(_, p)| p)
}

fn embedded(file: &lofty::file::TaggedFile) -> Option<Vec<u8>> {
    let pictures: Vec<_> = file.tags().iter().flat_map(|t| t.pictures()).collect();
    pictures.iter().find(|p| p.pic_type() == PictureType::CoverFront).or(pictures.first()).map(|p| p.data().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(names: &[&str]) -> Option<String> {
        folder_cover(names.iter().map(PathBuf::from)).map(|p| p.display().to_string())
    }

    #[test]
    fn finds_folder_covers_by_name_case_and_extension() {
        assert_eq!(pick(&["01.flac", "AlbumArt.jpg"]).as_deref(), Some("AlbumArt.jpg"));
        assert_eq!(pick(&["Front.JPEG", "COVER.jpeg"]).as_deref(), Some("COVER.jpeg"), "cover wins over front");
        assert_eq!(pick(&["AlbumArtSmall.jpg", "AlbumArt_{1A2B}_Large.jpg"]).as_deref(), Some("AlbumArt_{1A2B}_Large.jpg"));
        assert_eq!(pick(&["cover.txt", "back.jpg", "cd.png"]), None);
    }
}
