use sonusitory_domain::ports::{ArtworkProvider, MediaCommand, MediaSession};
use sonusitory_domain::{Error, Result, Track};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const SEEK_STEP_MS: i64 = 10_000;

/// System media controls: SMTC (Windows), MPRIS (Linux), Now Playing (macOS).
pub struct SystemMediaSession {
    controls: MediaControls,
    events: Receiver<MediaControlEvent>,
    artwork: Arc<dyn ArtworkProvider>,
    cover_file: PathBuf,
    last_track: Option<PathBuf>,
    last_playing: Option<bool>,
}

impl SystemMediaSession {
    /// `hwnd`: main window (required on Windows). `wake` wakes the UI when events arrive.
    pub fn new(
        hwnd: Option<*mut c_void>,
        artwork: Arc<dyn ArtworkProvider>,
        cover_file: PathBuf,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let config = PlatformConfig { display_name: "Sonusitory", dbus_name: "sonusitory", hwnd };
        let mut controls = MediaControls::new(config).map_err(|e| Error::new(format!("{e:?}")))?;
        let (tx, events) = mpsc::channel();
        controls
            .attach(move |event| {
                let _ = tx.send(event);
                wake();
            })
            .map_err(|e| Error::new(format!("{e:?}")))?;
        Ok(Self { controls, events, artwork, cover_file, last_track: None, last_playing: None })
    }

    /// Saves the cover to a file: the system only accepts paths or URLs.
    fn cover_url(&self, track: &Track) -> Option<String> {
        let bytes = self.artwork.artwork(&track.path)?;
        if let Some(dir) = self.cover_file.parent() {
            std::fs::create_dir_all(dir).ok()?;
        }
        std::fs::write(&self.cover_file, bytes).ok()?;
        Some(format!("file://{}", self.cover_file.display()))
    }
}

impl MediaSession for SystemMediaSession {
    fn update(&mut self, track: Option<&Track>, playing: bool, position: Duration) {
        let path = track.map(|t| t.path.clone());
        let track_changed = path != self.last_track;
        if track_changed {
            self.last_track = path;
            if let Some(track) = track {
                let cover = self.cover_url(track);
                let metadata = MediaMetadata {
                    title: Some(&track.title),
                    artist: Some(&track.artist),
                    album: Some(&track.album),
                    cover_url: cover.as_deref(),
                    duration: Some(track.duration),
                };
                if let Err(e) = self.controls.set_metadata(metadata) {
                    eprintln!("controles multimedia: {e:?}");
                }
            }
        }
        if track_changed || self.last_playing != Some(playing) {
            self.last_playing = Some(playing);
            let progress = Some(MediaPosition(position));
            let state = match (track.is_some(), playing) {
                (false, _) => MediaPlayback::Stopped,
                (true, true) => MediaPlayback::Playing { progress },
                (true, false) => MediaPlayback::Paused { progress },
            };
            if let Err(e) = self.controls.set_playback(state) {
                eprintln!("controles multimedia: {e:?}");
            }
        }
    }

    fn poll(&mut self) -> Vec<MediaCommand> {
        self.events.try_iter().filter_map(to_command).collect()
    }
}

fn to_command(event: MediaControlEvent) -> Option<MediaCommand> {
    let signed = |direction: SeekDirection, ms: i64| if matches!(direction, SeekDirection::Backward) { -ms } else { ms };
    Some(match event {
        MediaControlEvent::Play => MediaCommand::Play,
        MediaControlEvent::Pause => MediaCommand::Pause,
        MediaControlEvent::Toggle => MediaCommand::Toggle,
        MediaControlEvent::Next => MediaCommand::Next,
        MediaControlEvent::Previous => MediaCommand::Previous,
        MediaControlEvent::Stop => MediaCommand::Stop,
        MediaControlEvent::SetPosition(MediaPosition(p)) => MediaCommand::SeekTo(p),
        MediaControlEvent::Seek(direction) => MediaCommand::SeekBy(signed(direction, SEEK_STEP_MS)),
        MediaControlEvent::SeekBy(direction, amount) => MediaCommand::SeekBy(signed(direction, amount.as_millis() as i64)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_os_events_to_commands() {
        assert_eq!(to_command(MediaControlEvent::Toggle), Some(MediaCommand::Toggle));
        assert_eq!(to_command(MediaControlEvent::Seek(SeekDirection::Backward)), Some(MediaCommand::SeekBy(-SEEK_STEP_MS)));
        assert_eq!(to_command(MediaControlEvent::SeekBy(SeekDirection::Forward, Duration::from_secs(5))), Some(MediaCommand::SeekBy(5000)));
        assert_eq!(to_command(MediaControlEvent::Raise), None);
    }
}
