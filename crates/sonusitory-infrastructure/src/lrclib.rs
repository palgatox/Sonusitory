use serde::Deserialize;
use sonusitory_domain::ports::LyricsProvider;
use sonusitory_domain::{Error, Lyrics, Result, Track};
use std::time::Duration;

const BASE_URL: &str = "https://lrclib.net/api";
/// LRCLIB asks clients to identify themselves; no user data is included.
const USER_AGENT: &str = concat!("Sonusitory/", env!("CARGO_PKG_VERSION"), " (desktop music player)");
/// Duration tolerance when choosing among search results.
const DURATION_TOLERANCE_SECS: f64 = 5.0;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    duration: f64,
    #[serde(default)]
    instrumental: bool,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

impl Record {
    fn into_lyrics(self) -> Option<Lyrics> {
        if self.instrumental {
            return Some(Lyrics::Plain("♪ Instrumental ♪".into()));
        }
        self.synced_lyrics.as_deref().and_then(Lyrics::parse).or_else(|| self.plain_lyrics.as_deref().and_then(Lyrics::parse))
    }
}

/// Free online provider with no key: <https://lrclib.net>.
pub struct LrclibProvider {
    agent: ureq::Agent,
}

impl Default for LrclibProvider {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).user_agent(USER_AGENT).build().into();
        Self { agent }
    }
}

impl LrclibProvider {
    /// Exact match by artist, title, album and duration.
    fn get_exact(&self, track: &Track) -> Result<Option<Record>> {
        let response = self
            .agent
            .get(format!("{BASE_URL}/get"))
            .query("artist_name", &track.artist)
            .query("track_name", &track.title)
            .query("album_name", &track.album)
            .query("duration", track.duration.as_secs().to_string())
            .call();
        match response {
            Ok(mut r) => r.body_mut().read_json().map(Some).map_err(Error::new),
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(e) => Err(Error::new(e)),
        }
    }

    /// Fuzzy search; picks the result with the closest duration.
    fn search(&self, track: &Track) -> Result<Option<Record>> {
        let records: Vec<Record> = self
            .agent
            .get(format!("{BASE_URL}/search"))
            .query("artist_name", &track.artist)
            .query("track_name", &track.title)
            .call()
            .map_err(Error::new)?
            .body_mut()
            .read_json()
            .map_err(Error::new)?;
        Ok(best_match(records, track.duration.as_secs_f64()))
    }
}

fn best_match(records: Vec<Record>, duration: f64) -> Option<Record> {
    records.into_iter().filter(|r| duration == 0.0 || (r.duration - duration).abs() <= DURATION_TOLERANCE_SECS).min_by(|a, b| {
        // Synced first, then the closest duration.
        (a.synced_lyrics.is_none(), (a.duration - duration).abs())
            .partial_cmp(&(b.synced_lyrics.is_none(), (b.duration - duration).abs()))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

impl LyricsProvider for LrclibProvider {
    fn name(&self) -> &'static str {
        "LRCLIB"
    }

    fn find(&self, track: &Track) -> Result<Option<Lyrics>> {
        let record = match self.get_exact(track)? {
            Some(r) if r.synced_lyrics.is_some() || r.instrumental => Some(r),
            exact => self.search(track)?.or(exact),
        };
        Ok(record.and_then(Record::into_lyrics))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(duration: f64, synced: bool) -> Record {
        Record { duration, instrumental: false, plain_lyrics: Some("p".into()), synced_lyrics: synced.then(|| "[00:01.00]s".into()) }
    }

    #[test]
    fn best_match_prefers_synced_within_tolerance() {
        let chosen = best_match(vec![rec(200.0, false), rec(203.0, true), rec(300.0, true)], 200.0).unwrap();
        assert_eq!(chosen.duration, 203.0);
        assert!(best_match(vec![rec(300.0, true)], 200.0).is_none());
    }

    #[test]
    fn deserializes_api_shape() {
        let json = r#"{"id":1,"trackName":"x","duration":201.0,"instrumental":false,"plainLyrics":"a","syncedLyrics":"[00:01.00]a"}"#;
        let r: Record = serde_json::from_str(json).unwrap();
        assert!(r.into_lyrics().unwrap().is_synced());
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Test against the real API: `cargo test -p sonusitory-infrastructure -- --ignored`.
    #[test]
    #[ignore = "needs network"]
    fn finds_known_song() {
        let track = Track {
            title: "Bohemian Rhapsody".into(),
            artist: "Queen".into(),
            album: "A Night at the Opera".into(),
            duration: Duration::from_secs(354),
            ..Default::default()
        };
        assert!(LrclibProvider::default().find(&track).unwrap().unwrap().is_synced());
    }
}
