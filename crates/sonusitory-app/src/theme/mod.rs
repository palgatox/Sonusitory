//! Design system: Material 3 color tokens, typography (Inter) and icons.

pub mod color;
pub mod icons;

use color::TonalPalette;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Shadow, Stroke, TextStyle, Visuals};
use std::sync::Arc;

/// Accent seeds offered in Settings (the same ones Material 3 uses).
pub const ACCENTS: &[(u32, &str, &str)] = &[
    (0x6750A4, "Purple", "Violeta"),
    (0x0061A4, "Blue", "Azul"),
    (0x006874, "Cyan", "Turquesa"),
    (0x006A60, "Teal", "Verde azulado"),
    (0x4C662B, "Olive", "Oliva"),
    (0x7A5900, "Amber", "Ámbar"),
    (0x8F4C00, "Orange", "Naranja"),
    (0xB3261E, "Red", "Rojo"),
    (0x984061, "Pink", "Rosa"),
];

/// Material 3 color roles resolved for the current theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub surface: Color32,
    pub surface_container_lowest: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub surface_container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
    pub inverse_surface: Color32,
    pub inverse_on_surface: Color32,
    pub error: Color32,
}

impl Default for Palette {
    fn default() -> Self {
        Self::from_seed(Color32::from_rgb(0x67, 0x50, 0xA4), true)
    }
}

impl Palette {
    /// Material 3 "Tonal Spot" scheme.
    pub fn from_seed(seed: Color32, dark: bool) -> Self {
        let (_, _, hue) = color::to_lch(seed);
        let p = TonalPalette::new(hue, 36.0);
        let s = TonalPalette::new(hue, 16.0);
        let n = TonalPalette::new(hue, 5.0);
        let nv = TonalPalette::new(hue, 8.0);
        let t = |dark_tone: f32, light_tone: f32| if dark { dark_tone } else { light_tone };
        Self {
            dark,
            primary: p.tone(t(80.0, 40.0)),
            on_primary: p.tone(t(20.0, 100.0)),
            primary_container: p.tone(t(30.0, 90.0)),
            on_primary_container: p.tone(t(90.0, 10.0)),
            secondary_container: s.tone(t(30.0, 90.0)),
            on_secondary_container: s.tone(t(90.0, 10.0)),
            surface: n.tone(t(6.0, 98.0)),
            surface_container_lowest: n.tone(t(4.0, 100.0)),
            surface_container_low: n.tone(t(10.0, 96.0)),
            surface_container: n.tone(t(12.0, 94.0)),
            surface_container_high: n.tone(t(17.0, 92.0)),
            surface_container_highest: n.tone(t(22.0, 90.0)),
            on_surface: n.tone(t(90.0, 10.0)),
            on_surface_variant: nv.tone(t(80.0, 30.0)),
            outline: nv.tone(t(60.0, 50.0)),
            outline_variant: nv.tone(t(30.0, 80.0)),
            inverse_surface: n.tone(t(90.0, 20.0)),
            inverse_on_surface: n.tone(t(20.0, 95.0)),
            error: if dark { Color32::from_rgb(0xF2, 0xB8, 0xB5) } else { Color32::from_rgb(0xB3, 0x26, 0x1E) },
        }
    }

    /// "Black" variant: #000 background and near-black surfaces with a slight accent tint
    /// (keeps the elevation hierarchy without losing the pure black background).
    pub fn black(seed: Color32) -> Self {
        let (_, _, hue) = color::to_lch(seed);
        let n = TonalPalette::new(hue, 4.0);
        Self {
            surface: Color32::BLACK,
            surface_container_lowest: Color32::BLACK,
            surface_container_low: n.tone(4.0),
            surface_container: n.tone(6.0),
            surface_container_high: n.tone(9.0),
            surface_container_highest: n.tone(14.0),
            ..Self::from_seed(seed, true)
        }
    }

    /// State layer (hover/pressed) over a content color.
    pub fn state_layer(&self, hovered: bool, pressed: bool) -> Color32 {
        let a = if pressed {
            0.12
        } else if hovered {
            0.08
        } else {
            0.0
        };
        color::alpha(self.on_surface, a)
    }
}

pub fn seed_color(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn palette_id() -> Id {
    Id::unique("sonusitory-palette")
}

/// Active palette (stored in the egui context so any widget can read it).
pub fn palette(ctx: &egui::Context) -> Palette {
    ctx.data(|d| d.get_temp(palette_id())).unwrap_or_default()
}

/// Available font weights (embedded static Inter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Light,
    Regular,
    Medium,
    SemiBold,
    /// Inter Display SemiBold: large titles and lyrics.
    Display,
}

pub fn font(weight: Weight, size: f32) -> FontId {
    let family = match weight {
        Weight::Regular => FontFamily::Proportional,
        Weight::Light => FontFamily::Name("light".into()),
        Weight::Medium => FontFamily::Name("medium".into()),
        Weight::SemiBold => FontFamily::Name("semibold".into()),
        Weight::Display => FontFamily::Name("display".into()),
    };
    FontId::new(size, family)
}

/// Material 3 type scale.
pub mod type_scale {
    use super::{Weight, font};
    use eframe::egui::FontId;

    pub fn headline_small() -> FontId {
        font(Weight::SemiBold, 24.0)
    }
    pub fn title_large() -> FontId {
        font(Weight::Medium, 22.0)
    }
    pub fn title_medium() -> FontId {
        font(Weight::Medium, 16.0)
    }
    pub fn title_small() -> FontId {
        font(Weight::Medium, 14.0)
    }
    pub fn body_large() -> FontId {
        font(Weight::Regular, 16.0)
    }
    pub fn body_medium() -> FontId {
        font(Weight::Regular, 14.0)
    }
    pub fn body_small() -> FontId {
        font(Weight::Regular, 12.0)
    }
    pub fn label_large() -> FontId {
        font(Weight::Medium, 14.0)
    }
    pub fn label_medium() -> FontId {
        font(Weight::Medium, 12.0)
    }
}

/// Registers Inter (4 weights + Display), Material Icons and a system CJK font as fallback.
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let embedded: [(&str, &'static [u8]); 6] = [
        ("inter-light", include_bytes!("../../assets/fonts/Inter-Light.ttf")),
        ("inter-regular", include_bytes!("../../assets/fonts/Inter-Regular.ttf")),
        ("inter-medium", include_bytes!("../../assets/fonts/Inter-Medium.ttf")),
        ("inter-semibold", include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
        ("inter-display", include_bytes!("../../assets/fonts/InterDisplay-SemiBold.ttf")),
        ("material-icons", include_bytes!("../../assets/icons/MaterialIcons-Regular.ttf")),
    ];
    for (name, bytes) in embedded {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }

    // Fallback for Japanese, Chinese or Korean titles (only if the system has the font).
    let mut fallbacks: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Ok(windir) = std::env::var("WINDIR") {
        let dir = std::path::Path::new(&windir).join("Fonts");
        if let Some(bytes) = ["msyh.ttc", "YuGothM.ttc", "malgun.ttf"].iter().find_map(|f| std::fs::read(dir.join(f)).ok()) {
            defs.font_data.insert("cjk".into(), Arc::new(FontData::from_owned(bytes)));
            fallbacks.push("cjk".into());
        }
    }
    let chain = |first: &str| std::iter::once(first.to_string()).chain(fallbacks.iter().cloned()).collect::<Vec<_>>();
    defs.families.insert(FontFamily::Proportional, chain("inter-regular"));
    for (family, font) in
        [("light", "inter-light"), ("medium", "inter-medium"), ("semibold", "inter-semibold"), ("display", "inter-display")]
    {
        defs.families.insert(FontFamily::Name(family.into()), chain(font));
    }
    defs.families.insert(FontFamily::Name(icons::FAMILY.into()), vec!["material-icons".into()]);
    ctx.set_fonts(defs);
}

/// Applies the palette to egui's visuals and publishes it for the widgets.
pub fn apply(ctx: &egui::Context, palette: Palette) {
    ctx.data_mut(|d| d.insert_temp(palette_id(), palette));
    let p = palette;
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    v.override_text_color = Some(p.on_surface);
    v.panel_fill = p.surface;
    v.window_fill = p.surface_container;
    v.window_stroke = Stroke::NONE;
    v.window_corner_radius = CornerRadius::same(12);
    v.window_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: color::alpha(Color32::BLACK, 0.35) };
    v.popup_shadow = Shadow { offset: [0, 3], blur: 10, spread: 0, color: color::alpha(Color32::BLACK, 0.3) };
    v.menu_corner_radius = CornerRadius::same(6);
    v.extreme_bg_color = p.surface_container_highest;
    v.faint_bg_color = p.surface_container_low;
    v.hyperlink_color = p.primary;
    v.selection.bg_fill = color::alpha(p.primary, 0.35);
    v.selection.stroke = Stroke::new(1.0, p.on_surface);
    v.text_cursor.stroke = Stroke::new(2.0, p.primary);
    v.weak_text_color = Some(p.on_surface_variant);
    for (w, fill) in [
        (&mut v.widgets.noninteractive, Color32::TRANSPARENT),
        (&mut v.widgets.inactive, p.surface_container_highest),
        (&mut v.widgets.hovered, color::lerp(p.surface_container_highest, p.on_surface, 0.08)),
        (&mut v.widgets.active, color::lerp(p.surface_container_highest, p.on_surface, 0.12)),
        (&mut v.widgets.open, p.surface_container_highest),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = if fill == Color32::TRANSPARENT { fill } else { color::alpha(p.on_surface, 0.0) };
        w.corner_radius = CornerRadius::same(20);
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.5, p.on_surface);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.on_surface_variant);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.outline_variant);
    v.widgets.hovered.weak_bg_fill = p.state_layer(true, false);
    v.widgets.active.weak_bg_fill = p.state_layer(true, true);
    v.widgets.open.weak_bg_fill = p.state_layer(true, false);
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 4.0);
        s.spacing.button_padding = egui::vec2(16.0, 8.0);
        s.spacing.menu_margin = egui::Margin::symmetric(0, 8);
        s.spacing.interact_size.y = 36.0;
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.text_styles = [
            (TextStyle::Heading, type_scale::headline_small()),
            (TextStyle::Body, type_scale::body_medium()),
            (TextStyle::Button, type_scale::label_large()),
            (TextStyle::Small, type_scale::body_small()),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
    });
}

pub fn fmt_time(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
