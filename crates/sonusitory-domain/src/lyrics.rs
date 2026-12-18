use serde::{Deserialize, Serialize};
use std::time::Duration;

/// A line of synced lyrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

impl LyricLine {
    pub fn time(&self) -> Duration {
        Duration::from_millis(self.time_ms)
    }
}

/// A song's lyrics: synced (LRC) or plain text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Lyrics {
    Synced(Vec<LyricLine>),
    Plain(String),
}

impl Lyrics {
    /// Parses LRC or plain text. Returns `None` if there is no useful content.
    pub fn parse(text: &str) -> Option<Lyrics> {
        let mut offset_ms: i64 = 0;
        let mut lines = Vec::new();
        let mut plain = Vec::new();

        for raw in text.lines() {
            let (stamps, rest) = split_leading_tags(raw.trim());
            let mut timed = false;
            for tag in stamps {
                if let Some(ms) = parse_timestamp(tag) {
                    timed = true;
                    lines.push((ms, clean_text(rest)));
                } else if let Some(value) = tag.strip_prefix("offset:") {
                    offset_ms = value.trim().parse().unwrap_or(0);
                }
            }
            if !timed && !rest.is_empty() {
                plain.push(rest);
            }
        }

        if !lines.is_empty() {
            // Positive LRC offset means lyrics should appear earlier.
            let mut synced: Vec<LyricLine> =
                lines.into_iter().map(|(ms, text)| LyricLine { time_ms: (ms - offset_ms).max(0) as u64, text }).collect();
            synced.sort_by_key(|l| l.time_ms);
            return Some(Lyrics::Synced(synced));
        }
        let joined = plain.join("\n");
        (!joined.trim().is_empty()).then_some(Lyrics::Plain(joined))
    }

    pub fn is_synced(&self) -> bool {
        matches!(self, Lyrics::Synced(_))
    }

    /// Index of the active line at `position` (synced lyrics only).
    pub fn line_at(&self, position: Duration) -> Option<usize> {
        let Lyrics::Synced(lines) = self else {
            return None;
        };
        let ms = position.as_millis() as u64;
        lines.partition_point(|l| l.time_ms <= ms).checked_sub(1)
    }

    /// Serializes to LRC format (or plain text).
    pub fn to_lrc(&self) -> String {
        match self {
            Lyrics::Plain(text) => text.clone(),
            Lyrics::Synced(lines) => lines
                .iter()
                .map(|l| format!("[{:02}:{:02}.{:02}]{}", l.time_ms / 60_000, l.time_ms / 1000 % 60, l.time_ms % 1000 / 10, l.text))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// Splits a line's leading `[tags]` from the rest of the text.
fn split_leading_tags(mut line: &str) -> (Vec<&str>, &str) {
    let mut tags = Vec::new();
    while let Some(stripped) = line.strip_prefix('[') {
        let Some(end) = stripped.find(']') else { break };
        tags.push(&stripped[..end]);
        line = &stripped[end + 1..];
    }
    (tags, line.trim())
}

/// `mm:ss`, `mm:ss.xx`, `mm:ss.xxx` or `mm:ss:xx` → milliseconds.
fn parse_timestamp(tag: &str) -> Option<i64> {
    let (min, rest) = tag.split_once(':')?;
    let min: i64 = min.trim().parse().ok()?;
    let (sec, frac) = match rest.split_once(['.', ':']) {
        Some((s, f)) => (s, f),
        None => (rest, ""),
    };
    let sec: i64 = sec.trim().parse().ok()?;
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac[..3].parse::<i64>().ok()?,
    };
    Some(min * 60_000 + sec * 1000 + frac_ms)
}

/// Strips per-word timestamps from enhanced LRC (`<00:01.20>`).
fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        match rest[start..].find('>') {
            Some(end) if parse_timestamp(&rest[start + 1..start + end]).is_some() => rest = &rest[start + end + 1..],
            _ => {
                out.push('<');
                rest = &rest[start + 1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_with_metadata_offset_and_multi_stamps() {
        let lrc = "[ar:Someone]\n[offset:500]\n[00:01.00]Hola\n[00:10.50][01:00.00]Coro\n[00:05.123]Medio";
        let Some(Lyrics::Synced(lines)) = Lyrics::parse(lrc) else { panic!("expected synced") };
        let times: Vec<u64> = lines.iter().map(|l| l.time_ms).collect();
        assert_eq!(times, vec![500, 4623, 10_000, 59_500]);
        assert_eq!(lines[0].text, "Hola");
        assert_eq!(lines[3].text, "Coro");
    }

    #[test]
    fn strips_enhanced_word_timestamps() {
        let Some(Lyrics::Synced(lines)) = Lyrics::parse("[00:01.00]<00:01.00> Hola <00:01.50> mundo <a>") else { panic!() };
        assert_eq!(lines[0].text, "Hola mundo <a>");
    }

    #[test]
    fn falls_back_to_plain_and_rejects_empty() {
        assert_eq!(Lyrics::parse("[ti:x]\nLinea uno\nLinea dos"), Some(Lyrics::Plain("Linea uno\nLinea dos".into())));
        assert_eq!(Lyrics::parse("  \n[ar:x]\n"), None);
    }

    #[test]
    fn line_at_finds_active_line() {
        let lyrics = Lyrics::parse("[00:01.00]a\n[00:03.00]b").unwrap();
        assert_eq!(lyrics.line_at(Duration::from_millis(500)), None);
        assert_eq!(lyrics.line_at(Duration::from_millis(1000)), Some(0));
        assert_eq!(lyrics.line_at(Duration::from_secs(10)), Some(1));
    }

    #[test]
    fn lrc_roundtrip() {
        let lyrics = Lyrics::parse("[01:02.34]x\n[00:00.10]y").unwrap();
        assert_eq!(Lyrics::parse(&lyrics.to_lrc()), Some(lyrics));
    }
}
