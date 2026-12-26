//! Decoding ahead on its own thread (like mpv).
//!
//! rodio requests samples from the real-time audio thread. If decoding happens
//! there and a block takes longer than usual (CPU spike), the audio drops out.
//! `DecodeAhead` decodes on another thread and keeps ~2 s of samples ready: the audio
//! thread only copies memory.

use rodio::source::SeekError;
use rodio::{ChannelCount, Sample, SampleRate, Source};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

pub const DEFAULT_AHEAD: Duration = Duration::from_secs(2);
/// Samples per block: decoding and hand-off to the audio thread.
const BATCH: usize = 4096;
/// Longest the audio thread waits before giving up (never hang the app).
const STALL_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Inner {
    samples: VecDeque<Sample>,
    finished: bool,
    seek_to: Option<Duration>,
    seek_result: Option<Result<(), SeekError>>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    inner: Mutex<Inner>,
    changed: Condvar,
}

pub struct DecodeAhead {
    shared: Arc<Shared>,
    local: Vec<Sample>,
    local_pos: usize,
    channels: ChannelCount,
    sample_rate: SampleRate,
    total: Option<Duration>,
}

impl DecodeAhead {
    /// shortcut: assumes constant channels and sample rate for the whole track (the norm in
    /// music files); if they ever change midway, the "spans" would have to be propagated.
    pub fn new<S: Source + Send + 'static>(source: S, ahead: Duration) -> std::io::Result<Self> {
        let (channels, sample_rate, total) = (source.channels(), source.sample_rate(), source.total_duration());
        let capacity = ((ahead.as_secs_f32() * sample_rate.get() as f32) as usize * channels.get() as usize).max(BATCH * 2);
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        std::thread::Builder::new().name("decode-ahead".into()).spawn(move || decode(source, &worker, capacity))?;
        Ok(Self { shared, local: Vec::with_capacity(BATCH), local_pos: 0, channels, sample_rate, total })
    }
}

fn decode<S: Source>(mut source: S, shared: &Shared, capacity: usize) {
    let mut batch = Vec::with_capacity(BATCH);
    loop {
        {
            let mut inner = shared.inner.lock().unwrap();
            loop {
                if inner.closed {
                    return;
                }
                if let Some(pos) = inner.seek_to.take() {
                    drop(inner);
                    let result = source.try_seek(pos);
                    inner = shared.inner.lock().unwrap();
                    inner.samples.clear();
                    inner.finished = false;
                    inner.seek_result = Some(result);
                    shared.changed.notify_all();
                    continue;
                }
                if !inner.finished && inner.samples.len() < capacity {
                    break;
                }
                inner = shared.changed.wait(inner).unwrap();
            }
        }
        batch.clear();
        let mut ended = false;
        while batch.len() < BATCH {
            match source.next() {
                Some(sample) => batch.push(sample),
                None => {
                    ended = true;
                    break;
                }
            }
        }
        let mut inner = shared.inner.lock().unwrap();
        if inner.seek_to.is_some() {
            continue; // a seek invalidates what was just decoded
        }
        inner.samples.extend(batch.drain(..));
        inner.finished |= ended;
        drop(inner);
        shared.changed.notify_all();
    }
}

impl Iterator for DecodeAhead {
    type Item = Sample;

    fn next(&mut self) -> Option<Sample> {
        if self.local_pos >= self.local.len() {
            let mut inner = self.shared.inner.lock().unwrap();
            // Only waits if the decoder is behind (track start or after a seek).
            while inner.samples.is_empty() && !inner.finished {
                let (next, timeout) = self.shared.changed.wait_timeout(inner, STALL_TIMEOUT).unwrap();
                inner = next;
                if timeout.timed_out() && inner.samples.is_empty() {
                    eprintln!("decoding stalled: ending the track");
                    return None; // safety net: the audio thread is never left blocked
                }
            }
            let n = inner.samples.len().min(BATCH);
            if n == 0 {
                return None;
            }
            self.local.clear();
            self.local.extend(inner.samples.drain(..n));
            self.local_pos = 0;
            drop(inner);
            self.shared.changed.notify_all();
        }
        let sample = self.local[self.local_pos];
        self.local_pos += 1;
        Some(sample)
    }
}

impl Source for DecodeAhead {
    fn current_span_len(&self) -> Option<usize> {
        // The mixer only checks playback speed between spans. Keep 40 ms of whole frames.
        Some((self.sample_rate.get() as usize / 25).max(1) * self.channels.get() as usize)
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let mut inner = self.shared.inner.lock().unwrap();
        inner.seek_to = Some(pos);
        inner.seek_result = None;
        self.shared.changed.notify_all();
        while inner.seek_result.is_none() {
            let (next, timeout) = self.shared.changed.wait_timeout(inner, STALL_TIMEOUT).unwrap();
            inner = next;
            if timeout.timed_out() && inner.seek_result.is_none() {
                inner.seek_to = None;
                return Err(SeekError::Other(Arc::new(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "the seek didn't finish in time",
                ))));
            }
        }
        self.local.clear();
        self.local_pos = 0;
        inner.seek_result.take().unwrap_or(Ok(()))
    }
}

impl Drop for DecodeAhead {
    fn drop(&mut self) {
        self.shared.inner.lock().unwrap().closed = true;
        self.shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;
    use std::num::NonZero;

    fn buffer(len: usize) -> (Vec<Sample>, SamplesBuffer) {
        let data: Vec<Sample> = (0..len).map(|i| i as Sample).collect();
        let source = SamplesBuffer::new(NonZero::new(2).unwrap(), NonZero::new(1000).unwrap(), data.clone());
        (data, source)
    }

    #[test]
    fn yields_every_sample_in_order() {
        let (data, source) = buffer(BATCH * 7 + 11);
        // Tiny window to force many producer/consumer round trips.
        let ahead = DecodeAhead::new(source, Duration::from_millis(1)).unwrap();
        assert_eq!(ahead.channels().get(), 2);
        assert_eq!(ahead.collect::<Vec<_>>(), data);
    }

    #[test]
    fn seek_discards_buffered_samples() {
        let (data, source) = buffer(20_000);
        let mut ahead = DecodeAhead::new(source, Duration::from_secs(1)).unwrap();
        assert_eq!(ahead.next(), Some(0.0));
        // 2 channels × 1000 Hz: 3 s = sample 6000.
        ahead.try_seek(Duration::from_secs(3)).unwrap();
        assert_eq!(ahead.next(), Some(data[6000]));
        assert_eq!(ahead.next(), Some(data[6001]));
    }
}
