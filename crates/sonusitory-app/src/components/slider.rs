use crate::motion;
use crate::theme::{self, color, fmt_time, type_scale};
use eframe::egui::{self, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, epaint::PathShape};
use std::f32::consts::TAU;
use std::time::Duration;

#[derive(Clone, Copy)]
pub struct SliderColors {
    pub active: Color32,
    pub inactive: Color32,
}

impl SliderColors {
    pub fn themed(ui: &Ui) -> Self {
        let p = theme::palette(ui.ctx());
        Self { active: p.primary, inactive: p.surface_container_highest }
    }
}

/// Seek bar. While dragging it only previews; on release (or click)
/// it returns the chosen position in seconds. `wave` draws the animated Material 3 wave.
#[allow(clippy::too_many_arguments)] // drawing primitive: each parameter is a visual property
pub fn seek(
    ui: &mut Ui,
    id_salt: &str,
    position: f32,
    total: f32,
    width: f32,
    colors: SliderColors,
    wave: bool,
    playing: bool,
) -> Option<f32> {
    let height = if wave { 28.0 } else { 20.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let id = Id::unique(("seek", id_salt));
    let total = total.max(0.001);
    let to_value = |x: f32| ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) * total;

    let mut dragging: Option<f32> = ui.data(|d| d.get_temp(id));
    let mut result = None;
    if let Some(pointer) = response.interact_pointer_pos() {
        if response.dragged() {
            dragging = Some(to_value(pointer.x));
        }
        if response.clicked() {
            result = Some(to_value(pointer.x));
        }
    }
    if response.drag_stopped() {
        result = dragging.take();
    }
    ui.data_mut(|d| match dragging {
        Some(v) => {
            d.insert_temp(id, v);
        }
        None => {
            d.remove::<f32>(id);
        }
    });

    let shown = dragging.or(result).unwrap_or(position).clamp(0.0, total);
    let x = rect.left() + rect.width() * shown / total;
    let cy = rect.center().y;
    let ctx = ui.ctx().clone();
    let hover = motion::toggle(&ctx, id.with("hover"), response.hovered() || dragging.is_some(), motion::FAST);

    if wave {
        let amp = 3.0 * motion::toggle(&ctx, id.with("amp"), playing && dragging.is_none(), motion::MEDIUM);
        let phase = ctx.input(|i| i.time) as f32 * TAU * 0.6;
        let gap = 6.0;
        let end = (x - gap).max(rect.left());
        let points: Vec<Pos2> = (0..=((end - rect.left()) / 2.0) as usize)
            .map(|k| {
                let px = (rect.left() + k as f32 * 2.0).min(end);
                egui::pos2(px, cy + amp * (px / 32.0 * TAU - phase).sin())
            })
            .collect();
        if points.len() > 1 {
            ui.painter().add(PathShape::line(points, Stroke::new(4.0, colors.active)));
        }
        if x + gap < rect.right() {
            ui.painter().line_segment([egui::pos2(x + gap, cy), egui::pos2(rect.right(), cy)], Stroke::new(4.0, colors.inactive));
        }
        let thumb = Rect::from_center_size(egui::pos2(x, cy), Vec2::new(4.0, 18.0 + 4.0 * hover));
        ui.painter().rect_filled(thumb, CornerRadius::same(2), colors.active);
    } else {
        let track = Rect::from_min_max(egui::pos2(rect.left(), cy - 2.0), egui::pos2(rect.right(), cy + 2.0));
        ui.painter().rect_filled(track, CornerRadius::same(2), colors.inactive);
        ui.painter().rect_filled(Rect::from_min_max(track.min, egui::pos2(x, track.max.y)), CornerRadius::same(2), colors.active);
        let r = 6.0 + 2.0 * hover;
        if hover > 0.0 {
            ui.painter().circle_filled(egui::pos2(x, cy), r + 8.0 * hover, color::alpha(colors.active, 0.12 * hover));
        }
        ui.painter().circle_filled(egui::pos2(x, cy), r, colors.active);
    }

    // Time indicator above the pointer.
    if let Some(pointer) = response.hover_pos().filter(|_| total > 1.0) {
        let value = dragging.unwrap_or_else(|| to_value(pointer.x));
        let label = fmt_time(Duration::from_secs_f32(value));
        let p = theme::palette(&ctx);
        let galley = ui.painter().layout_no_wrap(label, type_scale::label_medium(), p.inverse_on_surface);
        let px = if dragging.is_some() { x } else { pointer.x };
        let bubble = Rect::from_center_size(egui::pos2(px, rect.top() - 16.0), galley.size() + Vec2::new(16.0, 8.0));
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("bubble")));
        painter.rect_filled(bubble, CornerRadius::same(12), p.inverse_surface);
        painter.galley(bubble.center() - galley.size() / 2.0, galley, p.inverse_on_surface);
    }
    result
}

/// Continuous 0–1 slider (volume, normalized speed). Mouse wheel: ±5 %.
pub fn continuous(ui: &mut Ui, id_salt: &str, value: f32, width: f32, colors: SliderColors) -> Option<f32> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click_and_drag());
    let mut out = None;
    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        out = Some(((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    }
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            out = Some((value + scroll.signum() * 0.05).clamp(0.0, 1.0));
        }
    }
    let v = out.unwrap_or(value);
    let cy = rect.center().y;
    let x = rect.left() + rect.width() * v;
    let hover = motion::toggle(ui.ctx(), Id::unique(("cont", id_salt)), response.hovered() || response.dragged(), motion::FAST);
    let track = Rect::from_min_max(egui::pos2(rect.left(), cy - 2.0), egui::pos2(rect.right(), cy + 2.0));
    ui.painter().rect_filled(track, CornerRadius::same(2), colors.inactive);
    ui.painter().rect_filled(Rect::from_min_max(track.min, egui::pos2(x, track.max.y)), CornerRadius::same(2), colors.active);
    if hover > 0.0 {
        ui.painter().circle_filled(egui::pos2(x, cy), 14.0 * hover, color::alpha(colors.active, 0.12 * hover));
    }
    ui.painter().circle_filled(egui::pos2(x, cy), 6.0 + 1.5 * hover, colors.active);
    out
}
