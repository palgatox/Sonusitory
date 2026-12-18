use crate::Track;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }
}

/// Play queue with shuffle and repeat. Pure logic, no I/O.
#[derive(Debug, Default, Clone)]
pub struct PlayQueue {
    tracks: Vec<Track>,
    /// Playback order: indices into `tracks`.
    order: Vec<usize>,
    /// Current position within `order`.
    cursor: usize,
    shuffle: bool,
    pub repeat: RepeatMode,
}

impl PlayQueue {
    /// Replaces the queue and moves to `start` (index into `tracks`).
    pub fn set(&mut self, tracks: Vec<Track>, start: usize, seed: u64) {
        self.order = (0..tracks.len()).collect();
        self.tracks = tracks;
        self.cursor = start.min(self.tracks.len().saturating_sub(1));
        if self.shuffle {
            self.reshuffle(seed);
        }
    }

    /// Appends a track to the end of the queue.
    pub fn push(&mut self, track: Track) {
        self.order.push(self.tracks.len());
        self.tracks.push(track);
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    pub fn current(&self) -> Option<&Track> {
        self.order.get(self.cursor).map(|&i| &self.tracks[i])
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Tracks in the order they will play.
    pub fn ordered(&self) -> impl Iterator<Item = &Track> {
        self.order.iter().map(|&i| &self.tracks[i])
    }

    /// Advances. `auto` means the track ended naturally (honors `RepeatMode::One`).
    pub fn advance(&mut self, auto: bool) -> Option<&Track> {
        if self.order.is_empty() {
            return None;
        }
        if auto && self.repeat == RepeatMode::One {
            return self.current();
        }
        if self.cursor + 1 < self.order.len() {
            self.cursor += 1;
        } else if self.repeat == RepeatMode::Off {
            return None;
        } else {
            self.cursor = 0;
        }
        self.current()
    }

    pub fn back(&mut self) -> Option<&Track> {
        if self.cursor > 0 {
            self.cursor -= 1;
        } else if self.repeat != RepeatMode::Off {
            self.cursor = self.order.len().saturating_sub(1);
        }
        self.current()
    }

    /// Jumps to a queue position (index in playback order).
    pub fn jump(&mut self, position: usize) -> Option<&Track> {
        if position < self.order.len() {
            self.cursor = position;
        }
        self.current()
    }

    /// "Play next": inserts right after the current track.
    pub fn insert_next(&mut self, tracks: Vec<Track>) {
        let at = if self.order.is_empty() { 0 } else { self.cursor + 1 };
        let first = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.splice(at..at, first..self.tracks.len());
    }

    /// Removes the track at `position` (playback order).
    /// Returns `true` if it was the current track.
    pub fn remove(&mut self, position: usize) -> bool {
        if position >= self.order.len() {
            return false;
        }
        let index = self.order.remove(position);
        self.tracks.remove(index);
        for i in &mut self.order {
            if *i > index {
                *i -= 1;
            }
        }
        let was_current = position == self.cursor;
        if position < self.cursor {
            self.cursor -= 1;
        }
        self.cursor = self.cursor.min(self.order.len().saturating_sub(1));
        was_current
    }

    /// Position (in playback order) of the track with that path.
    pub fn position_of(&self, path: &std::path::Path) -> Option<usize> {
        self.order.iter().position(|&i| self.tracks[i].path == path)
    }

    /// Moves an item in the playback order without interrupting the current track.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.order.len() || from == to {
            return;
        }
        let current = self.order.get(self.cursor).copied();
        let item = self.order.remove(from);
        self.order.insert(to.min(self.order.len()), item);
        if let Some(current) = current {
            self.cursor = self.order.iter().position(|&i| i == current).unwrap_or(0);
        }
    }

    /// `true` if "Next" leads somewhere: another track remains or repeat wraps around.
    pub fn has_next(&self) -> bool {
        !self.order.is_empty() && (self.cursor + 1 < self.order.len() || self.repeat != RepeatMode::Off)
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Toggles shuffle, keeping the current track.
    pub fn set_shuffle(&mut self, enabled: bool, seed: u64) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        if enabled {
            self.reshuffle(seed);
        } else if let Some(&current) = self.order.get(self.cursor) {
            self.order = (0..self.tracks.len()).collect();
            self.cursor = current;
        }
    }

    /// Shuffles everything but the current track, which stays first.
    fn reshuffle(&mut self, seed: u64) {
        let Some(&current) = self.order.get(self.cursor) else {
            return;
        };
        let mut rest: Vec<usize> = (0..self.tracks.len()).filter(|&i| i != current).collect();
        let mut state = seed | 1;
        for i in (1..rest.len()).rev() {
            // xorshift64: good enough for shuffling, with no dependencies.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            rest.swap(i, (state % (i as u64 + 1)) as usize);
        }
        self.order = std::iter::once(current).chain(rest).collect();
        self.cursor = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(n: usize) -> Track {
        Track { path: format!("{n}.mp3").into(), title: n.to_string(), ..Default::default() }
    }

    fn queue(n: usize, start: usize) -> PlayQueue {
        let mut q = PlayQueue::default();
        q.set((0..n).map(track).collect(), start, 42);
        q
    }

    #[test]
    fn advance_respects_repeat_modes() {
        let mut q = queue(2, 1);
        assert!(q.advance(true).is_none(), "Off ends at last track");
        q.repeat = RepeatMode::All;
        assert_eq!(q.advance(true).unwrap().title, "0");
        q.repeat = RepeatMode::One;
        assert_eq!(q.advance(true).unwrap().title, "0");
        assert_eq!(q.advance(false).unwrap().title, "1", "manual next skips even on RepeatOne");
    }

    #[test]
    fn shuffle_keeps_current_and_all_tracks() {
        let mut q = queue(20, 7);
        q.set_shuffle(true, 99);
        assert_eq!(q.current().unwrap().title, "7");
        let mut seen: Vec<usize> = q.ordered().map(|t| t.title.parse().unwrap()).collect();
        seen.sort();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
        q.advance(false);
        let now = q.current().unwrap().title.clone();
        q.set_shuffle(false, 0);
        assert_eq!(q.current().unwrap().title, now, "unshuffle keeps current track");
    }

    #[test]
    fn insert_next_and_remove_keep_cursor_consistent() {
        let mut q = queue(3, 1);
        q.insert_next(vec![track(7), track(8)]);
        let titles: Vec<_> = q.ordered().map(|t| t.title.clone()).collect();
        assert_eq!(titles, ["0", "1", "7", "8", "2"]);
        assert!(!q.remove(0), "removing before cursor is not current");
        assert_eq!(q.current().unwrap().title, "1");
        assert!(q.remove(q.cursor()));
        assert_eq!(q.current().unwrap().title, "7", "next track becomes current");
        assert!(!q.remove(9), "out of range is a no-op");
        q.remove(2);
        assert_eq!(q.len(), 2);
        assert_eq!(q.ordered().last().unwrap().title, "8");
    }

    #[test]
    fn move_item_keeps_current_track() {
        let mut q = queue(4, 1); // "1" is playing
        q.move_item(3, 0); // the fourth becomes the first
        let titles: Vec<_> = q.ordered().map(|t| t.title.clone()).collect();
        assert_eq!(titles, ["3", "0", "1", "2"]);
        assert_eq!(q.current().unwrap().title, "1", "the playing one doesn't change");
        assert_eq!(q.advance(false).unwrap().title, "2");
        assert_eq!(q.position_of(std::path::Path::new("0.mp3")), Some(1));
        q.move_item(1, 3);
        assert_eq!(q.current().unwrap().title, "2");
    }

    #[test]
    fn has_next_follows_queue_changes() {
        let mut q = queue(2, 1);
        assert!(!q.has_next(), "last track without repeat");
        q.push(track(9));
        assert!(q.has_next(), "appending re-enables it");
        q.move_item(2, 0); // the new one moves up: the current one is last again
        assert!(!q.has_next());
        q.repeat = RepeatMode::All;
        assert!(q.has_next(), "with repeat there is always a next");
        assert!(!PlayQueue::default().has_next());
    }

    #[test]
    fn back_and_jump() {
        let mut q = queue(3, 0);
        assert_eq!(q.back().unwrap().title, "0");
        assert_eq!(q.jump(2).unwrap().title, "2");
        assert_eq!(q.jump(9).unwrap().title, "2");
    }
}
