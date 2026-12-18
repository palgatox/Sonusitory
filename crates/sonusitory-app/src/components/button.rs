use crate::i18n::tr;
use crate::motion;
use crate::theme::{self, color, icons, type_scale};
use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Response, Sense, Shape, Stroke, Ui, Vec2, epaint::PathShape};
use std::f32::consts::TAU;

pub fn paint_icon(ui: &Ui, center: Pos2, glyph: &str, size: f32, color: Color32) {
    ui.painter().text(center, Align2::CENTER_CENTER, glyph, icons::font(size), color);
}

/// Standard icon button (40×40, 20 px icon) with a circular state layer.
pub fn icon_button(ui: &mut Ui, glyph: &str, color: Color32, tooltip: &str) -> Response {
    icon_button_sized(ui, glyph, 40.0, 20.0, color, tooltip)
}

pub fn icon_button_sized(ui: &mut Ui, glyph: &str, box_size: f32, icon_size: f32, color: Color32, tooltip: &str) -> Response {
    icon_button_enabled(ui, glyph, box_size, icon_size, color, tooltip, true)
}

/// Like `icon_button_sized`; when disabled it dims and doesn't respond (neither hover nor click).
pub fn icon_button_enabled(
    ui: &mut Ui,
    glyph: &str,
    box_size: f32,
    icon_size: f32,
    color: Color32,
    tooltip: &str,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(box_size), sense);
    // Smooth transition between enabled and disabled (e.g. when a track is added).
    let on = motion::toggle(ui.ctx(), response.id.with("enabled"), enabled, motion::MEDIUM);
    let color = color::alpha(color, (color.a() as f32 / 255.0) * (0.38 + 0.62 * on));
    if !enabled {
        paint_icon(ui, rect.center(), glyph, icon_size, color);
        return response;
    }
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
    // Hover layer visible on colored backgrounds too (bar tinted by the cover).
    let layer = if response.is_pointer_button_down_on() { 0.20 } else { 0.13 * hover };
    if layer > 0.0 {
        ui.painter().circle_filled(rect.center(), box_size / 2.0, color::alpha(color, layer));
    }
    paint_icon(ui, rect.center(), glyph, icon_size, color);
    if tooltip.is_empty() { response } else { response.on_hover_text(tooltip) }
}

/// Toggle button (shuffle, repeat…): active = accent color + dot below;
/// off = clearly visible "inactive" color (not dimmed like a disabled button).
#[allow(clippy::too_many_arguments)] // drawing primitive: each parameter is a visual property
pub fn toggle_button(
    ui: &mut Ui,
    glyph: &str,
    box_size: f32,
    icon_size: f32,
    active: bool,
    on: Color32,
    off: Color32,
    tooltip: &str,
) -> Response {
    let t = motion::toggle(ui.ctx(), ui.next_auto_id().with("toggle"), active, motion::FAST);
    let response = icon_button_sized(ui, glyph, box_size, icon_size, color::lerp(off, on, t), tooltip);
    if t > 0.0 {
        let dot = response.rect.center_bottom() - Vec2::new(0.0, box_size * 0.1);
        ui.painter().circle_filled(dot, 2.0 * t, color::alpha(on, t));
    }
    response
}

/// Text button (optional icon) in the given color; pill with a state layer.
pub fn text_button(ui: &mut Ui, glyph: Option<&str>, label: &str, color: Color32) -> Response {
    pill(ui, glyph, label, Color32::TRANSPARENT, color, 12.0)
}

pub fn filled_button(ui: &mut Ui, glyph: Option<&str>, label: &str, container: Color32, content: Color32) -> Response {
    pill(ui, glyph, label, container, content, 24.0)
}

pub fn tonal_button(ui: &mut Ui, glyph: Option<&str>, label: &str) -> Response {
    let p = theme::palette(ui.ctx());
    pill(ui, glyph, label, p.secondary_container, p.on_secondary_container, 24.0)
}

fn pill(ui: &mut Ui, glyph: Option<&str>, label: &str, container: Color32, content: Color32, pad: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), type_scale::label_large(), content);
    let icon_w = if glyph.is_some() { 18.0 + 8.0 } else { 0.0 };
    let size = Vec2::new(pad * 2.0 + icon_w + galley.size().x - if glyph.is_some() { 4.0 } else { 0.0 }, 40.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
    let layer = if response.is_pointer_button_down_on() { 0.12 } else { 0.08 * hover };
    let radius = CornerRadius::same(20);
    if container != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, radius, container);
    }
    if layer > 0.0 {
        ui.painter().rect_filled(rect, radius, color::alpha(content, layer));
    }
    let mut x = rect.left() + pad - if glyph.is_some() { 4.0 } else { 0.0 };
    if let Some(glyph) = glyph {
        paint_icon(ui, egui::pos2(x + 9.0, rect.center().y), glyph, 18.0, content);
        x += icon_w;
    }
    ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, content);
    response
}

/// Rounded-square FAB (Material 3).
pub fn fab(ui: &mut Ui, glyph: &str, size: f32, container: Color32, content: Color32, tooltip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let radius = CornerRadius::same((size * 0.28) as u8);
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
    shadow(ui, rect, radius, 0.25 + 0.15 * hover);
    ui.painter().rect_filled(rect, radius, container);
    ui.painter().rect_filled(rect, radius, color::alpha(content, 0.08 * hover));
    paint_icon(ui, rect.center(), glyph, size * 0.43, content);
    response.on_hover_text(tooltip)
}

/// Extended FAB: icon + label.
pub fn extended_fab(ui: &mut Ui, glyph: &str, label: &str, container: Color32, content: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.to_owned(), type_scale::label_large(), content);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(16.0 + 24.0 + 12.0 + galley.size().x + 20.0, 56.0), Sense::click());
    let radius = CornerRadius::same(16);
    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
    shadow(ui, rect, radius, 0.25 + 0.15 * hover);
    ui.painter().rect_filled(rect, radius, container);
    ui.painter().rect_filled(rect, radius, color::alpha(content, 0.08 * hover));
    paint_icon(ui, egui::pos2(rect.left() + 28.0, rect.center().y), glyph, 24.0, content);
    ui.painter().galley(egui::pos2(rect.left() + 52.0, rect.center().y - galley.size().y / 2.0), galley, content);
    response
}

pub fn shadow(ui: &Ui, rect: egui::Rect, radius: CornerRadius, strength: f32) {
    let shadow = egui::Shadow { offset: [0, 3], blur: 12, spread: 0, color: color::alpha(Color32::BLACK, strength) };
    ui.painter().add(shadow.as_shape(rect, radius));
}

/// Play/pause button with a morphing shape: "square" when paused,
/// wavy "sun" while playing (like the expressive Material 3 player).
pub fn play_pause(ui: &mut Ui, playing: bool, size: f32, container: Color32, content: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let ctx = ui.ctx().clone();
    let t = motion::toggle(&ctx, response.id.with("shape"), playing, motion::MEDIUM);
    let hover = motion::toggle(&ctx, response.id, response.hovered(), motion::FAST);
    let press = if response.is_pointer_button_down_on() { 0.94 } else { 1.0 };
    let r = size / 2.0 * press;
    let spin = if playing { (ctx.input(|i| i.time) as f32 * 0.35) % TAU } else { 0.0 };
    let points: Vec<Pos2> = (0..96)
        .map(|k| {
            let a = k as f32 / 96.0 * TAU;
            let square = r / (a.cos().abs().powi(4) + a.sin().abs().powi(4)).powf(0.25) * 0.86;
            let sunny = r * (0.90 + 0.07 * (8.0 * (a - spin)).cos());
            let radius = square + (sunny - square) * t;
            rect.center() + Vec2::angled(a) * radius
        })
        .collect();
    let fill = color::lerp(container, content, 0.08 * hover);
    // Fan from the center: valid for star-shaped (non-convex) shapes.
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), fill);
    for p in &points {
        mesh.colored_vertex(*p, fill);
    }
    for k in 0..points.len() as u32 {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % points.len() as u32);
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().add(PathShape::closed_line(points, Stroke::new(1.0, fill)));
    let icon_size = size * 0.42;
    for (glyph, alpha) in [(icons::PAUSE, t), (icons::PLAY, 1.0 - t)] {
        if alpha > 0.01 {
            paint_icon(ui, rect.center(), glyph, icon_size * (0.7 + 0.3 * alpha), color::alpha(content, alpha));
        }
    }
    response.on_hover_text(if playing { tr("Pause", "Pausar") } else { tr("Play", "Reproducir") })
}
