use sonusitory_domain::ports::AudioOutput;
use sonusitory_domain::{PlayQueue, Result, Track};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// "Previous" restarts the track if it has played longer than this.
const RESTART_THRESHOLD: Duration = Duration::from_secs(3);
/// Margin before the end that seeks are clamped to.
const SEEK_END_MARGIN: Duration = Duration::from_millis(500);

/// Controls playback: queue + injected audio output.
pub struct PlayerService<A: AudioOutput> {
    output: A,
    pub queue: PlayQueue,
    volume: f32,
    /// Volume before muting, to restore it.
    unmuted_volume: f32,
    speed: f32,
    stopped: bool,
}

impl<A: AudioOutput> PlayerService<A> {
    pub fn new(output: A, volume: f32) -> Self {
        let mut player = Self { output, queue: PlayQueue::default(), volume, unmuted_volume: volume.max(0.05), speed: 1.0, stopped: true };
        player.output.set_volume(volume);
        player
    }

    pub fn play_tracks(&mut self, tracks: Vec<Track>, start: usize) -> Result<()> {
        self.queue.set(tracks, start, seed());
        self.load_current()
    }

    pub fn enqueue(&mut self, track: Track) -> Result<()> {
        let was_empty = self.queue.is_empty();
        self.queue.push(track);
        if was_empty { self.load_current() } else { Ok(()) }
    }

    /// Inserts after the current track; if nothing is playing, starts playback.
    pub fn play_next(&mut self, tracks: Vec<Track>) -> Result<()> {
        let was_empty = self.queue.is_empty();
        self.queue.insert_next(tracks);
        if was_empty || self.stopped { self.load_current() } else { Ok(()) }
    }

    /// Removes a track from the queue; if it was the current one, moves to the next.
    pub fn remove_from_queue(&mut self, position: usize) -> Result<()> {
        if !self.queue.remove(position) {
            return Ok(());
        }
        if self.queue.is_empty() {
            self.output.stop();
            self.stopped = true;
            Ok(())
        } else {
            self.load_current()
        }
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.25, 3.0);
        self.output.set_speed(self.speed);
    }

    pub fn toggle_mute(&mut self) {
        if self.volume > 0.0 {
            self.unmuted_volume = self.volume;
            self.set_volume(0.0);
        } else {
            self.set_volume(self.unmuted_volume);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        if self.stopped { None } else { self.queue.current() }
    }

    pub fn is_playing(&self) -> bool {
        !self.stopped && !self.output.is_paused()
    }

    pub fn position(&self) -> Duration {
        self.output.position()
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.output.set_volume(self.volume);
    }

    pub fn toggle(&mut self) -> Result<()> {
        if self.stopped {
            return self.load_current();
        }
        if self.output.is_paused() {
            self.output.play()
        } else {
            self.output.pause()
        }
        Ok(())
    }

    pub fn next_track(&mut self) -> Result<()> {
        if self.queue.advance(false).is_some() { self.load_current() } else { Ok(()) }
    }

    pub fn previous_track(&mut self) -> Result<()> {
        if self.position() > RESTART_THRESHOLD {
            return self.output.seek(Duration::ZERO);
        }
        self.queue.back();
        self.load_current()
    }

    pub fn jump(&mut self, position: usize) -> Result<()> {
        self.queue.jump(position);
        self.load_current()
    }

    pub fn seek(&mut self, position: Duration) -> Result<()> {
        // Never seek to the exact end: the audio engine could finish the track
        // before handling the seek and keep waiting for it (known rodio race).
        let limit = self.current().map(|t| t.duration.saturating_sub(SEEK_END_MARGIN)).filter(|d| !d.is_zero());
        self.output.seek(limit.map_or(position, |limit| position.min(limit)))
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        self.queue.set_shuffle(enabled, seed());
    }

    pub fn cycle_repeat(&mut self) {
        self.queue.repeat = self.queue.repeat.cycle();
    }

    /// Call periodically: advances when a track ends.
    /// Returns `true` if the current track changed or stopped.
    pub fn tick(&mut self) -> Result<bool> {
        if self.stopped || !self.output.is_finished() {
            return Ok(false);
        }
        if self.queue.advance(true).is_some() {
            self.load_current()?;
        } else {
            self.queue.jump(0);
            self.output.stop();
            self.stopped = true;
        }
        Ok(true)
    }

    /// Restores a saved queue: leaves track `start` loaded and paused, from the beginning.
    pub fn restore(&mut self, tracks: Vec<Track>, start: usize) -> Result<()> {
        self.queue.set_shuffle(false, seed());
        self.queue.set(tracks, start, seed());
        self.load(false)
    }

    fn load_current(&mut self) -> Result<()> {
        self.load(true)
    }

    fn load(&mut self, play: bool) -> Result<()> {
        let Some(track) = self.queue.current() else {
            return Ok(());
        };
        let path = track.path.clone();
        self.stopped = true;
        self.output.load(&path)?;
        self.output.set_volume(self.volume);
        self.output.set_speed(self.speed);
        if play {
            self.output.play();
        } else {
            self.output.pause();
        }
        self.stopped = false;
        Ok(())
    }
}

fn seed() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[derive(Default)]
    struct FakeOutput {
        loaded: Option<PathBuf>,
        paused: bool,
        finished: bool,
        pos: Duration,
    }

    impl AudioOutput for FakeOutput {
        fn load(&mut self, path: &Path) -> Result<()> {
            self.loaded = Some(path.into());
            self.finished = false;
            self.pos = Duration::ZERO;
            Ok(())
        }
        fn play(&mut self) {
            self.paused = false;
        }
        fn pause(&mut self) {
            self.paused = true;
        }
        fn stop(&mut self) {
            self.loaded = None;
        }
        fn seek(&mut self, p: Duration) -> Result<()> {
            self.pos = p;
            Ok(())
        }
        fn position(&self) -> Duration {
            self.pos
        }
        fn is_paused(&self) -> bool {
            self.paused
        }
        fn is_finished(&self) -> bool {
            self.finished
        }
        fn set_volume(&mut self, _: f32) {}
        fn set_speed(&mut self, _: f32) {}
    }

    fn track(n: u8) -> Track {
        Track { path: format!("{n}.flac").into(), title: n.to_string(), ..Default::default() }
    }

    #[test]
    fn auto_advances_and_stops_at_end() {
        let mut p = PlayerService::new(FakeOutput::default(), 1.0);
        p.play_tracks(vec![track(0), track(1)], 0).unwrap();
        p.output.finished = true;
        assert!(p.tick().unwrap());
        assert_eq!(p.output.loaded.as_deref(), Some(Path::new("1.flac")));
        p.output.finished = true;
        assert!(p.tick().unwrap());
        assert!(p.current().is_none() && !p.is_playing());
    }

    #[test]
    fn play_next_and_remove_current_advance() {
        let mut p = PlayerService::new(FakeOutput::default(), 0.5);
        p.play_next(vec![track(0)]).unwrap();
        assert_eq!(p.current().unwrap().title, "0", "play_next on empty queue starts playback");
        p.play_next(vec![track(1)]).unwrap();
        p.remove_from_queue(0).unwrap();
        assert_eq!(p.output.loaded.as_deref(), Some(Path::new("1.flac")));
        p.toggle_mute();
        assert_eq!(p.volume(), 0.0);
        p.toggle_mute();
        assert_eq!(p.volume(), 0.5);
        p.remove_from_queue(0).unwrap();
        assert!(p.current().is_none());
    }

    #[test]
    fn restore_loads_paused_and_resumes_on_toggle() {
        let mut p = PlayerService::new(FakeOutput::default(), 1.0);
        p.restore(vec![track(0), track(1), track(2)], 1).unwrap();
        assert_eq!(p.current().unwrap().title, "1", "visible in the bar");
        assert!(!p.is_playing(), "but paused");
        assert_eq!(p.position(), Duration::ZERO);
        p.toggle().unwrap();
        assert!(p.is_playing());
        p.next_track().unwrap();
        assert_eq!(p.current().unwrap().title, "2", "the restored queue continues");
    }

    #[test]
    fn seek_never_lands_on_the_exact_end() {
        let mut p = PlayerService::new(FakeOutput::default(), 1.0);
        let mut t = track(0);
        t.duration = Duration::from_secs(200);
        p.play_tracks(vec![t], 0).unwrap();
        p.seek(Duration::from_secs(500)).unwrap();
        assert_eq!(p.position(), Duration::from_millis(199_500));
        p.seek(Duration::from_secs(20)).unwrap();
        assert_eq!(p.position(), Duration::from_secs(20), "normal seeks are unchanged");
    }

    #[test]
    fn previous_restarts_after_threshold() {
        let mut p = PlayerService::new(FakeOutput::default(), 1.0);
        p.play_tracks(vec![track(0), track(1)], 1).unwrap();
        p.output.pos = Duration::from_secs(10);
        p.previous_track().unwrap();
        assert_eq!((p.current().unwrap().title.as_str(), p.position()), ("1", Duration::ZERO));
        p.previous_track().unwrap();
        assert_eq!(p.current().unwrap().title, "0");
    }
}
