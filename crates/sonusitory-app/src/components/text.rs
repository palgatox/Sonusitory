use eframe::egui::{self, Align2, Color32, FontId, Galley, Painter, Pos2, Rect, TextFormat, Ui, text::LayoutJob};
use std::sync::Arc;

/// Single-line galley, truncated with "…" if it exceeds `max_width`.
pub fn single_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap =
        egui::text::TextWrapping { max_width: max_width.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Paints one line of text anchored at `pos` by `align`, truncated to `max_width`.
#[allow(clippy::too_many_arguments)] // drawing primitive: each parameter is a visual property
pub fn paint(painter: &Painter, ui: &Ui, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, max_width: f32) -> Rect {
    let galley = single_line(ui, text, font, color, max_width);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}
