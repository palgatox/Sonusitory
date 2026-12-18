use crate::action::{Action, ArtSearch, Dialog};
use crate::components::slider::{self, SliderColors};
use crate::components::{button, cover as cover_view, fields, text};
use crate::covers::CoverCache;
use crate::i18n::tr;
use crate::theme::{self, color, icons, type_scale};
use eframe::egui::{self, CornerRadius, CursorIcon, Id, Modal, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use sonusitory_domain::PlaylistCover;

/// Material 3 modal dialog (radius 28, elevated surface).
pub fn show(ctx: &egui::Context, dialog: &mut Dialog, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    let p = theme::palette(ctx);
    let frame = egui::Frame::new().fill(p.surface_container_high).corner_radius(28).inner_margin(24.0);
    let response = Modal::new(Id::unique("dialog")).frame(frame).backdrop_color(color::alpha(egui::Color32::BLACK, 0.45)).show(ctx, |ui| {
        ui.set_width(360.0);
        match dialog {
            Dialog::NewPlaylist { name, tracks } => {
                title(ui, tr("New playlist", "Nueva playlist"));
                let detail = if tracks.is_empty() {
                    tr("Choose a name.", "Elige un nombre.").to_string()
                } else {
                    tr(format!("{} songs will be added.", tracks.len()), format!("Se agregarán {} canciones.", tracks.len()))
                };
                body(ui, &detail);
                if let Some(confirmed) = name_form(ui, name, tr("Create", "Crear")) {
                    actions.push(if confirmed {
                        Action::CreatePlaylist { name: name.clone(), tracks: tracks.clone() }
                    } else {
                        Action::CloseDialog
                    });
                }
            }
            Dialog::RenamePlaylist { id, name } => {
                title(ui, tr("Rename playlist", "Renombrar playlist"));
                if let Some(confirmed) = name_form(ui, name, tr("Save", "Guardar")) {
                    actions.push(if confirmed { Action::RenamePlaylist { id: *id, name: name.clone() } } else { Action::CloseDialog });
                }
            }
            Dialog::PlaylistCover { id, cover, has_saved_cover } => {
                title(ui, tr("Playlist cover", "Portada de la playlist"));
                body(
                    ui,
                    tr(
                        "Drag the image to frame it. Use the wheel or the slider to zoom in.",
                        "Arrastra la imagen para encuadrarla. Con la rueda o el control puedes acercarla.",
                    ),
                );
                ui.add_space(16.0);
                cover_editor(ui, covers, cover);
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Zoom").font(type_scale::label_large()).color(p.on_surface_variant));
                    let normalized = (cover.zoom - 1.0) / (MAX_ZOOM - 1.0);
                    if let Some(v) = slider::continuous(ui, "cover-zoom", normalized, 240.0, SliderColors::themed(ui)) {
                        cover.zoom = 1.0 + v * (MAX_ZOOM - 1.0);
                    }
                    ui.label(
                        egui::RichText::new(format!("{:.1}×", cover.zoom)).font(type_scale::label_large()).color(p.on_surface_variant),
                    );
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if button::text_button(ui, Some(icons::IMAGE), tr("Change image", "Cambiar imagen"), p.primary).clicked() {
                        actions.push(Action::PickCoverImage);
                    }
                    if *has_saved_cover
                        && button::text_button(ui, Some(icons::DELETE), tr("Remove image", "Quitar imagen"), p.primary)
                            .on_hover_text(tr("Back to the cover collage", "Volver al collage de portadas"))
                            .clicked()
                    {
                        actions.push(Action::SetPlaylistCover { id: *id, cover: None });
                    }
                });
                ui.add_space(16.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button::filled_button(ui, None, tr("Save", "Guardar"), p.primary, p.on_primary).clicked() {
                        actions.push(Action::SetPlaylistCover { id: *id, cover: Some(cover.clone()) });
                    }
                    if button::text_button(ui, None, tr("Cancel", "Cancelar"), p.primary).clicked() {
                        actions.push(Action::CloseDialog);
                    }
                });
            }
            Dialog::AlbumArt { album, query, state, has_downloaded } => {
                ui.set_width(ART_GRID_WIDTH);
                title(ui, tr("Find cover", "Buscar portada"));
                body(
                    ui,
                    tr(
                        "Results from Deezer. Pick one to save it, or fix the title and press Enter.",
                        "Resultados de Deezer. Elige una para guardarla, o corrige el título y presiona Enter.",
                    ),
                );
                ui.add_space(12.0);
                let field = fields::outlined_text(ui, query, tr("Album title", "Título del álbum"), ART_GRID_WIDTH);
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !query.trim().is_empty() {
                    actions.push(Action::SearchAlbumArt { album: *album, query: Some(query.trim().to_string()) });
                }
                ui.add_space(16.0);
                album_art_results(ui, covers, *album, state, actions);
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if *has_downloaded
                        && button::text_button(
                            ui,
                            Some(icons::DELETE),
                            tr("Remove downloaded cover", "Quitar portada descargada"),
                            p.primary,
                        )
                        .on_hover_text(tr("Go back to the file's own cover, if it has one", "Volver a la portada del archivo, si tiene"))
                        .clicked()
                    {
                        actions.push(Action::ResetAlbumArt(*album));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if button::text_button(ui, None, tr("Cancel", "Cancelar"), p.primary).clicked() {
                            actions.push(Action::CloseDialog);
                        }
                    });
                });
            }
            Dialog::DeletePlaylist { id, name } => {
                title(ui, tr("Delete playlist?", "¿Eliminar playlist?"));
                body(
                    ui,
                    &tr(
                        format!("“{name}” will be deleted. The songs stay in your library."),
                        format!("«{name}» se eliminará. Las canciones no se borran de tu biblioteca."),
                    ),
                );
                ui.add_space(24.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button::text_button(ui, None, tr("Delete", "Eliminar"), p.error).clicked() {
                        actions.push(Action::DeletePlaylist(*id));
                    }
                    if button::text_button(ui, None, tr("Cancel", "Cancelar"), p.primary).clicked() {
                        actions.push(Action::CloseDialog);
                    }
                });
            }
        }
    });
    if response.should_close() {
        actions.push(Action::CloseDialog);
    }
}

const ART_TILE: f32 = 128.0;
const ART_GAP: f32 = 12.0;
const ART_COLUMNS: usize = 4;
const ART_GRID_WIDTH: f32 = ART_TILE * ART_COLUMNS as f32 + ART_GAP * (ART_COLUMNS as f32 - 1.0);

/// Candidate grid (click = save) or the search state.
fn album_art_results(ui: &mut Ui, covers: &mut CoverCache, album: usize, state: &ArtSearch, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let message = |ui: &mut Ui, spinner: bool, msg: &str| {
        ui.allocate_ui(Vec2::new(ART_GRID_WIDTH, 120.0), |ui| {
            ui.centered_and_justified(|ui| {
                ui.horizontal_centered(|ui| {
                    if spinner {
                        ui.add(egui::Spinner::new().size(20.0).color(p.primary));
                    }
                    ui.label(egui::RichText::new(msg).font(type_scale::body_medium()).color(p.on_surface_variant));
                });
            });
        });
    };
    let results = match state {
        ArtSearch::Searching => return message(ui, true, tr("Searching…", "Buscando…")),
        ArtSearch::Saving => return message(ui, true, tr("Downloading cover…", "Descargando portada…")),
        ArtSearch::Failed(e) => return message(ui, false, e),
        ArtSearch::Results(r) if r.is_empty() => {
            return message(ui, false, tr("No covers found for this album.", "No se encontraron portadas para este álbum."));
        }
        ArtSearch::Results(r) => r,
    };
    egui::ScrollArea::vertical().max_height(ART_TILE * 2.0 + 120.0).show(ui, |ui| {
        for row in results.chunks(ART_COLUMNS) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = ART_GAP;
                for (candidate, thumbnail) in row {
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(ART_TILE, ART_TILE + 44.0), Sense::click());
                    let art = Rect::from_min_size(rect.min, Vec2::splat(ART_TILE));
                    cover_view::paint(ui, covers, Some(thumbnail), art, CornerRadius::same(8), 1.0);
                    if response.hovered() {
                        ui.painter().rect_filled(art, 8, p.state_layer(true, response.is_pointer_button_down_on()));
                        ui.painter().rect_stroke(art, 8, Stroke::new(2.0, p.primary), StrokeKind::Inside);
                    }
                    let mut y = art.bottom() + 6.0;
                    for (line, font, color) in [
                        (&candidate.title, type_scale::label_large(), p.on_surface),
                        (&candidate.artist, type_scale::body_small(), p.on_surface_variant),
                    ] {
                        y = text::paint(ui.painter(), ui, egui::pos2(art.left(), y), egui::Align2::LEFT_TOP, line, font, color, ART_TILE)
                            .bottom()
                            + 2.0;
                    }
                    if response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("{} — {}", candidate.title, candidate.artist))
                        .clicked()
                    {
                        actions.push(Action::ChooseAlbumArt { album, candidate: candidate.clone() });
                    }
                }
            });
            ui.add_space(ART_GAP);
        }
    });
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(type_scale::headline_small()));
    ui.add_space(12.0);
}

fn body(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(type_scale::body_medium()).color(theme::palette(ui.ctx()).on_surface_variant));
}

/// Name field + buttons. `Some(true)` = confirm, `Some(false)` = cancel.
fn name_form(ui: &mut Ui, name: &mut String, confirm: &str) -> Option<bool> {
    let p = theme::palette(ui.ctx());
    ui.add_space(16.0);
    let field = fields::outlined_text(ui, name, tr("Name", "Nombre"), 360.0);
    if !field.has_focus() && name.is_empty() {
        field.request_focus();
    }
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    ui.add_space(24.0);
    let mut out = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let valid = !name.trim().is_empty();
        let color = if valid { p.primary } else { color::alpha(p.on_surface, 0.38) };
        if (button::text_button(ui, None, confirm, color).clicked() || enter) && valid {
            out = Some(true);
        }
        if button::text_button(ui, None, tr("Cancel", "Cancelar"), p.primary).clicked() {
            out = Some(false);
        }
    });
    out
}

const EDITOR_SIZE: f32 = 360.0;
const MAX_ZOOM: f32 = 4.0;
/// Distance in frame pixels at which the center "snaps" to the crosshair.
const SNAP_PX: f32 = 5.0;

/// Pulls `raw` to the center (0.5) if it is closer than `threshold`. Returns (value, snapped).
fn snap(raw: f32, threshold: f32, enabled: bool) -> (f32, bool) {
    if enabled && (raw - 0.5).abs() < threshold { (0.5, true) } else { (raw, false) }
}

/// Framing box: dragging moves the image, the wheel zooms; crosshair and thirds guides.
fn cover_editor(ui: &mut Ui, covers: &mut CoverCache, cover: &mut PlaylistCover) {
    let p = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(EDITOR_SIZE), Sense::click_and_drag());
    let radius = CornerRadius::same(12);
    let Some((texture, _)) = covers.any(&cover.image) else {
        ui.painter().rect_filled(rect, radius, p.surface_container_highest);
        ui.put(Rect::from_center_size(rect.center(), Vec2::splat(32.0)), egui::Spinner::new().size(32.0).color(p.primary));
        return;
    };
    let image = texture.resolution_vec2();
    let cursor = if response.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab };
    let response = response.on_hover_cursor(cursor);

    if response.hovered() {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            cover.zoom = (cover.zoom * (1.0 + wheel * 0.002)).clamp(1.0, MAX_ZOOM);
        }
    }
    // Snapping only affects what is shown: the "real" position keeps accumulating the drag,
    // so moving a few more pixels is enough to break away from the center. Alt disables it.
    let raw_id = response.id.with("raw-focus");
    let (mut snap_x, mut snap_y) = (false, false);
    if response.drag_started() {
        ui.data_mut(|d| d.insert_temp(raw_id, egui::pos2(cover.focus_x, cover.focus_y)));
    }
    if response.dragged() {
        let visible = cover_view::visible_size(image, 1.0, cover.zoom);
        // Fraction of the image covered by one frame pixel on each axis.
        let per_px = egui::vec2(visible.x / rect.width() / image.x, visible.y / rect.height() / image.y);
        let delta = response.drag_delta();
        let raw: Pos2 = ui.data(|d| d.get_temp(raw_id)).unwrap_or(egui::pos2(cover.focus_x, cover.focus_y));
        let raw = cover_view::clamp_focus(image, 1.0, egui::pos2(raw.x - delta.x * per_px.x, raw.y - delta.y * per_px.y), cover.zoom);
        ui.data_mut(|d| d.insert_temp(raw_id, raw));
        let magnet = !ui.input(|i| i.modifiers.alt);
        (cover.focus_x, snap_x) = snap(raw.x, SNAP_PX * per_px.x, magnet);
        (cover.focus_y, snap_y) = snap(raw.y, SNAP_PX * per_px.y, magnet);
    }
    let focus = cover_view::clamp_focus(image, 1.0, egui::pos2(cover.focus_x, cover.focus_y), cover.zoom);
    (cover.focus_x, cover.focus_y) = (focus.x, focus.y);

    cover_view::paint_framed(ui, covers, Some(&cover.image), rect, radius, focus, cover.zoom);

    // Guides: center crosshair (tinted when snapped) and faint thirds while interacting.
    let active = response.hovered() || response.dragged();
    if active {
        let painter = ui.painter().with_clip_rect(rect);
        let faint = Stroke::new(1.0, color::alpha(egui::Color32::WHITE, 0.22));
        for f in [1.0 / 3.0, 2.0 / 3.0] {
            painter.vline(rect.left() + rect.width() * f, rect.y_range(), faint);
            painter.hline(rect.x_range(), rect.top() + rect.height() * f, faint);
        }
        let guide =
            |snapped: bool| if snapped { Stroke::new(2.0, p.primary) } else { Stroke::new(1.0, color::alpha(egui::Color32::WHITE, 0.7)) };
        painter.vline(rect.center().x, rect.y_range(), guide(snap_x));
        painter.hline(rect.x_range(), rect.center().y, guide(snap_y));
        painter.circle_stroke(rect.center(), 6.0, guide(snap_x && snap_y));
    }
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, p.outline_variant), StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnet_releases_when_dragging_further() {
        let threshold = 0.01;
        // Slow drag from the center: 0.002 steps per frame.
        let mut raw = 0.5;
        let mut shown = Vec::new();
        for _ in 0..10 {
            raw += 0.002;
            shown.push(snap(raw, threshold, true).0);
        }
        assert_eq!(shown[0], 0.5, "near the center it snaps");
        assert!(*shown.last().unwrap() > 0.515, "keeps moving and breaks away: {shown:?}");
        assert_eq!(snap(0.503, threshold, false), (0.503, false), "Alt disables snapping");
    }
}
