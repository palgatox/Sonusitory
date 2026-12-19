use super::button::paint_icon;
use super::menu::{self, MenuContext};
use super::text;
use crate::action::Action;
use crate::i18n::{self, tr};
use crate::motion;
use crate::theme::{self, color, fmt_time, icons, type_scale};
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, Sense, Stroke, Ui, Vec2};
use sonusitory_application::TrackSort;
use sonusitory_domain::{Playlist, Track};
use std::path::Path;

pub const ROW_HEIGHT: f32 = 48.0;
const HEADER_HEIGHT: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    Index,
    TrackNumber,
}

#[derive(Clone, Copy)]
pub struct TableOptions {
    pub numbering: Numbering,
    pub show_album: bool,
    pub show_year: bool,
    /// Current sort; `Some` makes the headers clickable.
    pub sort: Option<(TrackSort, bool)>,
    /// `Some(id)` if the table shows a playlist (allows removing tracks).
    pub playlist: Option<u64>,
}

pub struct TableEnv<'a> {
    pub current: Option<&'a Path>,
    pub playing: bool,
    pub playlists: &'a [Playlist],
}

#[derive(Clone, Copy)]
enum Col {
    Number,
    Title,
    Artist,
    Album,
    Year,
    Duration,
    More,
}

/// Virtualized track table: only paints the rows visible in the scroll area
/// that contains it. Returns the sort requested by clicking a header.
pub fn show(
    ui: &mut Ui,
    id_salt: &str,
    tracks: &[Track],
    opts: TableOptions,
    env: &TableEnv,
    actions: &mut Vec<Action>,
) -> Option<TrackSort> {
    let p = theme::palette(ui.ctx());
    let width = ui.available_width();
    let columns = layout(width, opts);
    let id = Id::unique(("table", id_salt));
    let mut sort_request = None;

    // Header.
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
    for (col, x, w) in &columns {
        let label = match col {
            Col::Number => "#",
            Col::Title => tr("Title", "Título"),
            Col::Artist => tr("Artist", "Artista"),
            Col::Album => tr("Album", "Álbum"),
            Col::Year => tr("Year", "Año"),
            Col::Duration => tr("Duration", "Duración"),
            Col::More => continue,
        };
        let cell = Rect::from_min_size(egui::pos2(header.left() + x, header.top()), Vec2::new(*w, HEADER_HEIGHT));
        let sort_key = sort_key(*col);
        let active = opts.sort.zip(sort_key).filter(|((current, _), key)| current == key);
        let fg = if active.is_some() { p.primary } else { p.on_surface_variant };
        let align = if matches!(col, Col::Duration) { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        let anchor = if matches!(col, Col::Duration) {
            cell.right_center() - Vec2::new(16.0, 0.0)
        } else {
            cell.left_center() + Vec2::new(16.0, 0.0)
        };
        let drawn = text::paint(ui.painter(), ui, anchor, align, label, type_scale::label_large(), fg, *w - 32.0);
        if let Some(((_, ascending), _)) = active {
            let arrow = if ascending { icons::ARROW_UPWARD } else { icons::ARROW_DOWNWARD };
            paint_icon(ui, egui::pos2(drawn.right() + 12.0, cell.center().y), arrow, 16.0, p.primary);
        }
        if let (Some(key), Some(_)) = (sort_key, opts.sort) {
            let r = ui.interact(cell, id.with(("h", label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if r.clicked() {
                sort_request = Some(key);
            }
        }
    }
    ui.painter().hline(header.x_range(), header.bottom(), Stroke::new(1.0, p.outline_variant));

    // Each disc title takes the height of a row.
    let discs = if opts.numbering == Numbering::TrackNumber { disc_starts(tracks) } else { Vec::new() };
    let titles_before = |i: usize| discs.iter().filter(|&&(start, _)| start <= i).count();

    // Rows: the full height is reserved and only the visible ones are painted.
    let (body, _) = ui.allocate_exact_size(Vec2::new(width, (tracks.len() + discs.len()) as f32 * ROW_HEIGHT), Sense::hover());
    let clip = ui.clip_rect();
    let first = ((((clip.top() - body.top()) / ROW_HEIGHT).floor().max(0.0)) as usize).saturating_sub(discs.len());
    let last = (((clip.bottom() - body.top()) / ROW_HEIGHT).ceil().max(0.0) as usize).min(tracks.len());
    let time = ui.input(|i| i.time) as f32;
    // Drag to reorder: only in playlists (the user defines the order).
    let reorderable = opts.playlist.is_some();
    let drag_id = id.with("dragging");
    let dragging: Option<usize> = ui.data(|d| d.get_temp(drag_id)).filter(|&from| from < tracks.len());
    for i in first..last {
        let track = &tracks[i];
        let top = body.top() + (i + titles_before(i)) as f32 * ROW_HEIGHT;
        let row = Rect::from_min_size(egui::pos2(body.left(), top), Vec2::new(width, ROW_HEIGHT));
        if let Some((_, disc)) = discs.iter().find(|&&(start, _)| start == i) {
            let left = row.left_center() + Vec2::new(16.0, -ROW_HEIGHT);
            let label = format!("{} {disc}", tr("Disc", "CD"));
            paint_icon(ui, left + Vec2::new(8.0, 0.0), icons::ALBUM, 20.0, p.on_surface_variant);
            text::paint(
                ui.painter(),
                ui,
                left + Vec2::new(56.0, 0.0),
                Align2::LEFT_CENTER,
                &label,
                type_scale::label_large(),
                p.on_surface_variant,
                width - 88.0,
            );
        }
        let sense = if reorderable { Sense::click_and_drag() } else { Sense::click() };
        let response = ui.interact(row, id.with(i), sense);
        if reorderable && response.drag_started() {
            ui.data_mut(|d| d.insert_temp(drag_id, i));
        }
        if dragging == Some(i) {
            // The dragged row stays "empty" in its place.
            ui.painter().rect_stroke(
                row.shrink(2.0),
                CornerRadius::same(8),
                egui::Stroke::new(1.0, p.outline_variant),
                egui::StrokeKind::Inside,
            );
            continue;
        }
        let is_current = env.current == Some(track.path.as_path());
        let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), motion::FAST);
        if is_current {
            ui.painter().rect_filled(row, CornerRadius::same(8), color::alpha(p.primary, 0.10));
        }
        if hover > 0.0 {
            ui.painter().rect_filled(row, CornerRadius::same(8), color::alpha(p.on_surface, 0.06 * hover));
        }
        let main = if is_current { p.primary } else { p.on_surface };
        let weak = if is_current { color::alpha(p.primary, 0.85) } else { p.on_surface_variant };

        for (col, x, w) in &columns {
            let cell = Rect::from_min_size(egui::pos2(row.left() + x, row.top()), Vec2::new(*w, ROW_HEIGHT));
            let left = cell.left_center() + Vec2::new(16.0, 0.0);
            let max = *w - 32.0;
            match col {
                Col::Number => {
                    if response.hovered() {
                        paint_icon(ui, left + Vec2::new(8.0, 0.0), icons::PLAY, 22.0, main);
                    } else if is_current {
                        equalizer(ui, left + Vec2::new(8.0, 0.0), p.primary, env.playing, time);
                    } else {
                        let n = match (opts.numbering, track.track_number) {
                            (Numbering::TrackNumber, Some(n)) => n.to_string(),
                            _ => (i + 1).to_string(),
                        };
                        text::paint(ui.painter(), ui, left, Align2::LEFT_CENTER, &n, type_scale::body_medium(), weak, max);
                    }
                }
                Col::Title => {
                    text::paint(ui.painter(), ui, left, Align2::LEFT_CENTER, &track.title, type_scale::title_small(), main, max);
                }
                Col::Artist => {
                    if link(ui, id.with(("artist", i)), left, i18n::name(&track.artist), weak, max) {
                        actions.push(Action::GoToArtist(track.artist.clone()));
                    }
                }
                Col::Album => {
                    if link(ui, id.with(("album", i)), left, i18n::name(&track.album), weak, max) {
                        actions.push(Action::GoToAlbumOf(track.path.clone()));
                    }
                }
                Col::Year => {
                    let year = track.year.map(|y| y.to_string()).unwrap_or_default();
                    text::paint(ui.painter(), ui, left, Align2::LEFT_CENTER, &year, type_scale::body_medium(), weak, max);
                }
                Col::Duration => {
                    ui.painter().text(
                        cell.right_center() - Vec2::new(16.0, 0.0),
                        Align2::RIGHT_CENTER,
                        fmt_time(track.duration),
                        type_scale::body_medium(),
                        weak,
                    );
                }
                Col::More => {
                    let more_rect = Rect::from_center_size(cell.center(), Vec2::splat(36.0));
                    let more = ui.interact(more_rect, id.with(("more", i)), Sense::click());
                    if hover > 0.0 || more.hovered() {
                        if more.hovered() {
                            ui.painter().circle_filled(more_rect.center(), 18.0, p.state_layer(true, false));
                        }
                        paint_icon(ui, more_rect.center(), icons::MORE_VERT, 20.0, color::alpha(p.on_surface_variant, hover.max(0.4)));
                    }
                    egui::Popup::menu(&more).show(|ui| row_menu(ui, track, i, opts, env, actions));
                }
            }
        }
        if response.clicked() {
            actions.push(Action::Play { tracks: tracks.to_vec(), start: i, playlist: opts.playlist });
        }
        response.context_menu(|ui| row_menu(ui, track, i, opts, env, actions));
        if reorderable && response.hovered() && dragging.is_none() {
            paint_icon(ui, row.left_center() + Vec2::new(-10.0, 0.0), icons::DRAG_INDICATOR, 18.0, color::alpha(p.on_surface_variant, 0.6));
        }
    }
    if let (Some(from), Some(id)) = (dragging, opts.playlist) {
        drag_feedback(ui, body, &tracks[from], from, tracks.len(), drag_id, id, actions);
    }
    sort_request
}

/// While dragging: insertion line, "ghost" row and auto-scroll; on drop, moves.
#[allow(clippy::too_many_arguments)]
fn drag_feedback(ui: &mut Ui, body: Rect, track: &Track, from: usize, count: usize, drag_id: Id, playlist: u64, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let Some(pointer) = ui.ctx().pointer_latest_pos() else { return };
    // Insertion index (0..=count) from the nearest half row.
    let slot = ((pointer.y - body.top()) / ROW_HEIGHT).round().clamp(0.0, count as f32) as usize;
    let y = body.top() + slot as f32 * ROW_HEIGHT;
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, drag_id));
    painter.line_segment([egui::pos2(body.left() + 8.0, y), egui::pos2(body.right() - 8.0, y)], egui::Stroke::new(2.0, p.primary));
    painter.circle_filled(egui::pos2(body.left() + 8.0, y), 4.0, p.primary);

    let ghost = Rect::from_center_size(pointer, Vec2::new((body.width() * 0.5).clamp(240.0, 520.0), ROW_HEIGHT - 4.0));
    painter.add(
        egui::Shadow { offset: [0, 4], blur: 14, spread: 0, color: color::alpha(Color32::BLACK, 0.35) }
            .as_shape(ghost, CornerRadius::same(10)),
    );
    painter.rect_filled(ghost, CornerRadius::same(10), p.surface_container_highest);
    painter.text(
        ghost.left_center() + Vec2::new(20.0, 0.0),
        Align2::CENTER_CENTER,
        icons::DRAG_INDICATOR,
        icons::font(18.0),
        p.on_surface_variant,
    );
    let galley = text::single_line(ui, &track.title, type_scale::title_small(), p.on_surface, ghost.width() - 56.0);
    painter.galley(ghost.left_center() + Vec2::new(40.0, -galley.size().y / 2.0), galley, p.on_surface);

    // Auto-scroll near the edges of the visible area.
    let clip = ui.clip_rect();
    let edge = 48.0;
    let speed = if pointer.y < clip.top() + edge {
        (clip.top() + edge - pointer.y) / edge * 14.0
    } else if pointer.y > clip.bottom() - edge {
        -(pointer.y - (clip.bottom() - edge)) / edge * 14.0
    } else {
        0.0
    };
    if speed != 0.0 {
        ui.scroll_with_delta(Vec2::new(0.0, speed));
    }
    ui.ctx().request_repaint();

    if ui.input(|i| i.pointer.any_released() || i.key_pressed(egui::Key::Escape)) {
        let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.data_mut(|d| d.remove::<usize>(drag_id));
        let to = drop_index(from, slot);
        if !cancelled && to != from {
            actions.push(Action::MovePlaylistTrack { id: playlist, from, to });
        }
    }
}

/// Turns the insertion slot (before row `slot`) into the final index after removing `from`.
fn drop_index(from: usize, slot: usize) -> usize {
    if slot > from { slot - 1 } else { slot }
}

fn row_menu(ui: &mut Ui, track: &Track, position: usize, opts: TableOptions, env: &TableEnv, actions: &mut Vec<Action>) {
    let context = match opts.playlist {
        Some(id) => MenuContext::Playlist { id, position },
        None => MenuContext::Library,
    };
    menu::tracks(ui, std::slice::from_ref(track), env.playlists, context, actions);
}

/// First row and number of each disc; empty if there is only one.
fn disc_starts(tracks: &[Track]) -> Vec<(usize, u32)> {
    let mut starts: Vec<(usize, u32)> = Vec::new();
    for (i, track) in tracks.iter().enumerate() {
        if starts.last().is_none_or(|&(_, disc)| disc != track.disc()) {
            starts.push((i, track.disc()));
        }
    }
    if starts.len() > 1 { starts } else { Vec::new() }
}

/// Clickable text underlined on hover (artist, album).
fn link(ui: &mut Ui, id: Id, left: egui::Pos2, label: &str, color: Color32, max: f32) -> bool {
    let galley = text::single_line(ui, label, type_scale::body_medium(), color, max);
    let rect = Align2::LEFT_CENTER.anchor_size(left, galley.size());
    let r = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().galley(rect.min, galley, color);
    if r.hovered() {
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, color));
    }
    r.clicked()
}

/// Animated equalizer bars for the playing track.
fn equalizer(ui: &Ui, center: egui::Pos2, color: Color32, playing: bool, time: f32) {
    for k in 0..3 {
        let phase = time * (5.0 + k as f32 * 1.7) + k as f32 * 1.3;
        let h = if playing { 5.0 + 9.0 * (0.5 + 0.5 * phase.sin()) } else { 4.0 + k as f32 * 3.0 };
        let x = center.x - 6.0 + k as f32 * 6.0;
        let bar = Rect::from_min_max(egui::pos2(x - 1.75, center.y + 7.0 - h), egui::pos2(x + 1.75, center.y + 7.0));
        ui.painter().rect_filled(bar, CornerRadius::same(1), color);
    }
    if playing {
        ui.ctx().request_repaint();
    }
}

fn sort_key(col: Col) -> Option<TrackSort> {
    match col {
        Col::Title => Some(TrackSort::Title),
        Col::Artist => Some(TrackSort::Artist),
        Col::Album => Some(TrackSort::Album),
        Col::Year => Some(TrackSort::Year),
        Col::Duration => Some(TrackSort::Duration),
        Col::Number | Col::More => None,
    }
}

/// Columns (kind, x, width) splitting the available width.
fn layout(width: f32, opts: TableOptions) -> Vec<(Col, f32, f32)> {
    let mut fixed = vec![(Col::Number, 56.0)];
    let mut flex: Vec<(Col, f32)> = vec![(Col::Title, 0.42), (Col::Artist, 0.29)];
    if opts.show_album {
        flex.push((Col::Album, 0.29));
    }
    let tail: Vec<(Col, f32)> = [(opts.show_year, Col::Year, 72.0), (true, Col::Duration, 96.0), (true, Col::More, 48.0)]
        .into_iter()
        .filter(|(show, ..)| *show)
        .map(|(_, c, w)| (c, w))
        .collect();
    let fixed_total: f32 = 56.0 + tail.iter().map(|(_, w)| w).sum::<f32>();
    let flex_total: f32 = flex.iter().map(|(_, f)| f).sum();
    let remaining = (width - fixed_total).max(120.0);
    fixed.extend(flex.into_iter().map(|(c, f)| (c, remaining * f / flex_total)));
    fixed.extend(tail);
    let mut x = 0.0;
    fixed
        .into_iter()
        .map(|(c, w)| {
            let out = (c, x, w);
            x += w;
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{disc_starts, drop_index};
    use sonusitory_domain::Track;

    #[test]
    fn disc_titles_only_with_several_discs() {
        let tracks =
            |discs: &[Option<u32>]| discs.iter().map(|&disc_number| Track { disc_number, ..Default::default() }).collect::<Vec<_>>();
        assert!(disc_starts(&tracks(&[None, Some(1)])).is_empty());
        assert_eq!(disc_starts(&tracks(&[None, Some(1), Some(2), Some(2)])), [(0, 1), (2, 2)]);
    }

    #[test]
    fn drop_slot_to_final_index() {
        assert_eq!(drop_index(2, 0), 0, "third above the first");
        assert_eq!(drop_index(0, 3), 2, "first between the third and the fourth");
        assert_eq!(drop_index(1, 1), 1, "dropping in place doesn't move");
        assert_eq!(drop_index(1, 2), 1, "nor right below itself");
    }
}
