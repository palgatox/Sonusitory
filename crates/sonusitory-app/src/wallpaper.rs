//! The user's own now playing backgrounds: images and looping videos.

use crate::components::cover;
use eframe::egui::{self, Color32, ColorImage, Mesh, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2};
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgba, imageops};
use sonusitory_infrastructure::{ImportedFiles, VideoReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};

/// GIF is left out: it would show up as a still image.
pub const IMAGE_EXTENSIONS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "bmp"];
pub const VIDEO_EXTENSIONS: [&str; 2] = ["mp4", "m4v"];
/// Longest side of an image once loaded (4K), in pixels.
const MAX_IMAGE_SIDE: u32 = 3840;
const THUMBNAIL_SIDE: u32 = 480;
/// Longest side of the blurred copy: tiny, the GPU smooths it when enlarging.
const BLUR_SIDE: u32 = 64;
/// Decoded frames waiting to be shown: absorbs slow ones without using much memory.
const FRAMES_AHEAD: usize = 2;
/// Less than this part of the picture visible when filling the window → show it whole.
const MIN_VISIBLE: f32 = 0.5;

pub fn is_video(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO_EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(e)))
}

/// Still preview saved next to the background when it's added.
pub fn thumbnail_path(background: &Path) -> PathBuf {
    background.with_extension("thumb.jpg")
}

/// Copies a background into the app's folder, after checking that it can be shown.
pub fn import(store: &ImportedFiles, name: &str, source: &Path) -> Result<PathBuf, String> {
    let thumbnail = if is_video(source) {
        let mut video = VideoReader::open(source).map_err(|e| e.to_string())?;
        let frame = video.next_frame().map_err(|e| e.to_string())?;
        let [width, height] = frame.size;
        let picture = image::RgbaImage::from_raw(width as u32, height as u32, frame.rgba.into_flattened()).ok_or("invalid frame")?;
        let picture = DynamicImage::from(picture);
        match video.turns() {
            1 => picture.rotate90(),
            2 => picture.rotate180(),
            3 => picture.rotate270(),
            _ => picture,
        }
    } else {
        load_image(source)?
    };
    let copy = store.import(name, source).map_err(|e| e.to_string())?;
    let saved = thumbnail.thumbnail(THUMBNAIL_SIDE, THUMBNAIL_SIDE).into_rgb8().save(thumbnail_path(&copy));
    if let Err(e) = saved {
        store.discard(&copy);
        return Err(e.to_string());
    }
    Ok(copy)
}

struct Picture {
    image: ColorImage,
    blurred: ColorImage,
    /// Clockwise quarter turns.
    turns: u8,
    at: f64,
}

impl Picture {
    fn new(image: ColorImage, turns: u8, at: f64) -> Self {
        Self { blurred: blurred(&image), image, turns, at }
    }
}

struct Shown {
    image: TextureHandle,
    blurred: TextureHandle,
    turns: u8,
}

/// An open background. Dropping it stops the decoding and frees its memory.
pub struct Wallpaper {
    path: PathBuf,
    frames: Receiver<Picture>,
    next: Option<Picture>,
    shown: Option<Shown>,
    clock: f64,
}

impl Wallpaper {
    pub fn open(ctx: &egui::Context, path: &Path) -> Self {
        let (tx, frames) = mpsc::sync_channel(FRAMES_AHEAD);
        let (file, ctx) = (path.to_path_buf(), ctx.clone());
        std::thread::spawn(move || {
            if let Err(e) = decode(&file, &tx, &ctx) {
                eprintln!("background {}: {e}", file.display());
            }
            drop(tx);
            ctx.request_repaint();
        });
        Self { path: path.to_path_buf(), frames, next: None, shown: None, clock: 0.0 }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `true` once the first frame is ready, or if the file failed and there won't be one.
    pub fn loaded(&mut self) -> bool {
        if self.next.is_none() && self.shown.is_none() {
            match self.frames.try_recv() {
                Ok(picture) => self.next = Some(picture),
                Err(e) => return e == TryRecvError::Disconnected,
            }
        }
        true
    }

    /// Paints the current frame. `false` if there's nothing to show (the file failed).
    pub fn show(&mut self, ui: &Ui, rect: Rect) -> bool {
        self.advance(ui.ctx());
        let Some(shown) = &self.shown else { return false };
        let size = upright(shown.image.resolution_vec2(), shown.turns);
        let painter = ui.painter().with_clip_rect(rect);
        let target = placement(size, rect);
        if target != rect {
            painter.add(quad(&shown.blurred, rect, size, shown.turns));
        }
        painter.add(quad(&shown.image, target, size, shown.turns));
        true
    }

    fn advance(&mut self, ctx: &egui::Context) {
        if self.shown.is_some() {
            // Clamped: after being minimized it goes on from where it was.
            self.clock += f64::from(ctx.input(|i| i.stable_dt).min(0.1));
        }
        let mut due = None;
        loop {
            if self.next.is_none() {
                self.next = self.frames.try_recv().ok();
            }
            match &self.next {
                Some(next) if next.at <= self.clock => due = self.next.take(),
                _ => break,
            }
        }
        if let Some(picture) = due {
            // If decoding can't keep up, the video slows down instead of piling up delay.
            self.clock = self.clock.min(picture.at + 0.1);
            self.upload(ctx, picture);
        }
        if is_video(&self.path) {
            let wait = self.next.as_ref().map_or(0.016, |next| next.at - self.clock);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait.clamp(0.0, 1.0)));
        }
    }

    fn upload(&mut self, ctx: &egui::Context, picture: Picture) {
        match &mut self.shown {
            // Same texture for every frame: no GPU allocations while it plays.
            Some(shown) if shown.image.resolution() == picture.image.resolution() => {
                shown.image.set_partial([0, 0], picture.image, TextureOptions::LINEAR);
                shown.blurred.set_partial([0, 0], picture.blurred, TextureOptions::LINEAR);
            }
            _ => {
                self.shown = Some(Shown {
                    image: ctx.load_texture("background", picture.image, TextureOptions::LINEAR),
                    blurred: ctx.load_texture("background-blurred", picture.blurred, TextureOptions::LINEAR),
                    turns: picture.turns,
                });
            }
        }
    }
}

/// Runs on its own thread until the file ends (images) or the wallpaper is dropped (videos).
fn decode(path: &Path, frames: &SyncSender<Picture>, ctx: &egui::Context) -> Result<(), String> {
    if !is_video(path) {
        let image = load_image(path)?.into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let _ = frames.send(Picture::new(ColorImage::from_rgba_unmultiplied(size, image.as_raw()), 0, 0.0));
        return Ok(());
    }
    let mut video = VideoReader::open(path).map_err(|e| e.to_string())?;
    let mut first = true;
    loop {
        // `send` waits while the queue is full: nothing is decoded unless the screen is being drawn.
        let frame = video.next_frame().map_err(|e| e.to_string())?;
        let pixels = frame.rgba.into_iter().map(|[r, g, b, _]| Color32::from_rgb(r, g, b)).collect();
        if frames.send(Picture::new(ColorImage::new(frame.size, pixels), video.turns(), frame.at)).is_err() {
            return Ok(());
        }
        if first {
            ctx.request_repaint();
            first = false;
        }
    }
}

/// Upright image (cameras store the rotation apart), no larger than `MAX_IMAGE_SIDE`.
fn load_image(path: &Path) -> Result<DynamicImage, String> {
    let read = || -> image::ImageResult<DynamicImage> {
        let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        Ok(image)
    };
    let image = read().map_err(|e| e.to_string())?;
    let large = image.width().max(image.height()) > MAX_IMAGE_SIDE;
    Ok(if large { image.resize(MAX_IMAGE_SIDE, MAX_IMAGE_SIDE, imageops::FilterType::CatmullRom) } else { image })
}

fn blurred(image: &ColorImage) -> ColorImage {
    let [width, height] = image.resolution().map(|side| side as u32);
    let Some(full) = ImageBuffer::<Rgba<u8>, &[u8]>::from_raw(width, height, image.as_raw()) else { return image.clone() };
    let scaled = |side: u32| {
        let scale = side as f32 / width.max(height) as f32;
        (((width as f32 * scale) as u32).max(1), ((height as f32 * scale) as u32).max(1))
    };
    // A quick sampling first: averaging every pixel of each video frame would be wasted work.
    let (w, h) = scaled(BLUR_SIDE * 4);
    let sampled = imageops::resize(&full, w, h, imageops::FilterType::Nearest);
    let (w, h) = scaled(BLUR_SIDE);
    let small = imageops::fast_blur(&imageops::thumbnail(&sampled, w, h), 3.0);
    ColorImage::from_rgba_premultiplied([w as usize, h as usize], small.as_raw())
}

/// Where the picture goes: it fills `rect` (cropping the excess) unless most of it would be lost,
/// like a vertical one on a horizontal window; then it's shown whole. Never stretched.
fn placement(size: Vec2, rect: Rect) -> Rect {
    let ratio = (size.x / size.y) / (rect.width() / rect.height());
    if ratio.min(1.0 / ratio) >= MIN_VISIBLE {
        return rect;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    Rect::from_center_size(rect.center(), size * scale)
}

fn upright(size: Vec2, turns: u8) -> Vec2 {
    if turns % 2 == 1 { size.yx() } else { size }
}

/// `rect` filled with the center of the texture, rotated and cropped. `size` is the upright size.
fn quad(texture: &TextureHandle, rect: Rect, size: Vec2, turns: u8) -> Mesh {
    let crop = cover::crop_uv(size, rect.width() / rect.height().max(1.0), egui::pos2(0.5, 0.5), 1.0);
    let mut mesh = Mesh::with_texture(texture.id());
    for (position, uv) in [
        (rect.left_top(), crop.left_top()),
        (rect.right_top(), crop.right_top()),
        (rect.right_bottom(), crop.right_bottom()),
        (rect.left_bottom(), crop.left_bottom()),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos: position, uv: stored_uv(uv, turns), color: Color32::WHITE });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

/// Point of the stored picture that ends up at `uv` after `turns` clockwise quarter turns.
fn stored_uv(uv: Pos2, turns: u8) -> Pos2 {
    (0..turns).fold(uv, |p, _| egui::pos2(p.y, 1.0 - p.x))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(width: f32, height: f32) -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height))
    }

    #[test]
    fn similar_shapes_fill_and_opposite_ones_show_whole() {
        let (wide, tall) = (window(1920.0, 1080.0), window(1080.0, 1920.0));
        assert_eq!(placement(egui::vec2(1920.0, 1080.0), wide), wide);
        assert_eq!(placement(egui::vec2(1080.0, 1920.0), tall), tall);
        assert_eq!(placement(egui::vec2(1024.0, 768.0), wide), wide, "4:3 is cropped a little");
        assert_eq!(placement(egui::vec2(3440.0, 1440.0), wide), wide, "ultrawide too");
        let whole = placement(egui::vec2(1080.0, 1920.0), wide);
        assert_eq!((whole.height(), whole.width()), (1080.0, 607.5), "whole and not stretched");
        assert_eq!(whole.center(), wide.center());
        assert_eq!(placement(egui::vec2(1920.0, 1080.0), tall).width(), 1080.0);
    }

    #[test]
    fn rotated_video_maps_to_the_right_corner() {
        // One clockwise turn brings the stored bottom-left corner to the top-left.
        assert_eq!(stored_uv(egui::pos2(0.0, 0.0), 1), egui::pos2(0.0, 1.0));
        assert_eq!(stored_uv(egui::pos2(0.0, 0.0), 2), egui::pos2(1.0, 1.0));
        assert_eq!(stored_uv(egui::pos2(0.0, 0.0), 3), egui::pos2(1.0, 0.0));
        assert_eq!(upright(egui::vec2(16.0, 9.0), 1), egui::vec2(9.0, 16.0));
    }

    #[test]
    fn loaded_waits_for_the_first_frame_and_gives_up_on_bad_files() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sonusitory-infrastructure/tests/fixtures");
        for (file, has_frame) in [("rotated.mp4", true), ("missing.mp4", false)] {
            let mut wallpaper = Wallpaper::open(&egui::Context::default(), &fixtures.join(file));
            while !wallpaper.loaded() {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(wallpaper.next.is_some(), has_frame, "{file}");
        }
    }

    #[test]
    fn import_keeps_a_copy_with_an_upright_thumbnail() {
        let root = std::env::temp_dir().join(format!("sonusitory-backgrounds-{}", std::process::id()));
        let store = ImportedFiles::new(root.join("backgrounds"));
        let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sonusitory-infrastructure/tests/fixtures/rotated.mp4");
        let copy = import(&store, "background-0", &video).unwrap();
        let thumbnail = image::open(thumbnail_path(&copy)).unwrap();
        assert!(thumbnail.height() > thumbnail.width(), "64×48 rotated by the phone");
        assert!(store.owns(&copy) && store.owns(&thumbnail_path(&copy)));

        let fake = root.join("fake.mp4");
        std::fs::write(&fake, b"not a video").unwrap();
        assert!(import(&store, "background-1", &fake).is_err());
        assert_eq!(std::fs::read_dir(root.join("backgrounds")).unwrap().count(), 2, "nothing left from the failed one");
        std::fs::remove_dir_all(root).ok();
    }
}
