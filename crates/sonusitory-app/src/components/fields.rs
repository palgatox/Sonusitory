use super::button::paint_icon;
use crate::motion;
use crate::theme::{self, color, icons, type_scale};
use eframe::egui::{self, Align2, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2};

/// Rounded search field (40 px), with an icon and a clear button.
pub fn search_field(ui: &mut Ui, text: &mut String, width: f32, hint: &str) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
    let id = ui.unique_id().with("search-field");
    let focused = ui.ctx().memory(|m| m.has_focus(id));
    let focus = motion::toggle(ui.ctx(), id.with("focus"), focused, motion::FAST);
    ui.painter().rect_filled(rect, CornerRadius::same(20), color::lerp(p.surface_container_high, p.surface_container_highest, focus));
    if focus > 0.0 {
        ui.painter().rect_stroke(rect, CornerRadius::same(20), Stroke::new(1.5, color::alpha(p.primary, focus)), StrokeKind::Inside);
    }
    paint_icon(ui, egui::pos2(rect.left() + 22.0, rect.center().y), icons::SEARCH, 20.0, p.on_surface_variant);
    let edit_rect = Rect::from_min_max(egui::pos2(rect.left() + 42.0, rect.top()), egui::pos2(rect.right() - 40.0, rect.bottom()));
    let response = ui.put(
        edit_rect,
        TextEdit::singleline(text)
            .id(id)
            .frame(egui::Frame::NONE)
            .hint_text(egui::RichText::new(hint).color(p.on_surface_variant))
            .font(type_scale::body_medium())
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(edit_rect.width()),
    );
    if !text.is_empty() {
        let clear = Rect::from_center_size(egui::pos2(rect.right() - 22.0, rect.center().y), Vec2::splat(32.0));
        let r = ui.interact(clear, id.with("clear"), Sense::click());
        if r.hovered() {
            ui.painter().circle_filled(clear.center(), 16.0, p.state_layer(true, false));
        }
        paint_icon(ui, clear.center(), icons::CLOSE, 18.0, p.on_surface_variant);
        if r.clicked() {
            text.clear();
        }
    }
    response
}

/// Material 3 switch (52×32) with a check icon when on.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(52.0, 32.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = motion::toggle(ui.ctx(), response.id, *on, motion::FAST);
    let radius = CornerRadius::same(16);
    ui.painter().rect_filled(rect, radius, color::lerp(p.surface_container_highest, p.primary, t));
    if t < 1.0 {
        ui.painter().rect_stroke(rect, radius, Stroke::new(2.0, color::alpha(p.outline, 1.0 - t)), StrokeKind::Inside);
    }
    let pressed = response.is_pointer_button_down_on();
    let r = if pressed { 14.0 } else { 8.0 + 4.0 * t };
    let cx = rect.left() + 16.0 + (rect.width() - 32.0) * t;
    if response.hovered() {
        ui.painter().circle_filled(egui::pos2(cx, rect.center().y), 20.0, p.state_layer(true, pressed));
    }
    ui.painter().circle_filled(egui::pos2(cx, rect.center().y), r, color::lerp(p.outline, p.on_primary, t));
    if t > 0.5 {
        paint_icon(ui, egui::pos2(cx, rect.center().y), icons::CHECK, 16.0, color::alpha(p.on_primary_container, (t - 0.5) * 2.0));
    }
    response
}

/// Segmented buttons: returns the chosen index if it changed.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: usize) -> Option<usize> {
    let p = theme::palette(ui.ctx());
    let widths: Vec<f32> = options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            ui.painter().layout_no_wrap((*o).to_owned(), type_scale::label_large(), p.on_surface).size().x
                + if i == selected { 58.0 } else { 40.0 }
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 40.0), Sense::hover());
    let mut x = rect.left();
    let mut out = None;
    for (i, (label, w)) in options.iter().zip(&widths).enumerate() {
        let seg = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(*w, 40.0));
        let radius = CornerRadius {
            nw: if i == 0 { 20 } else { 0 },
            sw: if i == 0 { 20 } else { 0 },
            ne: if i + 1 == options.len() { 20 } else { 0 },
            se: if i + 1 == options.len() { 20 } else { 0 },
        };
        let r = ui.interact(seg, ui.unique_id().with(("seg", i)), Sense::click());
        if i == selected {
            ui.painter().rect_filled(seg, radius, p.secondary_container);
        } else if r.hovered() {
            ui.painter().rect_filled(seg, radius, p.state_layer(true, false));
        }
        ui.painter().rect_stroke(seg, radius, Stroke::new(1.0, p.outline), StrokeKind::Inside);
        let fg = if i == selected { p.on_secondary_container } else { p.on_surface };
        if i == selected {
            paint_icon(ui, egui::pos2(seg.left() + 24.0, seg.center().y), icons::CHECK, 18.0, fg);
            ui.painter().text(egui::pos2(seg.left() + 38.0, seg.center().y), Align2::LEFT_CENTER, *label, type_scale::label_large(), fg);
        } else {
            ui.painter().text(seg.center(), Align2::CENTER_CENTER, *label, type_scale::label_large(), fg);
        }
        if r.clicked() && i != selected {
            out = Some(i);
        }
        x += w;
    }
    out
}

/// Outlined text field (dialogs).
pub fn outlined_text(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let p = theme::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::hover());
    let response = ui.put(
        rect.shrink2(Vec2::new(16.0, 0.0)),
        TextEdit::singleline(text).frame(egui::Frame::NONE).hint_text(hint).font(type_scale::body_large()).align(egui::Align2::LEFT_CENTER),
    );
    let stroke = if response.has_focus() { Stroke::new(2.0, p.primary) } else { Stroke::new(1.0, p.outline) };
    ui.painter().rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);
    response
}
