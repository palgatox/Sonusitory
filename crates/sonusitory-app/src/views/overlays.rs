use crate::components::{button, text};
use crate::i18n::tr;
use crate::motion;
use crate::theme::{self, color, icons, type_scale};
use eframe::egui::{self, Align2, CornerRadius, Id, Rect, Ui, UiBuilder, Vec2};

/// Scan indicator (bottom left).
pub fn scan_progress(ui: &mut Ui, area: Rect, done: usize, total: usize) {
    let p = theme::palette(ui.ctx());
    let card = Rect::from_min_size(egui::pos2(area.left() + 16.0, area.bottom() - 16.0 - 72.0), Vec2::new(300.0, 72.0));
    button::shadow(ui, card, CornerRadius::same(12), 0.3);
    ui.painter().rect_filled(card, CornerRadius::same(12), p.surface_container_high);
    ui.put(
        Rect::from_center_size(egui::pos2(card.left() + 32.0, card.center().y), Vec2::splat(24.0)),
        egui::Spinner::new().size(24.0).color(p.primary),
    );
    let label = if total == 0 {
        tr("Looking for files…", "Buscando archivos…").to_string()
    } else {
        tr(format!("Indexing {done} of {total}"), format!("Indexando {done} de {total}"))
    };
    ui.painter().text(
        egui::pos2(card.left() + 60.0, card.center().y - 10.0),
        Align2::LEFT_CENTER,
        tr("Updating library", "Actualizando biblioteca"),
        type_scale::title_small(),
        p.on_surface,
    );
    ui.painter().text(
        egui::pos2(card.left() + 60.0, card.center().y + 10.0),
        Align2::LEFT_CENTER,
        label,
        type_scale::body_small(),
        p.on_surface_variant,
    );
    let bar = Rect::from_min_size(egui::pos2(card.left() + 60.0, card.bottom() - 14.0), Vec2::new(card.width() - 80.0, 4.0));
    ui.painter().rect_filled(bar, CornerRadius::same(2), p.surface_container_highest);
    let fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * fraction, 4.0)), CornerRadius::same(2), p.primary);
}

/// FAB anchored at the bottom right of the area.
pub fn corner_fab(ui: &mut Ui, area: Rect, glyph: &str, label: Option<&str>, tooltip: &str) -> bool {
    let p = theme::palette(ui.ctx());
    let size = if label.is_some() { Vec2::new(220.0, 56.0) } else { Vec2::splat(56.0) };
    let rect = Rect::from_min_size(area.right_bottom() - size - Vec2::splat(20.0), size);
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    match label {
        Some(label) => button::extended_fab(&mut child, glyph, label, p.primary_container, p.on_primary_container).clicked(),
        None => button::fab(&mut child, glyph, 56.0, p.primary_container, p.on_primary_container, tooltip).clicked(),
    }
}

/// Snackbar: short message centered at the bottom, with a fade.
pub struct Snackbar {
    text: String,
    shown_at: f64,
}

impl Snackbar {
    const DURATION: f64 = 3.2;

    pub fn new(text: impl Into<String>, now: f64) -> Self {
        Self { text: text.into(), shown_at: now }
    }

    /// Draws; returns `false` once it has expired.
    pub fn show(&self, ui: &Ui, area: Rect) -> bool {
        let p = theme::palette(ui.ctx());
        let age = ui.input(|i| i.time) - self.shown_at;
        if age > Self::DURATION {
            return false;
        }
        let fade = motion::ease_out_cubic((age / 0.2) as f32).min(motion::ease_out_cubic(((Self::DURATION - age) / 0.3) as f32));
        let galley = text::single_line(ui, &self.text, type_scale::body_medium(), p.inverse_on_surface, 560.0);
        let size = Vec2::new(galley.size().x + 32.0, 48.0);
        let rect = Rect::from_center_size(egui::pos2(area.center().x, area.bottom() - 40.0 + 12.0 * (1.0 - fade)), size);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("snackbar")));
        painter.add(
            egui::Shadow { offset: [0, 3], blur: 10, spread: 0, color: color::alpha(egui::Color32::BLACK, 0.3 * fade) }
                .as_shape(rect, CornerRadius::same(8)),
        );
        painter.rect_filled(rect, CornerRadius::same(8), color::alpha(p.inverse_surface, fade));
        painter.galley_with_override_text_color(
            rect.left_center() + Vec2::new(16.0, -galley.size().y / 2.0),
            galley,
            color::alpha(p.inverse_on_surface, fade),
        );
        ui.ctx().request_repaint();
        true
    }
}

/// Empty state: library without music.
pub fn empty_library(ui: &mut Ui, scanning: bool) -> bool {
    let p = theme::palette(ui.ctx());
    let mut add = false;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.28).max(24.0));
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(120.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 60.0, p.secondary_container);
        button::paint_icon(ui, rect.center(), icons::LIBRARY_MUSIC, 56.0, p.on_secondary_container);
        ui.add_space(24.0);
        if scanning {
            ui.label(egui::RichText::new(tr("Looking for your music…", "Buscando tu música…")).font(type_scale::headline_small()));
            ui.label(
                egui::RichText::new(tr("This may take a while the first time.", "Esto puede tardar un poco la primera vez."))
                    .color(p.on_surface_variant),
            );
            return;
        }
        ui.label(egui::RichText::new(tr("Your library is empty", "Tu biblioteca está vacía")).font(type_scale::headline_small()));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(tr(
                "Add a music folder and Sonusitory will organize it by albums, artists and genres.",
                "Agrega una carpeta con música y Sonusitory la va a organizar por álbumes, artistas y géneros.",
            ))
            .color(p.on_surface_variant),
        );
        ui.add_space(24.0);
        add = button::filled_button(ui, Some(icons::FOLDER_OPEN), tr("Add folder", "Agregar carpeta"), p.primary, p.on_primary).clicked();
    });
    add
}
