//! I controlli per scegliere, uguali in tutte le app: i campioni dei temi e
//! le voci di una scelta una accanto all'altra (la grandezza
//! dell'interfaccia).

use fumetto_render::{Align, Face, Layer, Measure, Rect, Text};
use nico_aspetto::Theme;
use nico_aspetto::lingua::t;

use crate::{Palette, caps, fit, pal, radius, size};

/// Il nome di un tema.
pub fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Black => t("Nero", "Black"),
        Theme::Graphite => t("Grafite", "Graphite"),
        Theme::Paper => t("Carta", "Paper"),
        Theme::Neon => "Neon",
        Theme::Sepia => t("Seppia", "Sepia"),
        Theme::Sakura => "Sakura",
        Theme::Night => t("Notte", "Night"),
        Theme::Forest => t("Foresta", "Forest"),
        Theme::Amber => t("Ambra", "Amber"),
        Theme::Signal => t("Segnale", "Signal"),
    }
}

/// Il campione di un tema in `[x, y, w, h]`: il suo fondo, il suo inchiostro
/// ("Aa") e il suo accento; sotto, il nome. Quello scelto (`on`) ha l'anello
/// dell'accento, quello sotto il mouse (`lit`) un anello piu' tenue.
pub fn draw_swatch(
    l: &mut Layer, m: &mut dyn Measure, theme: Theme, [x, y, w, h]: [f32; 4], on: bool, lit: bool, s: f32,
) {
    let p = pal();
    let own = Palette::of_theme(theme);
    let r = radius::MEDIUM * s;
    if on || lit {
        let (o, ring) = ((3.0 * s).round(), if on { p.accent } else { p.tick });
        let stroke = if on { (2.0 * s).round() } else { s.round().max(1.0) };
        l.rects.push(Rect::new(x - o, y - o, w + 2.0 * o, h + 2.0 * o, ring).radius(r + o).stroke(stroke));
    }
    l.rects.push(Rect::new(x, y, w, h, own.ground).radius(r));
    l.rects.push(Rect::new(x, y, w, h, p.hair).radius(r).stroke(s.round().max(1.0)));
    let aa = Text::new("Aa", Face::Serif, size::CARD * s, own.ink);
    l.texts.push(aa.on_baseline(x + 11.0 * s, y + h / 2.0 + 6.0 * s));
    let d = (8.0 * s).round();
    l.rects.push(Rect::new(x + w - 11.0 * s - d, y + (h - d) / 2.0, d, d, own.accent).radius(d / 2.0));
    let name = caps(theme_name(theme), size::MICRO * s, if on { p.ink } else { p.muted });
    l.texts.push(fit(m, name, w).boxed(w, Align::Center).on_baseline(x, y + h + 20.0 * s));
}

/// Le voci di una scelta nelle loro caselle (`boxes`, una per voce): la
/// scelta con l'anello dell'accento, come il tema; quella sotto il mouse
/// con uno piu' tenue.
pub fn draw_choice(l: &mut Layer, options: &[String], boxes: &[[f32; 4]], chosen: usize, hover: Option<usize>, s: f32) {
    let p = pal();
    let r = radius::MEDIUM * s;
    for (k, (text, &[x, y, w, h])) in options.iter().zip(boxes).enumerate() {
        let on = k == chosen;
        let lit = hover == Some(k);
        l.rects.push(Rect::new(x, y, w, h, if on || lit { p.fill_hover } else { p.fill_soft }).radius(r));
        let (ring, stroke) = match (on, lit) {
            (true, _) => (p.accent, (2.0 * s).round()),
            (false, true) => (p.tick, s.round().max(1.0)),
            (false, false) => (p.hair, s.round().max(1.0)),
        };
        l.rects.push(Rect::new(x, y, w, h, ring).radius(r).stroke(stroke));
        let ink = if on || lit { p.ink } else { p.muted };
        let text = Text::new(text.as_str(), Face::Sans, size::BODY * s, ink).weight(if on { 600 } else { 450 });
        l.texts.push(text.tabular().boxed(w, Align::Center).on_baseline(x, y + h / 2.0 + 4.5 * s));
    }
}
