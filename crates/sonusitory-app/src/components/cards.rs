use super::{button, cover, text};
use crate::covers::CoverCache;
use crate::motion;
use crate::theme::{self, Weight, color, icons, type_scale};
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Response, Sense, Ui, Vec2};
use sonusitory_domain::PlaylistCover;
use std::path::Path;

pub const CARD_TEXT_HEIGHT: f32 = 60.0;
const RADIUS: u8 = 12;

/// Album card: cover that zooms on hover + title and subtitle.
pub fn album(ui: &mut Ui, covers: &mut CoverCache, width: f32, art: Option<&Path>, title: &str, subtitle: &str) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, width + CARD_TEXT_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::MEDIUM);
    let radius = CornerRadius::same(RADIUS);
    button::shadow(ui, rect, radius, 0.10 + 0.18 * hover);
    ui.painter().rect_filled(rect, radius, p.surface_container_low);
    let art_rect = Rect::from_min_size(rect.min, Vec2::splat(width));
    cover::paint(ui, covers, art, art_rect, cover::top_radius(RADIUS), 1.0 + 0.07 * hover);
    ui.painter().rect_filled(rect, radius, color::alpha(p.on_surface, 0.05 * hover));
    let left = rect.left() + 12.0;
    let max = width - 24.0;
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(left, art_rect.bottom() + 12.0),
        Align2::LEFT_TOP,
        title,
        type_scale::title_small(),
        p.on_surface,
        max,
    );
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(left, art_rect.bottom() + 33.0),
        Align2::LEFT_TOP,
        subtitle,
        type_scale::body_small(),
        p.on_surface_variant,
        max,
    );
    response
}

/// Artist: circular image and centered name.
pub fn artist(ui: &mut Ui, covers: &mut CoverCache, width: f32, art: Option<&Path>, name: &str, subtitle: &str) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, width + CARD_TEXT_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::MEDIUM);
    let art_rect = Rect::from_min_size(rect.min, Vec2::splat(width)).shrink(8.0 * (1.0 - hover) + 4.0);
    let round = CornerRadius::same((art_rect.width() / 2.0).min(255.0) as u8);
    button::shadow(ui, art_rect, round, 0.15 + 0.2 * hover);
    cover::paint(ui, covers, art, art_rect, round, 1.0);
    let cx = rect.center().x;
    let top = rect.top() + width + 10.0;
    text::paint(ui.painter(), ui, egui::pos2(cx, top), Align2::CENTER_TOP, name, type_scale::title_small(), p.on_surface, width - 8.0);
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(cx, top + 21.0),
        Align2::CENTER_TOP,
        subtitle,
        type_scale::body_small(),
        p.on_surface_variant,
        width - 8.0,
    );
    response
}

/// Classic Material palette used to tint genres.
const GENRE_COLORS: [u32; 19] = [
    0xF44336, 0xE91E63, 0x9C27B0, 0x673AB7, 0x3F51B5, 0x2196F3, 0x03A9F4, 0x00BCD4, 0x009688, 0x4CAF50, 0x8BC34A, 0xCDDC39, 0xFFEB3B,
    0xFFC107, 0xFF9800, 0xFF5722, 0x795548, 0x9E9E9E, 0x607D8B,
];

pub fn genre_color(name: &str) -> Color32 {
    let hash = name.to_lowercase().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    theme::seed_color(GENRE_COLORS[(hash % GENRE_COLORS.len() as u64) as usize])
}

/// Genre: solid color card with a large name.
pub fn genre(ui: &mut Ui, width: f32, height: f32, name: &str, subtitle: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::MEDIUM);
    let fill = genre_color(name);
    let fg = color::on_color(fill);
    let radius = CornerRadius::same(RADIUS);
    button::shadow(ui, rect, radius, 0.12 + 0.2 * hover);
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter().rect_filled(rect, radius, color::alpha(Color32::WHITE, 0.08 * hover));
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        rect.right_bottom() + Vec2::new(-10.0 + 6.0 * hover, 18.0),
        Align2::RIGHT_BOTTOM,
        icons::MUSIC_NOTE,
        icons::font(height * 0.75),
        color::alpha(fg, 0.12),
    );
    text::paint(
        &painter,
        ui,
        rect.left_top() + Vec2::new(16.0, 16.0),
        Align2::LEFT_TOP,
        name,
        theme::font(Weight::Display, 22.0),
        fg,
        width - 32.0,
    );
    text::paint(
        &painter,
        ui,
        rect.left_bottom() + Vec2::new(16.0, -14.0),
        Align2::LEFT_BOTTOM,
        subtitle,
        type_scale::body_medium(),
        color::alpha(fg, 0.8),
        width - 32.0,
    );
    response
}

/// Playlist: 2×2 cover mosaic (or an icon if empty).
pub fn playlist(
    ui: &mut Ui,
    covers: &mut CoverCache,
    width: f32,
    cover: Option<&PlaylistCover>,
    arts: &[&Path],
    name: &str,
    subtitle: &str,
) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, width + CARD_TEXT_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::MEDIUM);
    let radius = CornerRadius::same(RADIUS);
    button::shadow(ui, rect, radius, 0.10 + 0.18 * hover);
    ui.painter().rect_filled(rect, radius, p.surface_container_low);
    let art_rect = Rect::from_min_size(rect.min, Vec2::splat(width));
    playlist_art(ui, covers, cover, arts, art_rect, cover::top_radius(RADIUS));
    ui.painter().rect_filled(rect, radius, color::alpha(p.on_surface, 0.05 * hover));
    let max = width - 24.0;
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(rect.left() + 12.0, art_rect.bottom() + 12.0),
        Align2::LEFT_TOP,
        name,
        type_scale::title_small(),
        p.on_surface,
        max,
    );
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(rect.left() + 12.0, art_rect.bottom() + 33.0),
        Align2::LEFT_TOP,
        subtitle,
        type_scale::body_small(),
        p.on_surface_variant,
        max,
    );
    response
}

/// Collage of covers from different albums: 1 = full, 2 = halves, 3 = half + two
/// quarters, 4 = 2×2 grid. Without covers, a playlist icon.
pub fn mosaic(ui: &Ui, covers: &mut CoverCache, arts: &[&Path], rect: Rect, radius: CornerRadius) {
    let p = theme::palette(ui.ctx());
    let cells = mosaic_cells(arts.len().min(4), rect, radius);
    if cells.is_empty() {
        ui.painter().rect_filled(rect, radius, p.primary_container);
        button::paint_icon(ui, rect.center(), icons::QUEUE_MUSIC, rect.height() * 0.4, p.on_primary_container);
        return;
    }
    for (art, (cell, corners)) in arts.iter().zip(cells) {
        cover::paint(ui, covers, Some(art), cell, corners, 1.0);
    }
}

/// Rects (and rounded corners) of each cover in the collage.
fn mosaic_cells(count: usize, rect: Rect, r: CornerRadius) -> Vec<(Rect, CornerRadius)> {
    let (left, right) = rect.split_left_right_at_fraction(0.5);
    let corners = |nw, ne, sw, se| CornerRadius { nw, ne, sw, se };
    match count {
        0 => Vec::new(),
        1 => vec![(rect, r)],
        2 => vec![(left, corners(r.nw, 0, r.sw, 0)), (right, corners(0, r.ne, 0, r.se))],
        3 => {
            let (top, bottom) = right.split_top_bottom_at_fraction(0.5);
            vec![(left, corners(r.nw, 0, r.sw, 0)), (top, corners(0, r.ne, 0, 0)), (bottom, corners(0, 0, 0, r.se))]
        }
        _ => {
            let (tl, bl) = left.split_top_bottom_at_fraction(0.5);
            let (tr, br) = right.split_top_bottom_at_fraction(0.5);
            vec![(tl, corners(r.nw, 0, 0, 0)), (tr, corners(0, r.ne, 0, 0)), (bl, corners(0, 0, r.sw, 0)), (br, corners(0, 0, 0, r.se))]
        }
    }
}

/// A playlist's art: its custom image (with framing) or the cover collage.
pub fn playlist_art(ui: &Ui, covers: &mut CoverCache, cover: Option<&PlaylistCover>, arts: &[&Path], rect: Rect, radius: CornerRadius) {
    match cover {
        Some(c) => {
            cover::paint_framed(ui, covers, Some(&c.image), rect, radius, egui::pos2(c.focus_x, c.focus_y), c.zoom);
        }
        None => mosaic(ui, covers, arts, rect, radius),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mosaic_layouts_cover_the_whole_square() {
        let rect = Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(100.0));
        for count in 1..=4 {
            let cells = mosaic_cells(count, rect, CornerRadius::same(12));
            assert_eq!(cells.len(), count);
            let area: f32 = cells.iter().map(|(c, _)| c.area()).sum();
            assert!((area - rect.area()).abs() < 0.01, "{count} cells cover everything without overlapping");
        }
        assert_eq!(mosaic_cells(2, rect, CornerRadius::same(12))[0].0.width(), 50.0, "dos discos: mitades");
        assert!(mosaic_cells(0, rect, CornerRadius::same(12)).is_empty());
    }
}
