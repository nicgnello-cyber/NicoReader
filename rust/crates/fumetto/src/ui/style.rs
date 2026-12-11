//! Lo stile dell'interfaccia, in un posto solo: i colori di ogni tema, la
//! scala dei caratteri, i raggi degli angoli, le velature per "sotto il
//! mouse" e "scelto", i pannelli che stanno sopra il resto; il maiuscolo
//! spaziato delle etichette, i testi tagliati perche' stiano nel loro spazio.
//!
//! Chi disegna usa questi valori, non numeri suoi: cosi' menu, tendine,
//! moduli, libreria e Home si somigliano, e cambiarne uno li cambia tutti.

use std::cell::Cell;

use fumetto_core::Theme;
use fumetto_core::tint::Tint;
use fumetto_render::{Align, Face, Layer, Measure, Rect, Text};

/// I colori di un tema. Chi disegna li prende da [`pal`], mai da numeri suoi:
/// cambiare tema cambia tutto insieme.
#[derive(Debug, PartialEq)]
pub(crate) struct Palette {
    /// Il fondo: dove stanno le tavole e le copertine, sotto le barre e i
    /// pannelli che coprono tutto (i tag, i moduli).
    pub(crate) ground: [f32; 4],
    /// I testi: quelli che si leggono, quelli che accompagnano, quelli accesi
    /// (un errore, un'azione che aspetta).
    pub(crate) ink: [u8; 4],
    pub(crate) muted: [u8; 4],
    pub(crate) accent_text: [u8; 4],
    /// Gli stessi, come colori dei rettangoli.
    pub(crate) ink_f: [f32; 4],
    pub(crate) muted_f: [f32; 4],
    /// I fili (separatori, piste) e le tacche, piu' marcate.
    pub(crate) hair: [f32; 4],
    pub(crate) tick: [f32; 4],
    /// L'accento, uno solo: cio' che e' scelto.
    pub(crate) accent: [f32; 4],
    /// Dove un'immagine non c'e' ancora (una copertina, una miniatura).
    pub(crate) plate: [f32; 4],
    /// Il fondo dei pannelli che stanno sopra il resto (menu, tendine, avvisi
    /// sotto i tasti, il foglio delle impostazioni): appena diverso dal
    /// fondo; e lo stesso pieno, dove sotto scorre qualcosa.
    pub(crate) surface: [f32; 4],
    pub(crate) surface_solid: [f32; 4],
    /// Il filo attorno a un pannello o a una copertina, e l'ombra sotto un
    /// pannello.
    pub(crate) outline: [f32; 4],
    pub(crate) shadow: [f32; 4],
    /// Le velature, dalla piu' leggera: il fondo di un tasto fermo, cio' che
    /// sta sotto il mouse (o scelto con le frecce), cio' che e' acceso.
    pub(crate) fill_soft: [f32; 4],
    pub(crate) fill_hover: [f32; 4],
    pub(crate) fill_strong: [f32; 4],
    /// La manopola di una regolazione, ferma (sotto il mouse e' `ink_f`).
    pub(crate) knob: [f32; 4],
    /// Cio' che sta sull'accento: il pallino di un interruttore acceso, il
    /// segno di un volume selezionato.
    pub(crate) on_accent: [f32; 4],
}

/// Un colore pieno, da `0xRRGGBB`: per i testi, e per i rettangoli.
const fn hex(c: u32) -> [u8; 4] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 0xFF]
}

const fn solid(c: u32) -> [f32; 4] {
    float(hex(c))
}

/// Un tema da pochi colori; gli altri si ricavano. `light`: chiaro (le
/// velature scuriscono invece di schiarire).
struct Base {
    ground: u32,
    ink: u32,
    muted: u32,
    accent: u32,
    accent_text: u32,
    hair: u32,
    tick: u32,
    plate: u32,
    surface: u32,
    knob: u32,
    on_accent: u32,
    /// Il colore delle velature e del filo (bianco sugli scuri, nero sul
    /// chiaro, azzurrato sul neon) e quanto sono forti filo e ombra.
    veil: [f32; 3],
    outline: f32,
    shadow: f32,
}

impl Palette {
    const fn of(b: Base) -> Palette {
        let [r, g, bl] = b.veil;
        let surface = solid(b.surface);
        Palette {
            ground: solid(b.ground),
            ink: hex(b.ink),
            muted: hex(b.muted),
            accent_text: hex(b.accent_text),
            ink_f: solid(b.ink),
            muted_f: solid(b.muted),
            hair: solid(b.hair),
            tick: solid(b.tick),
            accent: solid(b.accent),
            plate: solid(b.plate),
            surface: [surface[0], surface[1], surface[2], 0.98],
            surface_solid: surface,
            outline: [r, g, bl, b.outline],
            shadow: [0.0, 0.0, 0.0, b.shadow],
            fill_soft: [r, g, bl, 0.05],
            fill_hover: [r, g, bl, 0.07],
            fill_strong: [r, g, bl, 0.12],
            knob: solid(b.knob),
            on_accent: solid(b.on_accent),
        }
    }
}

/// Nero: le tavole sul nero, come quadri in una galleria. Il tema di sempre.
const BLACK_THEME: Palette = Palette::of(Base {
    ground: 0x000000,
    ink: 0xEDE8DF,
    muted: 0x9D978B,
    accent: 0xC9553C,
    accent_text: 0xE06A50,
    hair: 0x3B3833,
    tick: 0x5F5A52,
    plate: 0x171614,
    surface: 0x141311,
    knob: 0xD6D0C5,
    on_accent: 0xEDE8DF,
    veil: [1.0, 1.0, 1.0],
    outline: 0.09,
    shadow: 0.55,
});

/// Grafite: un grigio caldo al posto del nero, meno contrasto per la sera.
const GRAPHITE: Palette = Palette::of(Base {
    ground: 0x1E1D1B,
    ink: 0xE6E1D8,
    muted: 0xA29C91,
    accent: 0xC9553C,
    accent_text: 0xE5735A,
    hair: 0x46423D,
    tick: 0x6B665E,
    plate: 0x2C2A27,
    surface: 0x2A2826,
    knob: 0xD2CCC1,
    on_accent: 0xE6E1D8,
    veil: [1.0, 1.0, 1.0],
    outline: 0.08,
    shadow: 0.45,
});

/// Carta: fondo avorio e inchiostro scuro, per il giorno. L'accento e' un
/// rosso piu' scuro, che sul chiaro si legge.
const PAPER: Palette = Palette::of(Base {
    ground: 0xF2EDE3,
    ink: 0x24211D,
    muted: 0x6E675C,
    accent: 0xB9472F,
    accent_text: 0xA8402A,
    hair: 0xD3CBBD,
    tick: 0xA9A091,
    plate: 0xE5DED1,
    surface: 0xFBF8F2,
    knob: 0x5C564D,
    on_accent: 0xFFFFFF,
    veil: [0.0, 0.0, 0.0],
    outline: 0.10,
    shadow: 0.16,
});

/// Neon: un nero bluastro, testi freddi, l'accento fucsia acceso; i fili e
/// le velature azzurrati, come una luce al neon.
const NEON: Palette = Palette::of(Base {
    ground: 0x08080F,
    ink: 0xE9EEFF,
    muted: 0x8A90B5,
    accent: 0xFF2E97,
    accent_text: 0xFF5AAE,
    hair: 0x2B2D48,
    tick: 0x4C5080,
    plate: 0x15152A,
    surface: 0x11111D,
    knob: 0xD8DCF5,
    on_accent: 0xFFFFFF,
    veil: [0.6, 0.7, 1.0],
    outline: 0.16,
    shadow: 0.6,
});

/// Seppia: la carta ingiallita, inchiostro bruno, l'accento terra di Siena.
const SEPIA: Palette = Palette::of(Base {
    ground: 0xE9DCC3,
    ink: 0x2E2418,
    muted: 0x66563F,
    accent: 0x9A4A1F,
    accent_text: 0x86391A,
    hair: 0xCDBD9F,
    tick: 0xA69576,
    plate: 0xDCCBAE,
    surface: 0xF3E9D6,
    knob: 0x5F513E,
    on_accent: 0xFFFFFF,
    veil: [0.0, 0.0, 0.0],
    outline: 0.10,
    shadow: 0.16,
});

/// Sakura: un rosa appena accennato, l'accento ciliegia.
const SAKURA: Palette = Palette::of(Base {
    ground: 0xF6E9EA,
    ink: 0x2F2226,
    muted: 0x6B575D,
    accent: 0xB83A62,
    accent_text: 0x9E3156,
    hair: 0xD1B7BD,
    tick: 0xB49AA1,
    plate: 0xEBD9DC,
    surface: 0xFCF4F5,
    knob: 0x5E4A50,
    on_accent: 0xFFFFFF,
    veil: [0.0, 0.0, 0.0],
    outline: 0.10,
    shadow: 0.14,
});

/// Notte: blu notte, testi freddi, l'accento azzurro.
const NIGHT: Palette = Palette::of(Base {
    ground: 0x0D1321,
    ink: 0xE4EAF5,
    muted: 0x8C99B3,
    accent: 0x4C7FE6,
    accent_text: 0x7FA6F5,
    hair: 0x26324A,
    tick: 0x44557A,
    plate: 0x172036,
    surface: 0x141C2E,
    knob: 0xD5DDEC,
    on_accent: 0xFFFFFF,
    veil: [0.8, 0.87, 1.0],
    outline: 0.10,
    shadow: 0.55,
});

/// Foresta: verde scuro di bosco, l'accento verde foglia.
const FOREST: Palette = Palette::of(Base {
    ground: 0x0E1612,
    ink: 0xE3EADF,
    muted: 0x8FA394,
    accent: 0x3E8E50,
    accent_text: 0x6CBF7E,
    hair: 0x26352B,
    tick: 0x46604E,
    plate: 0x17241C,
    surface: 0x142019,
    knob: 0xD4DED2,
    on_accent: 0xFFFFFF,
    veil: [0.85, 1.0, 0.88],
    outline: 0.09,
    shadow: 0.55,
});

/// Ambra: nero con i testi color ambra, come i vecchi terminali; l'accento
/// arancio bruciato.
const AMBER: Palette = Palette::of(Base {
    ground: 0x0B0905,
    ink: 0xFFC266,
    muted: 0xB8893F,
    accent: 0xC2410C,
    accent_text: 0xFF8C42,
    hair: 0x3A2C14,
    tick: 0x6B5124,
    plate: 0x1A140A,
    surface: 0x140F07,
    knob: 0xFFC266,
    on_accent: 0xFFE2B0,
    veil: [1.0, 0.8, 0.5],
    outline: 0.12,
    shadow: 0.6,
});

/// Segnale: nero, bianco e un giallo acceso come i cartelli, fili e
/// velature piu' marcati; per chi vede poco.
const SIGNAL: Palette = Palette::of(Base {
    ground: 0x000000,
    ink: 0xFFFFFF,
    muted: 0xC8C8C8,
    accent: 0xFFD60A,
    accent_text: 0xFFD60A,
    hair: 0x707070,
    tick: 0xA0A0A0,
    plate: 0x1A1A1A,
    surface: 0x0A0A0A,
    knob: 0xFFFFFF,
    on_accent: 0x000000,
    veil: [1.0, 1.0, 1.0],
    outline: 0.30,
    shadow: 0.6,
});

impl Palette {
    pub(crate) fn of_theme(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Black => &BLACK_THEME,
            Theme::Graphite => &GRAPHITE,
            Theme::Paper => &PAPER,
            Theme::Neon => &NEON,
            Theme::Sepia => &SEPIA,
            Theme::Sakura => &SAKURA,
            Theme::Night => &NIGHT,
            Theme::Forest => &FOREST,
            Theme::Amber => &AMBER,
            Theme::Signal => &SIGNAL,
        }
    }
}

thread_local! {
    /// Il tema dell'interfaccia: uno per filo, perche' l'interfaccia si
    /// disegna su un filo solo (e le prove, ognuna sul suo, non si pestano).
    static THEME: Cell<Theme> = const { Cell::new(Theme::Black) };
}

/// Cambia il tema dell'interfaccia (lo fa l'app, all'avvio e dalle
/// impostazioni).
pub fn set_theme(theme: Theme) {
    THEME.with(|t| t.set(theme));
}

/// Il tema di adesso.
pub fn theme() -> Theme {
    THEME.with(Cell::get)
}

/// I colori del tema di adesso.
pub(crate) fn pal() -> &'static Palette {
    Palette::of_theme(theme())
}

/// Il fondo del tema di adesso, per la scheda video (sRGB, senza alfa).
pub fn ground() -> [f32; 3] {
    let [r, g, b, _] = pal().ground;
    [r, g, b]
}

/// Il fondo della lettura che prende il colore delle pagine a schermo (sRGB,
/// senza alfa). Della loro tinta conta il colore, non quanto e' chiara: la
/// si porta alla luce piena (il canale piu' forte a 1), e sui temi scuri se
/// ne aggiunge un poco al fondo, sui chiari se ne toglie il complementare,
/// come una carta appena colorata. Quanto, dipende da quanto sono colorate
/// le pagine.
pub fn tinted_ground(tint: Option<Tint>) -> [f32; 3] {
    let g = ground();
    let Some(t) = tint else { return g };
    let peak = t.rgb.iter().copied().fold(0.0, f32::max);
    if peak <= 0.0 {
        return g;
    }
    let hue = t.rgb.map(|c| c / peak);
    let k = t.strength.clamp(0.0, 1.0);
    let light = g.iter().sum::<f32>() / 3.0 > 0.5;
    std::array::from_fn(|i| {
        let c = if light { g[i] - (1.0 - hue[i]) * 0.12 * k } else { g[i] + hue[i] * 0.16 * k };
        c.clamp(0.0, 1.0)
    })
}

/// Un colore come pixel 0x00RRGGBB (per il disegno dal processore).
pub fn pixel(rgb: [f32; 3]) -> u32 {
    let [r, g, b] = rgb.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u32);
    (r << 16) | (g << 8) | b
}

/// Il nero vero, che non cambia con il tema: per i contrasti sopra le pagine
/// (il bordo della lente), che sono quelle che sono.
pub(crate) const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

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
    let p = pal();
    l.rects.push(Rect::new(x, y + 8.0 * s, w, h, p.shadow).radius(r).blur(20.0 * s));
    l.rects.push(Rect::new(x, y, w, h, p.outline).radius(r));
    l.rects.push(Rect::new(x + s, y + s, w - 2.0 * s, h - 2.0 * s, p.surface).radius((r - s).max(0.0)));
}

/// Un tasto con la scritta (la Home, la libreria vuota), in punti:
/// larghezza, altezza, spazio fra due tasti.
pub(crate) const BUTTON: (f32, f32, f32) = (184.0, 46.0, 12.0);

/// Un tasto con la scritta in (`x`, `y`), largo `w` e alto `h` pixel: velato,
/// con il filo; sotto il mouse o scelto con le frecce (`on`), piu' chiaro.
/// Tutti uguali: il rosso lacca resta per cio' che e' scelto.
pub(crate) fn button(l: &mut Layer, m: &mut dyn Measure, label: &str, [x, y, w, h]: [f32; 4], on: bool, s: f32) {
    let p = pal();
    l.rects.push(Rect::new(x, y, w, h, if on { p.fill_strong } else { p.fill_soft }).radius(radius::MEDIUM * s));
    l.rects.push(Rect::new(x, y, w, h, p.hair).radius(radius::MEDIUM * s).stroke(s.round().max(1.0)));
    let color = if on { p.ink } else { fade(p.ink, 0.85) };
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

    /// Il contrasto fra due colori pieni, come lo misura il WCAG (da 1 a 21).
    fn contrast(a: [f32; 4], b: [f32; 4]) -> f32 {
        let lum = |c: [f32; 4]| {
            let ch = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * ch(c[0]) + 0.7152 * ch(c[1]) + 0.0722 * ch(c[2])
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn ogni_tema_si_legge() {
        for theme in Theme::ALL {
            let p = Palette::of_theme(theme);
            for (what, back) in [("fondo", p.ground), ("pannelli", p.surface_solid)] {
                // il testo almeno AAA, quello che accompagna e gli avvisi almeno AA
                assert!(contrast(p.ink_f, back) >= 7.0, "{theme:?}: testo sul {what}");
                assert!(contrast(p.muted_f, back) >= 4.5, "{theme:?}: testo tenue sul {what}");
                assert!(contrast(float(p.accent_text), back) >= 4.5, "{theme:?}: testo acceso sul {what}");
            }
            // l'accento e le tacche si vedono sul fondo; il segno sull'accento
            assert!(contrast(p.accent, p.ground) >= 3.0, "{theme:?}: accento");
            assert!(contrast(p.on_accent, p.accent) >= 3.0, "{theme:?}: sopra l'accento");
            assert!(contrast(p.knob, p.surface_solid) >= 3.0, "{theme:?}: la manopola");
        }
    }

    #[test]
    fn il_tema_si_cambia_su_questo_filo() {
        assert_eq!(theme(), Theme::Black, "di partenza il nero");
        set_theme(Theme::Paper);
        assert_eq!(pal(), &PAPER);
        assert_eq!(pixel(ground()), 0xF2EDE3);
        set_theme(Theme::Black);
        assert_eq!(pixel(ground()), 0);
    }

    #[test]
    fn il_fondo_si_tinge_appena() {
        let red = Tint { rgb: [0.8, 0.1, 0.1], strength: 1.0 };
        for theme in [Theme::Black, Theme::Paper, Theme::Night] {
            set_theme(theme);
            let g = ground();
            assert_eq!(tinted_ground(None), g, "{theme:?}: una pagina senza tinta, il fondo del tema");
            let tinted = tinted_ground(Some(red));
            let moved: Vec<f32> = (0..3).map(|i| tinted[i] - g[i]).collect();
            assert!(moved.iter().all(|d| d.abs() <= 0.16), "{theme:?}: appena: {moved:?}");
            assert!(moved.iter().any(|d| d.abs() >= 0.08), "{theme:?}: ma si vede: {moved:?}");
            assert!(moved[0] > moved[2], "{theme:?}: verso il rosso: {moved:?}");
            // conta il colore, non quanto e' chiaro: un rosso scuro tinge come uno acceso
            let dark_red = tinted_ground(Some(Tint { rgb: [0.4, 0.05, 0.05], ..red }));
            assert!((0..3).all(|i| (dark_red[i] - tinted[i]).abs() < 1e-5), "{theme:?}");
            let faint = tinted_ground(Some(Tint { strength: 0.25, ..red }));
            let far = |c: [f32; 3]| (0..3).map(|i| (c[i] - g[i]).abs()).sum::<f32>();
            assert!(far(faint) < far(tinted), "{theme:?}: poco colore, poca tinta");
        }
        set_theme(Theme::Black);
    }

    #[test]
    fn i_colori_dei_testi_e_dei_rettangoli_sono_gli_stessi() {
        for theme in Theme::ALL {
            let p = Palette::of_theme(theme);
            assert_eq!(p.ink_f, float(p.ink), "{theme:?}");
            assert_eq!(p.muted_f, float(p.muted), "{theme:?}");
        }
        // il Nero e' quello di sempre
        assert_eq!(BLACK_THEME.ink_f, solid(0xEDE8DF));
        assert_eq!(BLACK_THEME.ground, BLACK);
    }

    #[test]
    fn un_pannello_ha_ombra_filo_e_fondo() {
        let mut l = Layer::default();
        panel(&mut l, [10.0, 20.0, 200.0, 100.0], 12.0, 1.0);
        assert_eq!(l.rects.len(), 3);
        assert_eq!(l.rects[2].top, pal().surface, "il fondo sopra il filo");
    }
}
