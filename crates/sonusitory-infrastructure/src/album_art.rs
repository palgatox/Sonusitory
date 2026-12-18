use crate::json_file;
use crate::lyrics_cache::fnv1a;
use sonusitory_domain::Result;
use sonusitory_domain::ports::AlbumArtStore;
use std::path::PathBuf;

/// Automatic search version stored in every `.none` marker: bumping it (e.g.
/// when title normalization improves) retries the albums that weren't found.
const SEARCH_VERSION: &[u8] = b"2";
/// "The user doesn't want it" marker: valid for every version.
const DECLINED: &[u8] = b"declined";

/// Downloaded covers in their own folder (music files are never touched).
/// `<hash>.img` = cover; `<hash>.none` = searched and there was none.
#[derive(Clone)]
pub struct FileAlbumArtStore {
    dir: PathBuf,
}

impl FileAlbumArtStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, album_key: &str, extension: &str) -> PathBuf {
        self.dir.join(format!("{:016x}.{extension}", fnv1a(album_key.as_bytes())))
    }
}

impl AlbumArtStore for FileAlbumArtStore {
    fn get(&self, album_key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.file(album_key, "img")).ok()
    }

    fn put(&self, album_key: &str, image: &[u8]) -> Result<()> {
        let _ = std::fs::remove_file(self.file(album_key, "none"));
        json_file::write_bytes(&self.file(album_key, "img"), image)
    }

    fn remove(&self, album_key: &str) {
        let _ = std::fs::remove_file(self.file(album_key, "img"));
    }

    fn mark_not_found(&self, album_key: &str) {
        let _ = json_file::write_bytes(&self.file(album_key, "none"), SEARCH_VERSION);
    }

    fn decline(&self, album_key: &str) {
        let _ = json_file::write_bytes(&self.file(album_key, "none"), DECLINED);
    }

    fn searched(&self, album_key: &str) -> bool {
        self.file(album_key, "img").exists()
            || std::fs::read(self.file(album_key, "none")).is_ok_and(|v| v == SEARCH_VERSION || v == DECLINED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_and_remembers_searches() {
        let dir = std::env::temp_dir().join(format!("sonusitory-album-art-{}", std::process::id()));
        let store = FileAlbumArtStore::new(dir.clone());
        assert!(!store.searched("queen|a night at the opera"));
        json_file::write_bytes(&store.file("queen|a night at the opera", "none"), b"").unwrap();
        assert!(!store.searched("queen|a night at the opera"), "marker from an older version: retried");
        store.mark_not_found("queen|a night at the opera");
        assert!(store.searched("queen|a night at the opera") && store.get("queen|a night at the opera").is_none());
        store.put("queen|a night at the opera", b"jpeg").unwrap();
        assert_eq!(store.get("queen|a night at the opera").as_deref(), Some(&b"jpeg"[..]));
        store.remove("queen|a night at the opera");
        store.decline("queen|a night at the opera");
        assert!(store.get("queen|a night at the opera").is_none() && store.searched("queen|a night at the opera"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
