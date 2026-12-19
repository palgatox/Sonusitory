use discord_rich_presence::activity::{Activity, ActivityType, Assets, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient, error::Error as IpcError};
use sonusitory_domain::{Result, Track, UNKNOWN_ALBUM, UNKNOWN_ARTIST};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Identifies Sonusitory to Discord. Public by design: it grants no access to anything.
const APPLICATION_ID: &str = "1583875023570210928";
/// Shown when the album has no online cover (Discord only takes public URLs).
const LOGO_URL: &str = "https://raw.githubusercontent.com/palgatox/Sonusitory/main/crates/sonusitory-app/assets/brand/icon.png";
/// Skipping through songs publishes only the last one.
const SETTLE: Duration = Duration::from_secs(1);
/// Discord accepts 5 updates every 20 seconds.
const MIN_GAP: Duration = Duration::from_secs(4);
/// How often to look for Discord while it's closed.
const RETRY: Duration = Duration::from_secs(15);
/// A bigger jump than this in the song's start time is a seek.
const SEEK_MS: i64 = 2000;
/// Longest text Discord accepts, in UTF-16 units.
const MAX_TEXT: usize = 128;

#[derive(Debug, Clone, PartialEq)]
struct Listening {
    track: Track,
    /// When the song would have started playing at `speed` (UNIX milliseconds).
    started_at: i64,
    speed: f32,
    find_cover: bool,
}

/// "Listening to…" on the user's Discord profile. Works on its own thread: Discord may be closed,
/// slow or opened later, and dropping this clears the profile.
pub struct DiscordPresence {
    states: Sender<Option<Listening>>,
    last: Option<Listening>,
}

impl DiscordPresence {
    /// `cover_url` finds the public URL of a track's cover.
    pub fn new(cover_url: impl Fn(&Track) -> Result<Option<String>> + Send + 'static) -> Self {
        let (states, received) = mpsc::channel();
        std::thread::spawn(move || run(&received, cover_url));
        Self { states, last: None }
    }

    /// Publishes what is playing (`None` clears it). Cheap when nothing changed: call it every frame.
    pub fn update(&mut self, track: Option<&Track>, position: Duration, speed: f32, find_cover: bool) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        let started_at = now - position.div_f32(speed).as_millis() as i64;
        let unchanged = match (&self.last, track) {
            (None, None) => true,
            (Some(last), Some(track)) => {
                last.track.path == track.path && last.speed == speed && (last.started_at - started_at).abs() < SEEK_MS
            }
            _ => false,
        };
        if !unchanged {
            self.last = track.map(|track| Listening { track: track.clone(), started_at, speed, find_cover });
            let _ = self.states.send(self.last.clone());
        }
    }
}

fn run(states: &Receiver<Option<Listening>>, cover_url: impl Fn(&Track) -> Result<Option<String>>) {
    let mut client = None;
    let mut covers: HashMap<String, Option<String>> = HashMap::new();
    let mut last_sent: Option<Instant> = None;
    while let Ok(mut state) = states.recv() {
        loop {
            let now = Instant::now();
            let due = last_sent.map_or(now + SETTLE, |sent| (sent + MIN_GAP).max(now + SETTLE));
            if !wait_until(due, states, &mut state) {
                return close(client);
            }
            let sent = match &state {
                Some(listening) => {
                    let cover = listening.find_cover.then(|| find_cover(&mut covers, &listening.track, &cover_url)).flatten();
                    publish(&mut client, &activity(listening, cover.as_deref().unwrap_or(LOGO_URL)))
                }
                None => {
                    client = client.take().and_then(|mut c| exchange(&mut c, None).ok().map(|()| c));
                    Ok(())
                }
            };
            if sent.is_ok() {
                last_sent = Some(Instant::now());
                break;
            }
            // Discord is closed: the song shows up if it's opened later.
            if !wait_until(Instant::now() + RETRY, states, &mut state) {
                return;
            }
        }
    }
    close(client);
}

/// Waits keeping only the newest state. `false` if there will be no more.
fn wait_until(due: Instant, states: &Receiver<Option<Listening>>, state: &mut Option<Listening>) -> bool {
    loop {
        match states.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(newer) => *state = newer,
            Err(RecvTimeoutError::Timeout) => return true,
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

fn find_cover(
    covers: &mut HashMap<String, Option<String>>,
    track: &Track,
    cover_url: impl Fn(&Track) -> Result<Option<String>>,
) -> Option<String> {
    let key = track.album_key();
    if let Some(known) = covers.get(&key) {
        return known.clone();
    }
    // A network failure isn't remembered: the next song of the album tries again.
    let found = cover_url(track).inspect_err(|e| eprintln!("cover for Discord: {e}")).ok()?;
    covers.insert(key, found.clone());
    found
}

fn activity(listening: &Listening, image: &str) -> Activity<'static> {
    let track = &listening.track;
    let mut timestamps = Timestamps::new().start(listening.started_at);
    if !track.duration.is_zero() {
        timestamps = timestamps.end(listening.started_at + track.duration.div_f32(listening.speed).as_millis() as i64);
    }
    let mut assets = Assets::new().large_image(image.to_owned());
    if track.album != UNKNOWN_ALBUM
        && let Some(album) = text(&track.album)
    {
        assets = assets.large_text(album);
    }
    let mut activity = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::Details)
        .timestamps(timestamps)
        .assets(assets);
    if let Some(title) = text(&track.title) {
        activity = activity.details(title);
    }
    if track.artist != UNKNOWN_ARTIST
        && let Some(artist) = text(&track.artist)
    {
        activity = activity.state(artist);
    }
    activity
}

/// Fits Discord's limits (2 to 128), or it rejects the whole activity.
fn text(value: &str) -> Option<String> {
    let mut units = 0;
    let mut fitted: String = value
        .trim()
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= MAX_TEXT
        })
        .collect();
    if fitted.chars().count() == 1 {
        fitted.push('\u{200b}');
    }
    (!fitted.is_empty()).then_some(fitted)
}

/// Sends the activity, connecting first if needed (also when Discord was restarted).
fn publish(client: &mut Option<DiscordIpcClient>, activity: &Activity<'static>) -> std::result::Result<(), IpcError> {
    if let Some(open) = client
        && exchange(open, Some(activity.clone())).is_ok()
    {
        return Ok(());
    }
    *client = None;
    let mut fresh = DiscordIpcClient::new(APPLICATION_ID);
    fresh.connect()?;
    exchange(&mut fresh, Some(activity.clone()))?;
    *client = Some(fresh);
    Ok(())
}

/// Sends (or clears, with `None`) and reads the reply, which otherwise piles up in the pipe.
fn exchange(client: &mut DiscordIpcClient, activity: Option<Activity<'static>>) -> std::result::Result<(), IpcError> {
    match activity {
        Some(activity) => client.set_activity(activity)?,
        None => client.clear_activity()?,
    }
    let (_, reply) = client.recv()?;
    if reply["evt"] == "ERROR" {
        eprintln!("Discord rejected the activity: {}", reply["data"]["message"]);
    }
    Ok(())
}

fn close(client: Option<DiscordIpcClient>) {
    if let Some(mut client) = client {
        let _ = exchange(&mut client, None);
        let _ = client.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str) -> Track {
        Track {
            path: format!("{title}.flac").into(),
            title: title.into(),
            artist: artist.into(),
            album: UNKNOWN_ALBUM.into(),
            duration: Duration::from_secs(200),
            ..Default::default()
        }
    }

    #[test]
    fn activity_says_listening_and_shows_the_song() {
        let listening = Listening { track: track("Song", "Band"), started_at: 1_000_000, speed: 2.0, find_cover: true };
        let json = serde_json::to_value(activity(&listening, "https://x/y.jpg")).unwrap();
        assert_eq!(json["type"], 2, "Listening");
        assert_eq!(json["status_display_type"], 2, "the member list shows `details`");
        assert_eq!((json["details"].as_str(), json["state"].as_str()), (Some("Song"), Some("Band")));
        assert_eq!(json["timestamps"]["end"], 1_100_000, "at 2× it ends in half the time");
        assert!(json["assets"].get("large_text").is_none(), "placeholders aren't published");
    }

    #[test]
    fn text_fits_the_limits() {
        assert_eq!(text("7").unwrap().chars().count(), 2);
        assert_eq!(text(&"a".repeat(300)).unwrap().len(), MAX_TEXT);
        assert_eq!(text(&"🎵".repeat(100)).unwrap().encode_utf16().count(), MAX_TEXT);
        assert_eq!(text("  "), None);
    }

    #[test]
    fn only_changes_are_sent() {
        let (states, received) = mpsc::channel();
        let mut presence = DiscordPresence { states, last: None };
        let (a, b) = (track("A", "X"), track("B", "X"));
        let at = Duration::from_secs;
        presence.update(None, at(0), 1.0, true);
        assert_eq!(received.try_iter().count(), 0, "nothing playing, nothing to clear");
        presence.update(Some(&a), at(10), 1.0, true);
        presence.update(Some(&a), at(10), 1.0, true);
        assert_eq!(received.try_iter().count(), 1, "same song");
        presence.update(Some(&a), at(60), 1.0, true);
        assert_eq!(received.try_iter().count(), 1, "seek");
        presence.update(Some(&b), at(0), 1.0, true);
        assert_eq!(received.try_iter().count(), 1, "next song");
        presence.update(None, at(0), 1.0, true);
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [None], "paused");
    }
}
