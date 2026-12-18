use super::Env;
use super::library::{self, MARGIN, plural};
use crate::action::{Action, Dialog};
use crate::components::table::{self, Numbering, TableOptions};
use crate::components::{button, cards, cover, menu, text};
use crate::covers::CoverCache;
use crate::i18n::{self, tr};
use crate::theme::{self, Weight, color, fmt_time, icons, type_scale};
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, ScrollArea, Sense, Ui, Vec2};
use sonusitory_domain::Track;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    Album(usize),
    Artist(usize),
    Genre(usize),
    Playlist(u64),
}

const HERO_ART: f32 = 232.0;

/// Title for the top bar.
pub fn title(subject: Subject, env: &Env) -> Option<String> {
    let lib = env.library;
    match subject {
        Subject::Album(i) => lib.albums.get(i).map(|a| i18n::name(&a.title).to_string()),
        Subject::Artist(i) => lib.artists.get(i).map(|a| i18n::name(&a.name).to_string()),
        Subject::Genre(i) => lib.genres.get(i).map(|g| i18n::name(&g.name).to_string()),
        Subject::Playlist(id) => env.playlists.iter().find(|p| p.id == id).map(|p| p.name.clone()),
    }
}

/// Detail page with a "hero" header and a song table. Returns whether it is scrolled.
pub fn show(ui: &mut Ui, subject: Subject, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) -> bool {
    let Some(data) = resolve(subject, env) else {
        ui.centered_and_justified(|ui| {
            ui.label(tr("This item is no longer in your library.", "Este elemento ya no está en tu biblioteca."))
        });
        return false;
    };
    ScrollArea::vertical()
        .id_salt(("detail", format!("{subject:?}")))
        .auto_shrink(false)
        .show(ui, |ui| {
            let scrolled = ui.clip_rect().top() - ui.max_rect().top() > 1.0;
            hero(ui, subject, &data, env, covers, actions);
            if let Subject::Artist(index) = subject {
                library::section_title(ui, tr("Albums", "Álbumes"), Some(env.library.artists[index].albums.len()));
                library::album_grid(ui, env, &env.library.artists[index].albums, covers, actions);
                library::section_title(ui, tr("Songs", "Canciones"), Some(data.tracks.len()));
            }
            let opts = TableOptions {
                numbering: if matches!(subject, Subject::Album(_)) { Numbering::TrackNumber } else { Numbering::Index },
                show_album: !matches!(subject, Subject::Album(_)),
                show_year: false,
                sort: None,
                playlist: if let Subject::Playlist(id) = subject { Some(id) } else { None },
            };
            ui.horizontal(|ui| {
                ui.add_space(MARGIN - 8.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width() - MARGIN + 8.0);
                    if data.tracks.is_empty() {
                        ui.add_space(24.0);
                        ui.label(
                            egui::RichText::new(tr(
                                "No songs yet. Add some from the ⋮ menu of any track.",
                                "Sin canciones todavía. Agrégalas desde el menú ⋮ de cualquier pista.",
                            ))
                            .color(theme::palette(ui.ctx()).on_surface_variant),
                        );
                    } else {
                        table::show(ui, &format!("{subject:?}"), &data.tracks, opts, &env.table_env(), actions);
                    }
                });
            });
            ui.add_space(96.0);
            scrolled
        })
        .inner
}

struct HeroData<'a> {
    /// The playlist's custom image (if any).
    cover: Option<sonusitory_domain::PlaylistCover>,
    kind: &'static str,
    title: String,
    meta: Vec<String>,
    tracks: Vec<Track>,
    art: Vec<&'a Path>,
}

fn resolve<'a>(subject: Subject, env: &Env<'a>) -> Option<HeroData<'a>> {
    let lib = env.library;
    let total = |tracks: &[Track]| fmt_time(tracks.iter().map(|t| t.duration).sum::<Duration>());
    Some(match subject {
        Subject::Album(i) => {
            let album = lib.albums.get(i)?;
            let tracks = lib.album_tracks(i);
            let mut meta = vec![i18n::name(&album.artist).to_string()];
            meta.push(
                [
                    album.year.map(|y| y.to_string()),
                    Some(plural(tracks.len(), tr("song", "canción"), tr("songs", "canciones"))),
                    Some(total(&tracks)),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · "),
            );
            HeroData {
                cover: None,
                kind: tr("ALBUM", "ÁLBUM"),
                title: i18n::name(&album.title).to_string(),
                meta,
                art: album.tracks.first().map(|&t| lib.tracks[t].path.as_path()).into_iter().collect(),
                tracks,
            }
        }
        Subject::Artist(i) => {
            let artist = lib.artists.get(i)?;
            let tracks = lib.artist_tracks(i);
            let meta = vec![format!(
                "{} · {} · {}",
                plural(artist.albums.len(), tr("album", "álbum"), tr("albums", "álbumes")),
                plural(tracks.len(), tr("song", "canción"), tr("songs", "canciones")),
                total(&tracks)
            )];
            let art = artist.albums.first().and_then(|&a| lib.albums[a].tracks.first()).map(|&t| lib.tracks[t].path.as_path());
            HeroData {
                cover: None,
                kind: tr("ARTIST", "ARTISTA"),
                title: i18n::name(&artist.name).to_string(),
                meta,
                art: art.into_iter().collect(),
                tracks,
            }
        }
        Subject::Genre(i) => {
            let genre = lib.genres.get(i)?;
            let tracks = lib.genre_tracks(i);
            let meta = vec![format!("{} · {}", plural(tracks.len(), tr("song", "canción"), tr("songs", "canciones")), total(&tracks))];
            HeroData {
                cover: None, kind: tr("GENRE", "GÉNERO"), title: i18n::name(&genre.name).to_string(), meta, art: Vec::new(), tracks
            }
        }
        Subject::Playlist(id) => {
            let playlist = env.playlists.iter().find(|p| p.id == id)?;
            let tracks = lib.resolve(&playlist.tracks);
            let meta = vec![format!("{} · {}", plural(tracks.len(), tr("song", "canción"), tr("songs", "canciones")), total(&tracks))];
            HeroData {
                cover: playlist.cover.clone(),
                kind: "PLAYLIST",
                title: playlist.name.clone(),
                meta,
                art: library::distinct_albums(lib, &playlist.tracks),
                tracks,
            }
        }
    })
}

fn hero(ui: &mut Ui, subject: Subject, data: &HeroData, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let height = HERO_ART + 64.0;
    let (band, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());

    let tint = match subject {
        Subject::Genre(_) => cards::genre_color(&data.title),
        _ => data.art.first().and_then(|a| covers.any(a)).map_or(p.primary, |(_, c)| c.accent),
    };
    gradient(
        ui,
        band.expand2(Vec2::new(0.0, 80.0)).translate(Vec2::new(0.0, -80.0)),
        color::alpha(tint, if p.dark { 0.30 } else { 0.22 }),
        color::alpha(tint, 0.0),
    );

    let art = Rect::from_min_size(egui::pos2(band.left() + MARGIN + 8.0, band.top() + 32.0), Vec2::splat(HERO_ART));
    match subject {
        Subject::Album(_) => {
            // White card around the cover.
            button::shadow(ui, art, CornerRadius::same(12), 0.35);
            ui.painter().rect_filled(art, CornerRadius::same(12), Color32::WHITE);
            cover::paint(ui, covers, data.art.first().copied(), art.shrink(8.0), CornerRadius::same(6), 1.0);
        }
        Subject::Artist(_) => {
            let round = CornerRadius::same((HERO_ART / 2.0) as u8);
            button::shadow(ui, art, round, 0.35);
            cover::paint(ui, covers, data.art.first().copied(), art, round, 1.0);
        }
        Subject::Genre(_) => {
            button::shadow(ui, art, CornerRadius::same(16), 0.3);
            ui.painter().rect_filled(art, CornerRadius::same(16), tint);
            button::paint_icon(ui, art.center(), icons::MUSIC_NOTE, 120.0, color::alpha(color::on_color(tint), 0.85));
        }
        Subject::Playlist(_) => {
            button::shadow(ui, art, CornerRadius::same(12), 0.3);
            cards::playlist_art(ui, covers, data.cover.as_ref(), &data.art, art, CornerRadius::same(12));
        }
    }

    let x = art.right() + 32.0;
    let max = band.right() - x - MARGIN;
    let mut y = art.top() + 20.0;
    text::paint(ui.painter(), ui, egui::pos2(x, y), Align2::LEFT_TOP, data.kind, type_scale::label_medium(), p.on_surface_variant, max);
    y += 22.0;
    let title_rect = text::paint(
        ui.painter(),
        ui,
        egui::pos2(x, y),
        Align2::LEFT_TOP,
        &data.title,
        theme::font(Weight::Display, 40.0),
        p.on_surface,
        max,
    );
    y = title_rect.bottom() + 10.0;
    for line in &data.meta {
        let r =
            text::paint(ui.painter(), ui, egui::pos2(x, y), Align2::LEFT_TOP, line, type_scale::body_large(), p.on_surface_variant, max);
        y = r.bottom() + 4.0;
    }

    let buttons = Rect::from_min_max(egui::pos2(x, art.bottom() - 44.0), egui::pos2(band.right() - MARGIN, art.bottom()));
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let tracks = &data.tracks;
    let playlist_id = if let Subject::Playlist(id) = subject { Some(id) } else { None };
    if button::filled_button(&mut row, Some(icons::PLAY), tr("Play", "Reproducir"), p.primary, p.on_primary).clicked() && !tracks.is_empty()
    {
        actions.push(Action::Play { tracks: tracks.clone(), start: 0, playlist: playlist_id });
    }
    if button::tonal_button(&mut row, Some(icons::SHUFFLE), tr("Shuffle", "Aleatorio")).clicked() && !tracks.is_empty() {
        actions.push(Action::Shuffle { tracks: tracks.clone(), playlist: playlist_id });
    }
    row.add_space(4.0);
    if button::icon_button(&mut row, icons::PLAYLIST_PLAY, p.on_surface_variant, tr("Play next", "Reproducir a continuación")).clicked() {
        actions.push(Action::PlayNext(tracks.clone()));
    }
    if button::icon_button(&mut row, icons::QUEUE_MUSIC, p.on_surface_variant, tr("Add to queue", "Agregar a la cola")).clicked() {
        actions.push(Action::Enqueue(tracks.clone()));
    }
    if !matches!(subject, Subject::Playlist(_)) {
        let add = button::icon_button(&mut row, icons::PLAYLIST_ADD, p.on_surface_variant, tr("Add to playlist", "Agregar a playlist"));
        egui::Popup::menu(&add).show(|ui| menu::playlist_submenu_items(ui, tracks, env.playlists, actions));
    }
    if let Subject::Album(album) = subject
        && button::icon_button(&mut row, icons::IMAGE, p.on_surface_variant, tr("Find cover online", "Buscar portada online")).clicked()
    {
        actions.push(Action::SearchAlbumArt { album, query: None });
    }
    if let Subject::Playlist(id) = subject {
        if button::icon_button(&mut row, icons::IMAGE, p.on_surface_variant, tr("Cover", "Portada")).clicked() {
            actions.push(Action::EditPlaylistCover(id));
        }
        if button::icon_button(&mut row, icons::EDIT, p.on_surface_variant, tr("Rename", "Renombrar")).clicked() {
            actions.push(Action::OpenDialog(Dialog::RenamePlaylist { id, name: data.title.clone() }));
        }
        if button::icon_button(&mut row, icons::DELETE, p.on_surface_variant, tr("Delete playlist", "Eliminar playlist")).clicked() {
            actions.push(Action::OpenDialog(Dialog::DeletePlaylist { id, name: data.title.clone() }));
        }
    }
}

/// Vertical gradient (`top` above, `bottom` below).
pub fn gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(mesh);
}
