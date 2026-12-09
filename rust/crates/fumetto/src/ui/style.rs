//! Lo stile dell'interfaccia, in un posto solo: i colori, la scala dei
//! caratteri, i raggi degli angoli, le velature per "sotto il mouse" e
//! "scelto", i pannelli che stanno sopra il resto; il maiuscolo spaziato
//! delle etichette, i testi tagliati perche' stiano nel loro spazio.
//!
//! Chi disegna usa questi valori, non numeri suoi: cosi' menu, tendine,
//! moduli, libreria e Home si somigliano, e cambiarne uno li cambia tutti.

use fumetto_render::{Align, Face, Layer, Measure, Rect, Text};

pub(crate) const INK: [u8; 4] = [0xED, 0xE8, 0xDF, 0xFF];
pub(crate) const MUTED: [u8; 4] = [0x9D, 0x97, 0x8B, 0xFF];
pub(crate) const ACCENT_TEXT: [u8; 4] = [0xE0, 0x6A, 0x50, 0xFF];
pub(crate) const HAIR: [f32; 4] = rgb(0x3B, 0x38, 0x33);
pub(crate) const TICK: [f32; 4] = rgb(0x5F, 0x5A, 0x52);
pub(crate) const ACCENT: [f32; 4] = rgb(0xC9, 0x55, 0x3C);
pub(crate) const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Dove un'immagine non c'e' ancora (una copertina, una miniatura).
pub(crate) const PLATE: [f32; 4] = rgb(0x17, 0x16, 0x14);

pub(crate) const INK_F: [f32; 4] = float(INK);
pub(crate) const MUTED_F: [f32; 4] = float(MUTED);

/// Il fondo dei pannelli che stanno sopra il resto (menu, tendine, avvisi
/// sotto i tasti, il foglio delle impostazioni): uno solo, appena piu'
/// chiaro del nero della galleria.
pub(crate) const SURFACE: [f32; 4] = [0x14 as f32 / 255.0, 0x13 as f32 / 255.0, 0x11 as f32 / 255.0, 0.98];
/// Lo stesso, pieno: dove sotto scorre qualcosa che non deve trasparire.
pub(crate) const SURFACE_SOLID: [f32; 4] = [SURFACE[0], SURFACE[1], SURFACE[2], 1.0];
/// Il filo chiaro attorno a un pannello o a una copertina.
pub(crate) const OUTLINE: [f32; 4] = [1.0, 1.0, 1.0, 0.09];
/// L'ombra sotto un pannello.
const SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.55];

/// Le velature chiare, dalla piu' leggera: il fondo di un tasto fermo,
/// cio' che sta sotto il mouse (o scelto con le frecce), cio' che e' acceso.
pub(crate) const FILL_SOFT: [f32; 4] = [1.0, 1.0, 1.0, 0.05];
pub(crate) const FILL_HOVER: [f32; 4] = [1.0, 1.0, 1.0, 0.07];
pub(crate) const FILL_STRONG: [f32; 4] = [1.0, 1.0, 1.0, 0.12];

/// La scala dei caratteri, in punti. Ogni testo ne usa un gradino: fra uno
/// e l'altro la differenza si vede, e due testi dello stesso ruolo hanno la
/// stessa misura in ogni schermata.
pub(crate) mod size {
    /// Maiuscolo spaziato piccolo: il nome di un campo, una categoria.
    pub(crate) const MICRO: f32 = 9.5;
    /// Maiuscolo spaziato: titoli di sezione, intestazioni; i numeri del
    /// righello.
    pub(crate) const LABEL: f32 = 10.5;
    /// Note, valori, tasti, dettagli sotto un titolo.
    pub(crate) const SMALL: f32 = 12.0;
    /// Voci di menu, righe, testo.
    pub(crate) const BODY: f32 = 13.5;
    /// Tasti, la ricerca, i suggerimenti, gli avvisi.
    pub(crate) const LEAD: f32 = 14.5;
    /// Cio' che si scrive in un campo.
    pub(crate) const INPUT: f32 = 17.0;
    /// Serif: i titoli delle copertine, la pagina e il titolo nella barra.
    pub(crate) const CARD: f32 = 18.0;
    /// Serif: titoli di riga, il nome nella barra della libreria.
    pub(crate) const TITLE: f32 = 22.0;
    /// Serif: il titolo di un pannello.
    pub(crate) const HEAD: f32 = 30.0;
    /// Serif: l'intestazione di una pagina (una serie, un modulo).
    pub(crate) const DISPLAY: f32 = 44.0;
    /// Serif: il nome nella Home.
    pub(crate) const HERO: f32 = 72.0;
}

// la scala sale, un gradino dopo l'altro: se no non compila
const _: () = {
    use size::*;
    assert!(MICRO < LABEL && LABEL < SMALL && SMALL < BODY && BODY < LEAD && LEAD < INPUT);
    assert!(CARD < TITLE && TITLE < HEAD && HEAD < DISPLAY && DISPLAY < HERO);
    assert!(radius::SMALL < radius::MEDIUM && radius::MEDIUM < radius::LARGE);
};

/// I raggi degli angoli, in punti: piccolo per le righe illuminate e i
/// tasti dentro un pannello, medio per i tasti, grande per i pannelli.
pub(crate) mod radius {
    pub(crate) const SMALL: f32 = 6.0;
    pub(crate) const MEDIUM: f32 = 8.0;
    pub(crate) const LARGE: f32 = 12.0;
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// Un colore dei testi come colore dei rettangoli.
const fn float(c: [u8; 4]) -> [f32; 4] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
}

pub(crate) fn fade(c: [u8; 4], a: f32) -> [u8; 4] {
    [c[0], c[1], c[2], (c[3] as f32 * a).round() as u8]
}

pub(crate) fn alpha(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], c[3] * a]
}

/// Un pannello che sta sopra il resto, in (`x`, `y`) largo `w` e alto `h`
/// pixel, con gli angoli di raggio `r` pixel: l'ombra morbida (si vede sulle
/// pagine chiare), il filo chiaro tutt'intorno, il fondo. Lo stesso per
/// menu, tendine, avvisi sotto i tasti, la barra della selezione.
pub(crate) fn panel(l: &mut Layer, [x, y, w, h]: [f32; 4], r: f32, s: f32) {
    l.rects.push(Rect::new(x, y + 8.0 * s, w, h, SHADOW).radius(r).blur(20.0 * s));
    l.rects.push(Rect::new(x, y, w, h, OUTLINE).radius(r));
    l.rects.push(Rect::new(x + s, y + s, w - 2.0 * s, h - 2.0 * s, SURFACE).radius((r - s).max(0.0)));
}

/// Un tasto con la scritta (la Home, la libreria vuota), in punti:
/// larghezza, altezza, spazio fra due tasti.
pub(crate) const BUTTON: (f32, f32, f32) = (184.0, 46.0, 12.0);

/// Un tasto con la scritta in (`x`, `y`), largo `w` e alto `h` pixel: velato,
/// con il filo; sotto il mouse o scelto con le frecce (`on`), piu' chiaro.
/// Tutti uguali: il rosso lacca resta per cio' che e' scelto.
pub(crate) fn button(l: &mut Layer, m: &mut dyn Measure, label: &str, [x, y, w, h]: [f32; 4], on: bool, s: f32) {
    l.rects.push(Rect::new(x, y, w, h, if on { FILL_STRONG } else { FILL_SOFT }).radius(radius::MEDIUM * s));
    l.rects.push(Rect::new(x, y, w, h, HAIR).radius(radius::MEDIUM * s).stroke(s.round().max(1.0)));
    let color = if on { INK } else { fade(INK, 0.85) };
    let text = Text::new(label, Face::Sans, size::LEAD * s, color).weight(500);
    l.texts.push(fit(m, text, w - 20.0 * s).boxed(w, Align::Center).on_baseline(x, y + h / 2.0 + 5.0 * s));
}

/// Maiuscolo spaziato, per le etichette.
pub(crate) fn caps(text: &str, size: f32, color: [u8; 4]) -> Text {
    Text::new(text.to_uppercase(), Face::Sans, size, color).weight(500).tracking(0.16)
}

/// Il testo com'e', o tagliato con i puntini perche' stia in `room` pixel.
pub(crate) fn fit(m: &mut dyn Measure, t: Text, room: f32) -> Text {
    if m.width(&t) <= room {
        return t;
    }
    let chars: Vec<char> = t.text.chars().collect();
    let cut = |n: usize| {
        let kept: String = chars[..n].iter().collect();
        Text { text: format!("{}\u{2026}", kept.trim_end()), ..t.clone() }
    };
    // quante lettere tenere: la piu' lunga che ci sta, per bisezione
    let (mut fits, mut too_long) = (0, chars.len());
    while too_long - fits > 1 {
        let mid = fits + (too_long - fits) / 2;
        if m.width(&cut(mid)) <= room { fits = mid } else { too_long = mid }
    }
    cut(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_colori_dei_testi_e_dei_rettangoli_sono_gli_stessi() {
        assert_eq!(INK_F, rgb(0xED, 0xE8, 0xDF));
        assert_eq!(MUTED_F, rgb(0x9D, 0x97, 0x8B));
    }

    #[test]
    fn un_pannello_ha_ombra_filo_e_fondo() {
        let mut l = Layer::default();
        panel(&mut l, [10.0, 20.0, 200.0, 100.0], 12.0, 1.0);
        assert_eq!(l.rects.len(), 3);
        assert_eq!(l.rects[2].top, SURFACE, "il fondo sopra il filo");
    }
}
