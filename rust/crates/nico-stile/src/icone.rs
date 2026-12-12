//! Le icone: pochi tratti sottili, disegnati con i rettangoli dell'overlay
//! (linee, cornici, anelli), che si ingrandiscono con la scala senza
//! sgranarsi.

use fumetto_render::{Layer, Rect};

/// Le icone che si possono disegnare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Close,
    Open,
    /// Una casetta: la Home.
    Home,
    /// Una griglia: le miniature delle pagine.
    Grid,
    Prev,
    Next,
    Single,
    Double,
    Strip,
    LeftToRight,
    RightToLeft,
    Minus,
    Plus,
    Full,
    FullExit,
    Bookmark,
    /// Dei dorsi su una mensola: la libreria.
    Shelf,
    /// Un cartellino: i tag.
    Tag,
    /// Le cartelle una dentro l'altra: la vista per cartelle.
    Tree,
    /// Righe sempre piu' corte: l'ordine.
    Sort,
    /// Una punta in giu': il tasto apre un menu.
    Down,
    /// Un triangolo che punta avanti: parte.
    Play,
    /// Due aste: in pausa.
    Pause,
    /// Un altoparlante con le onde: il volume.
    Sound,
    /// L'altoparlante zittito.
    Mute,
    /// Una pellicola: i video.
    Film,
    /// Uno schermo con due righe di testo in basso: i sottotitoli.
    Subtitles,
    /// Il segno di spunta: la voce scelta in un menu.
    Check,
}

/// Un'icona di tratti sottili, centrata in (cx, cy), in un quadrato di 16
/// punti. I tratti sono spessi 1,5 punti, come le aste delle etichette.
pub fn draw_icon(l: &mut Layer, icon: Icon, cx: f32, cy: f32, s: f32, color: [f32; 4]) {
    let w = (1.5 * s).max(1.0);
    let mut line = |pts: &[(f32, f32)]| {
        for p in pts.windows(2) {
            l.rects.push(Rect::line(cx + p[0].0 * s, cy + p[0].1 * s, cx + p[1].0 * s, cy + p[1].1 * s, w, color));
        }
    };
    let mut boxes: Vec<(f32, f32, f32, f32)> = Vec::new();
    let mut ring: Option<(f32, f32, f32)> = None;
    match icon {
        Icon::Open => {
            boxes.push((-8.0, -4.0, 16.0, 11.0));
            line(&[(-7.5, -4.0), (-7.5, -7.0), (-2.5, -7.0), (-0.5, -4.0)]);
        }
        // un tetto e la casa sotto
        Icon::Home => {
            line(&[(-8.0, -0.5), (0.0, -8.0), (8.0, -0.5)]);
            boxes.push((-5.5, -2.5, 11.0, 9.5));
        }
        Icon::Grid => {
            boxes.extend([(-7.0, -7.0, 6.0, 6.0), (1.0, -7.0, 6.0, 6.0), (-7.0, 1.0, 6.0, 6.0), (1.0, 1.0, 6.0, 6.0)])
        }
        Icon::Prev => line(&[(3.0, -6.0), (-3.0, 0.0), (3.0, 6.0)]),
        Icon::Next => line(&[(-3.0, -6.0), (3.0, 0.0), (-3.0, 6.0)]),
        Icon::Single => boxes.push((-5.0, -7.5, 10.0, 15.0)),
        Icon::Double => boxes.extend([(-8.5, -6.5, 8.0, 13.0), (0.5, -6.5, 8.0, 13.0)]),
        Icon::Strip => boxes.extend([(-5.0, -8.5, 10.0, 7.5), (-5.0, 1.0, 10.0, 7.5)]),
        Icon::LeftToRight => {
            line(&[(-7.0, 0.0), (7.0, 0.0)]);
            line(&[(3.0, -4.0), (7.0, 0.0), (3.0, 4.0)]);
        }
        Icon::RightToLeft => {
            line(&[(7.0, 0.0), (-7.0, 0.0)]);
            line(&[(-3.0, -4.0), (-7.0, 0.0), (-3.0, 4.0)]);
        }
        Icon::Minus => line(&[(-6.0, 0.0), (6.0, 0.0)]),
        Icon::Plus => {
            line(&[(-6.0, 0.0), (6.0, 0.0)]);
            line(&[(0.0, -6.0), (0.0, 6.0)]);
        }
        Icon::Full => {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(&[(7.0 * sx, 3.0 * sy), (7.0 * sx, 7.0 * sy), (3.0 * sx, 7.0 * sy)]);
            }
        }
        Icon::FullExit => {
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(&[(7.0 * sx, 3.0 * sy), (3.0 * sx, 3.0 * sy), (3.0 * sx, 7.0 * sy)]);
            }
        }
        Icon::Down => line(&[(-3.5, -1.75), (0.0, 1.75), (3.5, -1.75)]),
        // un nastrino con la coda a V
        Icon::Bookmark => line(&[(-4.5, -7.5), (4.5, -7.5), (4.5, 7.5), (0.0, 3.5), (-4.5, 7.5), (-4.5, -7.5)]),
        // due dorsi dritti e uno appoggiato, su una mensola
        Icon::Shelf => {
            boxes.extend([(-8.0, -5.0, 4.0, 11.0), (-3.0, -7.5, 4.0, 13.5)]);
            line(&[(2.0, 6.0), (5.5, -6.0), (8.8, -5.0), (5.6, 6.0)]);
            line(&[(-9.5, 7.75), (9.5, 7.75)]);
        }
        // la punta a sinistra, con il buco per il filo
        Icon::Tag => {
            line(&[(-8.5, 0.0), (-3.5, -6.0), (8.0, -6.0), (8.0, 6.0), (-3.5, 6.0), (-8.5, 0.0)]);
            ring = Some((-4.75, -1.25, 2.5));
        }
        Icon::Sort => {
            line(&[(-8.0, -5.5), (8.0, -5.5)]);
            line(&[(-8.0, 0.0), (3.0, 0.0)]);
            line(&[(-8.0, 5.5), (-2.0, 5.5)]);
        }
        Icon::Tree => {
            boxes.extend([(-8.0, -8.5, 7.0, 5.0), (0.0, -2.5, 8.0, 5.0), (0.0, 4.0, 8.0, 5.0)]);
            line(&[(-4.5, -3.5), (-4.5, 6.5), (0.0, 6.5)]);
            line(&[(-4.5, 0.0), (0.0, 0.0)]);
        }
        Icon::Close => {
            line(&[(-5.5, -5.5), (5.5, 5.5)]);
            line(&[(5.5, -5.5), (-5.5, 5.5)]);
        }
        Icon::Search => {
            ring = Some((-7.0, -7.0, 11.0));
            line(&[(2.5, 2.5), (7.0, 7.0)]);
        }
        // il triangolo un po' piu' a destra: a occhio sta al centro
        Icon::Play => line(&[(-4.0, -7.0), (6.5, 0.0), (-4.0, 7.0), (-4.0, -7.0)]),
        Icon::Pause => {
            line(&[(-3.5, -6.5), (-3.5, 6.5)]);
            line(&[(3.5, -6.5), (3.5, 6.5)]);
        }
        Icon::Sound | Icon::Mute => {
            line(&[(-8.0, -2.5), (-5.0, -2.5), (-0.5, -6.5), (-0.5, 6.5), (-5.0, 2.5), (-8.0, 2.5), (-8.0, -2.5)]);
            if icon == Icon::Sound {
                line(&[(2.5, -2.5), (3.75, 0.0), (2.5, 2.5)]);
                line(&[(5.0, -5.5), (7.5, 0.0), (5.0, 5.5)]);
            } else {
                line(&[(2.5, -3.0), (8.0, 3.0)]);
                line(&[(8.0, -3.0), (2.5, 3.0)]);
            }
        }
        // la pellicola: il fotogramma e i fori ai lati
        Icon::Film => {
            boxes.push((-8.0, -7.0, 16.0, 14.0));
            line(&[(-4.5, -7.0), (-4.5, 7.0)]);
            line(&[(4.5, -7.0), (4.5, 7.0)]);
            for y in [-3.5, 0.0, 3.5] {
                line(&[(-8.0, y), (-4.5, y)]);
                line(&[(4.5, y), (8.0, y)]);
            }
        }
        // lo schermo, e le righe di testo in basso
        Icon::Subtitles => {
            boxes.push((-8.0, -6.5, 16.0, 13.0));
            line(&[(-4.5, 0.5), (0.5, 0.5)]);
            line(&[(2.5, 0.5), (4.5, 0.5)]);
            line(&[(-4.5, 3.5), (4.5, 3.5)]);
        }
        Icon::Check => line(&[(-6.0, 0.0), (-2.0, 4.0), (6.0, -4.0)]),
    }
    if let Some((x, y, d)) = ring {
        l.rects.push(Rect::new(cx + x * s, cy + y * s, d * s, d * s, color).radius(d * s / 2.0).stroke(w));
    }
    for (x, y, bw, bh) in boxes {
        l.rects.push(Rect::new(cx + x * s, cy + y * s, bw * s, bh * s, color).radius(1.5 * s).stroke(w));
    }
}
