use crate::action::Action;
use crate::components::slider::{self, SliderColors};
use crate::components::{button, cover, fields, text};
use crate::covers::CoverCache;
use crate::i18n::{Language, tr};
use crate::settings::{ControlsColor, LyricsAlign, NowPlayingBackground, Settings, ThemeMode};
use crate::theme::{self, ACCENTS, Palette, Weight, color, icons, type_scale};
use crate::wallpaper;
use eframe::egui::{self, Align2, CornerRadius, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use sonusitory_infrastructure::LocalApi;
use std::path::Path;

pub struct Props<'a> {
    pub settings: &'a Settings,
    pub scanning: Option<(usize, usize)>,
    pub track_count: usize,
    pub album_count: usize,
    pub importing_background: bool,
    pub api_error: Option<&'a str>,
}

pub fn show(ui: &mut Ui, props: &Props, covers: &mut CoverCache, actions: &mut Vec<Action>) -> bool {
    let original = props.settings;
    let mut s = original.clone();
    let out = ScrollArea::vertical()
        .id_salt("settings")
        .auto_shrink(false)
        .show(ui, |ui| {
            let scrolled = ui.clip_rect().top() - ui.max_rect().top() > 1.0;
            let width = ui.available_width().min(880.0);
            let side = (ui.available_width() - width) / 2.0;
            ui.horizontal(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.add_space(24.0);
                    library_section(ui, props, &mut s, actions);
                    appearance_section(ui, &mut s);
                    now_playing_section(ui, props, &mut s, covers, actions);
                    lyrics_section(ui, &mut s);
                    shortcuts_section(ui);
                    about_section(ui);
                    ui.add_space(48.0);
                });
            });
            scrolled
        })
        .inner;
    if &s != original {
        actions.push(Action::UpdateSettings(Box::new(s)));
    }
    out
}

fn section(ui: &mut Ui, title: &str, subtitle: &str, body: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui.ctx());
    ui.label(egui::RichText::new(title).font(theme::font(Weight::Display, 24.0)));
    ui.label(egui::RichText::new(subtitle).font(type_scale::body_medium()).color(p.on_surface_variant));
    ui.add_space(12.0);
    egui::Frame::new().fill(p.surface_container_low).corner_radius(16).inner_margin(egui::Margin::symmetric(8, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
    ui.add_space(32.0);
}

/// Settings row: icon, title/subtitle and a control on the right.
fn row(ui: &mut Ui, glyph: &str, title: &str, subtitle: &str, trailing: impl FnOnce(&mut Ui)) {
    let p = theme::palette(ui.ctx());
    let height = if subtitle.is_empty() { 56.0 } else { 72.0 };
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add_space(12.0);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
        button::paint_icon(ui, icon_rect.center(), glyph, 22.0, p.on_surface_variant);
        ui.add_space(16.0);
        let text_w = (ui.available_width() - 320.0).max(160.0);
        let (text_rect, _) = ui.allocate_exact_size(Vec2::new(text_w, height), Sense::hover());
        let cy = text_rect.center().y;
        if subtitle.is_empty() {
            text::paint(
                ui.painter(),
                ui,
                egui::pos2(text_rect.left(), cy),
                Align2::LEFT_CENTER,
                title,
                type_scale::body_large(),
                p.on_surface,
                text_w,
            );
        } else {
            text::paint(
                ui.painter(),
                ui,
                egui::pos2(text_rect.left(), cy - 1.0),
                Align2::LEFT_BOTTOM,
                title,
                type_scale::body_large(),
                p.on_surface,
                text_w,
            );
            text::paint(
                ui.painter(),
                ui,
                egui::pos2(text_rect.left(), cy + 3.0),
                Align2::LEFT_TOP,
                subtitle,
                type_scale::body_medium(),
                p.on_surface_variant,
                text_w,
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(12.0);
            trailing(ui);
        });
    });
}

fn library_section(ui: &mut Ui, props: &Props, s: &mut Settings, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    let subtitle = tr(
        format!("{} songs in {} albums. Sonusitory indexes these folders and their subfolders.", props.track_count, props.album_count),
        format!("{} canciones en {} álbumes. Sonusitory indexa estas carpetas y sus subcarpetas.", props.track_count, props.album_count),
    );
    section(ui, tr("Library", "Biblioteca"), &subtitle, |ui| {
        for (i, folder) in props.settings.folders.iter().enumerate() {
            row(ui, icons::FOLDER, &folder.display().to_string(), "", |ui| {
                if button::icon_button(ui, icons::DELETE, p.on_surface_variant, tr("Remove folder", "Quitar carpeta")).clicked() {
                    actions.push(Action::RemoveFolder(i));
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            if button::tonal_button(ui, Some(icons::ADD), tr("Add folder", "Agregar carpeta")).clicked() {
                actions.push(Action::AddFolder);
            }
            match props.scanning {
                Some((done, total)) => {
                    ui.add_space(8.0);
                    ui.spinner();
                    ui.label(
                        egui::RichText::new(tr(format!("Indexing {done} of {total}…"), format!("Indexando {done} de {total}…")))
                            .color(p.on_surface_variant),
                    );
                }
                None => {
                    if button::text_button(ui, Some(icons::REFRESH), tr("Reindex all songs", "Reindexar todas las canciones"), p.primary)
                        .clicked()
                    {
                        actions.push(Action::Rescan);
                    }
                }
            }
        });
        row(
            ui,
            icons::REFRESH,
            tr("Watch music folders", "Detectar cambios en las carpetas"),
            tr(
                "Update the library when files change while Sonusitory is open.",
                "Actualiza la biblioteca cuando cambian los archivos con Sonusitory abierto.",
            ),
            |ui| {
                fields::switch(ui, &mut s.watch_folders);
            },
        );
        row(
            ui,
            icons::SPEED,
            tr("Scroll speed", "Velocidad de desplazamiento"),
            tr("How far each wheel or touchpad movement scrolls.", "Cuánto avanza cada movimiento de la rueda o del touchpad."),
            |ui| {
                let p = theme::palette(ui.ctx());
                ui.label(
                    egui::RichText::new(format!("{:.1}×", s.scroll_speed)).font(type_scale::label_large()).color(p.on_surface_variant),
                );
                let (min, max) = (0.5, 5.0);
                if let Some(v) =
                    slider::continuous(ui, "scroll-speed", (s.scroll_speed - min) / (max - min), 200.0, SliderColors::themed(ui))
                {
                    s.scroll_speed = ((min + v * (max - min)) * 2.0).round() / 2.0;
                }
            },
        );
        row(
            ui,
            icons::IMAGE,
            tr("Find missing covers online", "Buscar portadas faltantes online"),
            tr(
                "Deezer: downloaded once and kept. Your files are not modified.",
                "Deezer: se descarga una sola vez. No modifica tus archivos.",
            ),
            |ui| {
                fields::switch(ui, &mut s.online_covers);
            },
        );
        row(
            ui,
            icons::PERSON,
            tr("Group albums by artist", "Agrupar álbumes por artista"),
            tr(
                "When sorting by artist: one section per artist with a side index.",
                "Al ordenar por artista: secciones por artista con índice lateral.",
            ),
            |ui| {
                fields::switch(ui, &mut s.group_albums_by_artist);
            },
        );
        ui.add_space(8.0);
    });
}

fn appearance_section(ui: &mut Ui, s: &mut Settings) {
    section(
        ui,
        tr("Appearance", "Apariencia"),
        tr("Language, theme, accent color and dynamic colors.", "Idioma, tema, color de acento y colores dinámicos."),
        |ui| {
            row(ui, icons::LANGUAGE, tr("Language", "Idioma"), "", |ui| {
                let languages = [Language::English, Language::Spanish];
                let selected = languages.iter().position(|l| *l == s.language).unwrap_or(0);
                if let Some(i) = fields::segmented(ui, &["English", "Español"], selected) {
                    s.language = languages[i];
                }
            });
            row(ui, icons::PALETTE, tr("Theme", "Tema"), "", |ui| {
                let modes = [ThemeMode::Dark, ThemeMode::Black, ThemeMode::Light, ThemeMode::System];
                let selected = modes.iter().position(|m| *m == s.theme_mode).unwrap_or(0);
                if let Some(i) = fields::segmented(
                    ui,
                    &[tr("Dark", "Oscuro"), tr("Black", "Negro"), tr("Light", "Claro"), tr("System", "Sistema")],
                    selected,
                ) {
                    s.theme_mode = modes[i];
                }
            });
            row(
                ui,
                icons::PALETTE,
                tr("Accent color", "Color de acento"),
                tr(
                    "The whole interface is generated from this color (Material You).",
                    "Toda la interfaz se genera a partir de este color (Material You).",
                ),
                |_| {},
            );
            ui.horizontal_wrapped(|ui| {
                ui.add_space(52.0);
                let dark = theme::palette(ui.ctx()).dark;
                for (seed, en, es) in ACCENTS {
                    let swatch = Palette::from_seed(theme::seed_color(*seed), dark);
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
                    let selected = s.accent == *seed;
                    ui.painter().circle_filled(rect.center(), 18.0, swatch.primary);
                    if selected {
                        ui.painter().circle_stroke(rect.center(), 21.5, Stroke::new(2.0, swatch.primary));
                        button::paint_icon(ui, rect.center(), icons::CHECK, 20.0, swatch.on_primary);
                    } else if r.hovered() {
                        ui.painter().circle_stroke(rect.center(), 21.5, Stroke::new(1.0, swatch.outline));
                    }
                    if r.on_hover_text(tr(*en, *es)).clicked() {
                        s.accent = *seed;
                    }
                }
            });
            ui.add_space(8.0);
            row(
                ui,
                icons::PLAY,
                tr("Playback controls", "Controles de reproducción"),
                tr("Color of the bar below and of the lyrics screen.", "Color en la barra de abajo y en la pantalla de letras."),
                |ui| {
                    let colors = [ControlsColor::Cover, ControlsColor::Accent, ControlsColor::Neutral];
                    let selected = colors.iter().position(|c| *c == s.controls_color).unwrap_or(0);
                    let labels = [tr("Cover", "Portada"), tr("Accent", "Acento"), tr("White/black", "Blanco/negro")];
                    if let Some(i) = fields::segmented(ui, &labels, selected) {
                        s.controls_color = colors[i];
                    }
                },
            );
            row(
                ui,
                icons::WALLPAPER,
                tr("Tint the playback bar", "Teñir la barra de reproducción"),
                tr("Background of the bar below, with the cover color.", "Fondo de la barra de abajo, con el color de la portada."),
                |ui| {
                    fields::switch(ui, &mut s.colored_now_playing_bar);
                },
            );
        },
    );
}

fn now_playing_section(ui: &mut Ui, props: &Props, s: &mut Settings, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    section(
        ui,
        tr("Now playing", "Reproduciendo"),
        tr("Full screen with cover, lyrics and controls.", "Pantalla completa con portada, letra y controles."),
        |ui| {
            row(ui, icons::WALLPAPER, tr("Background", "Fondo"), "", |ui| {
                // With a custom background neither is selected.
                let selected = match s.now_playing_background {
                    NowPlayingBackground::Gradient => 0,
                    NowPlayingBackground::Solid => 1,
                    NowPlayingBackground::Custom(_) => usize::MAX,
                };
                if let Some(i) =
                    fields::segmented(ui, &[tr("Animated gradient", "Degradado animado"), tr("Solid color", "Color sólido")], selected)
                {
                    s.now_playing_background = if i == 0 { NowPlayingBackground::Gradient } else { NowPlayingBackground::Solid };
                }
            });
            backgrounds(ui, props, s, covers, actions);
            row(
                ui,
                icons::LYRICS,
                tr("Show lyrics", "Mostrar letra"),
                tr("Synced lyrics over the background.", "Letra sincronizada sobre el fondo."),
                |ui| {
                    fields::switch(ui, &mut s.show_lyrics);
                },
            );
            row(
                ui,
                icons::HEADSET,
                tr("Show on Discord", "Mostrar en Discord"),
                tr("Your profile shows the current song. Covers from Deezer.", "Tu perfil muestra la canción actual. Portadas de Deezer."),
                |ui| {
                    fields::switch(ui, &mut s.discord_presence);
                },
            );
            row(
                ui,
                icons::CAST,
                tr("Widget and local API", "Widget y API local"),
                tr("The current song, for OBS and other programs on this PC.", "La canción actual, para OBS y otros programas de este PC."),
                |ui| {
                    fields::switch(ui, &mut s.local_api);
                },
            );
            if s.local_api {
                api_rows(ui, props.api_error, actions);
            }
        },
    );
}

/// Addresses of the local API, or why it isn't available.
fn api_rows(ui: &mut Ui, error: Option<&str>, actions: &mut Vec<Action>) {
    let p = theme::palette(ui.ctx());
    if let Some(error) = error {
        let title = tr("Couldn't start", "No se pudo iniciar");
        return row(ui, icons::INFO, title, error, |_| {});
    }
    for (glyph, path, hint) in [
        (
            icons::WIDGETS,
            "/widget",
            tr("Add this address to OBS as a Browser source.", "Agrega esta dirección en OBS como fuente de navegador."),
        ),
        (
            icons::CODE,
            "/now-playing",
            tr(
                "Song data in JSON, for your own widget or implementation.",
                "Datos de la canción en JSON, para tu propio widget o implementación.",
            ),
        ),
        (icons::IMAGE, "/cover", tr("Cover of the current song.", "Portada de la canción actual.")),
    ] {
        let url = LocalApi::url(path);
        row(ui, glyph, &url, hint, |ui| {
            if button::tonal_button(ui, Some(icons::COPY), tr("Copy", "Copiar")).clicked() {
                actions.push(Action::CopyToClipboard(url.clone()));
            }
            let edit = tr("Edit the widget (HTML)", "Editar el widget (HTML)");
            if path == "/widget" && button::icon_button(ui, icons::EDIT, p.on_surface_variant, edit).clicked() {
                actions.push(Action::CustomizeWidget);
            }
        });
    }
}

/// The user's images and videos: click to use one, with a button to remove it.
fn backgrounds(ui: &mut Ui, props: &Props, s: &mut Settings, covers: &mut CoverCache, actions: &mut Vec<Action>) {
    row(
        ui,
        icons::IMAGE,
        tr("Your backgrounds", "Tus fondos"),
        tr("Images or MP4 videos (H.264), copied to the app's folder.", "Imágenes o videos MP4 (H.264), copiados a la carpeta de la app."),
        |ui| {
            if props.importing_background {
                ui.spinner();
            } else if button::tonal_button(ui, Some(icons::ADD), tr("Add", "Agregar")).clicked() {
                actions.push(Action::AddBackgrounds);
            }
        },
    );
    let p = theme::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(52.0);
        let note = egui::Frame::new().fill(p.secondary_container).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 10));
        note.show(ui, |ui| {
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            button::paint_icon(ui, icon.center(), icons::INFO, 18.0, p.on_secondary_container);
            let text = tr("Videos use more memory and CPU.", "Los videos consumen más memoria y CPU.");
            ui.add(egui::Label::new(egui::RichText::new(text).font(type_scale::body_medium()).color(p.on_secondary_container)).wrap());
        });
        ui.add_space(12.0);
    });
    ui.add_space(12.0);
    if s.backgrounds.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(52.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(12.0);
            for path in &s.backgrounds {
                let selected = matches!(&s.now_playing_background, NowPlayingBackground::Custom(b) if b == path);
                match background_tile(ui, path, selected, covers) {
                    Some(TileClick::Use) => s.now_playing_background = NowPlayingBackground::Custom(path.clone()),
                    Some(TileClick::Remove) => actions.push(Action::RemoveBackground(path.clone())),
                    None => {}
                }
            }
        });
    });
    ui.add_space(12.0);
}

enum TileClick {
    Use,
    Remove,
}

fn background_tile(ui: &mut Ui, path: &Path, selected: bool, covers: &mut CoverCache) -> Option<TileClick> {
    let p = theme::palette(ui.ctx());
    let radius = CornerRadius::same(12);
    let (rect, tile) = ui.allocate_exact_size(Vec2::new(176.0, 99.0), Sense::click());
    cover::paint(ui, covers, Some(&wallpaper::thumbnail_path(path)), rect, radius, 1.0);
    if selected {
        ui.painter().rect_stroke(rect, radius, Stroke::new(3.0, p.primary), StrokeKind::Outside);
    } else if tile.hovered() {
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, p.outline), StrokeKind::Outside);
    }
    let badge = |ui: &Ui, center: egui::Pos2| ui.painter().circle_filled(center, 14.0, color::alpha(egui::Color32::BLACK, 0.6));
    if wallpaper::is_video(path) {
        let center = rect.left_bottom() + Vec2::new(20.0, -20.0);
        badge(ui, center);
        button::paint_icon(ui, center, icons::PLAY, 18.0, egui::Color32::WHITE);
    }
    let corner = Rect::from_center_size(rect.right_top() + Vec2::new(-20.0, 20.0), Vec2::splat(28.0));
    badge(ui, corner.center());
    let mut child = ui.new_child(UiBuilder::new().id_salt(path).max_rect(corner));
    let remove =
        button::icon_button_sized(&mut child, icons::CLOSE, 28.0, 16.0, egui::Color32::WHITE, tr("Remove background", "Quitar fondo"));
    if remove.clicked() {
        return Some(TileClick::Remove);
    }
    tile.clicked().then_some(TileClick::Use)
}

fn lyrics_section(ui: &mut Ui, s: &mut Settings) {
    let p = theme::palette(ui.ctx());
    section(
        ui,
        tr("Lyrics", "Letras"),
        tr(
            "Search order: .lrc file next to the song → lyrics in the tags → cache → LRCLIB. Local lyrics always work, offline and without an account.",
            "Orden de búsqueda: archivo .lrc junto a la canción → letra en los tags → caché → LRCLIB. Las letras locales funcionan siempre, sin conexión ni cuenta.",
        ),
        |ui| {
            row(
                ui,
                icons::SEARCH,
                tr("Find lyrics online", "Buscar letras online"),
                tr("LRCLIB: a free, open database of synced lyrics.", "LRCLIB: base de datos abierta y gratuita de letras sincronizadas."),
                |ui| {
                    fields::switch(ui, &mut s.online_lyrics);
                },
            );
            row(ui, icons::TEXT_FIELDS, tr("Current line size", "Tamaño de la línea activa"), "", |ui| {
                size_slider(ui, "focused", &mut s.lyrics_focused_size, 32.0, 88.0);
            });
            row(ui, icons::TEXT_FIELDS, tr("Other lines size", "Tamaño del resto de las líneas"), "", |ui| {
                size_slider(ui, "unfocused", &mut s.lyrics_unfocused_size, 16.0, 44.0);
            });
            row(ui, icons::TEXT_FIELDS, tr("Alignment", "Alineación"), "", |ui| {
                let selected = usize::from(s.lyrics_align == LyricsAlign::Left);
                if let Some(i) = fields::segmented(ui, &[tr("Centered", "Centrada"), tr("Left", "Izquierda")], selected) {
                    s.lyrics_align = if i == 0 { LyricsAlign::Center } else { LyricsAlign::Left };
                }
            });
            // Preview at scale.
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
            let preview = rect.shrink2(Vec2::new(12.0, 8.0));
            ui.painter().rect_filled(
                preview,
                CornerRadius::same(12),
                color::lerp(egui::Color32::from_rgb(16, 14, 22), p.primary_container, 0.35),
            );
            let scale = 0.55;
            let lines = [
                (tr("This is how the current line looks", "Así se ve la línea que suena"), s.lyrics_focused_size, 1.0),
                (tr("and this is the next one", "y así la que viene después"), s.lyrics_unfocused_size, 0.5),
            ];
            let mut y = preview.top() + 28.0;
            for (line, size, alpha) in lines {
                let (anchor, align) = match s.lyrics_align {
                    LyricsAlign::Center => (egui::pos2(preview.center().x, y), Align2::CENTER_TOP),
                    LyricsAlign::Left => (egui::pos2(preview.left() + 24.0, y), Align2::LEFT_TOP),
                };
                let r = text::paint(
                    ui.painter(),
                    ui,
                    anchor,
                    align,
                    line,
                    theme::font(Weight::Display, size * scale),
                    color::alpha(egui::Color32::WHITE, alpha),
                    preview.width() - 48.0,
                );
                y = r.bottom() + 10.0;
            }
            ui.painter().rect_stroke(preview, CornerRadius::same(12), Stroke::new(1.0, p.outline_variant), StrokeKind::Inside);
            ui.add_space(8.0);
        },
    );
}

fn size_slider(ui: &mut Ui, id: &str, value: &mut f32, min: f32, max: f32) {
    let p = theme::palette(ui.ctx());
    ui.label(egui::RichText::new(format!("{value:.0} px")).font(type_scale::label_large()).color(p.on_surface_variant));
    let normalized = (*value - min) / (max - min);
    if let Some(v) = slider::continuous(ui, id, normalized, 200.0, SliderColors::themed(ui)) {
        *value = (min + v * (max - min)).round();
    }
}

fn shortcuts_section(ui: &mut Ui) {
    let p = theme::palette(ui.ctx());
    section(
        ui,
        tr("Keyboard shortcuts", "Atajos de teclado"),
        tr("They work on any screen while you're not typing.", "Funcionan en cualquier pantalla mientras no estés escribiendo."),
        |ui| {
            for (keys, what) in [
                (tr("Space", "Espacio"), tr("Play / pause", "Reproducir / pausar")),
                ("Ctrl + → / ←", tr("Next / previous", "Siguiente / anterior")),
                ("Shift + → / ←", tr("Forward / back 5 seconds", "Avanzar / retroceder 5 segundos")),
                ("Ctrl + ↑ / ↓", tr("Volume up / down", "Subir / bajar volumen")),
                ("Ctrl + F", tr("Search", "Buscar")),
                (
                    tr("Ctrl + wheel / Ctrl + −/+", "Ctrl + rueda / Ctrl + −/+"),
                    tr("Playlist thumbnail size (Ctrl + 0: original)", "Tamaño de las miniaturas de playlists (Ctrl + 0: original)"),
                ),
                ("Ctrl + L", tr("Now playing screen", "Pantalla Reproduciendo")),
                ("F11", tr("Full screen", "Pantalla completa")),
                ("Esc", tr("Back", "Volver")),
            ] {
                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 40.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(16.0);
                    let galley = ui.painter().layout_no_wrap(keys.into(), type_scale::label_large(), p.on_secondary_container);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 20.0, 28.0), Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(8), p.secondary_container);
                    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.on_secondary_container);
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new(what).font(type_scale::body_large()));
                });
            }
        },
    );
}

fn about_section(ui: &mut Ui) {
    let p = theme::palette(ui.ctx());
    section(ui, tr("About", "Acerca de"), "", |ui| {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(16), p.primary_container);
            button::paint_icon(ui, rect.center(), icons::GRAPHIC_EQ, 32.0, p.on_primary_container);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(egui::RichText::new(format!("Sonusitory {}", env!("CARGO_PKG_VERSION"))).font(type_scale::title_large()));
                ui.label(
                    egui::RichText::new(tr("A local music player, made in Rust.", "Reproductor de música local, hecho en Rust."))
                        .color(p.on_surface_variant),
                );
            });
        });
        ui.add_space(12.0);
        for (what, who, url) in [
            (tr("Synced lyrics", "Letras sincronizadas"), "LRCLIB", "https://lrclib.net"),
            (tr("Typeface", "Tipografía"), "Inter — SIL Open Font License", "https://rsms.me/inter"),
            (tr("Icons", "Íconos"), "Material Icons — Apache 2.0", "https://fonts.google.com/icons"),
        ] {
            row(ui, icons::INFO, what, who, |ui| {
                ui.hyperlink_to(egui::RichText::new(tr("Open", "Abrir")).color(p.primary), url);
            });
        }
    });
}
