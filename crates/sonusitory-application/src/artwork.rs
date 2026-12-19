use sonusitory_domain::ports::{AlbumArtStore, ArtworkCandidate, ArtworkSearch};
use sonusitory_domain::{Result, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST};

/// Values the scanner uses when tags are missing: no point searching for them online.
const UNKNOWN: [&str; 2] = [UNKNOWN_ALBUM, UNKNOWN_ARTIST];

/// Online covers: manual search (pick among candidates) and automatic search for
/// albums without a cover. Downloads are kept for good in `store`.
pub struct ArtworkService {
    search: Box<dyn ArtworkSearch>,
    store: Box<dyn AlbumArtStore>,
}

impl ArtworkService {
    pub fn new(search: Box<dyn ArtworkSearch>, store: Box<dyn AlbumArtStore>) -> Self {
        Self { search, store }
    }

    pub fn candidates(&self, track: &Track) -> Result<Vec<ArtworkCandidate>> {
        self.search.search(track.album_owner(), search_title(&track.album))
    }

    pub fn download(&self, url: &str) -> Result<Vec<u8>> {
        self.search.download(url)
    }

    /// Saves the chosen cover for the album of `track`.
    pub fn choose(&self, track: &Track, candidate: &ArtworkCandidate) -> Result<()> {
        self.store.put(&track.album_key(), &self.search.download(&candidate.image_url)?)
    }

    /// Goes back to the file's cover (or none) and stops searching for it automatically.
    pub fn reset(&self, track: &Track) {
        self.store.remove(&track.album_key());
        self.store.decline(&track.album_key());
    }

    pub fn has_downloaded(&self, track: &Track) -> bool {
        self.store.get(&track.album_key()).is_some()
    }

    /// Worth searching automatically? (known tags and never searched).
    pub fn should_fetch(&self, track: &Track) -> bool {
        is_tagged(track) && !self.store.searched(&track.album_key())
    }

    /// Public URL of the album's online cover, with the same match rule as the automatic search.
    pub fn cover_url(&self, track: &Track) -> Result<Option<String>> {
        if !is_tagged(track) {
            return Ok(None);
        }
        Ok(self.candidates(track)?.into_iter().find(|c| matches(c, track)).map(|c| c.image_url))
    }

    /// Automatic search: only accepts an album and artist match, so another record's
    /// cover is never used. `Ok(true)` if one was saved.
    pub fn fetch_missing(&self, track: &Track) -> Result<bool> {
        let candidates = self.candidates(track)?;
        let Some(best) = candidates.iter().find(|c| matches(c, track)) else {
            self.store.mark_not_found(&track.album_key());
            return Ok(false);
        };
        self.choose(track, best)?;
        Ok(true)
    }
}

fn is_tagged(track: &Track) -> bool {
    !UNKNOWN.contains(&track.album.as_str()) && !UNKNOWN.contains(&track.album_owner())
}

fn matches(candidate: &ArtworkCandidate, track: &Track) -> bool {
    normalize(&candidate.title) == normalize(&track.album) && normalize(&candidate.artist) == normalize(track.album_owner())
}

/// Title without bracketed suffixes ("(Remastered 2011)", "[Deluxe]",
/// "(Japan, BVCP-21552)"): editions and catalog numbers that services don't use.
/// A title that starts with a bracket ("(What's the Story) Morning Glory?") stays whole.
pub fn search_title(album: &str) -> &str {
    let base = album.split(['(', '[']).next().unwrap_or(album).trim();
    if base.is_empty() { album } else { base }
}

/// Lowercase, letters and digits only, no edition suffixes.
fn normalize(text: &str) -> String {
    search_title(text).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(title: &str, artist: &str) -> ArtworkCandidate {
        ArtworkCandidate { id: 1, title: title.into(), artist: artist.into(), thumbnail_url: String::new(), image_url: String::new() }
    }

    fn track(album: &str, artist: &str) -> Track {
        Track { album: album.into(), artist: artist.into(), ..Default::default() }
    }

    #[test]
    fn matches_ignoring_case_punctuation_and_edition() {
        let t = track("A Night at the Opera", "Queen");
        assert!(matches(&candidate("A Night At The Opera (2011 Remaster)", "QUEEN"), &t));
        assert!(matches(&candidate("A Night at the Opera [Deluxe]", "Queen"), &t));
        assert!(!matches(&candidate("A Day at the Races", "Queen"), &t), "another record");
        assert!(!matches(&candidate("A Night at the Opera", "Tribute Band"), &t), "another artist");
        assert!(matches(&candidate("Pokémon", "Él"), &track("pokémon", "él")), "accents");
        assert!(!matches(&candidate("(What's the Story) Morning Glory?", "Oasis"), &track("(Untitled)", "Oasis")));
    }

    #[test]
    fn search_title_drops_edition_and_catalog_suffixes() {
        assert_eq!(
            search_title("Echoes, Silence, Patience & Grace (Japan, BVCP-21552 (88697-15501-2))"),
            "Echoes, Silence, Patience & Grace"
        );
        assert_eq!(search_title("Nevermind [Deluxe]"), "Nevermind");
        assert_eq!(search_title("(What's the Story) Morning Glory?"), "(What's the Story) Morning Glory?");
    }
}
