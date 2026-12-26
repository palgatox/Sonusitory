use serde::{Deserialize, Serialize};
use sonusitory_domain::ports::{LibraryScanner, LibraryStore, ScanMode};
use sonusitory_domain::{Track, UNKNOWN_GENRE};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Album {
    pub title: String,
    pub artist: String,
    pub year: Option<u32>,
    /// Indices into `Library::tracks`, sorted by disc and track number.
    pub tracks: Vec<usize>,
    /// Most recent modification among its tracks.
    pub modified: u64,
}

#[derive(Debug, Clone)]
pub struct Artist {
    pub name: String,
    /// Indices into `Library::albums`.
    pub albums: Vec<usize>,
    pub track_count: usize,
}

#[derive(Debug, Clone)]
pub struct Genre {
    pub name: String,
    /// Indices into `Library::tracks`.
    pub tracks: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AlbumSort {
    #[default]
    Title,
    Artist,
    Year,
    Added,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TrackSort {
    #[default]
    Title,
    Artist,
    Album,
    Year,
    Added,
    Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ArtistSort {
    #[default]
    Name,
    TrackCount,
}

/// In-memory library index, grouped by album, artist and genre.
#[derive(Debug, Default, Clone)]
pub struct Library {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub genres: Vec<Genre>,
    by_path: HashMap<PathBuf, usize>,
    /// Album index of each track.
    album_of: Vec<usize>,
    /// Last result of `all_tracks_sorted`.
    sorted: RefCell<Option<SortedTracks>>,
}

type SortedTracks = ((TrackSort, bool), Arc<[Track]>);

impl Library {
    pub fn from_tracks(mut tracks: Vec<Track>) -> Self {
        crate::discs::infer(&mut tracks);
        tracks.sort_by_cached_key(|t| {
            (t.album_owner().to_lowercase(), t.album.to_lowercase(), t.disc(), t.track_number.unwrap_or(u32::MAX), t.title.to_lowercase())
        });

        let mut album_map: BTreeMap<(String, String), Album> = BTreeMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let album = album_map.entry((t.album.to_lowercase(), t.album_owner().to_lowercase())).or_insert_with(|| Album {
                title: t.album.clone(),
                artist: t.album_owner().to_string(),
                year: t.year,
                tracks: Vec::new(),
                modified: 0,
            });
            album.tracks.push(i);
            album.modified = album.modified.max(t.modified);
            album.year = album.year.or(t.year);
        }
        let albums: Vec<Album> = album_map.into_values().collect();

        let mut album_of = vec![0; tracks.len()];
        let mut artist_map: BTreeMap<String, Artist> = BTreeMap::new();
        for (a, album) in albums.iter().enumerate() {
            for &t in &album.tracks {
                album_of[t] = a;
            }
            let artist = artist_map.entry(album.artist.to_lowercase()).or_insert_with(|| Artist {
                name: album.artist.clone(),
                albums: Vec::new(),
                track_count: 0,
            });
            artist.albums.push(a);
            artist.track_count += album.tracks.len();
        }

        let mut genre_map: BTreeMap<String, Genre> = BTreeMap::new();
        for (i, t) in tracks.iter().enumerate() {
            let name = if t.genre.is_empty() { UNKNOWN_GENRE } else { t.genre.as_str() };
            let genre = genre_map.entry(name.to_lowercase()).or_insert_with(|| Genre { name: name.to_string(), tracks: Vec::new() });
            // Prefer the capitalized variant ("Rock" over "rock").
            if genre.name.starts_with(char::is_lowercase) {
                genre.name = name.to_string();
            }
            genre.tracks.push(i);
        }

        let by_path = tracks.iter().enumerate().map(|(i, t)| (t.path.clone(), i)).collect();
        Self {
            tracks,
            albums,
            artists: artist_map.into_values().collect(),
            genres: genre_map.into_values().collect(),
            by_path,
            album_of,
            sorted: RefCell::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn track_index(&self, path: &Path) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// Album the track at `path` belongs to.
    pub fn album_of(&self, path: &Path) -> Option<usize> {
        self.track_index(path).map(|i| self.album_of[i])
    }

    pub fn artist_named(&self, name: &str) -> Option<usize> {
        let lower = name.to_lowercase();
        self.artists.iter().position(|a| a.name.to_lowercase() == lower)
    }

    /// Resolves paths (e.g. from a playlist) to existing tracks, keeping their order.
    pub fn resolve(&self, paths: &[PathBuf]) -> Vec<Track> {
        paths.iter().filter_map(|p| self.track_index(p)).map(|i| self.tracks[i].clone()).collect()
    }

    pub fn album_tracks(&self, album: usize) -> Vec<Track> {
        self.albums[album].tracks.iter().map(|&i| self.tracks[i].clone()).collect()
    }

    pub fn artist_tracks(&self, artist: usize) -> Vec<Track> {
        self.artists[artist].albums.iter().flat_map(|&a| self.album_tracks(a)).collect()
    }

    pub fn genre_tracks(&self, genre: usize) -> Vec<Track> {
        self.genres[genre].tracks.iter().map(|&i| self.tracks[i].clone()).collect()
    }

    pub fn albums_sorted(&self, sort: AlbumSort, ascending: bool, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut out: Vec<usize> = (0..self.albums.len())
            .filter(|&i| q.is_empty() || contains(&self.albums[i].title, &q) || contains(&self.albums[i].artist, &q))
            .collect();
        out.sort_by(|&a, &b| {
            let (x, y) = (&self.albums[a], &self.albums[b]);
            let primary = match sort {
                AlbumSort::Title => cmp_text(&x.title, &y.title),
                AlbumSort::Artist => cmp_text(&x.artist, &y.artist),
                AlbumSort::Year => x.year.cmp(&y.year),
                AlbumSort::Added => x.modified.cmp(&y.modified),
            };
            directed(primary, ascending).then_with(|| cmp_text(&x.title, &y.title))
        });
        out
    }

    /// Albums grouped by artist (alphabetical by artist, then by year and title).
    /// Each group: (artist name, album indices).
    pub fn albums_by_artist(&self, ascending: bool) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (index, album) in self.albums.iter().enumerate() {
            match groups.iter_mut().find(|(name, _)| name.to_lowercase() == album.artist.to_lowercase()) {
                Some((_, albums)) => albums.push(index),
                None => groups.push((album.artist.clone(), vec![index])),
            }
        }
        groups.sort_by(|a, b| directed(cmp_text(&a.0, &b.0), ascending));
        for (_, albums) in &mut groups {
            albums.sort_by(|&a, &b| {
                let (x, y) = (&self.albums[a], &self.albums[b]);
                x.year.cmp(&y.year).then_with(|| cmp_text(&x.title, &y.title))
            });
        }
        groups
    }

    pub fn tracks_sorted(&self, sort: TrackSort, ascending: bool, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut out: Vec<usize> = (0..self.tracks.len()).filter(|&i| q.is_empty() || self.tracks[i].matches(&q)).collect();
        out.sort_by(|&a, &b| {
            let (x, y) = (&self.tracks[a], &self.tracks[b]);
            let primary = match sort {
                TrackSort::Title => cmp_text(&x.title, &y.title),
                TrackSort::Artist => cmp_text(&x.artist, &y.artist),
                TrackSort::Album => cmp_text(&x.album, &y.album).then(x.disc().cmp(&y.disc())).then(x.track_number.cmp(&y.track_number)),
                TrackSort::Year => x.year.cmp(&y.year),
                TrackSort::Added => x.modified.cmp(&y.modified),
                TrackSort::Duration => x.duration.cmp(&y.duration),
            };
            directed(primary, ascending).then_with(|| cmp_text(&x.title, &y.title))
        });
        out
    }

    /// Every track in order. Remembers the last one: the song table asks for it on each frame,
    /// and sorting a big library takes longer than drawing it.
    pub fn all_tracks_sorted(&self, sort: TrackSort, ascending: bool) -> Arc<[Track]> {
        let mut sorted = self.sorted.borrow_mut();
        match &*sorted {
            Some((order, tracks)) if *order == (sort, ascending) => tracks.clone(),
            _ => {
                let tracks: Arc<[Track]> = self.tracks_sorted(sort, ascending, "").into_iter().map(|i| self.tracks[i].clone()).collect();
                *sorted = Some(((sort, ascending), tracks.clone()));
                tracks
            }
        }
    }

    pub fn artists_sorted(&self, sort: ArtistSort, ascending: bool, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut out: Vec<usize> = (0..self.artists.len()).filter(|&i| q.is_empty() || contains(&self.artists[i].name, &q)).collect();
        out.sort_by(|&a, &b| {
            let (x, y) = (&self.artists[a], &self.artists[b]);
            let primary = match sort {
                ArtistSort::Name => cmp_text(&x.name, &y.name),
                ArtistSort::TrackCount => x.track_count.cmp(&y.track_count),
            };
            directed(primary, ascending).then_with(|| cmp_text(&x.name, &y.name))
        });
        out
    }

    pub fn genres_matching(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        (0..self.genres.len()).filter(|&i| q.is_empty() || contains(&self.genres[i].name, &q)).collect()
    }
}

fn contains(text: &str, query_lower: &str) -> bool {
    text.to_lowercase().contains(query_lower)
}

fn cmp_text(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

fn directed(ordering: Ordering, ascending: bool) -> Ordering {
    if ascending { ordering } else { ordering.reverse() }
}

/// Loads and rescans the library through the injected ports.
pub struct LibraryService {
    scanner: Box<dyn LibraryScanner>,
    store: Box<dyn LibraryStore>,
}

impl LibraryService {
    pub fn new(scanner: Box<dyn LibraryScanner>, store: Box<dyn LibraryStore>) -> Self {
        Self { scanner, store }
    }

    pub fn load_cached(&self) -> Library {
        Library::from_tracks(self.store.load())
    }

    pub fn rescan(&self, roots: &[PathBuf], mode: ScanMode, progress: &dyn Fn(usize, usize)) -> Option<Library> {
        // Use raw tags, before Library::from_tracks infers disc numbers.
        let tracks = self.scanner.scan(roots, mode, self.store.load(), progress)?;
        if let Err(e) = self.store.save(&tracks) {
            eprintln!("couldn't save the library: {e}");
        }
        Some(Library::from_tracks(tracks))
    }

    /// Reads a loose file (outside the library).
    pub fn read_file(&self, path: &Path) -> Option<Track> {
        self.scanner.read(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(title: &str, artist: &str, album: &str, no: u32, genre: &str, modified: u64) -> Track {
        Track {
            path: title.into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            genre: genre.into(),
            track_number: Some(no),
            modified,
            ..Default::default()
        }
    }

    fn lib() -> Library {
        Library::from_tracks(vec![
            t("B", "X", "One", 2, "Rock", 5),
            t("A", "X", "One", 1, "rock", 1),
            t("C", "Y", "Two", 1, "", 9),
            t("D", "X", "Three", 1, "Jazz", 3),
        ])
    }

    #[test]
    fn groups_albums_artists_and_genres() {
        let lib = lib();
        assert_eq!(lib.albums.len(), 3);
        let one = lib.albums.iter().position(|a| a.title == "One").unwrap();
        let titles: Vec<_> = lib.album_tracks(one).into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["A", "B"]);
        let x = lib.artists.iter().find(|a| a.name == "X").unwrap();
        assert_eq!((x.albums.len(), x.track_count), (2, 3));
        let genres: Vec<_> = lib.genres.iter().map(|g| (g.name.as_str(), g.tracks.len())).collect();
        assert_eq!(genres, [("Jazz", 1), ("Rock", 2), (UNKNOWN_GENRE, 1)], "case-insensitive grouping");
        assert_eq!(lib.album_of(Path::new("B")), Some(one));
    }

    #[test]
    fn albums_grouped_by_artist() {
        let mut tracks = vec![t("A", "X", "Late", 1, "", 0), t("B", "y", "Only", 1, "", 0), t("C", "X", "Early", 1, "", 0)];
        tracks[0].year = Some(2010);
        tracks[2].year = Some(2001);
        let lib = Library::from_tracks(tracks);
        let names = |groups: &[(String, Vec<usize>)]| {
            groups.iter().map(|(n, a)| (n.clone(), a.iter().map(|&i| lib.albums[i].title.clone()).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        assert_eq!(
            names(&lib.albums_by_artist(true)),
            [("X".to_string(), vec!["Early".to_string(), "Late".to_string()]), ("y".to_string(), vec!["Only".to_string()])]
        );
        assert_eq!(lib.albums_by_artist(false)[0].0, "y", "descending reverses artists only");
    }

    #[test]
    fn remembered_order_follows_the_sort() {
        let lib = lib();
        let titles = |ascending| lib.all_tracks_sorted(TrackSort::Title, ascending).iter().map(|t| t.title.clone()).collect::<Vec<_>>();
        let first = lib.all_tracks_sorted(TrackSort::Title, true);
        assert!(Arc::ptr_eq(&first, &lib.all_tracks_sorted(TrackSort::Title, true)), "not sorted again");
        let mut descending = titles(false);
        descending.reverse();
        assert_eq!(descending, titles(true), "a new order replaces the remembered one");
    }

    #[test]
    fn sorting_and_search() {
        let lib = lib();
        let newest: Vec<_> = lib.albums_sorted(AlbumSort::Added, false, "").into_iter().map(|i| lib.albums[i].title.as_str()).collect();
        assert_eq!(newest, ["Two", "One", "Three"]);
        let by_duration_desc = lib.tracks_sorted(TrackSort::Title, false, "");
        assert_eq!(lib.tracks[by_duration_desc[0]].title, "D");
        assert_eq!(lib.tracks_sorted(TrackSort::Title, true, "jazz").len(), 1, "search includes genre");
        let resolved = lib.resolve(&["C".into(), "missing".into(), "A".into()]);
        assert_eq!(resolved.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["C", "A"]);
    }
}
