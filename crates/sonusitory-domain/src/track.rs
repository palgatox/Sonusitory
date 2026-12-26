use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

/// Placeholders the scanner uses for missing tags; the UI translates them for display.
pub const UNKNOWN_ARTIST: &str = "Unknown artist";
pub const UNKNOWN_ALBUM: &str = "Unknown album";
pub const UNKNOWN_GENRE: &str = "Unknown";

/// An audio track of the local library.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
    #[serde(with = "duration_ms")]
    pub duration: Duration,
    pub format: AudioFormat,
    /// Last file modification (UNIX seconds): "recently added" sorting.
    pub modified: u64,
    pub modified_nanos: u32,
    pub file_size: Option<u64>,
}

/// Technical file data, shown as "FLAC • 44.1 kHz • 16 bit".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioFormat {
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub bitrate_kbps: Option<u32>,
    pub channels: Option<u8>,
}

impl Track {
    /// Artist the album is grouped under (album artist if present, otherwise the artist).
    pub fn album_owner(&self) -> &str {
        if self.album_artist.is_empty() { &self.artist } else { &self.album_artist }
    }

    /// Disc the track belongs to; albums without disc numbers have a single one.
    pub fn disc(&self) -> u32 {
        self.disc_number.unwrap_or(1)
    }

    /// Album identity (same grouping as the library): key for downloaded covers.
    pub fn album_key(&self) -> String {
        format!("{}|{}", self.album_owner().to_lowercase(), self.album.to_lowercase())
    }

    /// Stable key used to cache derived data (lyrics, covers).
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.artist.to_lowercase(), self.title.to_lowercase(), self.duration.as_secs())
    }

    pub fn matches(&self, query_lower: &str) -> bool {
        [&self.title, &self.artist, &self.album, &self.album_artist, &self.genre]
            .iter()
            .any(|field| field.to_lowercase().contains(query_lower))
    }

    /// Readable technical description, e.g. `FLAC • 44.1 kHz • 16 bit`.
    pub fn format_label(&self) -> String {
        let codec = self.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
        let f = &self.format;
        let mut parts = vec![codec];
        if let Some(rate) = f.sample_rate {
            let khz = rate as f32 / 1000.0;
            parts.push(if khz.fract() == 0.0 { format!("{khz:.0} kHz") } else { format!("{khz:.1} kHz") });
        }
        match (f.bit_depth, f.bitrate_kbps) {
            (Some(bits), _) => parts.push(format!("{bits} bit")),
            (None, Some(kbps)) => parts.push(format!("{kbps} kbps")),
            _ => {}
        }
        parts.retain(|p| !p.is_empty());
        parts.join(" • ")
    }
}

mod duration_ms {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S: Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(d.as_millis() as u64)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Duration, D::Error> {
        u64::deserialize(d).map(Duration::from_millis)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_label_lossless_and_lossy() {
        let flac = Track {
            path: "a.flac".into(),
            format: AudioFormat { sample_rate: Some(44_100), bit_depth: Some(16), ..Default::default() },
            ..Default::default()
        };
        assert_eq!(flac.format_label(), "FLAC • 44.1 kHz • 16 bit");
        let mp3 = Track {
            path: "a.mp3".into(),
            format: AudioFormat { sample_rate: Some(48_000), bitrate_kbps: Some(320), ..Default::default() },
            ..Default::default()
        };
        assert_eq!(mp3.format_label(), "MP3 • 48 kHz • 320 kbps");
    }
}
