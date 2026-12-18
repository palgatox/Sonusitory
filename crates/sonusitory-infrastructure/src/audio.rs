use crate::decode_ahead::{self, DecodeAhead};
use crate::prefetch::PrefetchReader;
use rodio::cpal::BufferSize;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use sonusitory_domain::ports::AudioOutput;
use sonusitory_domain::{Error, Result};
use std::path::Path;
use std::time::Duration;

/// Audio output on top of rodio (decoding with symphonia).
pub struct RodioOutput {
    device: MixerDeviceSink,
    player: Player,
    volume: f32,
    speed: f32,
}

impl RodioOutput {
    pub fn open_default() -> Result<Self> {
        // ~180 ms buffer (rodio uses 50 ms): tolerates CPU or disk spikes without audible dropouts.
        let mut device = match safe_buffer_frames() {
            Some(frames) => DeviceSinkBuilder::from_default_device()
                .map_err(Error::new)?
                .with_buffer_size(BufferSize::Fixed(frames))
                .open_sink_or_fallback()
                .or_else(|_| DeviceSinkBuilder::open_default_sink())
                .map_err(Error::new)?,
            None => DeviceSinkBuilder::open_default_sink().map_err(Error::new)?,
        };
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        Ok(Self { device, player, volume: 1.0, speed: 1.0 })
    }
}

/// Buffer frames: the nearest power of 2 below ~200 ms at the device's sample rate.
fn safe_buffer_frames() -> Option<u32> {
    let rate = rodio::cpal::default_host().default_output_device()?.default_output_config().ok()?.sample_rate();
    Some(buffer_frames_for(rate))
}

fn buffer_frames_for(sample_rate: u32) -> u32 {
    let target = (sample_rate / 5).max(256);
    1 << (31 - target.leading_zeros())
}

impl AudioOutput for RodioOutput {
    fn load(&mut self, path: &Path) -> Result<()> {
        let reader = PrefetchReader::open(path).map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        let len = reader.len();
        let source = Decoder::builder()
            .with_data(reader)
            .with_byte_len(len)
            .with_seekable(true)
            .build()
            .map_err(|e| Error::new(format!("{}: {e}", path.display())))?;
        // Reading (PrefetchReader) and decoding (DecodeAhead) off the audio thread.
        let source = DecodeAhead::new(source, decode_ahead::DEFAULT_AHEAD).map_err(Error::new)?;
        // A new Player per track: cleanly drops the previous one.
        self.player = Player::connect_new(self.device.mixer());
        // Starts paused: the caller decides whether to play (avoids a "blip" when restoring paused).
        self.player.pause();
        self.player.set_volume(self.volume * self.volume);
        self.player.set_speed(self.speed);
        self.player.append(source);
        Ok(())
    }

    fn play(&mut self) {
        self.player.play();
    }

    fn pause(&mut self) {
        self.player.pause();
    }

    fn stop(&mut self) {
        self.player.stop();
    }

    fn seek(&mut self, position: Duration) -> Result<()> {
        self.player.try_seek(position).map_err(Error::new)
    }

    fn position(&self) -> Duration {
        self.player.get_pos()
    }

    fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    fn is_finished(&self) -> bool {
        self.player.empty()
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = volume;
        // Quadratic curve: the slider feels linear to the ear.
        self.player.set_volume(volume * volume);
    }

    fn set_speed(&mut self, speed: f32) {
        self.speed = speed;
        self.player.set_speed(speed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_is_power_of_two_around_200ms() {
        assert_eq!(buffer_frames_for(44_100), 8192);
        assert_eq!(buffer_frames_for(48_000), 8192);
        assert_eq!(buffer_frames_for(96_000), 16_384);
        assert_eq!(buffer_frames_for(0), 256);
    }
}
