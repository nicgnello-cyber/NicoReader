//! La Home: la pagina da cui si parte, sempre la stessa, quando non si
//! legge e la libreria non e' aperta (all'avvio, chiuso un volume, dal tasto
//! della casa). Il nome; i tasti per fare le cose, sempre nello stesso posto:
//! tre grandi (la libreria, i tag, aprire un volume) e sotto, piu' leggere,
//! le altre (aprire una cartella, aggiungere alla libreria, le impostazioni);
//! sotto ancora "Continua a leggere" con gli ultimi letti e la loro
//! copertina. E dove stanno, per i clic.

use super::*;
use crate::shelf::CoverSlot;

/// Quanti dei tasti sono grandi (i primi); gli altri sono voci leggere.
const MAIN: usize = 3;
/// Una voce leggera, in punti: larghezza e altezza.
const LINK: (f32, f32) = (184.0, 34.0);
/// Dalla cima della pagina alla cima dei tasti, dai tasti grandi alle voci
/// leggere, e da queste agli ultimi letti.
const TO_BUTTONS: f32 = 128.0;
const TO_LINKS: f32 = 16.0;
const TO_RECENT: f32 = 92.0;
/// Il fondo, con i tasti da sapere.
const FOOT: f32 = 64.0;

/// I tasti della Home: cosa dicono e cosa fanno. I primi [`MAIN`] sono grandi.
fn buttons() -> [(&'static str, Command); 7] {
    [
        (t("Libreria", "Library"), Command::Act(Action::ToggleLibrary)),
        (t("Tag", "Tags"), Command::OpenTags),
        (t("Apri un volume\u{2026}", "Open a volume\u{2026}"), Command::Act(Action::Open)),
        (t("Apri una cartella\u{2026}", "Open a folder\u{2026}"), Command::Act(Action::OpenFolder)),
        (t("Aggiungi una cartella\u{2026}", "Add a folder\u{2026}"), Command::Act(Action::AddLibraryFolder)),
        (t("Aggiungi un server\u{2026}", "Add a server\u{2026}"), Command::AskServer),
        (t("Impostazioni\u{2026}", "Settings\u{2026}"), Command::Act(Action::ToggleSettings)),
    ]
}

/// Dove stanno le cose della Home, in pixel.
struct Layout {
    /// La cima della pagina.
    top: f32,
    /// Il riquadro di ogni tasto, grande o leggero: x, y, larghezza, altezza.
    buttons: Vec<[f32; 4]>,
    /// La cima della prima riga degli ultimi letti, e quanti se ne mostrano.
    rows_top: f32,
    shown: usize,
}

/// `n` riquadri larghi `w` e alti `h`, `per_row` per riga, centrati in una
/// finestra larga `vw`, a partire da `top`; fra uno e l'altro `gap`.
fn grid(n: usize, per_row: usize, (w, h, gap): (f32, f32, f32), vw: f32, top: f32) -> Vec<[f32; 4]> {
    (0..n)
        .map(|i| {
            let (row, col) = (i / per_row, i % per_row);
            let in_row = (n - row * per_row).min(per_row);
            let row_w = in_row as f32 * w + (in_row - 1) as f32 * gap;
            let x = (vw - row_w) / 2.0 + col as f32 * (w + gap);
            [x.round(), (top + row as f32 * (h + gap)).round(), w.round(), h.round()]
        })
        .collect()
}

/// Quanti per riga e quanto larghi: `n` riquadri in un blocco largo `wide`,
/// con `gap` fra uno e l'altro, tutti in una riga se ognuno resta largo
/// almeno `least`; se no a due a due, o uno per riga.
fn columns(n: usize, wide: f32, gap: f32, least: f32) -> (usize, f32) {
    [n, 2, 1]
        .into_iter()
        .map(|k| (k, (wide - (k - 1) as f32 * gap) / k as f32))
        .find(|&(k, w)| w >= least || k == 1)
        .unwrap_or((1, wide))
}

impl Layout {
    fn of(ctx: &Context) -> Layout {
        let s = ctx.scale;
        let (vw, vh) = ctx.view;
        let n = buttons().len();
        // i tasti grandi e le voci leggere stanno in un blocco solo: le due
        // righe cominciano e finiscono insieme
        let wide = (4.0 * LINK.0 * s).min(vw - 32.0 * s);
        let gap = BUTTON.2 * s;
        let (main_row, main_w) = columns(MAIN, wide, gap, 150.0 * s);
        let (link_row, link_w) = columns(n - MAIN, wide, 0.0, 140.0 * s);
        let (bh, lh) = (BUTTON.1 * s, LINK.1 * s);
        let main_rows = MAIN.div_ceil(main_row);
        let link_rows = (n - MAIN).div_ceil(link_row);
        let main_h = main_rows as f32 * bh + (main_rows - 1) as f32 * gap;
        let grid_h = main_h + TO_LINKS * s + link_rows as f32 * lh;
        let shown = recent_count(ctx, grid_h);
        let recent_h = if shown > 0 { TO_RECENT * s + shown as f32 * WELCOME_ROW * s } else { 0.0 };
        let height = TO_BUTTONS * s + grid_h + recent_h;
        let top = ((vh - FOOT * s - height) / 2.0).max(24.0 * s).round();
        let grid_top = top + TO_BUTTONS * s;
        let mut placed = grid(MAIN, main_row, (main_w, bh, gap), vw, grid_top);
        placed.extend(grid(n - MAIN, link_row, (link_w, lh, 0.0), vw, grid_top + main_h + TO_LINKS * s));
        Layout { top, buttons: placed, rows_top: grid_top + grid_h + TO_RECENT * s, shown }
    }
}

/// Quanti ultimi letti stanno sotto i tasti (alti `grid_h`), fino a sei.
fn recent_count(ctx: &Context, grid_h: f32) -> usize {
    let s = ctx.scale;
    let room = ctx.view.1 - 24.0 * s - FOOT * s - TO_BUTTONS * s - grid_h - TO_RECENT * s;
    let fit = (room / (WELCOME_ROW * s)).floor().max(0.0) as usize;
    ctx.recent.len().min(6).min(fit)
}

/// La Home: il nome, i tasti, gli ultimi letti. `hover`: il tasto sotto il
/// mouse; `selected`: l'ultimo letto scelto con le frecce.
pub(super) fn welcome(ctx: &Context, selected: Option<usize>, hover: Option<usize>, m: &mut dyn Measure) -> Layer {
    let s = ctx.scale;
    let (vw, vh) = ctx.view;
    let cx = vw / 2.0;
    let lay = Layout::of(ctx);
    let wide = 900.0 * s;
    let centered = |text: Text, base: f32| text.boxed(wide, Align::Center).on_baseline(cx - wide / 2.0, base);
    let mut l = Layer::default();
    l.texts.push(centered(Text::new("NicoReader", Face::Serif, size::HERO * s, pal().ink), lay.top + 64.0 * s));
    let drop = t("Trascina qui un volume per aprirlo", "Drop a volume here to open it");
    l.texts.push(centered(caps(drop, size::LABEL * s, pal().muted), lay.top + 100.0 * s));
    for (i, ((label, _), frame)) in buttons().into_iter().zip(lay.buttons.iter().copied()).enumerate() {
        if i < MAIN {
            button(&mut l, m, label, frame, hover == Some(i), s);
        } else {
            link(&mut l, m, label, frame, hover == Some(i), s);
        }
    }
    // fra due voci leggere sulla stessa riga, un punto
    for pair in lay.buttons[MAIN..].windows(2) {
        let ([x0, y0, w0, h0], [x1, y1, ..]) = (pair[0], pair[1]);
        if y0 == y1 {
            let d = (3.0 * s).round();
            let cx = ((x0 + w0 + x1) / 2.0 - d / 2.0).round();
            l.rects.push(Rect::new(cx, (y0 + h0 / 2.0 - d / 2.0).round(), d, d, pal().tick).radius(d / 2.0));
        }
    }
    let recent = &ctx.recent[..recent_shown(ctx)];
    if !recent.is_empty() {
        let line_y = lay.rows_top - TO_RECENT * s + 34.0 * s;
        l.rects.push(Rect::new((cx - 20.0 * s).round(), line_y.round(), (40.0 * s).round(), s.round(), pal().tick));
        l.texts.push(centered(
            caps(t("Continua a leggere", "Continue reading"), size::LABEL * s, pal().muted),
            line_y + 34.0 * s,
        ));
        draw_recent(&mut l, ctx, recent, selected, m);
    }
    l.texts
        .push(centered(Text::new(keys_hint(ctx), Face::Sans, size::SMALL * s, fade(pal().muted, 0.75)), vh - 36.0 * s));
    l
}

/// Una voce leggera della Home: la scritta, e sotto il mouse (o scelta con
/// le frecce) piu' chiara, su un fondo velato.
fn link(l: &mut Layer, m: &mut dyn Measure, label: &str, [x, y, w, h]: [f32; 4], on: bool, s: f32) {
    if on {
        l.rects.push(Rect::new(x, y, w, h, pal().fill_hover).radius(radius::SMALL * s));
    }
    let text = Text::new(label, Face::Sans, size::BODY * s, if on { pal().ink } else { pal().muted }).weight(450);
    l.texts.push(fit(m, text, w - 16.0 * s).boxed(w, Align::Center).on_baseline(x, y + h / 2.0 + 4.5 * s));
}

/// Quanti tasti ha la Home, e il comando del tasto `i` (per la tastiera).
pub(super) fn home_buttons() -> usize {
    buttons().len()
}

pub(super) fn home_command(i: usize) -> Option<Command> {
    buttons().into_iter().nth(i).map(|(_, cmd)| cmd)
}

/// Il tasto della Home in (`x`, `y`), con il suo comando.
pub(super) fn home_button_at(ctx: &Context, x: f32, y: f32) -> Option<(usize, Command)> {
    let lay = Layout::of(ctx);
    let i = lay.buttons.iter().position(|&[bx, by, w, h]| x >= bx && x < bx + w && y >= by && y < by + h)?;
    buttons().into_iter().nth(i).map(|(_, cmd)| (i, cmd))
}

/// Gli ultimi letti, uno per riga: la copertina (la disegna la scheda video,
/// qui c'e' il suo filo di luce), il titolo e dove si e' arrivati; quello
/// scelto con le frecce, illuminato.
fn draw_recent(l: &mut Layer, ctx: &Context, recent: &[Recent], selected: Option<usize>, m: &mut dyn Measure) {
    let s = ctx.scale;
    let w = WELCOME_W * s;
    let x0 = ctx.view.0 / 2.0 - w / 2.0;
    let rows_top = welcome_rows_top(ctx);
    let text_x = x0 + (COVER_W + 18.0) * s;
    for (i, r) in recent.iter().enumerate() {
        let y = rows_top + i as f32 * WELCOME_ROW * s;
        if selected == Some(i) {
            l.rects.push(
                Rect::new(x0 - 12.0 * s, y + 3.0 * s, w + 24.0 * s, (WELCOME_ROW - 6.0) * s, pal().fill_hover)
                    .radius(radius::MEDIUM * s),
            );
        }
        if i > 0 {
            l.rects.push(Rect::new(text_x, y.round(), x0 + w - text_x, s.round(), alpha(pal().hair, 0.7)));
        }
        let c = cover_slot(ctx, i, r);
        l.rects.push(Rect::new(c.x, c.y, c.w, c.h, pal().outline).radius(c.radius).stroke(s.round().max(1.0)));
        let base = y + (WELCOME_ROW / 2.0 + 7.0) * s;
        let title = Text::new(r.title.as_str(), Face::Serif, size::TITLE * s, pal().ink);
        l.texts.push(fit(m, title, x0 + w - text_x - 120.0 * s).on_baseline(text_x, base));
        l.texts.push(
            Text::new(r.place.as_str(), Face::Sans, size::SMALL * s, pal().muted)
                .tabular()
                .boxed(110.0 * s, Align::Right)
                .on_baseline(x0 + w - 110.0 * s, base - s),
        );
    }
}

/// La copertina di un ultimo letto, a sinistra della sua riga.
fn cover_slot(ctx: &Context, i: usize, r: &Recent) -> CoverSlot {
    let s = ctx.scale;
    let (w, h) = ((COVER_W * s).round(), (COVER_W * 1.5 * s).round());
    let y = welcome_rows_top(ctx) + i as f32 * WELCOME_ROW * s;
    CoverSlot {
        path: r.path.clone(),
        x: ((ctx.view.0 - WELCOME_W * s) / 2.0).round(),
        y: (y + (WELCOME_ROW * s - h) / 2.0).round(),
        w,
        h,
        radius: (2.0 * s).round(),
        on_screen: true,
    }
}

/// Dove disegnare le copertine degli ultimi letti, quando si vede la Home.
pub fn welcome_covers(ctx: &Context) -> Vec<CoverSlot> {
    if ctx.book.is_some() || ctx.shelf.is_some() || ctx.thumbs.is_some() {
        return Vec::new();
    }
    ctx.recent.iter().take(recent_shown(ctx)).enumerate().map(|(i, r)| cover_slot(ctx, i, r)).collect()
}

/// La larghezza delle copertine degli ultimi letti, in punti.
const COVER_W: f32 = 32.0;

/// Quanti ultimi letti si mostrano: fino a sei, quanti ne stanno fra i tasti
/// e i tasti da sapere, in fondo.
pub(super) fn recent_shown(ctx: &Context) -> usize {
    Layout::of(ctx).shown
}

/// In fondo, i tasti da sapere: come si sceglie con la tastiera (i tasti a
/// schermo li dicono gia' da se'), come si esce, il menu.
fn keys_hint(ctx: &Context) -> String {
    let quit = ctx.keys.label(Bind::Quit);
    let dot = "   \u{00b7}   ";
    if italian() {
        format!(
            "\u{2190} \u{2192} \u{2191} \u{2193} per scegliere{dot}Invio per aprire{dot}{quit} per uscire{dot}tasto destro per il menu"
        )
    } else {
        format!(
            "\u{2190} \u{2192} \u{2191} \u{2193} to choose{dot}Enter to open{dot}{quit} to quit{dot}right click for the menu"
        )
    }
}

/// La cima della prima riga degli ultimi letti.
pub(super) fn welcome_rows_top(ctx: &Context) -> f32 {
    Layout::of(ctx).rows_top
}

/// Quale degli ultimi letti e' in (`x`, `y`).
pub(super) fn welcome_hit(ctx: &Context, x: f32, y: f32) -> Option<usize> {
    let s = ctx.scale;
    let x0 = (ctx.view.0 - WELCOME_W * s) / 2.0;
    let top = welcome_rows_top(ctx);
    if x < x0 || x > x0 + WELCOME_W * s || y < top {
        return None;
    }
    let i = ((y - top) / (WELCOME_ROW * s)) as usize;
    (i < recent_shown(ctx)).then_some(i)
}
