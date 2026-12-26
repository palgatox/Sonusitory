use crate::action::Tab;
use crate::i18n::Language;
use serde::{Deserialize, Serialize};
use sonusitory_application::{AlbumSort, ArtistSort, TrackSort};
use sonusitory_infrastructure::{AppPaths, json_file};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    /// Pure black (ideal for OLED screens).
    Black,
    Light,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NowPlayingBackground {
    /// Animated gradient with the cover colors.
    #[default]
    Gradient,
    /// Solid cover color.
    Solid,
    /// One of `Settings::backgrounds`.
    Custom(PathBuf),
}

/// Color of the playback controls, in the bar and over the lyrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ControlsColor {
    #[default]
    Cover,
    /// The theme's accent color.
    Accent,
    /// White or black, whichever the background calls for.
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LyricsAlign {
    #[default]
    Center,
    Left,
}

/// User preferences, persisted as JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folders: Vec<PathBuf>,
    pub watch_folders: bool,
    pub language: Language,
    pub volume: f32,
    pub theme_mode: ThemeMode,
    /// Theme seed color (RGB).
    pub accent: u32,
    pub controls_color: ControlsColor,
    /// Tint the playback bar's background with the cover color.
    pub colored_now_playing_bar: bool,
    /// Search LRCLIB for lyrics when there are no local ones.
    pub online_lyrics: bool,
    /// Search Deezer for the cover of albums without one (downloaded once).
    pub online_covers: bool,
    /// Show the current song on the user's Discord profile.
    pub discord_presence: bool,
    /// Serve the current song to widgets and other programs on this computer.
    pub local_api: bool,
    pub show_lyrics: bool,
    pub lyrics_focused_size: f32,
    pub lyrics_unfocused_size: f32,
    pub lyrics_align: LyricsAlign,
    /// Per-song lyrics offset (ms), key = `Track::key()`.
    pub lyrics_offsets: HashMap<String, i64>,
    pub now_playing_background: NowPlayingBackground,
    /// Images and videos added by the user (copies in the app's folder).
    pub backgrounds: Vec<PathBuf>,
    pub tab: Tab,
    pub album_sort: AlbumSort,
    pub album_ascending: bool,
    /// With "Artist" sorting: one section per artist with a side index.
    pub group_albums_by_artist: bool,
    /// Mouse wheel / touchpad multiplier.
    pub scroll_speed: f32,
    /// Playlist thumbnail width (Ctrl + wheel / Ctrl +/−).
    pub playlist_tile_size: f32,
    pub track_sort: TrackSort,
    pub track_ascending: bool,
    pub artist_sort: ArtistSort,
    pub artist_ascending: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            watch_folders: true,
            folders: AppPaths::music_dir().into_iter().collect(),
            language: Language::English,
            volume: 0.8,
            theme_mode: ThemeMode::Dark,
            accent: 0x6750A4,
            controls_color: ControlsColor::Cover,
            colored_now_playing_bar: false,
            online_lyrics: true,
            online_covers: true,
            discord_presence: false,
            local_api: false,
            show_lyrics: true,
            lyrics_focused_size: 56.0,
            lyrics_unfocused_size: 28.0,
            lyrics_align: LyricsAlign::Center,
            lyrics_offsets: HashMap::new(),
            now_playing_background: NowPlayingBackground::Gradient,
            backgrounds: Vec::new(),
            tab: Tab::Albums,
            album_sort: AlbumSort::Title,
            album_ascending: true,
            group_albums_by_artist: true,
            scroll_speed: 2.0,
            playlist_tile_size: crate::views::library::PLAYLIST_TILE_DEFAULT,
            track_sort: TrackSort::Title,
            track_ascending: true,
            artist_sort: ArtistSort::Name,
            artist_ascending: true,
        }
    }
}

impl Settings {
    /// The background after the current one: gradient, solid color and then the user's.
    pub fn next_background(&self) -> NowPlayingBackground {
        let custom = |i: usize| self.backgrounds.get(i).cloned().map_or(NowPlayingBackground::Gradient, NowPlayingBackground::Custom);
        match &self.now_playing_background {
            NowPlayingBackground::Gradient => NowPlayingBackground::Solid,
            NowPlayingBackground::Solid => custom(0),
            NowPlayingBackground::Custom(path) => custom(self.backgrounds.iter().position(|b| b == path).map_or(0, |i| i + 1)),
        }
    }

    pub fn load(path: &Path) -> Self {
        json_file::read(path).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Err(e) = json_file::write(path, self) {
            eprintln!("couldn't save the settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_button_goes_through_all_of_them() {
        let mut s = Settings { backgrounds: vec!["a.mp4".into(), "b.jpg".into()], ..Default::default() };
        let mut seen = Vec::new();
        for _ in 0..5 {
            s.now_playing_background = s.next_background();
            seen.push(s.now_playing_background.clone());
        }
        use NowPlayingBackground::{Custom, Gradient, Solid};
        assert_eq!(seen, [Solid, Custom("a.mp4".into()), Custom("b.jpg".into()), Gradient, Solid]);
    }
}
