//! Material 3 style tonal palettes from a seed color.
//! Uses CIELAB (L* = M3 "tone") with chroma clipping to stay within sRGB.

use eframe::egui::Color32;

fn to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(c: f32) -> Option<u8> {
    if !(-0.0001..=1.0001).contains(&c) {
        return None;
    }
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    Some((s * 255.0).round() as u8)
}

const WHITE: [f32; 3] = [0.95047, 1.0, 1.08883];

fn lab_f(t: f32) -> f32 {
    if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 }
}

fn lab_f_inv(t: f32) -> f32 {
    let t3 = t * t * t;
    if t3 > 216.0 / 24389.0 { t3 } else { (116.0 * t - 16.0) / (24389.0 / 27.0) }
}

/// sRGB → (L*, C*, h°).
pub fn to_lch(c: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (to_linear(c.r()), to_linear(c.g()), to_linear(c.b()));
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let (fx, fy, fz) = (lab_f(x / WHITE[0]), lab_f(y / WHITE[1]), lab_f(z / WHITE[2]));
    let (l, a, bb) = (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz));
    (l, a.hypot(bb), bb.atan2(a).to_degrees().rem_euclid(360.0))
}

fn from_lch(l: f32, c: f32, h: f32) -> Option<Color32> {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let fy = (l + 16.0) / 116.0;
    let (x, y, z) = (lab_f_inv(fy + a / 500.0) * WHITE[0], lab_f_inv(fy) * WHITE[1], lab_f_inv(fy - b / 200.0) * WHITE[2]);
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let g = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let bl = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    Some(Color32::from_rgb(from_linear(r)?, from_linear(g)?, from_linear(bl)?))
}

/// Color at tone `tone` (0–100) with the requested hue and chroma, reducing chroma if out of gamut.
pub fn tone(hue: f32, chroma: f32, tone: f32) -> Color32 {
    if let Some(c) = from_lch(tone, chroma, hue) {
        return c;
    }
    let (mut lo, mut hi) = (0.0, chroma);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if from_lch(tone, mid, hue).is_some() { lo = mid } else { hi = mid }
    }
    from_lch(tone, lo, hue).unwrap_or(Color32::from_gray((tone * 2.55) as u8))
}

#[derive(Clone, Copy)]
pub struct TonalPalette {
    hue: f32,
    chroma: f32,
}

impl TonalPalette {
    pub fn new(hue: f32, chroma: f32) -> Self {
        Self { hue, chroma }
    }

    /// M3 keeps chroma constant in CAM16; in CIELAB that means more chroma
    /// in dark tones. Linear compensation: ×1.5 at tone ≤ 40, ×1.0 at tone ≥ 80.
    pub fn tone(self, t: f32) -> Color32 {
        let boost = 1.0 + 0.5 * ((80.0 - t) / 40.0).clamp(0.0, 1.0);
        tone(self.hue, self.chroma * boost, t)
    }
}

/// Relative luminance (WCAG) to choose light or dark text over a color.
pub fn luminance(c: Color32) -> f32 {
    0.2126 * to_linear(c.r()) + 0.7152 * to_linear(c.g()) + 0.0722 * to_linear(c.b())
}

pub fn on_color(c: Color32) -> Color32 {
    if luminance(c) > 0.4 { Color32::from_rgb(20, 18, 24) } else { Color32::WHITE }
}

/// WCAG contrast ratio between two colors (1 = equal, 21 = white/black).
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Adjusts `fg` (lightening or darkening it, keeping the hue as much as possible) until it
/// reaches `min_ratio` contrast against `bg`. Useful for accents derived from covers.
pub fn ensure_contrast(fg: Color32, bg: Color32, min_ratio: f32) -> Color32 {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    // Towards white if the background is dark, towards black if it's light.
    let target = if luminance(bg) < 0.18 { Color32::WHITE } else { Color32::BLACK };
    (1..=20).map(|i| lerp(fg, target, i as f32 / 20.0)).find(|c| contrast_ratio(*c, bg) >= min_ratio).unwrap_or(target)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Same color with opacity `alpha` (0–1).
/// egui stores colors premultiplied: un-premultiply first, otherwise an already
/// translucent color would be dimmed twice (and look grey instead of the requested tone).
pub fn alpha(c: Color32, alpha: f32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Color32, hex: u32, tol: i32) -> bool {
        let b = Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
        [(a.r(), b.r()), (a.g(), b.g()), (a.b(), b.b())].iter().all(|&(x, y)| (x as i32 - y as i32).abs() <= tol)
    }

    #[test]
    fn lch_roundtrip() {
        let c = Color32::from_rgb(0x67, 0x50, 0xA4);
        let (l, ch, h) = to_lch(c);
        assert_eq!(from_lch(l, ch, h), Some(c));
    }

    #[test]
    fn baseline_m3_scheme_is_close_to_reference() {
        let (_, _, hue) = to_lch(Color32::from_rgb(0x67, 0x50, 0xA4));
        let primary = TonalPalette::new(hue, 36.0);
        // Material 3 baseline (seed #6750A4): dark primary #D0BCFF, light primary #6750A4.
        assert!(close(primary.tone(80.0), 0xD0BCFF, 14), "{:?}", primary.tone(80.0));
        assert!(close(primary.tone(40.0), 0x6750A4, 14), "{:?}", primary.tone(40.0));
        // Neutral surface dark ≈ #141218.
        assert!(close(TonalPalette::new(hue, 6.0).tone(6.0), 0x141218, 6));
    }

    #[test]
    fn black_palette_is_pure_black_with_ordered_elevation() {
        let p = super::super::Palette::black(Color32::from_rgb(0x67, 0x50, 0xA4));
        assert_eq!(p.surface, Color32::BLACK);
        let levels = [p.surface, p.surface_container_low, p.surface_container, p.surface_container_high, p.surface_container_highest];
        assert!(levels.windows(2).all(|w| luminance(w[0]) < luminance(w[1])), "each elevation is lighter");
        assert!(luminance(p.surface_container_highest) < 0.03, "still near-black");
        assert!(p.dark);
    }

    #[test]
    fn alpha_sets_opacity_without_compounding() {
        let once = alpha(Color32::WHITE, 0.72);
        assert_eq!(alpha(once, 0.72), once, "reapplying the same opacity doesn't multiply it again");
        assert_eq!(alpha(once, 1.0), Color32::WHITE, "the original tone is kept");
        assert_eq!(once.to_srgba_unmultiplied(), [255, 255, 255, 184]);
    }

    #[test]
    fn contrast_is_enforced_for_similar_colors() {
        assert!((contrast_ratio(Color32::WHITE, Color32::BLACK) - 21.0).abs() < 0.01);
        let bg = Color32::from_rgb(0x5A, 0x6E, 0x62); // greyish green from a cover
        let similar = Color32::from_rgb(0x6A, 0x80, 0x70);
        assert!(contrast_ratio(similar, bg) < 3.0);
        let fixed = ensure_contrast(similar, bg, 3.0);
        assert!(contrast_ratio(fixed, bg) >= 3.0, "accent readable on the bar");
        // White background: it darkens instead of lightening.
        let on_white = ensure_contrast(Color32::from_rgb(240, 240, 240), Color32::WHITE, 3.0);
        assert!(contrast_ratio(on_white, Color32::WHITE) >= 3.0 && luminance(on_white) < 0.5);
        // If it already contrasts, it's left alone.
        assert_eq!(ensure_contrast(Color32::WHITE, Color32::BLACK, 3.0), Color32::WHITE);
    }

    #[test]
    fn tone_stays_in_gamut_for_extreme_chroma() {
        let c = tone(140.0, 200.0, 50.0);
        assert!(c.g() > c.r() && c.g() > c.b());
    }
}
