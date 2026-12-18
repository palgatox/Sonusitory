use serde::Serialize;
use serde::de::DeserializeOwned;
use sonusitory_domain::{Error, Result};
use std::path::Path;

/// Reads JSON; returns `None` if it doesn't exist or is corrupt.
pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).map_err(|e| eprintln!("{}: {e}", path.display())).ok()
}

/// Writes atomically (temp file + rename) so data isn't corrupted if the app closes midway.
pub fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_bytes(path, &serde_json::to_vec(value).map_err(Error::new)?)
}

pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(Error::new)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(Error::new)?;
    std::fs::rename(&tmp, path).map_err(Error::new)
}
