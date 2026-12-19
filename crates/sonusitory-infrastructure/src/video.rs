//! Plays the picture of H.264 MP4 files (no sound), used as animated backgrounds.

use openh264::OpenH264API;
use openh264::decoder::{DecodedYUV, Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use re_mp4::{Mp4, TrackKind};
use sonusitory_domain::{Error, Result};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub struct VideoFrame {
    pub size: [usize; 2],
    /// Row by row, opaque RGBA.
    pub rgba: Vec<[u8; 4]>,
    /// Seconds since the first frame; keeps growing when the video starts over.
    pub at: f64,
}

/// Reads a video frame by frame, in an endless loop.
pub struct VideoReader {
    file: File,
    file_len: u64,
    /// Offset and size of each encoded frame, in decoding order.
    samples: Vec<(u64, u64)>,
    /// When each frame is shown, in display order.
    times: Vec<f64>,
    duration: f64,
    /// Clockwise quarter turns needed to show it upright (phone videos).
    turns: u8,
    config: AvcConfig,
    decoder: Decoder,
    next_sample: usize,
    shown: usize,
    loop_start: f64,
    ready: VecDeque<VideoFrame>,
}

impl VideoReader {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).map_err(Error::new)?;
        let file_len = file.metadata().map_err(Error::new)?.len();
        let mp4 = Mp4::read(&mut file, file_len).map_err(Error::new)?;
        let track = mp4.tracks().values().find(|t| t.kind == Some(TrackKind::Video)).ok_or_else(|| Error::new("no video track"))?;
        let codec = track.codec_string(&mp4).unwrap_or_default();
        if !codec.starts_with("avc1") {
            return Err(Error::new(format!("unsupported video codec: {codec}")));
        }
        let config =
            track.raw_codec_config(&mp4).and_then(|raw| AvcConfig::parse(&raw)).ok_or_else(|| Error::new("invalid H.264 header"))?;
        let timescale = track.timescale.max(1) as f64;
        let mut times: Vec<f64> = track.samples.iter().map(|s| s.composition_timestamp as f64 / timescale).collect();
        times.sort_by(f64::total_cmp);
        let last = *times.last().ok_or_else(|| Error::new("empty video"))?;
        // The last frame lasts as long as the average one (its declared duration isn't reliable).
        let duration = if last > 0.0 { last + last / (times.len() - 1) as f64 } else { 1.0 };
        let matrix = &track.trak(&mp4).tkhd.matrix;
        let turns = match (matrix.a, matrix.b) {
            (0, b) if b > 0 => 1,
            (a, 0) if a < 0 => 2,
            (0, b) if b < 0 => 3,
            _ => 0,
        };
        Ok(Self {
            samples: track.samples.iter().map(|s| (s.offset, s.size)).collect(),
            decoder: config.decoder()?,
            file,
            file_len,
            times,
            duration,
            turns,
            config,
            next_sample: 0,
            shown: 0,
            loop_start: 0.0,
            ready: VecDeque::new(),
        })
    }

    pub fn turns(&self) -> u8 {
        self.turns
    }

    pub fn next_frame(&mut self) -> Result<VideoFrame> {
        loop {
            if let Some(frame) = self.ready.pop_front() {
                return Ok(frame);
            }
            let Some(&(offset, size)) = self.samples.get(self.next_sample) else {
                self.start_over()?;
                continue;
            };
            self.next_sample += 1;
            let packet = self.packet(offset, size)?;
            // A damaged frame is skipped: the next key frame recovers the picture.
            if let Ok(Some(picture)) = self.decoder.decode(&packet) {
                let at = self.loop_start + self.times[self.shown.min(self.times.len() - 1)];
                self.shown += 1;
                self.ready.push_back(to_frame(&picture, at));
            }
        }
    }

    /// Takes the frames the decoder was still holding and goes back to the beginning.
    fn start_over(&mut self) -> Result<()> {
        for picture in self.decoder.flush_remaining().map_err(Error::new)? {
            let at = self.loop_start + self.times[self.shown.min(self.times.len() - 1)];
            self.shown += 1;
            self.ready.push_back(to_frame(&picture, at));
        }
        if self.shown == 0 {
            return Err(Error::new("no frame could be decoded"));
        }
        self.decoder = self.config.decoder()?;
        self.loop_start += self.duration;
        (self.next_sample, self.shown) = (0, 0);
        Ok(())
    }

    fn packet(&mut self, offset: u64, size: u64) -> Result<Vec<u8>> {
        if offset.checked_add(size).is_none_or(|end| end > self.file_len) {
            return Err(Error::new("truncated video"));
        }
        let mut sample = vec![0; size as usize];
        self.file.seek(SeekFrom::Start(offset)).map_err(Error::new)?;
        self.file.read_exact(&mut sample).map_err(Error::new)?;
        Ok(annex_b(&sample, self.config.length_size))
    }
}

/// The MP4 `avcC` box: how frames are split and the parameter sets the decoder needs first.
struct AvcConfig {
    length_size: usize,
    parameter_sets: Vec<u8>,
}

impl AvcConfig {
    fn parse(raw: &[u8]) -> Option<Self> {
        let length_size = (raw.get(4)? & 3) as usize + 1;
        let mut parameter_sets = Vec::new();
        let mut at = 5;
        for count_mask in [0x1f, 0xff] {
            let count = raw.get(at)? & count_mask;
            at += 1;
            for _ in 0..count {
                let len = u16::from_be_bytes([*raw.get(at)?, *raw.get(at + 1)?]) as usize;
                parameter_sets.extend(START_CODE);
                parameter_sets.extend(raw.get(at + 2..at + 2 + len)?);
                at += 2 + len;
            }
        }
        Some(Self { length_size, parameter_sets })
    }

    fn decoder(&self) -> Result<Decoder> {
        // Without flushing: the decoder holds frames back to return them in display order.
        let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
        let mut decoder = Decoder::with_api_config(OpenH264API::from_source(), config).map_err(Error::new)?;
        decoder.decode(&self.parameter_sets).map_err(Error::new)?;
        Ok(decoder)
    }
}

const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// MP4 prefixes each unit with its length; the decoder expects start codes.
fn annex_b(mut sample: &[u8], length_size: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(sample.len() + 16);
    while let Some((length, rest)) = sample.split_at_checked(length_size) {
        let length = length.iter().fold(0, |n, b| n << 8 | *b as usize);
        let Some((unit, rest)) = rest.split_at_checked(length) else { break };
        out.extend(START_CODE);
        out.extend(unit);
        sample = rest;
    }
    out
}

/// YUV 4:2:0 to RGB. The crate's own conversion always uses the SD matrix, which shifts HD colors.
/// shortcut: assumes limited range and guesses the matrix by size; read the SPS if some video looks washed out.
fn to_frame(picture: &DecodedYUV<'_>, at: f64) -> VideoFrame {
    let (width, height) = picture.dimensions();
    let (y_stride, u_stride, v_stride) = picture.strides();
    let hd = width.max(height) >= 1280;
    let (rv, gu, gv, bu) = if hd { (459, -55, -136, 541) } else { (409, -100, -208, 516) };
    let mut rgba = vec![[0, 0, 0, 255]; width * height];
    for (row, line) in rgba.chunks_exact_mut(width).enumerate() {
        let y = &picture.y()[row * y_stride..][..width];
        let u = &picture.u()[row / 2 * u_stride..][..width / 2];
        let v = &picture.v()[row / 2 * v_stride..][..width / 2];
        for (((pixels, y), u), v) in line.chunks_exact_mut(2).zip(y.chunks_exact(2)).zip(u).zip(v) {
            let (u, v) = (*u as i32 - 128, *v as i32 - 128);
            let (r, g, b) = (rv * v, gu * u + gv * v, bu * u);
            for (pixel, y) in pixels.iter_mut().zip(y) {
                let luma = 298 * (*y as i32 - 16) + 128;
                *pixel = [channel(luma + r), channel(luma + g), channel(luma + b), 255];
            }
        }
    }
    VideoFrame { size: [width, height], rgba, at }
}

fn channel(value: i32) -> u8 {
    (value >> 8).clamp(0, 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 64×48, 10 frames at 10 fps with B-frames, left half red and right half blue, rotated 90°.
    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rotated.mp4")
    }

    #[test]
    fn plays_in_order_and_loops() {
        let mut video = VideoReader::open(&fixture()).unwrap();
        assert_eq!(video.turns(), 1, "phone rotation");
        for i in 0..25 {
            let frame = video.next_frame().unwrap();
            assert_eq!(frame.size, [64, 48]);
            assert!((frame.at - i as f64 / 10.0).abs() < 1e-6, "frame {i} at {}", frame.at);
            let (left, right) = (frame.rgba[24 * 64 + 8], frame.rgba[24 * 64 + 56]);
            assert!(left[0] > 220 && left[2] < 40, "red: {left:?}");
            assert!(right[2] > 220 && right[0] < 40, "blue: {right:?}");
        }
    }

    #[test]
    fn rejects_what_is_not_a_video() {
        assert!(VideoReader::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
    }

    #[test]
    fn annex_b_survives_bad_lengths() {
        assert_eq!(annex_b(&[0, 1, 9, 0, 2, 7, 8], 2), [0, 0, 0, 1, 9, 0, 0, 0, 1, 7, 8]);
        assert!(annex_b(&[0, 50, 1], 2).is_empty());
        assert!(AvcConfig::parse(&[1, 2, 3, 4, 255, 225, 0, 50]).is_none());
    }
}
