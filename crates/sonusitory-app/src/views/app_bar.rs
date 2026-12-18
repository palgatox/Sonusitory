use crate::action::{Action, Route, Tab};
use crate::components::{button, fields, text};
use crate::i18n::tr;
use crate::motion;
use crate::theme::{self, Weight, color, font, icons, type_scale};
use eframe::egui::{self, Align2, CursorIcon, Id, Rect, Sense, Ui, Vec2};

pub const HEIGHT: f32 = 64.0;

pub struct AppBarProps<'a> {
    pub route: Route,
    pub title: Option<&'a str>,
    pub can_go_back: bool,
    pub elevated: bool,
}

/// Desktop top bar: uppercase tabs or a title with "back", search and actions.
pub fn show(ui: &mut Ui, props: &AppBarProps, search: &mut String, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let rect = ui.max_rect();
    let elevation = motion::toggle(ui.ctx(), Id::unique("app-bar-elevation"), props.elevated, motion::MEDIUM);
    ui.painter().rect_filled(rect, 0.0, color::lerp(p.surface, color::lerp(p.surface, p.primary, 0.08), elevation));
    if elevation > 0.0 {
        let shadow = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom()), egui::pos2(rect.right(), rect.bottom() + 6.0));
        let mut mesh = egui::Mesh::default();
        let dark = color::alpha(egui::Color32::BLACK, 0.18 * elevation);
        let clear = color::alpha(egui::Color32::BLACK, 0.0);
        mesh.colored_vertex(shadow.left_top(), dark);
        mesh.colored_vertex(shadow.right_top(), dark);
        mesh.colored_vertex(shadow.left_bottom(), clear);
        mesh.colored_vertex(shadow.right_bottom(), clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, Id::unique("app-bar-shadow"))).add(mesh);
    }

    let narrow = rect.width() < 1100.0;
    ui.horizontal_centered(|ui| {
        ui.add_space(8.0);
        match props.route {
            Route::Library(current) => {
                for tab in Tab::ALL {
                    tab_label(ui, tab, current == tab, if narrow { 16.0 } else { 20.0 }, actions);
                }
            }
            _ => {
                if props.can_go_back && button::icon_button(ui, icons::ARROW_BACK, p.on_surface, tr("Back", "Atrás")).clicked() {
                    actions.push(Action::Back);
                }
                ui.add_space(8.0);
                if let Some(title) = props.title {
                    let max = (rect.width() - 520.0).max(120.0);
                    let galley = text::single_line(ui, title, type_scale::title_large(), p.on_surface, max);
                    let (r, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                    ui.painter().galley(r.min, galley, p.on_surface);
                }
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(12.0);
            if button::icon_button(ui, icons::SETTINGS, p.on_surface_variant, tr("Settings", "Ajustes")).clicked() {
                actions.push(Action::Navigate(Route::Settings));
            }
            if button::icon_button(ui, icons::FILE_OPEN, p.on_surface_variant, tr("Open file", "Abrir archivo")).clicked() {
                actions.push(Action::OpenFile);
            }
            ui.add_space(4.0);
            let width = if narrow { 220.0 } else { 280.0 };
            let response = fields::search_field(ui, search, width, tr("Search your library", "Buscar en tu biblioteca"));
            if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                response.request_focus();
            }
            if response.changed() && !search.is_empty() && !matches!(props.route, Route::Library(_)) {
                actions.push(Action::Navigate(Route::Library(Tab::Albums)));
            }
        });
    });
}

/// Tab: smooth transition between Light and SemiBold weight, same width reserved for both.
fn tab_label(ui: &mut Ui, tab: Tab, selected: bool, size: f32, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let label = tab.label();
    let bold = ui.painter().layout_no_wrap(label.into(), font(Weight::SemiBold, size), p.on_surface);
    let light = ui.painter().layout_no_wrap(label.into(), font(Weight::Light, size), p.on_surface);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(bold.size().x.max(light.size().x) + 24.0, HEIGHT - 16.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let t = motion::toggle(ui.ctx(), response.id, selected, motion::FAST);
    let hover = motion::toggle(ui.ctx(), response.id.with("h"), response.hovered() && !selected, motion::FAST);
    let center = rect.center();
    let alpha_light = (1.0 - t) * (0.85 + 0.15 * hover);
    ui.painter().galley_with_override_text_color(
        Align2::CENTER_CENTER.anchor_size(center, light.size()).min,
        light,
        color::alpha(p.on_surface, alpha_light),
    );
    ui.painter().galley_with_override_text_color(
        Align2::CENTER_CENTER.anchor_size(center, bold.size()).min,
        bold,
        color::alpha(p.on_surface, t),
    );
    if response.clicked() && !selected {
        actions.push(Action::Navigate(Route::Library(tab)));
    }
}
