//! Reader with bounded read-ahead (like mpv's demuxer: `demuxer-max-bytes`).
//!
//! A dedicated thread reads from disk up to `ahead` bytes past the read position
//! and keeps `back` bytes behind it (decoders sometimes step back a little).
//! That way the decoding thread never touches the disk and memory stays bounded even if
//! the track lasts hours. A seek outside the window restarts reading at that point.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, Weak};

/// Read-ahead: several minutes of FLAC.
pub const DEFAULT_AHEAD: usize = 32 * 1024 * 1024;
/// History kept behind the read position.
pub const DEFAULT_BACK: usize = 2 * 1024 * 1024;
const CHUNK: usize = 256 * 1024;
/// Longest wait for disk data before giving up on the track.
const STALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(Default)]
struct State {
    /// File offset of the first byte of `data`.
    start: u64,
    data: Vec<u8>,
    /// Current consumer position (to know how far to read ahead and what to drop).
    read_pos: u64,
    eof: bool,
    /// Seek requested by the consumer outside the window.
    seek_to: Option<u64>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

pub struct PrefetchReader {
    shared: Arc<Shared>,
    len: u64,
    pos: u64,
    ahead: usize,
}

impl PrefetchReader {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::with_window(path, DEFAULT_AHEAD, DEFAULT_BACK)
    }

    pub fn with_window(path: &Path, ahead: usize, back: usize) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        let shared = Arc::new(Shared::default());
        let weak = Arc::downgrade(&shared);
        let name = path.display().to_string();
        std::thread::Builder::new().name("prefetch".into()).spawn(move || produce(file, &weak, ahead, back, &name))?;
        Ok(Self { shared, len, pos: 0, ahead })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Bytes held in memory right now.
    pub fn buffered(&self) -> usize {
        self.shared.state.lock().unwrap().data.len()
    }
}

/// Reader thread: fills the window, handles seeks and ends when the reader is dropped.
fn produce(mut file: File, weak: &Weak<Shared>, ahead: usize, back: usize, name: &str) {
    let mut chunk = vec![0; CHUNK];
    loop {
        let Some(shared) = weak.upgrade() else { return };
        // What to read next?
        let file_pos = {
            let mut state = shared.state.lock().unwrap();
            loop {
                if let Some(target) = state.seek_to.take() {
                    state.start = target;
                    state.data.clear();
                    state.eof = false;
                }
                let end = state.start + state.data.len() as u64;
                let behind_reader = end.saturating_sub(state.read_pos) as usize;
                if !state.eof && behind_reader < ahead {
                    break end;
                }
                // Window full or file finished: wait for the consumer (or for the drop).
                let (next, timeout) = shared.changed.wait_timeout(state, std::time::Duration::from_millis(250)).unwrap();
                state = next;
                if timeout.timed_out() && Arc::strong_count(&shared) == 1 {
                    return;
                }
            }
        };
        drop(shared);

        let read = file.seek(SeekFrom::Start(file_pos)).and_then(|_| file.read(&mut chunk));
        let Some(shared) = weak.upgrade() else { return };
        let mut state = shared.state.lock().unwrap();
        let end = state.start + state.data.len() as u64;
        if state.seek_to.is_some() || end != file_pos {
            continue; // there was a seek while reading: discard this block
        }
        match read {
            Ok(0) => state.eof = true,
            Ok(n) => state.data.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                eprintln!("reading {name}: {e}");
                state.eof = true;
            }
        }
        // Drop what was already read, in blocks so memory isn't moved on every loop.
        let consumed = state.read_pos.saturating_sub(state.start) as usize;
        if consumed > back * 2 {
            let drop_n = (consumed - back).min(state.data.len());
            state.data.drain(..drop_n);
            state.start += drop_n as u64;
        }
        drop(state);
        shared.changed.notify_all();
    }
}

impl Read for PrefetchReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.pos >= self.len {
            return Ok(0);
        }
        let mut state = self.shared.state.lock().unwrap();
        loop {
            let end = state.start + state.data.len() as u64;
            if (state.start..end).contains(&self.pos) {
                let offset = (self.pos - state.start) as usize;
                let n = (state.data.len() - offset).min(out.len());
                out[..n].copy_from_slice(&state.data[offset..offset + n]);
                self.pos += n as u64;
                state.read_pos = self.pos;
                drop(state);
                self.shared.changed.notify_all();
                return Ok(n);
            }
            let reachable = self.pos >= state.start && self.pos < end + self.ahead as u64;
            if state.eof && self.pos >= end && state.seek_to.is_none() {
                return Ok(0); // earlier read error: end the track
            }
            if !reachable && state.seek_to != Some(self.pos) {
                state.seek_to = Some(self.pos);
            }
            // Report where we are before waiting: otherwise, after a forward seek the disk
            // thread believes the window is full and both wait for each other forever.
            if state.read_pos != self.pos {
                state.read_pos = self.pos;
            }
            self.shared.changed.notify_all();
            let (next, timeout) = self.shared.changed.wait_timeout(state, STALL_TIMEOUT).unwrap();
            state = next;
            if timeout.timed_out() && !(state.start..state.start + state.data.len() as u64).contains(&self.pos) {
                // Safety net: never hang the audio (or the app) waiting for the disk.
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the disk didn't respond in time"));
            }
        }
    }
}

impl Seek for PrefetchReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::End(d) => self.len as i64 + d,
            SeekFrom::Current(d) => self.pos as i64 + d,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "negative position"));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("sonusitory-prefetch-{}-{tag}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    #[test]
    fn reads_whole_file_and_seeks() {
        let bytes = pattern(CHUNK * 3 + 123);
        let path = temp_file("full", &bytes);
        let mut reader = PrefetchReader::open(&path).unwrap();
        let mut all = Vec::new();
        reader.read_to_end(&mut all).unwrap();
        assert_eq!(all, bytes);
        reader.seek(SeekFrom::End(-3)).unwrap();
        let mut tail = Vec::new();
        reader.read_to_end(&mut tail).unwrap();
        assert_eq!(tail, bytes[bytes.len() - 3..]);
        assert!(reader.seek(SeekFrom::Current(-(bytes.len() as i64) - 1)).is_err());
        std::fs::remove_file(path).ok();
    }

    /// Regression: a forward seek landing right after a full window used to hang
    /// the app (the reader waited for data and the disk thread believed the window was full).
    #[test]
    fn forward_seek_just_past_full_window_does_not_deadlock() {
        let (ahead, back) = (CHUNK * 2, CHUNK);
        let bytes = pattern(CHUNK * 12);
        let path = temp_file("forward", &bytes);
        let mut reader = PrefetchReader::with_window(&path, ahead, back).unwrap();
        let mut one = [0; 1];
        reader.read_exact(&mut one).unwrap();
        // Wait for the window to fill up.
        while reader.buffered() < ahead {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let target = reader.buffered() as u64 + CHUNK as u64 / 2; // just past the end of the window
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            reader.seek(SeekFrom::Start(target)).unwrap();
            let mut four = [0; 4];
            let result = reader.read_exact(&mut four).map(|_| four);
            let _ = tx.send(result);
        });
        let four = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("deadlock: the read never returned").unwrap();
        assert_eq!(four, bytes[target as usize..target as usize + 4]);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn memory_stays_bounded_and_far_seeks_refill() {
        let (ahead, back) = (CHUNK * 2, CHUNK);
        let bytes = pattern(CHUNK * 20);
        let path = temp_file("window", &bytes);
        let mut reader = PrefetchReader::with_window(&path, ahead, back).unwrap();
        let mut buf = vec![0; 64 * 1024];
        let mut max_buffered = 0;
        let mut seen = Vec::new();
        loop {
            let n = reader.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
            max_buffered = max_buffered.max(reader.buffered());
        }
        assert_eq!(seen, bytes, "intact content");
        assert!(max_buffered <= ahead + back * 2 + CHUNK * 2, "memoria acotada: {max_buffered}");

        // Backward seek outside the window: must read from disk again.
        reader.seek(SeekFrom::Start(100)).unwrap();
        let mut four = [0; 4];
        reader.read_exact(&mut four).unwrap();
        assert_eq!(four, bytes[100..104]);
        std::fs::remove_file(path).ok();
    }
}
