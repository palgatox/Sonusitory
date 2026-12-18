use super::Env;
use crate::action::{Action, Dialog, Route, Tab};
use crate::components::table::{self, Numbering, TableOptions};
use crate::components::{button, cards, menu, text};
use crate::covers::CoverCache;
use crate::i18n::{self, tr};
use crate::settings::Settings;
use crate::theme::color;
use crate::theme::{self, Weight, icons, type_scale};
use eframe::egui::{self, Align2, CornerRadius, CursorIcon, Id, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use sonusitory_application::{AlbumSort, ArtistSort, Library, TrackSort};
use sonusitory_domain::Track;
use std::path::Path;

pub const MARGIN: f32 = 24.0;
const GAP: f32 = 16.0;
const HEADER: f32 = 56.0;

/// Main library screen. Returns `true` if the content is scrolled
/// (to elevate the top bar).
pub fn show(ui: &mut Ui, tab: Tab, search: &str, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) -> bool {
    if !search.trim().is_empty() {
        return search_results(ui, search, env, covers, actions);
    }
    let lib = env.library;
    let s = env.settings;
    if tab == Tab::Albums && s.album_sort == AlbumSort::Artist && s.group_albums_by_artist {
        return albums_by_artist(ui, env, covers, actions);
    }
    ScrollArea::vertical()
        .id_salt(("library", tab))
        .auto_shrink(false)
        .show(ui, |ui| {
            let scrolled = ui.clip_rect().top() - ui.max_rect().top() > 1.0;
            ui.add_space(4.0);
            match tab {
                Tab::Albums => {
                    let order = lib.albums_sorted(s.album_sort, s.album_ascending, "");
                    header(ui, tab, env, actions);
                    album_grid(ui, env, &order, covers, actions);
                }
                Tab::Tracks => {
                    let tracks: Vec<Track> =
                        lib.tracks_sorted(s.track_sort, s.track_ascending, "").into_iter().map(|i| lib.tracks[i].clone()).collect();
                    header(ui, tab, env, actions);
                    let opts = TableOptions {
                        numbering: Numbering::Index,
                        show_album: true,
                        show_year: true,
                        sort: Some((s.track_sort, s.track_ascending)),
                        playlist: None,
                    };
                    if let Some(sort) = table::show(ui, "tracks", &tracks, opts, &env.table_env(), actions) {
                        let mut next = s.clone();
                        next.track_ascending = if sort == s.track_sort { !s.track_ascending } else { true };
                        next.track_sort = sort;
                        actions.push(Action::UpdateSettings(Box::new(next)));
                    }
                }
                Tab::Artists => {
                    let order = lib.artists_sorted(s.artist_sort, s.artist_ascending, "");
                    header(ui, tab, env, actions);
                    artist_grid(ui, env, &order, covers, actions);
                }
                Tab::Genres => {
                    header(ui, tab, env, actions);
                    genre_grid(ui, env, &lib.genres_matching(""), actions);
                }
                Tab::Playlists => {
                    zoom_playlists(ui, s, actions);
                    let tile = ui.ctx().animate_value_with_time(egui::Id::unique("playlist-tile"), s.playlist_tile_size, 0.12);
                    header(ui, tab, env, actions);
                    playlist_grid(ui, env, tile, covers, actions);
                }
            }
            ui.add_space(96.0);
            scrolled
        })
        .inner
}

/// "Play all · Shuffle … Sort" row.
fn header(ui: &mut Ui, tab: Tab, env: &Env, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let s = env.settings;
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), HEADER), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add_space(MARGIN - 12.0);
        if tab == Tab::Playlists {
            ui.add_space(12.0);
            let count = plural(env.playlists.len(), "playlist", "playlists");
            ui.label(egui::RichText::new(count).font(type_scale::body_medium()).color(p.on_surface_variant));
            if !env.playlists.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(MARGIN - 12.0);
                    tile_size_control(ui, s, actions);
                });
            }
            return;
        }
        let all = || -> Vec<Track> {
            env.library.tracks_sorted(s.track_sort, s.track_ascending, "").into_iter().map(|i| env.library.tracks[i].clone()).collect()
        };
        if button::text_button(ui, Some(icons::PLAY), tr("Play all", "Reproducir todo"), p.primary).clicked() {
            actions.push(Action::Play { tracks: all(), start: 0, playlist: None });
        }
        if button::text_button(ui, Some(icons::SHUFFLE), tr("Shuffle", "Aleatorio"), p.primary).clicked() {
            actions.push(Action::Shuffle { tracks: all(), playlist: None });
        }
        ui.add_space(8.0);
        let count = match tab {
            Tab::Albums => tr(format!("{} albums", env.library.albums.len()), format!("{} álbumes", env.library.albums.len())),
            Tab::Tracks => tr(format!("{} songs", env.library.tracks.len()), format!("{} canciones", env.library.tracks.len())),
            Tab::Artists => tr(format!("{} artists", env.library.artists.len()), format!("{} artistas", env.library.artists.len())),
            Tab::Genres => tr(format!("{} genres", env.library.genres.len()), format!("{} géneros", env.library.genres.len())),
            Tab::Playlists => String::new(),
        };
        ui.label(egui::RichText::new(count).font(type_scale::body_medium()).color(p.on_surface_variant));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(MARGIN - 12.0);
            sort_button(ui, tab, s, actions);
        });
    });
}

fn sort_button(ui: &mut Ui, tab: Tab, s: &Settings, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let (options, current, ascending): (Vec<(&str, usize)>, usize, bool) = match tab {
        Tab::Albums => (
            vec![
                (tr("Title", "Título"), 0),
                (tr("Artist", "Artista"), 1),
                (tr("Year", "Año"), 2),
                (tr("Recently added", "Agregados recientemente"), 3),
            ],
            s.album_sort as usize,
            s.album_ascending,
        ),
        Tab::Tracks => (
            vec![
                (tr("Title", "Título"), 0),
                (tr("Artist", "Artista"), 1),
                (tr("Album", "Álbum"), 2),
                (tr("Year", "Año"), 3),
                (tr("Recently added", "Agregadas recientemente"), 4),
                (tr("Duration", "Duración"), 5),
            ],
            s.track_sort as usize,
            s.track_ascending,
        ),
        Tab::Artists => (
            vec![(tr("Name", "Nombre"), 0), (tr("Number of songs", "Cantidad de canciones"), 1)],
            s.artist_sort as usize,
            s.artist_ascending,
        ),
        Tab::Genres | Tab::Playlists => return,
    };
    let label = options.iter().find(|(_, v)| *v == current).map_or("", |(l, _)| *l);
    let response = button::text_button(ui, Some(icons::SORT), label, p.on_surface_variant);
    egui::Popup::menu(&response).show(|ui| {
        ui.set_min_width(240.0);
        for (name, value) in &options {
            let glyph = if *value == current { icons::CHECK } else { " " };
            if menu::item(ui, glyph, name) {
                actions.push(Action::UpdateSettings(Box::new(with_sort(s, tab, *value, ascending))));
            }
        }
        if tab == Tab::Albums {
            ui.separator();
            let glyph = if s.group_albums_by_artist { icons::CHECK } else { " " };
            if menu::item(ui, glyph, tr("Group by artist", "Agrupar por artista")) {
                let mut next = s.clone();
                next.group_albums_by_artist = !s.group_albums_by_artist;
                actions.push(Action::UpdateSettings(Box::new(next)));
            }
        }
        ui.separator();
        for (name, asc) in [(tr("Ascending", "Ascendente"), true), (tr("Descending", "Descendente"), false)] {
            let glyph = if asc == ascending { icons::CHECK } else { " " };
            if menu::item(ui, glyph, name) {
                actions.push(Action::UpdateSettings(Box::new(with_sort(s, tab, current, asc))));
            }
        }
    });
}

fn with_sort(s: &Settings, tab: Tab, value: usize, ascending: bool) -> Settings {
    let mut next = s.clone();
    match tab {
        Tab::Albums => {
            next.album_sort = [AlbumSort::Title, AlbumSort::Artist, AlbumSort::Year, AlbumSort::Added][value];
            next.album_ascending = ascending;
        }
        Tab::Tracks => {
            next.track_sort =
                [TrackSort::Title, TrackSort::Artist, TrackSort::Album, TrackSort::Year, TrackSort::Added, TrackSort::Duration][value];
            next.track_ascending = ascending;
        }
        Tab::Artists => {
            next.artist_sort = [ArtistSort::Name, ArtistSort::TrackCount][value];
            next.artist_ascending = ascending;
        }
        Tab::Genres | Tab::Playlists => {}
    }
    next
}

/// Virtualized grid inside the current scroll area. `cell(ui, i, width)`
/// draws item `i`; only called for visible rows.
pub fn grid(
    ui: &mut Ui,
    count: usize,
    min_width: f32,
    stretch: bool,
    item_height: impl Fn(f32) -> f32,
    mut cell: impl FnMut(&mut Ui, usize, f32),
) {
    let width = ui.available_width() - 2.0 * MARGIN;
    let columns = (((width + GAP) / (min_width + GAP)).floor() as usize).max(1);
    // `stretch`: cells grow to fill the row; otherwise exact width (continuous zoom).
    let item_w = if stretch { (width - GAP * (columns - 1) as f32) / columns as f32 } else { min_width.min(width) };
    let row_h = item_height(item_w) + GAP;
    let rows = count.div_ceil(columns);
    let top = ui.cursor().top();
    let left = ui.max_rect().left() + MARGIN;
    let clip = ui.clip_rect();
    for row in 0..rows {
        let y = top + row as f32 * row_h;
        if y + row_h < clip.top() || y > clip.bottom() {
            continue;
        }
        for c in 0..columns {
            let i = row * columns + c;
            if i >= count {
                break;
            }
            let rect = Rect::from_min_size(egui::pos2(left + c as f32 * (item_w + GAP), y), Vec2::new(item_w, row_h - GAP));
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(("cell", i)));
            cell(&mut child, i, item_w);
        }
    }
    ui.allocate_exact_size(Vec2::new(ui.available_width(), rows as f32 * row_h), Sense::hover());
}

pub fn album_grid(ui: &mut Ui, env: &Env, order: &[usize], covers: &mut CoverCache, actions: &mut Vec<Action>) {
    let lib = env.library;
    grid(
        ui,
        order.len(),
        172.0,
        true,
        |w| w + cards::CARD_TEXT_HEIGHT,
        |ui, i, w| {
            let index = order[i];
            let album = &lib.albums[index];
            let art = album.tracks.first().map(|&t| lib.tracks[t].path.as_path());
            let subtitle = match album.year {
                Some(y) => format!("{} · {y}", i18n::name(&album.artist)),
                None => i18n::name(&album.artist).to_string(),
            };
            let response = cards::album(ui, covers, w, art, i18n::name(&album.title), &subtitle);
            if response.clicked() {
                actions.push(Action::Navigate(Route::Album(index)));
            }
            response.context_menu(|ui| menu::tracks(ui, &lib.album_tracks(index), env.playlists, menu::MenuContext::Library, actions));
        },
    );
}

pub fn artist_grid(ui: &mut Ui, env: &Env, order: &[usize], covers: &mut CoverCache, actions: &mut Vec<Action>) {
    let lib = env.library;
    grid(
        ui,
        order.len(),
        160.0,
        true,
        |w| w + cards::CARD_TEXT_HEIGHT,
        |ui, i, w| {
            let index = order[i];
            let artist = &lib.artists[index];
            let art = artist.albums.first().and_then(|&a| lib.albums[a].tracks.first()).map(|&t| lib.tracks[t].path.as_path());
            let subtitle = plural(artist.track_count, tr("song", "canción"), tr("songs", "canciones"));
            let response = cards::artist(ui, covers, w, art, i18n::name(&artist.name), &subtitle);
            if response.clicked() {
                actions.push(Action::Navigate(Route::Artist(index)));
            }
            response.context_menu(|ui| menu::tracks(ui, &lib.artist_tracks(index), env.playlists, menu::MenuContext::Library, actions));
        },
    );
}

fn genre_grid(ui: &mut Ui, env: &Env, order: &[usize], actions: &mut Vec<Action>) {
    let lib = env.library;
    grid(
        ui,
        order.len(),
        200.0,
        true,
        |w| (w * 0.6).max(110.0),
        |ui, i, w| {
            let index = order[i];
            let genre = &lib.genres[index];
            let response = cards::genre(
                ui,
                w,
                (w * 0.6).max(110.0),
                i18n::name(&genre.name),
                &plural(genre.tracks.len(), tr("song", "canción"), tr("songs", "canciones")),
            );
            if response.clicked() {
                actions.push(Action::Navigate(Route::Genre(index)));
            }
            response.context_menu(|ui| menu::tracks(ui, &lib.genre_tracks(index), env.playlists, menu::MenuContext::Library, actions));
        },
    );
}

fn playlist_grid(ui: &mut Ui, env: &Env, tile: f32, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    if env.playlists.is_empty() {
        let p = theme::palette(ui.ctx());
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            button::paint_icon(ui, ui.cursor().center_top() + Vec2::new(0.0, 40.0), icons::QUEUE_MUSIC, 72.0, p.outline);
            ui.add_space(96.0);
            ui.label(egui::RichText::new(tr("No playlists yet", "Todavía no tienes playlists")).font(type_scale::title_large()));
            ui.label(
                egui::RichText::new(tr(
                    "Create one and add songs from the menu of any track.",
                    "Crea una y agrégale canciones desde el menú de cualquier pista.",
                ))
                .color(p.on_surface_variant),
            );
            ui.add_space(16.0);
            if button::filled_button(ui, Some(icons::ADD), tr("New playlist", "Nueva playlist"), p.primary, p.on_primary).clicked() {
                actions.push(Action::OpenDialog(Dialog::NewPlaylist { name: String::new(), tracks: Vec::new() }));
            }
        });
        return;
    }
    grid(
        ui,
        env.playlists.len(),
        tile,
        false,
        |w| w + cards::CARD_TEXT_HEIGHT,
        |ui, i, w| {
            let playlist = &env.playlists[i];
            let arts: Vec<&Path> = distinct_albums(env.library, &playlist.tracks);
            let response = cards::playlist(
                ui,
                covers,
                w,
                playlist.cover.as_ref(),
                &arts,
                &playlist.name,
                &plural(playlist.tracks.len(), tr("song", "canción"), tr("songs", "canciones")),
            );
            if response.clicked() {
                actions.push(Action::Navigate(Route::Playlist(playlist.id)));
            }
            response.context_menu(|ui| {
                let tracks = env.library.resolve(&playlist.tracks);
                if menu::item(ui, icons::PLAY, tr("Play", "Reproducir")) {
                    actions.push(Action::Play { tracks: tracks.clone(), start: 0, playlist: Some(playlist.id) });
                }
                if menu::item(ui, icons::SHUFFLE, tr("Shuffle", "Aleatorio")) {
                    actions.push(Action::Shuffle { tracks: tracks.clone(), playlist: Some(playlist.id) });
                }
                if menu::item(ui, icons::QUEUE_MUSIC, tr("Add to queue", "Agregar a la cola")) {
                    actions.push(Action::Enqueue(tracks));
                }
                ui.separator();
                if menu::item(ui, icons::IMAGE, tr("Change cover", "Cambiar portada")) {
                    actions.push(Action::EditPlaylistCover(playlist.id));
                }
                if menu::item(ui, icons::EDIT, tr("Rename", "Renombrar")) {
                    actions.push(Action::OpenDialog(Dialog::RenamePlaylist { id: playlist.id, name: playlist.name.clone() }));
                }
                if menu::item(ui, icons::DELETE, tr("Delete", "Eliminar")) {
                    actions.push(Action::OpenDialog(Dialog::DeletePlaylist { id: playlist.id, name: playlist.name.clone() }));
                }
            });
        },
    );
}

/// First tracks of different albums (for cover mosaics).
pub fn distinct_albums<'a>(lib: &'a Library, paths: &[std::path::PathBuf]) -> Vec<&'a Path> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for path in paths {
        if let (Some(album), Some(i)) = (lib.album_of(path), lib.track_index(path))
            && !seen.contains(&album)
        {
            seen.push(album);
            out.push(lib.tracks[i].path.as_path());
            if out.len() == 4 {
                break;
            }
        }
    }
    out
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn search_results(ui: &mut Ui, query: &str, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) -> bool {
    let p = theme::palette(ui.ctx());
    let lib = env.library;
    let albums = lib.albums_sorted(AlbumSort::Title, true, query);
    let artists = lib.artists_sorted(ArtistSort::Name, true, query);
    let tracks: Vec<Track> = lib.tracks_sorted(TrackSort::Title, true, query).into_iter().map(|i| lib.tracks[i].clone()).collect();
    ScrollArea::vertical()
        .id_salt("search")
        .auto_shrink(false)
        .show(ui, |ui| {
            let scrolled = ui.clip_rect().top() - ui.max_rect().top() > 1.0;
            ui.add_space(16.0);
            section_title(ui, &tr(format!("Results for “{}”", query.trim()), format!("Resultados para «{}»", query.trim())), None);
            if albums.is_empty() && artists.is_empty() && tracks.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(60.0);
                    button::paint_icon(ui, ui.cursor().center_top() + Vec2::new(0.0, 36.0), icons::SEARCH, 64.0, p.outline);
                    ui.add_space(84.0);
                    ui.label(egui::RichText::new(tr("No results", "Sin resultados")).font(type_scale::title_large()));
                    ui.label(
                        egui::RichText::new(tr(
                            "Try another title, artist, album or genre.",
                            "Prueba con otro título, artista, álbum o género.",
                        ))
                        .color(p.on_surface_variant),
                    );
                });
                return scrolled;
            }
            if !albums.is_empty() {
                section_title(ui, tr("Albums", "Álbumes"), Some(albums.len()));
                album_grid(ui, env, &albums[..albums.len().min(12)], covers, actions);
            }
            if !artists.is_empty() {
                section_title(ui, tr("Artists", "Artistas"), Some(artists.len()));
                artist_grid(ui, env, &artists[..artists.len().min(12)], covers, actions);
            }
            if !tracks.is_empty() {
                section_title(ui, tr("Songs", "Canciones"), Some(tracks.len()));
                ui.horizontal(|ui| {
                    ui.add_space(MARGIN - 16.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - MARGIN + 16.0);
                        let opts =
                            TableOptions { numbering: Numbering::Index, show_album: true, show_year: false, sort: None, playlist: None };
                        table::show(ui, "search-tracks", &tracks, opts, &env.table_env(), actions);
                    });
                });
            }
            ui.add_space(96.0);
            scrolled
        })
        .inner
}

pub fn section_title(ui: &mut Ui, title: &str, count: Option<usize>) {
    let p = theme::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let drawn = text::paint(
        ui.painter(),
        ui,
        egui::pos2(rect.left() + MARGIN, rect.center().y),
        Align2::LEFT_CENTER,
        title,
        theme::font(Weight::Display, 22.0),
        p.on_surface,
        rect.width() - 2.0 * MARGIN,
    );
    if let Some(n) = count {
        ui.painter().text(
            egui::pos2(drawn.right() + 10.0, rect.center().y + 1.0),
            Align2::LEFT_CENTER,
            n.to_string(),
            type_scale::body_medium(),
            p.on_surface_variant,
        );
    }
}

const ARTIST_INDEX_WIDTH: f32 = 200.0;
const ARTIST_INDEX_ROW: f32 = 32.0;

/// Albums in sections per artist with a side index to jump.
fn albums_by_artist(ui: &mut Ui, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) -> bool {
    let p = theme::palette(ui.ctx());
    let groups = env.library.albums_by_artist(env.settings.album_ascending);
    let (offsets_id, scroll_id, jump_id) =
        (Id::unique("artist-groups-offsets"), Id::unique("artist-groups-scroll"), Id::unique("artist-groups-jump"));
    // Positions measured in the previous frame: used for jumping and to highlight the visible artist.
    let offsets: Vec<f32> = ui.data(|d| d.get_temp(offsets_id)).unwrap_or_default();
    let scroll: f32 = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
    let visible = offsets.partition_point(|&o| o <= scroll + 1.0).saturating_sub(1);

    let full = ui.max_rect();
    let side = Rect::from_min_max(full.min, egui::pos2(full.left() + ARTIST_INDEX_WIDTH, full.bottom()));
    let main = Rect::from_min_max(egui::pos2(side.right(), full.top()), full.max);

    ui.painter().rect_filled(side, 0.0, p.surface_container_low);
    let mut side_ui = ui.new_child(UiBuilder::new().max_rect(side).id_salt("artist-index"));
    ScrollArea::vertical().id_salt("artist-index").auto_shrink(false).show_rows(
        &mut side_ui,
        ARTIST_INDEX_ROW,
        groups.len(),
        |ui, range| {
            for i in range {
                let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ARTIST_INDEX_ROW), Sense::click());
                let r = r.on_hover_cursor(CursorIcon::PointingHand);
                let row = rect.shrink2(Vec2::new(6.0, 1.0));
                let current = i == visible;
                if current {
                    ui.painter().rect_filled(row, CornerRadius::same(8), p.secondary_container);
                } else if r.hovered() {
                    ui.painter().rect_filled(row, CornerRadius::same(8), color::alpha(p.on_surface, 0.06));
                }
                let fg = if current { p.on_secondary_container } else { p.on_surface_variant };
                text::paint(
                    ui.painter(),
                    ui,
                    egui::pos2(row.left() + 12.0, row.center().y),
                    Align2::LEFT_CENTER,
                    i18n::name(&groups[i].0),
                    type_scale::body_medium(),
                    fg,
                    row.width() - 20.0,
                );
                if r.clicked()
                    && let Some(&y) = offsets.get(i)
                {
                    ui.data_mut(|d| d.insert_temp(jump_id, y));
                }
            }
        },
    );

    let mut main_ui = ui.new_child(UiBuilder::new().max_rect(main).id_salt("albums-by-artist"));
    let jump: Option<f32> = main_ui.data_mut(|d| d.remove_temp(jump_id));
    let mut area = ScrollArea::vertical().id_salt("albums-by-artist").auto_shrink(false);
    if let Some(y) = jump {
        area = area.vertical_scroll_offset(y);
    }
    area.show(&mut main_ui, |ui| {
        let top = ui.max_rect().top();
        let scrolled = ui.clip_rect().top() - top;
        ui.add_space(4.0);
        header(ui, Tab::Albums, env, actions);
        let mut measured = Vec::with_capacity(groups.len());
        for (name, albums) in &groups {
            measured.push(ui.cursor().top() - top);
            group_title(ui, name, albums, env, actions);
            album_grid(ui, env, albums, covers, actions);
        }
        ui.add_space(96.0);
        ui.data_mut(|d| {
            d.insert_temp(offsets_id, measured);
            d.insert_temp(scroll_id, scrolled);
        });
        scrolled > 1.0
    })
    .inner
}

/// "Artist ▶": the name opens the artist and the button plays their albums.
fn group_title(ui: &mut Ui, name: &str, albums: &[usize], env: &Env, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 52.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add_space(MARGIN);
        let galley =
            text::single_line(ui, i18n::name(name), theme::font(Weight::SemiBold, 18.0), p.on_surface, ui.available_width() - 120.0);
        let (rect, r) = ui.allocate_exact_size(galley.size(), Sense::click());
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().galley(rect.min, galley, p.on_surface);
        if r.hovered() {
            ui.painter().hline(rect.x_range(), rect.bottom() + 1.0, egui::Stroke::new(1.0, p.on_surface));
        }
        if r.clicked() {
            actions.push(Action::GoToArtist(name.to_string()));
        }
        if button::icon_button_sized(ui, icons::PLAY, 32.0, 22.0, p.on_surface_variant, tr("Play", "Reproducir")).clicked() {
            let tracks = albums.iter().flat_map(|&a| env.library.album_tracks(a)).collect();
            actions.push(Action::Play { tracks, start: 0, playlist: None });
        }
    });
}

pub const PLAYLIST_TILE_DEFAULT: f32 = 172.0;
const PLAYLIST_TILE_MIN: f32 = 120.0;
const PLAYLIST_TILE_MAX: f32 = 420.0;
/// Factor per Ctrl + / Ctrl − (and per wheel "notch", roughly).
const PLAYLIST_TILE_STEP: f32 = 1.15;

/// Thumbnail size after applying a zoom factor, within the limits.
fn zoom_tile(size: f32, factor: f32) -> f32 {
    (size * factor).clamp(PLAYLIST_TILE_MIN, PLAYLIST_TILE_MAX).round()
}

/// Ctrl + wheel and Ctrl +/−/0 change the playlist thumbnail size.
fn zoom_playlists(ui: &mut Ui, s: &Settings, actions: &mut Vec<Action>) {
    if ui.ctx().text_edit_focused() {
        return;
    }
    let hovered = ui.rect_contains_pointer(ui.max_rect());
    let (wheel, plus, minus, reset) = ui.input_mut(|i| {
        let ctrl = egui::Modifiers::COMMAND;
        (
            if hovered { i.zoom_delta() } else { 1.0 },
            i.consume_key(ctrl, egui::Key::Plus) || i.consume_key(ctrl, egui::Key::Equals),
            i.consume_key(ctrl, egui::Key::Minus),
            i.consume_key(ctrl, egui::Key::Num0),
        )
    });
    let mut size = s.playlist_tile_size;
    if reset {
        size = PLAYLIST_TILE_DEFAULT;
    }
    if plus {
        size = zoom_tile(size, PLAYLIST_TILE_STEP);
    }
    if minus {
        size = zoom_tile(size, 1.0 / PLAYLIST_TILE_STEP);
    }
    if wheel != 1.0 {
        size = zoom_tile(size, wheel);
    }
    if size != s.playlist_tile_size {
        let mut next = s.clone();
        next.playlist_tile_size = size;
        actions.push(Action::UpdateSettings(Box::new(next)));
    }
}

/// Zoom out, slider and zoom in on the Playlists header.
fn tile_size_control(ui: &mut Ui, s: &Settings, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let mut set = |size: f32| {
        let mut next = s.clone();
        next.playlist_tile_size = size;
        actions.push(Action::UpdateSettings(Box::new(next)));
    };
    let tip = tr(
        "Thumbnail size (Ctrl + wheel, Ctrl + / Ctrl −, Ctrl + 0)",
        "Tamaño de las miniaturas (Ctrl + rueda, Ctrl + / Ctrl −, Ctrl + 0)",
    );
    if button::icon_button(ui, icons::ZOOM_IN, p.on_surface_variant, tip).clicked() {
        set(zoom_tile(s.playlist_tile_size, PLAYLIST_TILE_STEP));
    }
    let normalized = (s.playlist_tile_size - PLAYLIST_TILE_MIN) / (PLAYLIST_TILE_MAX - PLAYLIST_TILE_MIN);
    if let Some(v) =
        crate::components::slider::continuous(ui, "playlist-tile", normalized, 120.0, crate::components::slider::SliderColors::themed(ui))
    {
        set((PLAYLIST_TILE_MIN + v * (PLAYLIST_TILE_MAX - PLAYLIST_TILE_MIN)).round());
    }
    if button::icon_button(ui, icons::ZOOM_OUT, p.on_surface_variant, tip).clicked() {
        set(zoom_tile(s.playlist_tile_size, 1.0 / PLAYLIST_TILE_STEP));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_zoom_respects_limits() {
        assert_eq!(zoom_tile(PLAYLIST_TILE_DEFAULT, PLAYLIST_TILE_STEP), 198.0);
        assert_eq!(zoom_tile(400.0, 2.0), PLAYLIST_TILE_MAX);
        assert_eq!(zoom_tile(130.0, 0.5), PLAYLIST_TILE_MIN);
        // A round trip gets back (roughly) to the same size.
        let back = zoom_tile(zoom_tile(200.0, PLAYLIST_TILE_STEP), 1.0 / PLAYLIST_TILE_STEP);
        assert!((back - 200.0).abs() <= 1.0);
    }
}
