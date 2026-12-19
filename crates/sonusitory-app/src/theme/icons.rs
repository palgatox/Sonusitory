//! Material Icons (the same icon font Flutter uses). Apache-2.0.

pub const FAMILY: &str = "material-icons";

pub const PLAY: &str = "\u{e037}";
pub const PAUSE: &str = "\u{e034}";
pub const SKIP_NEXT: &str = "\u{e044}";
pub const SKIP_PREVIOUS: &str = "\u{e045}";
pub const SHUFFLE: &str = "\u{e043}";
pub const REPEAT: &str = "\u{e040}";
pub const REPEAT_ONE: &str = "\u{e041}";
pub const VOLUME_UP: &str = "\u{e050}";
pub const VOLUME_DOWN: &str = "\u{e04d}";
pub const VOLUME_OFF: &str = "\u{e04f}";
pub const QUEUE_MUSIC: &str = "\u{e03d}";
pub const PLAYLIST_ADD: &str = "\u{e03b}";
pub const PLAYLIST_PLAY: &str = "\u{e05f}";
pub const SEARCH: &str = "\u{e8b6}";
pub const SETTINGS: &str = "\u{e8b8}";
pub const ARROW_BACK: &str = "\u{e5c4}";
pub const MUSIC_NOTE: &str = "\u{e405}";
pub const ALBUM: &str = "\u{e019}";
pub const PERSON: &str = "\u{e7fd}";
pub const LYRICS: &str = "\u{ec0b}";
pub const FULLSCREEN: &str = "\u{e5d0}";
pub const FULLSCREEN_EXIT: &str = "\u{e5d1}";
pub const CLOSE: &str = "\u{e5cd}";
pub const REFRESH: &str = "\u{e5d5}";
pub const ADD: &str = "\u{e145}";
pub const DELETE: &str = "\u{e872}";
pub const MORE_VERT: &str = "\u{e5d4}";
pub const FOLDER: &str = "\u{e2c7}";
pub const FOLDER_OPEN: &str = "\u{e2c8}";
pub const SORT: &str = "\u{e164}";
pub const ARROW_UPWARD: &str = "\u{e5d8}";
pub const ARROW_DOWNWARD: &str = "\u{e5db}";
pub const SPEED: &str = "\u{e9e4}";
pub const LIBRARY_MUSIC: &str = "\u{e030}";
pub const CHECK: &str = "\u{e5ca}";
pub const FILE_OPEN: &str = "\u{eaf3}";
pub const WALLPAPER: &str = "\u{e1bc}";
pub const PALETTE: &str = "\u{e40a}";
pub const INFO: &str = "\u{e88e}";
pub const EDIT: &str = "\u{e3c9}";
pub const IMAGE: &str = "\u{e3f4}";
pub const DRAG_INDICATOR: &str = "\u{e945}";
pub const ZOOM_IN: &str = "\u{e8ff}";
pub const ZOOM_OUT: &str = "\u{e900}";
pub const GRAPHIC_EQ: &str = "\u{e1b8}";
pub const TEXT_FIELDS: &str = "\u{e262}";
pub const HEADSET: &str = "\u{e310}";
pub const CAST: &str = "\u{e307}";
pub const CODE: &str = "\u{e86f}";
pub const WIDGETS: &str = "\u{e1bd}";
pub const COPY: &str = "\u{e14d}";
pub const LANGUAGE: &str = "\u{e894}";

pub fn font(size: f32) -> eframe::egui::FontId {
    eframe::egui::FontId::new(size, eframe::egui::FontFamily::Name(FAMILY.into()))
}
