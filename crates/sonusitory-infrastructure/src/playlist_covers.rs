//! Copies of the images chosen as playlist covers (in the app's data folder,
//! so they keep working if the original is moved or deleted).

use sonusitory_domain::{Error, Result};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct PlaylistCoverStore {
    dir: PathBuf,
}

impl PlaylistCoverStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// `true` if the image is already a copy managed by this store.
    pub fn owns(&self, path: &Path) -> bool {
        path.parent() == Some(self.dir.as_path())
    }

    /// Copies `source` as the cover of playlist `id` (unique name: invalidates texture caches).
    pub fn import(&self, id: u64, source: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.dir).map_err(Error::new)?;
        let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("img").to_lowercase();
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let target = self.dir.join(format!("playlist-{id}-{stamp}.{ext}"));
        std::fs::copy(source, &target).map_err(|e| Error::new(format!("{}: {e}", source.display())))?;
        Ok(target)
    }

    /// Deletes a managed copy (ignores foreign paths).
    pub fn discard(&self, path: &Path) {
        if self.owns(path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_copies_and_discard_only_touches_own_files() {
        let root = std::env::temp_dir().join(format!("sonusitory-covers-{}", std::process::id()));
        let source = root.join("foto.PNG");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&source, b"png").unwrap();
        let store = PlaylistCoverStore::new(root.join("covers"));

        let copy = store.import(7, &source).unwrap();
        assert!(store.owns(&copy) && !store.owns(&source));
        assert!(copy.file_name().unwrap().to_string_lossy().starts_with("playlist-7-"));
        assert_eq!(copy.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&copy).unwrap(), b"png");

        store.discard(&source);
        assert!(source.exists(), "never deletes the user's original");
        store.discard(&copy);
        assert!(!copy.exists());
        std::fs::remove_dir_all(root).ok();
    }
}
