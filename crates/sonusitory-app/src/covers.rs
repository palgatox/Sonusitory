use crate::theme::color::{self, luminance};
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions, ecolor::Hsva};
use sonusitory_domain::ports::ArtworkProvider;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Resolutions covers are decoded at (longest side, in physical pixels).
/// The smallest one that fits the on-screen size is requested: sharp without wasting memory.
pub const BUCKETS: [u32; 7] = [256, 384, 512, 768, 1024, 1536, 2048];
const WORKERS: usize = 2;
/// Linear with mipmaps: no jaggies when showing an image smaller than its resolution.
const TEXTURE_OPTIONS: TextureOptions = TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..TextureOptions::LINEAR };
/// Covers not drawn for this long are freed (whatever left the view).
/// The margin avoids reloading when scrolling back a little.
const EVICT_AFTER_SECS: f64 = 3.0;

type Key = (PathBuf, u32);
type Decoded = (Key, Option<(ColorImage, CoverColors)>);

/// Colors derived from a cover.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverColors {
    /// Vivid color for accents (buttons, sliders).
    pub accent: Color32,
    /// Dominant colors, from most to least frequent (animated backgrounds).
    pub swatches: [Color32; 4],
}

enum Entry {
    Pending,
    Missing,
    Ready { texture: TextureHandle, colors: CoverColors, last_used: f64 },
}

/// Covers decoded in the background and uploaded to the GPU on demand.
pub struct CoverCache {
    requests: Sender<Key>,
    results: Receiver<Decoded>,
    entries: HashMap<Key, Entry>,
    now: f64,
    /// Audio tracks without a cover found since the last `take_missing`.
    missing: Vec<PathBuf>,
}

impl CoverCache {
    pub fn new(ctx: &egui::Context, provider: Arc<dyn ArtworkProvider>) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<Key>();
        let (res_tx, res_rx) = mpsc::channel::<Decoded>();
        let req_rx = Arc::new(Mutex::new(req_rx));
        for _ in 0..WORKERS {
            let (req_rx, res_tx, provider, ctx) = (req_rx.clone(), res_tx.clone(), provider.clone(), ctx.clone());
            std::thread::spawn(move || {
                loop {
                    let Ok(key) = req_rx.lock().unwrap().recv() else {
                        return;
                    };
                    let decoded = provider.artwork(&key.0).and_then(|bytes| decode(&bytes, key.1));
                    if res_tx.send((key, decoded)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        }
        Self { requests: req_tx, results: res_rx, entries: HashMap::new(), now: 0.0, missing: Vec::new() }
    }

    /// Uploads what was decoded to the GPU and frees old textures. Call once per frame.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        let last_frame = std::mem::replace(&mut self.now, ctx.input(|i| i.time));
        while let Ok((key, decoded)) = self.results.try_recv() {
            let entry = match decoded {
                Some((image, colors)) => {
                    let name = format!("cover:{}:{}", key.0.display(), key.1);
                    Entry::Ready { texture: ctx.load_texture(name, image, TEXTURE_OPTIONS), colors, last_used: self.now }
                }
                None => {
                    if !sonusitory_infrastructure::artwork::is_image(&key.0) {
                        self.missing.push(key.0.clone());
                        // The consumer runs on the next frame: make sure it happens even without input.
                        ctx.request_repaint();
                    }
                    Entry::Missing
                }
            };
            self.entries.insert(key, entry);
        }
        let now = self.now;
        self.entries.retain(|_, e| !matches!(e, Entry::Ready { last_used, .. } if left_view(*last_used, last_frame, now)));
    }

    /// Cover at resolution `size` (a value from `BUCKETS`). While that one isn't ready,
    /// returns another already loaded version of the same image (avoids flicker when zooming).
    pub fn get(&mut self, track_path: &Path, size: u32) -> Option<(TextureHandle, CoverColors)> {
        let key = (track_path.to_path_buf(), size);
        match self.entries.get_mut(&key) {
            Some(Entry::Ready { texture, colors, last_used }) => {
                *last_used = self.now;
                return Some((texture.clone(), *colors));
            }
            Some(_) => {}
            None => {
                let _ = self.requests.send(key.clone());
                self.entries.insert(key, Entry::Pending);
            }
        }
        self.loaded_any(track_path)
    }

    /// Tracks shown without a cover (to search for one online).
    pub fn take_missing(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.missing)
    }

    /// Drops what was loaded for these tracks: their cover is read again (e.g. a downloaded one).
    pub fn forget(&mut self, paths: &[PathBuf]) {
        self.entries.retain(|(path, _), _| !paths.contains(path));
    }

    /// Any loaded version (for colors or proportions); if none, requests the smallest.
    pub fn any(&mut self, track_path: &Path) -> Option<(TextureHandle, CoverColors)> {
        self.loaded_any(track_path).or_else(|| self.get(track_path, BUCKETS[0]))
    }

    /// The largest version already loaded; only that one is marked as used (the rest get freed).
    fn loaded_any(&mut self, track_path: &Path) -> Option<(TextureHandle, CoverColors)> {
        let now = self.now;
        BUCKETS.iter().rev().find_map(|&size| match self.entries.get_mut(&(track_path.to_path_buf(), size)) {
            Some(Entry::Ready { texture, colors, last_used }) => {
                *last_used = now;
                Some((texture.clone(), *colors))
            }
            _ => None,
        })
    }
}

/// Unused for a while and also missing from the last frame: with the app idle there may be no
/// frames for longer than the margin, and what is on screen must not be freed then.
fn left_view(last_used: f64, last_frame: f64, now: f64) -> bool {
    last_used < last_frame && now - last_used > EVICT_AFTER_SECS
}

fn decode(bytes: &[u8], size: u32) -> Option<(ColorImage, CoverColors)> {
    let decoded = image::load_from_memory(bytes).ok()?;
    let small = decoded.thumbnail(48, 48).to_rgba8();
    // Quality filter when downscaling; never upscale past the original.
    let image = if decoded.width().max(decoded.height()) > size {
        decoded.resize(size, size, image::imageops::FilterType::CatmullRom)
    } else {
        decoded
    }
    .into_rgba8();
    let image_size = [image.width() as usize, image.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(image_size, image.as_raw()), colors_of(small.as_raw())))
}

/// Histogram palette (4 bits per channel) + accent = the most saturated frequent color.
fn colors_of(rgba: &[u8]) -> CoverColors {
    let mut buckets = vec![(0u32, [0u32; 3]); 4096];
    for p in rgba.chunks_exact(4) {
        let key = ((p[0] as usize >> 4) << 8) | ((p[1] as usize >> 4) << 4) | (p[2] as usize >> 4);
        let b = &mut buckets[key];
        b.0 += 1;
        for (sum, channel) in b.1.iter_mut().zip(p) {
            *sum += *channel as u32;
        }
    }
    buckets.sort_by_key(|b| std::cmp::Reverse(b.0));
    let mut swatches: Vec<Color32> = Vec::with_capacity(4);
    for (count, sum) in buckets.iter().take_while(|b| b.0 > 0) {
        let c = Color32::from_rgb((sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8);
        let distinct = swatches.iter().all(|s| {
            let d = |x: u8, y: u8| (x as i32 - y as i32).abs();
            d(s.r(), c.r()) + d(s.g(), c.g()) + d(s.b(), c.b()) > 60
        });
        if distinct {
            swatches.push(c);
        }
        if swatches.len() == 4 {
            break;
        }
    }
    let fallback = Color32::from_rgb(0x4F, 0x37, 0x8B);
    while swatches.len() < 4 {
        swatches.push(*swatches.last().unwrap_or(&fallback));
    }
    let accent = swatches.iter().copied().max_by(|a, b| Hsva::from(*a).s.total_cmp(&Hsva::from(*b).s)).map(vivid).unwrap_or(fallback);
    CoverColors { accent, swatches: [swatches[0], swatches[1], swatches[2], swatches[3]] }
}

/// Brings a color to a saturation/brightness usable as an accent on a dark background.
fn vivid(c: Color32) -> Color32 {
    let mut hsva = Hsva::from(c);
    if hsva.s < 0.12 {
        return color::lerp(Color32::from_gray(200), c, 0.5);
    }
    hsva.s = hsva.s.clamp(0.45, 0.85);
    hsva.v = 0.85;
    hsva.into()
}

/// Dark version of a color for backgrounds (white text readable on top).
pub fn darken_for_background(c: Color32) -> Color32 {
    darken_to(c, 0.12)
}

/// Darkens `c` until its luminance doesn't exceed `max_luminance`.
pub fn darken_to(c: Color32, max_luminance: f32) -> Color32 {
    let mut out = c;
    while luminance(out) > max_luminance {
        out = color::lerp(out, Color32::BLACK, 0.15);
    }
    out
}

/// Smallest resolution in `BUCKETS` that covers `pixels` (or the largest available).
pub fn bucket_for(pixels: f32) -> u32 {
    BUCKETS.iter().copied().find(|&b| b as f32 >= pixels).unwrap_or(BUCKETS[BUCKETS.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_covers_requested_pixels() {
        assert_eq!(bucket_for(100.0), 256);
        assert_eq!(bucket_for(256.0), 256);
        assert_eq!(bucket_for(525.0), 768, "420 px card at 125 % scaling");
        assert_eq!(bucket_for(1680.0), 2048, "custom cover at 4× zoom");
        assert_eq!(bucket_for(9000.0), 2048);
    }

    #[test]
    fn idle_time_does_not_free_visible_covers() {
        assert!(!left_view(10.0, 10.0, 60.0), "drawn in the last frame, before a long pause");
        assert!(!left_view(59.0, 60.0, 60.1), "just left the view: kept for a while");
        assert!(left_view(10.0, 60.0, 60.1));
    }

    #[test]
    fn palette_finds_dominant_and_accent() {
        let mut rgba = [20u8, 20, 20, 255].repeat(70);
        rgba.extend([200u8, 30, 30, 255].repeat(30));
        let colors = colors_of(&rgba);
        assert_eq!(colors.swatches[0], Color32::from_rgb(20, 20, 20), "most frequent first");
        assert!(colors.accent.r() > colors.accent.g(), "accent is the saturated red");
        assert!(luminance(darken_for_background(Color32::WHITE)) <= 0.12);
    }
}
