use serde::Deserialize;
use sonusitory_domain::ports::{ArtworkCandidate, ArtworkSearch};
use sonusitory_domain::{Error, Result};
use std::time::Duration;

const SEARCH_URL: &str = "https://api.deezer.com/search/album";
/// Same as with LRCLIB: identifies the client, with no user data.
const USER_AGENT: &str = concat!("Sonusitory/", env!("CARGO_PKG_VERSION"), " (desktop music player)");
const RESULTS: usize = 12;

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    data: Vec<Album>,
}

#[derive(Deserialize)]
struct Album {
    id: u64,
    title: String,
    artist: Artist,
    cover_medium: Option<String>,
    cover_xl: Option<String>,
}

#[derive(Deserialize)]
struct Artist {
    name: String,
}

/// Covers from Deezer's public API: free, no key, up to 1000×1000.
pub struct DeezerArtwork {
    agent: ureq::Agent,
}

impl Default for DeezerArtwork {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).user_agent(USER_AGENT).build().into();
        Self { agent }
    }
}

impl DeezerArtwork {
    fn query(&self, q: &str) -> Result<Vec<ArtworkCandidate>> {
        let page: Page = self.agent.get(SEARCH_URL).query("q", q).call().map_err(Error::new)?.body_mut().read_json().map_err(Error::new)?;
        Ok(page.data.into_iter().filter_map(Album::into_candidate).take(RESULTS).collect())
    }
}

impl Album {
    fn into_candidate(self) -> Option<ArtworkCandidate> {
        Some(ArtworkCandidate {
            id: self.id,
            title: self.title,
            artist: self.artist.name,
            thumbnail_url: self.cover_medium?,
            image_url: self.cover_xl?,
        })
    }
}

impl ArtworkSearch for DeezerArtwork {
    fn search(&self, artist: &str, album: &str) -> Result<Vec<ArtworkCandidate>> {
        let quote = |s: &str| s.replace('"', "");
        // Fielded search first (most precise); then the free one, which tolerates
        // tags spelled differently and gives more options to choose from.
        let mut found = self.query(&format!("artist:\"{}\" album:\"{}\"", quote(artist), quote(album)))?;
        for extra in self.query(&format!("{artist} {album}"))? {
            if found.len() < RESULTS && !found.iter().any(|c| c.id == extra.id) {
                found.push(extra);
            }
        }
        Ok(found)
    }

    fn download(&self, url: &str) -> Result<Vec<u8>> {
        let mut response = self.agent.get(url).call().map_err(Error::new)?;
        let bytes = response.body_mut().read_to_vec().map_err(Error::new)?;
        // What gets saved must be an image (JPEG or PNG), not an error page.
        if bytes.starts_with(&[0xFF, 0xD8]) || bytes.starts_with(b"\x89PNG") {
            Ok(bytes)
        } else {
            Err(Error::new(std::io::Error::other("the response is not an image")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_api_shape() {
        let json = r#"{"data":[{"id":7,"title":"A Night At The Opera","cover_medium":"m.jpg","cover_xl":"xl.jpg","artist":{"id":1,"name":"Queen"}},
            {"id":8,"title":"Sin portada","artist":{"name":"X"}}],"total":2}"#;
        let page: Page = serde_json::from_str(json).unwrap();
        let candidates: Vec<_> = page.data.into_iter().filter_map(Album::into_candidate).collect();
        assert_eq!(candidates.len(), 1, "albums without an image are dropped");
        assert_eq!((candidates[0].id, candidates[0].artist.as_str(), candidates[0].image_url.as_str()), (7, "Queen", "xl.jpg"));
    }

    /// Against the real API: `cargo test -p sonusitory-infrastructure -- --ignored`.
    #[test]
    #[ignore = "needs network"]
    fn finds_known_album() {
        let deezer = DeezerArtwork::default();
        let found = deezer.search("Queen", "A Night at the Opera").unwrap();
        assert!(!found.is_empty());
        assert!(deezer.download(&found[0].image_url).unwrap().len() > 10_000);
    }
}
