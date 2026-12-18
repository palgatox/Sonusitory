use crate::components::button::paint_icon;
use crate::covers::{CoverCache, CoverColors};
use crate::theme::{self, icons};
use eframe::egui::{self, CornerRadius, Pos2, Rect, Ui, Vec2};
use std::path::Path;

/// Paints the cover (with optional zoom, centered) or a placeholder.
/// If `rect` isn't square, the image is cropped instead of distorted.
pub fn paint(ui: &Ui, covers: &mut CoverCache, path: Option<&Path>, rect: Rect, radius: CornerRadius, zoom: f32) -> Option<CoverColors> {
    paint_framed(ui, covers, path, rect, radius, egui::pos2(0.5, 0.5), zoom)
}

/// Like `paint`, choosing which image point sits at the center (`focus`, 0–1).
#[allow(clippy::too_many_arguments)] // drawing primitive: each parameter is a visual property
pub fn paint_framed(
    ui: &Ui,
    covers: &mut CoverCache,
    path: Option<&Path>,
    rect: Rect,
    radius: CornerRadius,
    focus: Pos2,
    zoom: f32,
) -> Option<CoverColors> {
    // Resolution from the real on-screen size (Windows scaling and framing zoom).
    let pixels = rect.width().max(rect.height()) * ui.ctx().pixels_per_point() * zoom.max(1.0);
    let request = crate::covers::bucket_for(pixels);
    match path.and_then(|p| covers.get(p, request)) {
        Some((texture, colors)) => {
            let uv = crop_uv(texture.resolution_vec2(), rect.width() / rect.height().max(1.0), focus, zoom);
            egui::Image::new(&texture).uv(uv).corner_radius(radius).paint_at(ui, rect);
            Some(colors)
        }
        None => {
            let p = theme::palette(ui.ctx());
            ui.painter().rect_filled(rect, radius, p.surface_container_highest);
            paint_icon(ui, rect.center(), icons::MUSIC_NOTE, (rect.height() * 0.36).min(96.0), p.on_surface_variant);
            None
        }
    }
}

/// Visible region (in image pixels) for a frame with aspect ratio `aspect`.
pub fn visible_size(image: Vec2, aspect: f32, zoom: f32) -> Vec2 {
    let (mut w, mut h) = (image.x, image.x / aspect.max(0.01));
    if h > image.y {
        h = image.y;
        w = image.y * aspect;
    }
    Vec2::new(w, h) / zoom.max(1.0)
}

/// Clamps `focus` to the range where the crop stays fully inside the image.
pub fn clamp_focus(image: Vec2, aspect: f32, focus: Pos2, zoom: f32) -> Pos2 {
    let size = visible_size(image, aspect, zoom);
    let half = Vec2::new(size.x / image.x.max(1.0), size.y / image.y.max(1.0)) / 2.0;
    egui::pos2(focus.x.clamp(half.x, 1.0 - half.x), focus.y.clamp(half.y, 1.0 - half.y))
}

/// UV coordinates of the crop: frame aspect ratio, centered on `focus`, with `zoom`.
pub fn crop_uv(image: Vec2, aspect: f32, focus: Pos2, zoom: f32) -> Rect {
    let size = visible_size(image, aspect, zoom);
    let center = clamp_focus(image, aspect, focus, zoom);
    Rect::from_center_size(center, Vec2::new(size.x / image.x.max(1.0), size.y / image.y.max(1.0)))
}

/// Rounded top corners (image inside a card).
pub fn top_radius(r: u8) -> CornerRadius {
    CornerRadius { nw: r, ne: r, sw: 0, se: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Rect, b: Rect) -> bool {
        (a.min - b.min).length() < 1e-4 && (a.max - b.max).length() < 1e-4
    }

    #[test]
    fn square_image_in_square_frame_is_untouched() {
        let uv = crop_uv(Vec2::splat(500.0), 1.0, egui::pos2(0.5, 0.5), 1.0);
        assert!(close(uv, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))));
    }

    #[test]
    fn tall_frame_crops_sides_without_stretching() {
        // Square image in half a cell (height = 2× width): the middle strip shows.
        let uv = crop_uv(Vec2::splat(400.0), 0.5, egui::pos2(0.5, 0.5), 1.0);
        assert!(close(uv, Rect::from_min_max(egui::pos2(0.25, 0.0), egui::pos2(0.75, 1.0))));
    }

    #[test]
    fn focus_and_zoom_are_clamped_inside_image() {
        // 2:1 panorama, square frame, focus on the left edge: doesn't leave the image.
        let uv = crop_uv(Vec2::new(800.0, 400.0), 1.0, egui::pos2(0.0, 0.5), 1.0);
        assert!(close(uv, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(0.5, 1.0))));
        let zoomed = crop_uv(Vec2::splat(400.0), 1.0, egui::pos2(1.0, 1.0), 2.0);
        assert!(close(zoomed, Rect::from_min_max(egui::pos2(0.5, 0.5), egui::pos2(1.0, 1.0))));
    }
}
