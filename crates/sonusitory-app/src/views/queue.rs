use crate::action::Action;
use crate::components::{button, cover, text};
use crate::covers::CoverCache;
use crate::i18n::{self, tr};
use crate::motion;
use crate::theme::{self, color, fmt_time, icons, type_scale};
use eframe::egui::{self, Align2, CornerRadius, Rect, ScrollArea, Sense, Ui, Vec2};
use sonusitory_domain::Track;
use std::time::Duration;

pub const WIDTH: f32 = 400.0;
const ROW: f32 = 64.0;

/// Side panel with the queue. `jump_to_current` centers the current track (when opened).
pub fn show(ui: &mut Ui, queue: &[&Track], cursor: usize, covers: &mut CoverCache, jump_to_current: bool, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(tr("Up next", "A continuación")).font(type_scale::title_large()));
            let remaining: Duration = queue.iter().skip(cursor + 1).map(|t| t.duration).sum();
            ui.label(
                egui::RichText::new(tr(
                    format!("{} in queue · {} left", queue.len(), fmt_time(remaining)),
                    format!("{} en cola · {} restantes", queue.len(), fmt_time(remaining)),
                ))
                .font(type_scale::body_medium())
                .color(p.on_surface_variant),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(8.0);
            if button::icon_button(ui, icons::CLOSE, p.on_surface_variant, tr("Close", "Cerrar")).clicked() {
                actions.push(Action::ToggleQueue);
            }
        });
    });
    ui.add_space(8.0);
    if queue.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(tr("The queue is empty", "La cola está vacía"))
                    .font(type_scale::title_medium())
                    .color(p.on_surface_variant),
            );
        });
        return;
    }
    let mut area = ScrollArea::vertical().id_salt("queue").auto_shrink(false);
    if jump_to_current {
        area = area.vertical_scroll_offset((cursor as f32 * ROW - ROW * 2.0).max(0.0));
    }
    area.show_rows(ui, ROW, queue.len(), |ui, range| {
        for i in range {
            let track = queue[i];
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
            let current = i == cursor;
            let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
            let row = rect.shrink2(Vec2::new(8.0, 2.0));
            if current {
                ui.painter().rect_filled(row, CornerRadius::same(12), p.secondary_container);
            }
            if hover > 0.0 {
                ui.painter().rect_filled(row, CornerRadius::same(12), color::alpha(p.on_surface, 0.06 * hover));
            }
            let art = Rect::from_min_size(row.min + Vec2::new(10.0, 8.0), Vec2::splat(44.0));
            cover::paint(ui, covers, Some(&track.path), art, CornerRadius::same(8), 1.0);
            let x = art.right() + 14.0;
            let max = row.right() - x - 64.0;
            let fg = if current { p.on_secondary_container } else { p.on_surface };
            text::paint(
                ui.painter(),
                ui,
                egui::pos2(x, row.center().y - 2.0),
                Align2::LEFT_BOTTOM,
                &track.title,
                type_scale::title_small(),
                fg,
                max,
            );
            text::paint(
                ui.painter(),
                ui,
                egui::pos2(x, row.center().y + 2.0),
                Align2::LEFT_TOP,
                i18n::name(&track.artist),
                type_scale::body_small(),
                p.on_surface_variant,
                max,
            );
            let right = egui::pos2(row.right() - 28.0, row.center().y);
            if response.hovered() && !current {
                let close = Rect::from_center_size(right, Vec2::splat(36.0));
                let r = ui.interact(close, response.id.with("remove"), Sense::click());
                button::paint_icon(ui, right, icons::CLOSE, 18.0, if r.hovered() { p.on_surface } else { p.on_surface_variant });
                if r.clicked() {
                    actions.push(Action::RemoveFromQueue(i));
                    continue;
                }
            } else {
                ui.painter().text(right, Align2::CENTER_CENTER, fmt_time(track.duration), type_scale::body_small(), p.on_surface_variant);
            }
            if response.clicked() && !current {
                actions.push(Action::JumpInQueue(i));
            }
        }
    });
}
