use super::Env;
use super::now_playing_bar::{self, PlayerSnapshot};
use crate::action::Action;
use crate::components::slider::{self, SliderColors};
use crate::components::{button, cover, menu, text};
use crate::covers::{CoverCache, darken_to};
use crate::i18n::{self, tr};
use crate::motion::{self, Spring};
use crate::settings::{LyricsAlign, NowPlayingBackground, Settings};
use crate::theme::{self, Weight, color, fmt_time, icons, type_scale};
use crate::wallpaper::Wallpaper;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Id, Rect, Sense, TextFormat, Ui, UiBuilder, Vec2, emath::TSTransform, epaint::TextShape,
    text::LayoutJob,
};
use sonusitory_domain::{Lyrics, RepeatMode};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum LyricsStatus {
    Idle,
    Loading,
    Found(Lyrics),
    NotFound,
}

/// The screen's own visual state (animations that persist across frames).
#[derive(Default)]
pub struct NowPlayingState {
    scroll: Spring,
    track: Option<PathBuf>,
    manual_offset: f32,
    manual_until: f64,
    from_colors: [Color32; 4],
    to_colors: [Color32; 4],
    colors_changed_at: f64,
    /// The user's background. It stays open (paused) outside this screen, to be there at once on return.
    wallpaper: Option<Wallpaper>,
    /// The one that will replace it as soon as it has something to show.
    opening: Option<Wallpaper>,
}

impl NowPlayingState {
    /// Opens the chosen background ahead of time, so the screen never shows it loading.
    pub fn sync_wallpaper(&mut self, ctx: &egui::Context, mode: &NowPlayingBackground) {
        let NowPlayingBackground::Custom(path) = mode else {
            (self.wallpaper, self.opening) = (None, None);
            return;
        };
        if self.wallpaper.as_ref().is_some_and(|w| w.path() == path) {
            self.opening = None;
            return;
        }
        if self.opening.as_ref().is_none_or(|w| w.path() != path) {
            self.opening = Some(Wallpaper::open(ctx, path));
        }
        if self.opening.as_mut().is_some_and(Wallpaper::loaded) {
            self.wallpaper = self.opening.take();
        }
    }
}

pub struct Props<'a> {
    pub player: &'a PlayerSnapshot<'a>,
    pub lyrics: &'a LyricsStatus,
    pub fullscreen: bool,
}

const WHITE: Color32 = Color32::WHITE;
/// Stands for the darkened backgrounds behind the controls, to choose a readable color for them.
const BACKDROP: Color32 = Color32::from_gray(72);

/// Faint copies that add up to a blurred shadow: a single dark one outlines the steps of the letters' edges.
const SOFT_SHADOW: [(f32, f32); 9] =
    [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (0.0, 3.0), (2.0, 1.0), (-2.0, 1.0), (1.0, 2.0), (-1.0, 2.0)];

pub fn show(ui: &mut Ui, props: &Props, env: &Env, covers: &mut CoverCache, state: &mut NowPlayingState, actions: &mut Vec<Action>) {
    let full = ui.max_rect();
    let now = ui.input(|i| i.time);
    let Some(track) = props.player.current else {
        ui.painter().rect_filled(full, 0.0, Color32::from_rgb(12, 12, 14));
        ui.painter().text(
            full.center(),
            Align2::CENTER_CENTER,
            tr("Nothing playing", "Nada en reproducción"),
            type_scale::title_large(),
            color::alpha(WHITE, 0.6),
        );
        top_bar(ui, full, props, env.settings, None, actions);
        return;
    };
    let cover_colors = covers.any(&track.path).map(|(_, c)| c);
    background(ui, full, cover_colors.map(|c| c.swatches), &env.settings.now_playing_background, state, now);

    if state.track.as_ref() != Some(&track.path) {
        state.track = Some(track.path.clone());
        state.scroll = Spring::new(0.0);
        state.manual_offset = 0.0;
    }

    let cover_side = (full.height() * 0.24).clamp(120.0, 232.0);
    let controls_h = cover_side + 32.0 + 40.0 + 64.0 + 24.0;
    let lyrics_rect = Rect::from_min_max(full.min + Vec2::new(48.0, 72.0), egui::pos2(full.right() - 48.0, full.bottom() - controls_h));
    if env.settings.show_lyrics {
        lyrics(ui, lyrics_rect, props, env.settings, &track.key(), state, now, actions);
    }

    // Bottom block: cover, titles and controls.
    let bottom = Rect::from_min_max(
        egui::pos2(full.left() + 40.0, full.bottom() - controls_h),
        egui::pos2(full.right() - 40.0, full.bottom() - 20.0),
    );
    let art = Rect::from_min_size(bottom.min, Vec2::splat(cover_side));
    button::shadow(ui, art, CornerRadius::same(10), 0.45);
    ui.painter().rect_filled(art, CornerRadius::same(10), WHITE);
    cover::paint(ui, covers, Some(&track.path), art.shrink(6.0), CornerRadius::same(5), 1.0);

    let tx = art.right() + 32.0;
    let max = bottom.right() - tx - 72.0;
    let mid = art.center().y;
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(tx, mid - 26.0),
        Align2::LEFT_BOTTOM,
        &track.title,
        theme::font(Weight::Display, 34.0),
        WHITE,
        max,
    );
    let subtitle =
        [i18n::name(&track.artist), i18n::name(&track.album)].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" • ");
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(tx, mid - 16.0),
        Align2::LEFT_TOP,
        &subtitle,
        type_scale::body_large(),
        color::alpha(WHITE, 0.85),
        max,
    );
    text::paint(
        ui.painter(),
        ui,
        egui::pos2(tx, mid + 10.0),
        Align2::LEFT_TOP,
        &track.format_label(),
        type_scale::body_medium(),
        color::alpha(WHITE, 0.6),
        max,
    );

    let queue_fab = Rect::from_center_size(egui::pos2(bottom.right() - 24.0, art.bottom() - 24.0), Vec2::splat(48.0));
    let mut fab_ui = ui.new_child(UiBuilder::new().max_rect(queue_fab));
    if button::fab(&mut fab_ui, icons::QUEUE_MUSIC, 44.0, Color32::from_rgb(16, 16, 18), WHITE, tr("Queue", "Cola de reproducción"))
        .clicked()
    {
        actions.push(Action::ToggleQueue);
    }

    // Progress with a wave.
    let seek_y = art.bottom() + 40.0;
    let total = track.duration.as_secs_f32();
    ui.painter().text(
        egui::pos2(bottom.left(), seek_y),
        Align2::LEFT_CENTER,
        fmt_time(props.player.position),
        type_scale::label_large(),
        WHITE,
    );
    ui.painter().text(egui::pos2(bottom.right(), seek_y), Align2::RIGHT_CENTER, fmt_time(track.duration), type_scale::label_large(), WHITE);
    let accent = now_playing_bar::controls_color(ui, env.settings.controls_color, cover_colors, BACKDROP, WHITE);
    let seek_rect = Rect::from_center_size(egui::pos2(bottom.center().x, seek_y), Vec2::new(bottom.width() - 120.0, slider::SEEK_HEIGHT));
    let mut seek_ui = ui.new_child(UiBuilder::new().max_rect(seek_rect));
    let colors = SliderColors { active: accent, inactive: color::alpha(WHITE, 0.3) };
    if let Some(v) = slider::seek(
        &mut seek_ui,
        "now-playing",
        props.player.position.as_secs_f32(),
        total,
        seek_rect.width(),
        colors,
        props.player.playing,
    ) {
        actions.push(Action::Seek(Duration::from_secs_f32(v)));
    }

    controls(
        ui,
        Rect::from_min_max(egui::pos2(bottom.left() - 8.0, seek_y + 22.0), egui::pos2(bottom.right() + 8.0, seek_y + 86.0)),
        props,
        env,
        track,
        colors,
        actions,
    );
    top_bar(ui, full, props, env.settings, Some(&track.key()), actions);
    if props.player.playing {
        ui.ctx().request_repaint();
    }
}

fn controls(
    ui: &mut Ui,
    rect: Rect,
    props: &Props,
    env: &Env,
    track: &sonusitory_domain::Track,
    colors: SliderColors,
    actions: &mut Vec<Action>,
) {
    let accent = colors.active;
    let player = props.player;
    // Off: visible but secondary (not to be confused with disabled).
    let idle = Color32::from_gray(205);

    // Center: transport.
    let center_w = 40.0 * 4.0 + 64.0 + 4.0 * 12.0;
    let center = Rect::from_center_size(rect.center(), Vec2::new(center_w, 64.0));
    let mut c = ui.new_child(UiBuilder::new().max_rect(center).layout(egui::Layout::left_to_right(egui::Align::Center)));
    c.spacing_mut().item_spacing.x = 12.0;
    if button::toggle_button(&mut c, icons::SHUFFLE, 40.0, 20.0, player.shuffle, accent, idle, tr("Shuffle", "Aleatorio")).clicked() {
        actions.push(Action::ToggleShuffle);
    }
    if button::icon_button_sized(&mut c, icons::SKIP_PREVIOUS, 40.0, 30.0, WHITE, tr("Previous", "Anterior")).clicked() {
        actions.push(Action::Previous);
    }
    if button::play_pause(&mut c, player.playing, 64.0, accent, color::on_color(accent)).clicked() {
        actions.push(Action::TogglePlay);
    }
    if button::icon_button_enabled(&mut c, icons::SKIP_NEXT, 40.0, 30.0, WHITE, tr("Next", "Siguiente"), player.has_next).clicked() {
        actions.push(Action::Next);
    }
    let repeat = if player.repeat == RepeatMode::One { icons::REPEAT_ONE } else { icons::REPEAT };
    if button::toggle_button(&mut c, repeat, 40.0, 20.0, player.repeat != RepeatMode::Off, accent, idle, tr("Repeat", "Repetir")).clicked()
    {
        actions.push(Action::CycleRepeat);
    }

    // Left: playlist and volume.
    let left = Rect::from_min_max(rect.min, egui::pos2(center.left() - 16.0, rect.bottom()));
    let mut l = ui.new_child(UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let add = button::icon_button(&mut l, icons::PLAYLIST_ADD, WHITE, tr("Add to playlist", "Agregar a playlist"));
    egui::Popup::menu(&add).show(|ui| menu::playlist_submenu_items(ui, std::slice::from_ref(track), env.playlists, actions));
    let volume_icon = if player.volume == 0.0 {
        icons::VOLUME_OFF
    } else if player.volume < 0.5 {
        icons::VOLUME_DOWN
    } else {
        icons::VOLUME_UP
    };
    if button::icon_button(&mut l, volume_icon, WHITE, tr("Mute", "Silenciar")).clicked() {
        actions.push(Action::ToggleMute);
    }
    if let Some(v) = slider::continuous(&mut l, "np-volume", player.volume, 108.0, colors) {
        actions.push(Action::SetVolume(v));
    }

    // Right: lyrics, background, full screen.
    let right = Rect::from_min_max(egui::pos2(center.right() + 16.0, rect.top()), rect.max);
    let mut r = ui.new_child(UiBuilder::new().max_rect(right).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let (fs_icon, fs_tip) = if props.fullscreen {
        (icons::FULLSCREEN_EXIT, tr("Exit full screen", "Salir de pantalla completa"))
    } else {
        (icons::FULLSCREEN, tr("Full screen", "Pantalla completa"))
    };
    if button::icon_button(&mut r, fs_icon, WHITE, fs_tip).clicked() {
        actions.push(Action::ToggleFullscreen);
    }
    let s = env.settings;
    if button::icon_button(&mut r, icons::WALLPAPER, WHITE, tr("Change background", "Cambiar fondo")).clicked() {
        let mut next = s.clone();
        next.now_playing_background = s.next_background();
        actions.push(Action::UpdateSettings(Box::new(next)));
    }
    if button::toggle_button(
        &mut r,
        icons::LYRICS,
        40.0,
        20.0,
        s.show_lyrics,
        accent,
        idle,
        if s.show_lyrics { tr("Hide lyrics", "Ocultar letra") } else { tr("Show lyrics", "Mostrar letra") },
    )
    .clicked()
    {
        let mut next = s.clone();
        next.show_lyrics = !s.show_lyrics;
        actions.push(Action::UpdateSettings(Box::new(next)));
    }
}

/// Transparent top bar: back + lyrics menu.
fn top_bar(ui: &mut Ui, full: Rect, props: &Props, settings: &Settings, track_key: Option<&str>, actions: &mut Vec<Action>) {
    let bar = Rect::from_min_size(full.min + Vec2::new(16.0, 12.0), Vec2::new(full.width() - 32.0, 48.0));
    let mut ui = ui.new_child(UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
    if button::icon_button(&mut ui, icons::ARROW_BACK, WHITE, tr("Back", "Volver")).clicked() {
        actions.push(Action::Back);
    }
    let _ = props;
    let Some(key) = track_key else { return };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let tune = button::icon_button(ui, icons::TEXT_FIELDS, WHITE, tr("Lyrics settings", "Ajustes de letra"));
        egui::Popup::menu(&tune).show(|ui| {
            let offset = settings.lyrics_offsets.get(key).copied().unwrap_or(0);
            ui.set_min_width(260.0);
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tr(
                    format!("   Sync: {:+.1} s", offset as f32 / 1000.0),
                    format!("   Sincronía: {:+.1} s", offset as f32 / 1000.0),
                ))
                .font(type_scale::title_small()),
            );
            if menu::item(ui, icons::ARROW_UPWARD, tr("Shift earlier 0.5 s", "Adelantar 0,5 s")) {
                actions.push(Action::ShiftLyrics(500));
            }
            if menu::item(ui, icons::ARROW_DOWNWARD, tr("Shift later 0.5 s", "Atrasar 0,5 s")) {
                actions.push(Action::ShiftLyrics(-500));
            }
            if offset != 0 && menu::item(ui, icons::CLOSE, tr("Reset sync", "Restablecer sincronía")) {
                actions.push(Action::ShiftLyrics(-offset));
            }
            ui.separator();
            if menu::item(ui, icons::REFRESH, tr("Search lyrics again", "Buscar la letra de nuevo")) {
                actions.push(Action::RefreshLyrics);
            }
        });
    });
}

/// Background: the user's image or video, or else an animated mesh gradient (or solid color)
/// with a cross-fade between songs.
fn background(ui: &Ui, rect: Rect, swatches: Option<[Color32; 4]>, mode: &NowPlayingBackground, state: &mut NowPlayingState, now: f64) {
    // Brighter than the bar: the gradient's motion has to be noticeable.
    let target = swatches.map_or([Color32::from_rgb(40, 30, 70); 4], |s| s.map(|c| darken_to(c, 0.22)));
    if target != state.to_colors {
        let t = motion::ease_in_out(((now - state.colors_changed_at) / 0.8) as f32);
        let shown: Vec<Color32> = (0..4).map(|i| color::lerp(state.from_colors[i], state.to_colors[i], t)).collect();
        state.from_colors = if state.colors_changed_at == 0.0 { target } else { [shown[0], shown[1], shown[2], shown[3]] };
        state.to_colors = target;
        state.colors_changed_at = now;
    }
    let t = motion::ease_in_out(((now - state.colors_changed_at) / 0.8) as f32);
    let colors: Vec<Color32> = (0..4).map(|i| color::lerp(state.from_colors[i], state.to_colors[i], t)).collect();
    if t < 1.0 {
        ui.ctx().request_repaint();
    }

    let custom = state.wallpaper.as_mut().is_some_and(|w| w.show(ui, rect));
    match mode {
        _ if custom => {}
        NowPlayingBackground::Solid => {
            ui.painter().rect_filled(rect, 0.0, colors[0]);
        }
        // Also if the custom one can't be read.
        NowPlayingBackground::Gradient | NowPlayingBackground::Custom(_) => {
            let time = now as f32;
            let (cols, rows) = (40u32, 26u32);
            let mut mesh = egui::Mesh::default();
            for y in 0..=rows {
                for x in 0..=cols {
                    let (u, v) = (x as f32 / cols as f32, y as f32 / rows as f32);
                    let col = flow_color(u, v, time, [colors[0], colors[1], colors[2], colors[3]]);
                    mesh.colored_vertex(egui::pos2(rect.left() + u * rect.width(), rect.top() + v * rect.height()), col);
                }
            }
            for y in 0..rows {
                for x in 0..cols {
                    let i = y * (cols + 1) + x;
                    mesh.add_triangle(i, i + 1, i + cols + 1);
                    mesh.add_triangle(i + 1, i + cols + 2, i + cols + 1);
                }
            }
            ui.painter().add(mesh);
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
    }
    // Dark veil + top/bottom vignette for legibility (a custom background can be any color).
    ui.painter().rect_filled(rect, 0.0, color::alpha(Color32::BLACK, if custom { 0.5 } else { 0.2 }));
    let band = rect.height() * 0.2;
    super::detail::gradient(
        ui,
        Rect::from_min_size(rect.min, Vec2::new(rect.width(), band)),
        color::alpha(Color32::BLACK, 0.25),
        color::alpha(Color32::BLACK, 0.0),
    );
    super::detail::gradient(
        ui,
        Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - band * 2.0), rect.max),
        color::alpha(Color32::BLACK, 0.0),
        color::alpha(Color32::BLACK, 0.35),
    );
}

/// Gradient flow speed (radians per second, roughly).
const FLOW_SPEED: f32 = 0.35;

/// Color of the "liquid" gradient at (u, v) ∈ [0,1]² at instant `time`:
/// four color blobs orbit and space warps (mesh gradient).
fn flow_color(u: f32, v: f32, time: f32, colors: [Color32; 4]) -> Color32 {
    let t = time * FLOW_SPEED;
    // Wavy distortion: feels fluid instead of rigid blotches.
    let wu = u + 0.09 * (std::f32::consts::TAU * (v * 1.3) + t * 1.7).sin();
    let wv = v + 0.09 * (std::f32::consts::TAU * (u * 1.1) - t * 1.3).cos();
    let centers = [
        (0.25 + 0.28 * (t * 1.0).sin(), 0.30 + 0.25 * (t * 0.8).cos()),
        (0.75 + 0.25 * (t * 0.7).cos(), 0.25 + 0.28 * (t * 1.1).sin()),
        (0.30 + 0.26 * (t * 0.9 + 2.0).cos(), 0.75 + 0.22 * (t * 1.2).sin()),
        (0.70 + 0.24 * (t * 1.3 + 1.0).sin(), 0.70 + 0.26 * (t * 0.6).cos()),
    ];
    let mut acc = [0.0f32; 3];
    let mut total = 0.0;
    for (c, (cx, cy)) in colors.iter().zip(centers) {
        let d2 = (wu - cx).powi(2) + (wv - cy).powi(2);
        let w = 1.0 / (d2 * d2 + 0.003);
        acc[0] += c.r() as f32 * w;
        acc[1] += c.g() as f32 * w;
        acc[2] += c.b() as f32 * w;
        total += w;
    }
    Color32::from_rgb((acc[0] / total) as u8, (acc[1] / total) as u8, (acc[2] / total) as u8)
}

#[allow(clippy::too_many_arguments)]
fn lyrics(
    ui: &mut Ui,
    area: Rect,
    props: &Props,
    settings: &Settings,
    key: &str,
    state: &mut NowPlayingState,
    now: f64,
    actions: &mut Vec<Action>,
) {
    let muted = color::alpha(WHITE, 0.55);
    match props.lyrics {
        LyricsStatus::Idle | LyricsStatus::Loading => {
            let spin = Rect::from_center_size(area.center() - Vec2::new(0.0, 16.0), Vec2::splat(28.0));
            ui.put(spin, egui::Spinner::new().size(28.0).color(muted));
            ui.painter().text(
                area.center() + Vec2::new(0.0, 24.0),
                Align2::CENTER_CENTER,
                tr("Searching lyrics…", "Buscando letra…"),
                type_scale::body_large(),
                muted,
            );
        }
        LyricsStatus::NotFound => {
            button::paint_icon(ui, area.center() - Vec2::new(0.0, 24.0), icons::LYRICS, 48.0, color::alpha(WHITE, 0.35));
            ui.painter().text(
                area.center() + Vec2::new(0.0, 24.0),
                Align2::CENTER_CENTER,
                tr("No lyrics for this song", "No hay letra para esta canción"),
                type_scale::title_medium(),
                muted,
            );
        }
        LyricsStatus::Found(Lyrics::Plain(plain)) => {
            let mut child = ui.new_child(UiBuilder::new().max_rect(area));
            egui::ScrollArea::vertical().id_salt(("plain", key)).auto_shrink(false).show(&mut child, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new(plain)
                            .font(theme::font(Weight::Display, settings.lyrics_unfocused_size))
                            .color(WHITE)
                            .line_height(Some(settings.lyrics_unfocused_size * 1.5)),
                    );
                    ui.add_space(48.0);
                });
            });
        }
        LyricsStatus::Found(found @ Lyrics::Synced(lines)) => {
            let offset_ms = settings.lyrics_offsets.get(key).copied().unwrap_or(0);
            let position = props.player.position + Duration::from_millis(offset_ms.max(0) as u64)
                - Duration::from_millis((-offset_ms).max(0) as u64).min(props.player.position);
            let active = found.line_at(position);
            synced(ui, area, lines, active, settings, state, now, offset_ms, actions);
        }
    }
}

/// Font size a line is rasterized at before being scaled down to `size`. Twice as big, because egui thickens
/// the edges of light text and they look jagged; while the line grows it moves in steps, because every
/// distinct size stays in the glyph atlas.
fn raster_size(size: f32, unfocused: f32, focus: f32) -> f32 {
    const STEP: f32 = 1.25;
    if focus <= 0.0 || focus >= 1.0 {
        return size * 2.0;
    }
    unfocused * 2.0 * STEP.powf((size / unfocused).log(STEP).ceil())
}

#[allow(clippy::too_many_arguments)]
fn synced(
    ui: &mut Ui,
    area: Rect,
    lines: &[sonusitory_domain::LyricLine],
    active: Option<usize>,
    settings: &Settings,
    state: &mut NowPlayingState,
    now: f64,
    offset_ms: i64,
    actions: &mut Vec<Action>,
) {
    let ctx = ui.ctx().clone();
    let (focused, unfocused) = (settings.lyrics_focused_size, settings.lyrics_unfocused_size);
    let wrap = (area.width() * if settings.lyrics_align == LyricsAlign::Center { 0.86 } else { 0.92 }).max(200.0);
    let align = settings.lyrics_align;

    // Measure each line at its animated size.
    let mut layouts = Vec::with_capacity(lines.len());
    let mut y = 0.0;
    let mut active_center = 0.0;
    for (i, line) in lines.iter().enumerate() {
        let focus = ctx.animate_value_with_time(Id::unique(("lyric", i)), if Some(i) == active { 1.0 } else { 0.0 }, motion::MEDIUM);
        let focus = motion::ease_in_out(focus);
        let text = if line.text.is_empty() { "♪" } else { line.text.as_str() };
        // A long line grows only as far as it fits on one line (down to 60% of the focused size).
        let one_line = ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), theme::font(Weight::Display, focused), WHITE).size().x);
        // 0.98: margin so rounding at the smaller size doesn't push the last word down.
        let peak = (focused * wrap * 0.98 / one_line).clamp((focused * 0.6).max(unfocused).min(focused), focused);
        let size = unfocused + (peak - unfocused) * focus;
        let raster = raster_size(size, unfocused, focus);
        let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(theme::font(Weight::Display, raster), WHITE));
        // Lines too long even then break where they break when focused, so they keep their shape as they grow.
        job.wrap.max_width = wrap * raster / peak.max(size);
        job.halign = if align == LyricsAlign::Center { egui::Align::Center } else { egui::Align::LEFT };
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let scale = size / raster;
        let h = galley.size().y * scale;
        if Some(i) == active {
            active_center = y + h / 2.0;
        }
        layouts.push((y, galley, scale, focus));
        y += h + unfocused * 0.55;
    }

    // Scroll: spring towards the active line; the mouse wheel moves it temporarily.
    let response = ui.interact(area, Id::unique("lyrics-area"), Sense::hover());
    if response.hovered() {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            state.manual_offset -= wheel;
            state.manual_until = now + 3.0;
        }
    }
    if now > state.manual_until {
        state.manual_offset *= 0.85;
    }
    let target = active_center - area.height() * 0.42 + state.manual_offset;
    let dt = ui.input(|i| i.stable_dt);
    if state.scroll.step(target, dt, 9.0) {
        ctx.request_repaint();
    }

    let painter = ui.painter().with_clip_rect(area);
    // Fade out at the top and bottom.
    for (i, (top, galley, scale, focus)) in layouts.iter().enumerate() {
        let y = area.top() + top - state.scroll.value;
        let rect = galley.rect * *scale;
        let h = rect.height();
        if y + h < area.top() || y > area.bottom() {
            continue;
        }
        let distance = active.map_or(3.0, |a| (i as f32 - a as f32).abs());
        let base = (0.5 - 0.07 * (distance - 1.0).max(0.0)).max(0.22);
        // Images and videos have bright or busy areas: inactive lines need more presence.
        let base = if state.wallpaper.is_some() { base * 1.6 } else { base };
        let edge = ((y - area.top()).min(area.bottom() - y - h) / 80.0).clamp(0.0, 1.0);
        let alpha = (base + (1.0 - base) * focus) * (0.25 + 0.75 * edge);
        let x = match align {
            LyricsAlign::Center => area.center().x - rect.center().x,
            LyricsAlign::Left => area.left() - rect.left(),
        };
        let line_rect = Rect::from_min_size(egui::pos2(x + rect.left(), y), rect.size());
        let r = ui.interact(line_rect, Id::unique(("lyric-hit", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = motion::toggle(&ctx, r.id, r.hovered(), motion::FAST);
        let alpha = (alpha + 0.25 * hover).min(1.0);
        let mut shape = TextShape::new(egui::Pos2::ZERO, galley.clone(), WHITE);
        shape.transform(TSTransform::from_scaling(*scale));
        let paint = |x, y, color| painter.add(TextShape { pos: egui::pos2(x, y), ..shape.clone() }.with_override_text_color(color));
        if state.wallpaper.is_some() {
            for (dx, dy) in SOFT_SHADOW {
                paint(x + dx, y + dy, color::alpha(Color32::BLACK, alpha * 0.14));
            }
        }
        paint(x, y, color::alpha(WHITE, alpha));
        if r.clicked() {
            let ms = lines[i].time_ms as i64 - offset_ms + 50;
            actions.push(Action::Seek(Duration::from_millis(ms.max(0) as u64)));
            state.manual_until = 0.0;
            state.manual_offset = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: [Color32; 4] =
        [Color32::from_rgb(120, 20, 20), Color32::from_rgb(20, 120, 20), Color32::from_rgb(20, 20, 120), Color32::from_rgb(90, 90, 20)];

    #[test]
    fn gradient_flows_over_time() {
        let at = |time| flow_color(0.5, 0.5, time, COLORS);
        assert_ne!(at(0.0), at(1.0), "the background changes from one second to the next");
        let step = |a: Color32, b: Color32| {
            (a.r() as i32 - b.r() as i32).abs() + (a.g() as i32 - b.g() as i32).abs() + (a.b() as i32 - b.b() as i32).abs()
        };
        assert!(step(at(0.0), at(1.0 / 60.0)) <= 6, "the change between frames is smooth");
    }

    #[test]
    fn growing_lines_use_few_font_sizes() {
        let (unfocused, peak) = (17.0, 50.0);
        let mut rasters = Vec::new();
        for i in 0..=1000 {
            let focus = i as f32 / 1000.0;
            let size = unfocused + (peak - unfocused) * focus;
            let raster = raster_size(size, unfocused, focus);
            assert!((1.99..=2.51).contains(&(raster / size)), "{raster} for {size}");
            rasters.push(raster);
        }
        rasters.dedup();
        assert!(rasters.len() <= 8, "{rasters:?}");
        assert_eq!((rasters[0], rasters[rasters.len() - 1]), (unfocused * 2.0, peak * 2.0));
    }

    #[test]
    fn gradient_stays_within_palette() {
        for (u, v, t) in [(0.0, 0.0, 3.0), (1.0, 1.0, 7.5), (0.3, 0.9, 42.0)] {
            let c = flow_color(u, v, t, COLORS);
            assert!(c.r() <= 120 && c.g() <= 120 && c.b() <= 120 && c.r() >= 20 && c.g() >= 20 && c.b() >= 20);
        }
    }
}
