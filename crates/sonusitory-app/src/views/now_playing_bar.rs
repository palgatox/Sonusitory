use super::Env;
use crate::action::{Action, Route};
use crate::components::slider::{self, SliderColors};
use crate::components::{button, cover, menu, text};
use crate::covers::{CoverCache, CoverColors, darken_for_background};
use crate::i18n::{self, tr};
use crate::motion;
use crate::settings::{ControlsColor, Settings};
use crate::theme::{self, color, fmt_time, icons, type_scale};
use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use sonusitory_domain::{RepeatMode, Track};
use std::time::Duration;

pub const HEIGHT: f32 = 88.0;

/// Player state the bar needs.
pub struct PlayerSnapshot<'a> {
    pub current: Option<&'a Track>,
    pub position: Duration,
    pub playing: bool,
    pub volume: f32,
    pub speed: f32,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue_open: bool,
    /// There is a next track (or repeat wraps around).
    pub has_next: bool,
}

/// Color of the playback controls, readable over `background`. `neutral`: the text color there.
pub fn controls_color(ui: &Ui, mode: ControlsColor, cover: Option<CoverColors>, background: Color32, neutral: Color32) -> Color32 {
    let accent = match (mode, cover) {
        (ControlsColor::Neutral, _) => return neutral,
        (ControlsColor::Cover, Some(cover)) => cover.accent,
        _ => theme::palette(ui.ctx()).primary,
    };
    color::ensure_contrast(accent, background, 3.0)
}

/// Bar colors: from the theme, or from the cover if so configured.
pub struct BarColors {
    pub background: Color32,
    pub text: Color32,
    pub weak: Color32,
    /// Toggle icons when off: visible but secondary.
    pub idle: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub track: Color32,
}

impl BarColors {
    pub fn resolve(ui: &Ui, cover: Option<CoverColors>, settings: &Settings) -> Self {
        let p = theme::palette(ui.ctx());
        match cover.filter(|_| settings.colored_now_playing_bar) {
            Some(c) => {
                // Everything derives from the background with guaranteed contrast (WCAG), whatever the cover.
                let background = darken_for_background(c.swatches[0]);
                let text = color::on_color(background);
                let accent = controls_color(ui, settings.controls_color, cover, background, text);
                Self {
                    background,
                    text,
                    weak: color::alpha(text, 0.72),
                    // Opaque (not translucent): thin-stroke icons look fine on any background.
                    idle: color::ensure_contrast(color::lerp(background, text, 0.82), background, 4.5),
                    accent,
                    on_accent: color::on_color(accent),
                    track: color::alpha(text, 0.25),
                }
            }
            None => {
                let accent = controls_color(ui, settings.controls_color, cover, p.surface_container, p.on_surface);
                Self {
                    background: p.surface_container,
                    text: p.on_surface,
                    weak: p.on_surface_variant,
                    idle: color::ensure_contrast(p.on_surface_variant, p.surface_container, 4.5),
                    accent,
                    on_accent: color::on_color(accent),
                    track: p.surface_container_highest,
                }
            }
        }
    }
}

pub fn show(ui: &mut Ui, player: &PlayerSnapshot, env: &Env, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    let art_colors = player.current.and_then(|t| covers.any(&t.path)).map(|(_, c)| c);
    let c = BarColors::resolve(ui, art_colors, env.settings);
    ui.painter().rect_filled(rect, 0.0, c.background);
    ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, color::alpha(theme::palette(ui.ctx()).outline_variant, 0.5)));

    let center_w = (rect.width() / 2.5).clamp(360.0, 640.0);
    let side_w = (rect.width() - center_w) / 2.0;

    // Left: cover + titles.
    let art = Rect::from_min_size(rect.min, Vec2::splat(rect.height()));
    let art_response = ui.interact(art, ui.unique_id().with("bar-art"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let hover = motion::toggle(ui.ctx(), art_response.id, art_response.hovered(), motion::FAST);
    cover::paint(ui, covers, player.current.map(|t| t.path.as_path()), art, CornerRadius::ZERO, 1.0 + 0.06 * hover);
    if hover > 0.0 && player.current.is_some() {
        ui.painter().rect_filled(art, 0.0, color::alpha(Color32::BLACK, 0.5 * hover));
        button::paint_icon(ui, art.center(), icons::MUSIC_NOTE, 32.0, color::alpha(Color32::WHITE, hover));
    }
    if art_response.clicked() && player.current.is_some() {
        actions.push(Action::Navigate(Route::NowPlaying));
    }
    if let Some(track) = player.current {
        let x = art.right() + 16.0;
        let max = side_w - art.width() - 28.0;
        let cy = rect.center().y;
        text::paint(ui.painter(), ui, egui::pos2(x, cy - 22.0), Align2::LEFT_TOP, &track.title, type_scale::title_medium(), c.text, max);
        let artist = text::single_line(ui, i18n::name(&track.artist), type_scale::body_medium(), c.weak, max);
        let artist_rect = Rect::from_min_size(egui::pos2(x, cy - 1.0), artist.size());
        let link = ui.interact(artist_rect, ui.unique_id().with("bar-artist"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ui.painter().galley(artist_rect.min, artist, c.weak);
        if link.hovered() {
            ui.painter().hline(artist_rect.x_range(), artist_rect.bottom(), Stroke::new(1.0, c.weak));
        }
        if link.clicked() {
            actions.push(Action::GoToArtist(track.album_owner().to_string()));
        }
        text::paint(
            ui.painter(),
            ui,
            egui::pos2(x, cy + 19.0),
            Align2::LEFT_TOP,
            &track.format_label(),
            type_scale::body_small(),
            color::alpha(c.weak, 0.8),
            max,
        );
    }

    // Center: controls + progress.
    let center = Rect::from_min_size(egui::pos2(rect.left() + side_w, rect.top()), Vec2::new(center_w, rect.height()));
    let controls = Rect::from_min_size(center.min + Vec2::new(0.0, 6.0), Vec2::new(center_w, 52.0));
    let mut row = ui.new_child(UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)));
    row.spacing_mut().item_spacing.x = 8.0;
    row.add_space((center_w - (40.0 * 4.0 + 52.0 + 8.0 * 4.0)) / 2.0);
    if button::toggle_button(&mut row, icons::SHUFFLE, 40.0, 22.0, player.shuffle, c.accent, c.idle, tr("Shuffle", "Aleatorio")).clicked() {
        actions.push(Action::ToggleShuffle);
    }
    if button::icon_button_sized(&mut row, icons::SKIP_PREVIOUS, 40.0, 26.0, c.text, tr("Previous", "Anterior")).clicked() {
        actions.push(Action::Previous);
    }
    if button::play_pause(&mut row, player.playing, 52.0, c.accent, c.on_accent).clicked() {
        actions.push(Action::TogglePlay);
    }
    if button::icon_button_enabled(&mut row, icons::SKIP_NEXT, 40.0, 26.0, c.text, tr("Next", "Siguiente"), player.has_next).clicked() {
        actions.push(Action::Next);
    }
    let (repeat_icon, repeat_tip) = match player.repeat {
        RepeatMode::One => (icons::REPEAT_ONE, tr("Repeat one", "Repetir una")),
        RepeatMode::All => (icons::REPEAT, tr("Repeat all", "Repetir todo")),
        RepeatMode::Off => (icons::REPEAT, tr("Repeat: off", "Repetir: desactivado")),
    };
    let repeating = player.repeat != RepeatMode::Off;
    if button::toggle_button(&mut row, repeat_icon, 40.0, 22.0, repeating, c.accent, c.idle, repeat_tip).clicked() {
        actions.push(Action::CycleRepeat);
    }

    let seek_y = rect.top() + 70.0;
    let total = player.current.map_or(0.0, |t| t.duration.as_secs_f32());
    let label_w = 52.0;
    let time_font = type_scale::label_medium();
    ui.painter().text(
        egui::pos2(center.left() + label_w - 8.0, seek_y),
        Align2::RIGHT_CENTER,
        fmt_time(player.position),
        time_font.clone(),
        c.weak,
    );
    ui.painter().text(
        egui::pos2(center.right() - label_w + 8.0, seek_y),
        Align2::LEFT_CENTER,
        player.current.map_or("0:00".into(), |t| fmt_time(t.duration)),
        time_font,
        c.weak,
    );
    let seek_rect = Rect::from_center_size(egui::pos2(center.center().x, seek_y), Vec2::new(center_w - 2.0 * label_w, slider::SEEK_HEIGHT));
    let mut seek_ui = ui.new_child(UiBuilder::new().max_rect(seek_rect));
    let colors = SliderColors { active: c.accent, inactive: c.track };
    if let Some(value) = slider::seek(&mut seek_ui, "bar", player.position.as_secs_f32(), total, seek_rect.width(), colors, player.playing)
    {
        actions.push(Action::Seek(Duration::from_secs_f32(value)));
    }

    // Right: secondary actions and volume.
    let right = Rect::from_min_max(egui::pos2(center.right() + 8.0, rect.top()), egui::pos2(rect.right() - 12.0, rect.bottom()));
    let mut r = ui.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    r.spacing_mut().item_spacing.x = 2.0;
    let speed = button::toggle_button(
        &mut r,
        icons::SPEED,
        40.0,
        20.0,
        (player.speed - 1.0).abs() > 0.01,
        c.accent,
        c.text,
        tr("Speed", "Velocidad"),
    );
    egui::Popup::menu(&speed).show(|ui| speed_panel(ui, player.speed, actions));
    if let Some(v) = slider::continuous(&mut r, "volume", player.volume, 100.0, colors) {
        actions.push(Action::SetVolume(v));
    }
    let volume_icon = if player.volume == 0.0 {
        icons::VOLUME_OFF
    } else if player.volume < 0.5 {
        icons::VOLUME_DOWN
    } else {
        icons::VOLUME_UP
    };
    if button::icon_button(
        &mut r,
        volume_icon,
        c.text,
        if player.volume == 0.0 { tr("Unmute", "Activar sonido") } else { tr("Mute", "Silenciar") },
    )
    .clicked()
    {
        actions.push(Action::ToggleMute);
    }
    if button::toggle_button(
        &mut r,
        icons::QUEUE_MUSIC,
        40.0,
        20.0,
        player.queue_open,
        c.accent,
        c.text,
        tr("Queue", "Cola de reproducción"),
    )
    .clicked()
    {
        actions.push(Action::ToggleQueue);
    }
    if let Some(track) = player.current {
        let add = button::icon_button(&mut r, icons::PLAYLIST_ADD, c.text, tr("Add to playlist", "Agregar a playlist"));
        egui::Popup::menu(&add).show(|ui| menu::playlist_submenu_items(ui, std::slice::from_ref(track), env.playlists, actions));
        if button::icon_button(&mut r, icons::LYRICS, c.text, tr("Lyrics", "Letras")).clicked() {
            actions.push(Action::Navigate(Route::NowPlaying));
        }
    }
}

/// Speed popup: 0.5×–2× slider and quick values.
fn speed_panel(ui: &mut Ui, speed: f32, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    ui.set_min_width(260.0);
    egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
        ui.label(egui::RichText::new(tr(format!("Speed  {speed:.2}×"), format!("Velocidad  {speed:.2}×"))).font(type_scale::title_small()));
        ui.add_space(8.0);
        let normalized = (speed - 0.5) / 1.5;
        if let Some(v) = slider::continuous(ui, "speed", normalized, 228.0, SliderColors::themed(ui)) {
            actions.push(Action::SetSpeed(((0.5 + v * 1.5) * 20.0).round() / 20.0));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            for preset in [0.75, 1.0, 1.25, 1.5] {
                let selected = (speed - preset).abs() < 0.01;
                let label = egui::RichText::new(format!("{preset}×")).color(if selected { p.primary } else { p.on_surface });
                if ui.add(egui::Button::new(label).frame(selected)).clicked() {
                    actions.push(Action::SetSpeed(preset));
                }
            }
        });
    });
}
