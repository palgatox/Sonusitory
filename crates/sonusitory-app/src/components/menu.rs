use crate::action::{Action, Dialog};
use crate::i18n::tr;
use crate::theme::{self, icons, type_scale};
use eframe::egui::{self, Button, RichText, Ui, Vec2};
use sonusitory_domain::{Playlist, Track};

/// Where the menu was opened: adds actions specific to that context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuContext {
    Library,
    Playlist { id: u64, position: usize },
}

/// Material menu item: icon + label, full width.
pub fn item(ui: &mut Ui, glyph: &str, label: &str) -> bool {
    let p = theme::palette(ui.ctx());
    let atoms = (
        RichText::new(glyph).font(icons::font(20.0)).color(p.on_surface_variant),
        RichText::new(label).font(type_scale::body_large()).color(p.on_surface),
    );
    ui.add(Button::new(atoms).frame(false).min_size(Vec2::new(232.0, 40.0))).clicked()
}

/// Context menu for tracks (one or several).
pub fn tracks(ui: &mut Ui, tracks: &[Track], playlists: &[Playlist], context: MenuContext, actions: &mut Vec<Action>) {
    ui.set_min_width(232.0);
    let many = tracks.len() > 1;
    if item(ui, icons::PLAY, tr("Play", "Reproducir")) {
        actions.push(Action::Play { tracks: tracks.to_vec(), start: 0, playlist: None });
    }
    if many && item(ui, icons::SHUFFLE, tr("Shuffle", "Aleatorio")) {
        actions.push(Action::Shuffle { tracks: tracks.to_vec(), playlist: None });
    }
    if item(ui, icons::PLAYLIST_PLAY, tr("Play next", "Reproducir a continuación")) {
        actions.push(Action::PlayNext(tracks.to_vec()));
    }
    if item(ui, icons::QUEUE_MUSIC, tr("Add to queue", "Agregar a la cola")) {
        actions.push(Action::Enqueue(tracks.to_vec()));
    }
    playlist_submenu(ui, tracks, playlists, actions);
    ui.separator();
    if let [track] = tracks {
        if item(ui, icons::ALBUM, tr("Go to album", "Ir al álbum")) {
            actions.push(Action::GoToAlbumOf(track.path.clone()));
        }
        if item(ui, icons::PERSON, tr("Go to artist", "Ir al artista")) {
            actions.push(Action::GoToArtist(track.album_owner().to_string()));
        }
        if item(ui, icons::FOLDER_OPEN, tr("Show in folder", "Mostrar en la carpeta")) {
            actions.push(Action::ShowInFolder(track.path.clone()));
        }
    }
    if let MenuContext::Playlist { id, position } = context
        && item(ui, icons::DELETE, tr("Remove from playlist", "Quitar de la playlist"))
    {
        actions.push(Action::RemoveFromPlaylist { id, position });
    }
}

pub fn playlist_submenu(ui: &mut Ui, tracks: &[Track], playlists: &[Playlist], actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let atoms = (
        RichText::new(icons::PLAYLIST_ADD).font(icons::font(20.0)).color(p.on_surface_variant),
        RichText::new(tr("Add to playlist", "Agregar a playlist")).font(type_scale::body_large()).color(p.on_surface),
    );
    egui::containers::menu::SubMenuButton::new(atoms).ui(ui, |ui| playlist_submenu_items(ui, tracks, playlists, actions));
}

/// "New playlist…" + one entry per existing playlist.
pub fn playlist_submenu_items(ui: &mut Ui, tracks: &[Track], playlists: &[Playlist], actions: &mut Vec<Action>) {
    ui.set_min_width(220.0);
    if item(ui, icons::ADD, tr("New playlist…", "Nueva playlist…")) {
        actions.push(Action::OpenDialog(Dialog::NewPlaylist { name: String::new(), tracks: tracks.to_vec() }));
    }
    if !playlists.is_empty() {
        ui.separator();
    }
    for playlist in playlists {
        if item(ui, icons::QUEUE_MUSIC, &playlist.name) {
            actions.push(Action::AddToPlaylist { id: playlist.id, tracks: tracks.to_vec() });
        }
    }
}
