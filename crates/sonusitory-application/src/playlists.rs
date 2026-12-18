use sonusitory_domain::ports::PlaylistStore;
use sonusitory_domain::{Error, Playlist, PlaylistCover, Result};
use std::path::PathBuf;

/// Playlist CRUD; persists after every change.
pub struct PlaylistService {
    store: Box<dyn PlaylistStore>,
    playlists: Vec<Playlist>,
}

impl PlaylistService {
    pub fn new(store: Box<dyn PlaylistStore>) -> Self {
        let playlists = store.load();
        Self { store, playlists }
    }

    pub fn all(&self) -> &[Playlist] {
        &self.playlists
    }

    pub fn get(&self, id: u64) -> Option<&Playlist> {
        self.playlists.iter().find(|p| p.id == id)
    }

    pub fn create(&mut self, name: &str) -> Result<u64> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::new("the name can't be empty"));
        }
        let id = self.playlists.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.playlists.push(Playlist { id, name: name.to_string(), ..Default::default() });
        self.persist()?;
        Ok(id)
    }

    pub fn rename(&mut self, id: u64, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::new("the name can't be empty"));
        }
        self.find_mut(id)?.name = name.to_string();
        self.persist()
    }

    pub fn delete(&mut self, id: u64) -> Result<()> {
        self.playlists.retain(|p| p.id != id);
        self.persist()
    }

    /// Adds tracks, skipping those already present. Returns the ones actually added.
    pub fn add(&mut self, id: u64, paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
        let playlist = self.find_mut(id)?;
        let mut added = Vec::new();
        for path in paths {
            if !playlist.tracks.contains(&path) && !added.contains(&path) {
                added.push(path);
            }
        }
        playlist.tracks.extend(added.iter().cloned());
        self.persist()?;
        Ok(added)
    }

    /// Replaces (or removes, with `None`) the custom image. Returns the previous one.
    pub fn set_cover(&mut self, id: u64, cover: Option<PlaylistCover>) -> Result<Option<PlaylistCover>> {
        let previous = std::mem::replace(&mut self.find_mut(id)?.cover, cover);
        self.persist()?;
        Ok(previous)
    }

    pub fn remove_track(&mut self, id: u64, position: usize) -> Result<()> {
        let playlist = self.find_mut(id)?;
        if position < playlist.tracks.len() {
            playlist.tracks.remove(position);
        }
        self.persist()
    }

    /// Moves the track at `from` so it ends up at position `to` (indices after removing it).
    pub fn move_track(&mut self, id: u64, from: usize, to: usize) -> Result<()> {
        let tracks = &mut self.find_mut(id)?.tracks;
        if from >= tracks.len() || from == to {
            return Ok(());
        }
        let track = tracks.remove(from);
        tracks.insert(to.min(tracks.len()), track);
        self.persist()
    }

    fn find_mut(&mut self, id: u64) -> Result<&mut Playlist> {
        self.playlists.iter_mut().find(|p| p.id == id).ok_or_else(|| Error::new("the playlist doesn't exist"))
    }

    fn persist(&self) -> Result<()> {
        self.store.save(&self.playlists)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Mem(Arc<Mutex<Vec<Playlist>>>);
    impl PlaylistStore for Mem {
        fn load(&self) -> Vec<Playlist> {
            self.0.lock().unwrap().clone()
        }
        fn save(&self, p: &[Playlist]) -> Result<()> {
            *self.0.lock().unwrap() = p.to_vec();
            Ok(())
        }
    }

    #[test]
    fn crud_persists_and_dedupes() {
        let mem = Mem::default();
        let mut s = PlaylistService::new(Box::new(mem.clone()));
        assert!(s.create("  ").is_err());
        let id = s.create("Viaje").unwrap();
        assert_eq!(s.add(id, vec!["a".into(), "b".into(), "a".into()]).unwrap(), vec![PathBuf::from("a"), PathBuf::from("b")]);
        assert!(s.add(id, vec!["b".into()]).unwrap().is_empty());
        let cover = PlaylistCover { zoom: 2.0, ..PlaylistCover::new("img.png".into()) };
        assert_eq!(s.set_cover(id, Some(cover.clone())).unwrap(), None);
        assert_eq!(s.set_cover(id, None).unwrap(), Some(cover));
        s.rename(id, "Ruta").unwrap();
        s.remove_track(id, 0).unwrap();
        let reloaded = PlaylistService::new(Box::new(mem.clone()));
        let p = reloaded.get(id).unwrap();
        assert_eq!((p.name.as_str(), p.tracks.len()), ("Ruta", 1));
        s.add(id, vec!["x".into(), "y".into()]).unwrap();
        s.move_track(id, 2, 0).unwrap(); // third one to the top
        assert_eq!(s.get(id).unwrap().tracks, [PathBuf::from("y"), PathBuf::from("b"), PathBuf::from("x")]);
        s.move_track(id, 0, 9).unwrap(); // past the end: becomes last
        assert_eq!(s.get(id).unwrap().tracks.last(), Some(&PathBuf::from("y")));
        s.delete(id).unwrap();
        assert!(mem.load().is_empty());
    }
}
