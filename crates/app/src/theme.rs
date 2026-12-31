//! Кольори й відступи світлої та темної тем.
use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme, vec2};

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub struct Palette {
    pub dark: bool,
    /// Єдиний акцент: вибране, активне, головна кнопка.
    pub accent: Color32,
    pub on_accent: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub canvas: Color32,
    /// Полотно поза робочим полем.
    pub outside: Color32,
    /// Лінії сітки: дрібна, кожна десята, вісь.
    pub grid: [Color32; 3],
}

static DARK: Palette = Palette {
    dark: true,
    accent: rgb(0xff9f45),
    on_accent: rgb(0x1b1206),
    panel: rgb(0x1f232a),
    raised: rgb(0x2b303a),
    hover: rgb(0x38404c),
    border: rgb(0x363c47),
    text: rgb(0xe4e8ee),
    weak: rgb(0xa0a9b8),
    good: rgb(0x7ad08a),
    bad: rgb(0xff7f76),
    canvas: rgb(0x14171c),
    outside: rgb(0x0b0d10),
    grid: [rgb(0x1d2127), rgb(0x2a2f38), rgb(0x515a68)],
};

static LIGHT: Palette = Palette {
    dark: false,
    accent: rgb(0xb84d08),
    on_accent: rgb(0xffffff),
    panel: rgb(0xf4f5f7),
    raised: rgb(0xe5e8ec),
    hover: rgb(0xd7dce3),
    border: rgb(0xcdd3db),
    text: rgb(0x1c2129),
    weak: rgb(0x596373),
    good: rgb(0x1c7638),
    bad: rgb(0xc02626),
    canvas: rgb(0xffffff),
    outside: rgb(0xe9ecef),
    grid: [rgb(0xf0f2f4), rgb(0xe0e4e9), rgb(0xa3acb9)],
};

pub fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn of(ui: &egui::Ui) -> &'static Palette {
    palette(ui.visuals().dark_mode)
}

impl Palette {
    /// Колір шару, видимий на цьому тлі: темне освітлюємо, світле затемнюємо, а чорне й біле міняємо місцями.
    pub fn layer(&self, c: [u8; 3]) -> Color32 {
        let c = c.map(|v| v as f32 / 255.0);
        let light = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        let gray = c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min) < 0.1;
        let [r, g, b] = c.map(|v| match (self.dark, gray) {
            (true, true) if light < 0.45 => 0.9 - light * 0.6,
            (false, true) if light > 0.55 => 0.7 - light * 0.6,
            (true, _) if light < 0.42 => v + (1.0 - v) * (0.42 - light) / (1.0 - light),
            (false, _) if light > 0.38 => v * 0.38 / light,
            _ => v,
        });
        Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
    }

    /// Відтінки сусідніх деталей.
    pub fn part(&self, i: usize) -> Color32 {
        const HUES: [u32; PARTS] = [0x4aa8ff, 0x5ccf7a, 0xe07be0, 0xe8c84a, 0x46d0d0, 0x9d8cff, 0xff8fa3, 0xa8d060];
        let [r, g, b, _] = rgb(HUES[i % PARTS]).to_array();
        self.layer([r, g, b])
    }
}

/// Скільки різних відтінків мають деталі.
pub const PARTS: usize = 8;

pub fn install(ctx: &egui::Context) {
    for (theme, p) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            for f in s.text_styles.values_mut() {
                f.size *= 1.1;
            }
            s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(12.5));
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.interact_size.y = 24.0;
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.border);
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
            v.extreme_bg_color = p.canvas;
            v.weak_text_color = Some(p.weak);
            v.hyperlink_color = p.accent;
            v.selection.bg_fill = p.accent.gamma_multiply(0.35);
            v.selection.stroke = Stroke::new(1.0, if p.dark { p.accent } else { p.text });
            let w = &mut v.widgets;
            for (w, fill, line) in [
                (&mut w.noninteractive, p.panel, p.border),
                (&mut w.inactive, p.raised, p.border),
                (&mut w.hovered, p.hover, p.weak),
                (&mut w.active, p.hover, p.accent),
                (&mut w.open, p.hover, p.border),
            ] {
                w.bg_fill = fill;
                w.weak_bg_fill = fill;
                w.bg_stroke = Stroke::new(1.0, line);
                w.fg_stroke = Stroke::new(1.5, p.text);
                w.corner_radius = CornerRadius::same(6);
                w.expansion = 0.0;
            }
        });
    }
    ctx.set_theme(Theme::Dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let l = |c: Color32| {
            let f = |v: u8| if v < 11 { v as f32 / 3294.6 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b()) + 0.05
        };
        let (a, b) = (l(a), l(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn readable_on_both_backgrounds() {
        for p in [&DARK, &LIGHT] {
            for c in [p.text, p.weak, p.accent, p.good, p.bad] {
                assert!(contrast(c, p.panel) >= 4.5, "{c:?} на {:?}: {}", p.panel, contrast(c, p.panel));
            }
            assert!(contrast(p.accent, p.on_accent) >= 4.5 && contrast(p.weak, p.raised) >= 4.5);
            for c in [[0, 0, 0], [255, 255, 255], [128, 128, 128], [0, 0, 255], [255, 255, 0], [255, 0, 0], [0, 255, 0], [0, 255, 255], [40, 0, 60]] {
                assert!(contrast(p.layer(c), p.canvas) >= 2.9, "{c:?}: {}", contrast(p.layer(c), p.canvas));
            }
        }
    }
}
