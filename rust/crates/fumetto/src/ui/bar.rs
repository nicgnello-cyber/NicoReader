//! La barra in alto: i tasti, le loro icone (tratti disegnati qui, alla
//! scala dello schermo) e i suggerimenti.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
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
}

/// Cosa mostra un tasto della barra, e quindi quale tasto e'.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Look {
    Icon(Icon),
    /// La pagina: "11–12 / 82".
    Folio(String),
    /// Lo zoom: "72%".
    Zoom(String),
}

/// Un tasto della barra: dove sta, cosa mostra, cosa fa.
pub(super) struct Button {
    pub(super) face: Look,
    pub(super) x: f32,
    pub(super) w: f32,
    pub(super) cmd: Option<Command>,
    on: bool,
    tip: String,
}

impl Button {
    /// Chi e': l'icona, o quale scritta (per ricordare quale ha il mouse sopra).
    pub(super) fn id(&self) -> Hover {
        match &self.face {
            Look::Icon(i) => Hover::Icon(*i),
            Look::Folio(_) => Hover::Folio,
            Look::Zoom(_) => Hover::Zoom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hover {
    Icon(Icon),
    Folio,
    Zoom,
}

fn tip(what: &str, key: &str) -> String {
    format!("{what}   \u{00b7}   {key}")
}

/// I tasti della barra, da sinistra a destra.
pub(super) fn hud_buttons(ctx: &Context, b: &BookInfo) -> Vec<Button> {
    let fit = Squeeze::for_width(ctx.view.0 / ctx.scale);
    let (right, right_start) = right_buttons(ctx, b, fit);
    let mut v = left_buttons(ctx);
    v.extend(center_buttons(ctx, b, right_start));
    v.extend(right);
    v
}

/// Quali gruppi di tasti stanno nella barra. In una finestra stretta se ne
/// va prima lo zoom, poi i modi di lettura: restano i loro tasti sulla
/// tastiera e le voci nei menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Squeeze {
    pub(super) zoom: bool,
    pub(super) modes: bool,
}

/// Larghezze in punti: i tasti a sinistra, i gruppi del centro e di destra,
/// lo spazio fra i gruppi.
const LEFT_W: f32 = 10.0 + 3.0 * BTN + 2.0 * 2.0;
const FOLIO_W: f32 = 150.0;
const CENTER_W: f32 = 2.0 * BTN + FOLIO_W;
const GROUP_GAP: f32 = 17.0;
const ZOOM_W: f32 = 78.0;
/// Bordo, schermo intero, il segno.
const RIGHT_BASE_W: f32 = 10.0 + BTN + (BTN + 2.0);
const ZOOM_GROUP_W: f32 = GROUP_GAP + ZOOM_W;
const MODES_GROUP_W: f32 = GROUP_GAP + 4.0 * BTN + 6.0;

impl Squeeze {
    const ALL: [Squeeze; 3] = [
        Squeeze { zoom: true, modes: true },
        Squeeze { zoom: false, modes: true },
        Squeeze { zoom: false, modes: false },
    ];

    /// Il primo passo con cui tutto sta in `width` punti.
    pub(super) fn for_width(width: f32) -> Squeeze {
        let last = Squeeze::ALL[Squeeze::ALL.len() - 1];
        Squeeze::ALL.into_iter().find(|q| q.width() <= width).unwrap_or(last)
    }

    /// Quanto serve, in punti, con un po' d'aria fra sinistra, centro e destra.
    fn width(self) -> f32 {
        let right =
            RIGHT_BASE_W + if self.zoom { ZOOM_GROUP_W } else { 0.0 } + if self.modes { MODES_GROUP_W } else { 0.0 };
        LEFT_W + 24.0 + CENTER_W + 24.0 + right
    }
}

fn act(a: Action) -> Option<Command> {
    Some(Command::Act(a))
}

impl Button {
    fn new(face: Look, x: f32, w: f32, cmd: Option<Command>, on: bool, tip: String) -> Button {
        Button { face, x: x.round(), w: w.round(), cmd, on, tip }
    }

    fn icon(icon: Icon, x: f32, w: f32, cmd: Option<Command>, on: bool, tip: String) -> Button {
        Button::new(Look::Icon(icon), x, w, cmd, on, tip)
    }
}

/// A sinistra: la Home, la libreria, le miniature.
fn left_buttons(ctx: &Context) -> Vec<Button> {
    let s = ctx.scale;
    let btn = BTN * s;
    [
        (Icon::Home, Action::Home, "Home".to_owned()),
        (Icon::Shelf, Action::ToggleLibrary, tip(t("Libreria", "Library"), &ctx.keys.label(Bind::Library))),
        (Icon::Grid, Action::ToggleThumbs, tip(t("Miniature", "Thumbnails"), &ctx.keys.label(Bind::Thumbs))),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (icon, action, tip))| {
        let x = 10.0 * s + i as f32 * (btn + 2.0 * s);
        Button::icon(icon, x, btn, act(action), false, tip)
    })
    .collect()
}

/// Al centro: la pagina e come muoversi (nei manga al contrario: avanti e'
/// a sinistra). Si scosta a sinistra se a destra non c'e' posto, ma non
/// sopra i tasti di sinistra.
fn center_buttons(ctx: &Context, b: &BookInfo, right_start: f32) -> [Button; 3] {
    let s = ctx.scale;
    let k = |b: Bind| ctx.keys.label(b);
    // in pixel interi: i tasti, arrotondati uno per uno, restano accostati
    let (btn, folio_w) = ((BTN * s).round(), (FOLIO_W * s).round());
    let center_w = 2.0 * btn + folio_w;
    let x0 = ((ctx.view.0 - center_w) / 2.0).min(right_start - 24.0 * s - center_w).max((LEFT_W + 24.0) * s).round();
    let (back, forth, back_key, forth_key) = if b.manga {
        (Action::Next, Action::Prev, k(Bind::Right), k(Bind::Left))
    } else {
        (Action::Prev, Action::Next, k(Bind::Left), k(Bind::Right))
    };
    let folio = Look::Folio(format!("{}  /  {}", b.folio, b.pages));
    let go = tip(t("Vai a pagina", "Go to page"), &k(Bind::GoTo));
    [
        Button::icon(Icon::Prev, x0, btn, act(back), false, tip(t("Indietro", "Back"), &back_key)),
        Button::new(folio, x0 + btn, folio_w, act(Action::AskPage), false, go),
        Button::icon(Icon::Next, x0 + btn + folio_w, btn, act(forth), false, tip(t("Avanti", "Forward"), &forth_key)),
    ]
}

/// A destra, dal bordo verso il centro: lo schermo intero e il segno; lo
/// zoom; i modi e il verso (zoom e modi solo se c'e' posto). I tasti (da
/// sinistra), e dove comincia il gruppo.
fn right_buttons(ctx: &Context, b: &BookInfo, fit: Squeeze) -> (Vec<Button>, f32) {
    let s = ctx.scale;
    let btn = BTN * s;
    let mut r = ctx.view.0 - 10.0 * s;
    let mut left_of = |w: f32| {
        r -= w;
        r
    };
    let full = left_of(btn);
    let mark = left_of(btn + 2.0 * s);
    let zoom = fit.zoom.then(|| {
        left_of(GROUP_GAP * s); // fra i gruppi, un po' d'aria
        left_of(ZOOM_W * s)
    });
    let modes = fit.modes.then(|| {
        left_of(GROUP_GAP * s);
        let dir = left_of(btn);
        let strip = left_of(btn + 6.0 * s);
        let double = left_of(btn);
        [left_of(btn), double, strip, dir]
    });
    let start = modes.map(|m| m[0]).or(zoom).unwrap_or(mark);

    let mut v = Vec::new();
    if let Some(at) = modes {
        v.extend(mode_buttons(ctx, b, at));
    }
    if let Some(at) = zoom {
        v.push(zoom_button(ctx, b, at));
    }
    let k = |b: Bind| ctx.keys.label(b);
    let bookmark =
        if b.bookmarked { t("Pagina segnata", "Bookmarked") } else { t("Segna la pagina", "Bookmark the page") };
    v.push(Button::icon(
        Icon::Bookmark,
        mark,
        btn,
        act(Action::ToggleBookmark),
        b.bookmarked,
        tip(bookmark, &k(Bind::Bookmark)),
    ));
    let (full_icon, full_tip) = if ctx.fullscreen {
        (Icon::FullExit, t("Esci dallo schermo intero", "Exit full screen"))
    } else {
        (Icon::Full, t("Schermo intero", "Full screen"))
    };
    v.push(Button::icon(
        full_icon,
        full,
        btn,
        act(Action::ToggleFullscreen),
        false,
        tip(full_tip, &k(Bind::Fullscreen)),
    ));
    (v, start)
}

/// Pagina singola, doppia, nastro, e il verso di lettura.
fn mode_buttons(ctx: &Context, b: &BookInfo, [single, double, strip, dir]: [f32; 4]) -> [Button; 4] {
    let btn = BTN * ctx.scale;
    let k = |b: Bind| ctx.keys.label(b);
    // la pagina singola si raggiunge lasciando il modo in cui si e'; gia' li', torna alla pagina intera
    let single_cmd = if b.double {
        Action::ToggleDouble
    } else if b.strip {
        Action::ToggleStrip
    } else {
        Action::ZoomTo(Zoom::Page)
    };
    let single_key = k(if b.double { Bind::Double } else { Bind::Strip });
    let (dir_icon, dir_tip) = if b.manga {
        (Icon::RightToLeft, t("Da destra a sinistra", "Right to left"))
    } else {
        (Icon::LeftToRight, t("Da sinistra a destra", "Left to right"))
    };
    [
        Button::icon(
            Icon::Single,
            single,
            btn,
            act(single_cmd),
            !b.double && !b.strip,
            tip(t("Pagina singola", "Single page"), &single_key),
        ),
        Button::icon(
            Icon::Double,
            double,
            btn,
            act(Action::ToggleDouble),
            b.double,
            tip(t("Doppia pagina", "Two pages"), &k(Bind::Double)),
        ),
        Button::icon(
            Icon::Strip,
            strip,
            btn,
            act(Action::ToggleStrip),
            b.strip,
            tip(t("Nastro", "Strip"), &k(Bind::Strip)),
        ),
        Button::icon(dir_icon, dir, btn, act(Action::ToggleManga), b.manga, tip(dir_tip, &k(Bind::Manga))),
    ]
}

/// La percentuale, che apre il menu dello zoom (i livelli, ingrandire e
/// ridurre). Dove lo zoom non si regola (la doppia pagina) dice "adatta",
/// spento, al suo posto: gli altri tasti non si spostano.
fn zoom_button(ctx: &Context, b: &BookInfo, x: f32) -> Button {
    let w = ZOOM_W * ctx.scale;
    let Some(percent) = b.zoom else {
        return Button::new(Look::Zoom(t("adatta", "fit").to_owned()), x, w, None, false, String::new());
    };
    let k = |b: Bind| ctx.keys.label(b);
    let keys = [Bind::ZoomIn, Bind::ZoomOut, Bind::ZoomPage, Bind::ZoomWidth, Bind::ZoomActual].map(k).join(" ");
    let cmd = act(Action::ZoomTo(Zoom::Page));
    Button::new(Look::Zoom(format!("{percent}%")), x, w, cmd, false, tip(t("Zoom", "Zoom"), &keys))
}

/// Il tasto della barra sotto il punto (x, y), se c'e'.
pub(super) fn hud_hit(ctx: &Context, x: f32, y: f32) -> Option<Button> {
    let b = ctx.book.as_ref().filter(|_| ctx.bar())?;
    let h = hud_height(ctx.scale);
    if y < 0.0 || y >= h {
        return None;
    }
    hud_buttons(ctx, b).into_iter().find(|btn| x >= btn.x && x < btn.x + btn.w)
}

/// Il fondo di una barra in alto (del lettore, della libreria, delle
/// miniature): nero come la galleria, un filo la separa da cio' che sta sotto.
pub(crate) fn bar_layer(vw: f32, h: f32, s: f32) -> Layer {
    let mut l = Layer::default();
    l.rects.push(Rect::new(0.0, 0.0, vw, h, pal().ground));
    l.rects.push(Rect::new(0.0, h - s.round(), vw, s.round(), alpha(pal().hair, 0.8)));
    l
}

/// Un tasto della barra, alto `bh` da `by`: sotto il mouse (`hover`) con la
/// velatura, la voce scelta con il punto rosso sotto.
fn draw_button(l: &mut Layer, btn: &Button, hover: bool, (by, bh): (f32, f32), s: f32) {
    let enabled = btn.cmd.is_some();
    let hovered = hover && enabled;
    if hovered {
        l.rects.push(Rect::new(btn.x, by, btn.w, bh, pal().fill_hover).radius(radius::MEDIUM * s));
    }
    let color = button_color(btn, hovered);
    let (cx, cy) = (btn.x + btn.w / 2.0, by + bh / 2.0);
    match &btn.face {
        Look::Icon(icon) => draw_icon(l, *icon, cx.round(), cy.round(), s, color),
        Look::Folio(label) => l.texts.push(
            Text::new(label.as_str(), Face::Serif, size::CARD * s, pal().ink)
                .boxed(btn.w, Align::Center)
                .on_baseline(btn.x, cy + 6.5 * s),
        ),
        Look::Zoom(label) => {
            // acceso, con la punta in giu' del menu che apre
            let arrow = if enabled { 14.0 * s } else { 0.0 };
            l.texts.push(
                Text::new(label.as_str(), Face::Sans, size::SMALL * s, to_u8(color))
                    .weight(500)
                    .tabular()
                    .boxed(btn.w - arrow, Align::Center)
                    .on_baseline(btn.x + arrow / 4.0, cy + 4.5 * s),
            );
            if enabled {
                draw_icon(l, Icon::Down, (btn.x + btn.w - arrow).round(), cy.round(), s, color);
            }
        }
    }
    if btn.on {
        let d = 4.0 * s;
        l.rects.push(Rect::new(cx - d / 2.0, by + bh - 1.0 * s, d, d, pal().accent).radius(d));
    }
}

/// Il colore di un tasto: spento tenue (lo zoom "adatta" meno: e'
/// un'informazione, non un tasto spento), acceso o sotto il mouse pieno.
fn button_color(btn: &Button, hovered: bool) -> [f32; 4] {
    match (btn.cmd.is_some(), &btn.face) {
        (false, Look::Zoom(_)) => alpha(pal().muted_f, 0.6),
        (false, _) => alpha(pal().muted_f, 0.35),
        _ if btn.on || hovered => pal().ink_f,
        _ => pal().muted_f,
    }
}

/// La barra in alto del lettore.
pub(super) fn hud(ctx: &Context, b: &BookInfo, hover: Option<Hover>, m: &mut dyn Measure) -> Layer {
    let s = ctx.scale;
    let vw = ctx.view.0;
    let h = hud_height(s);
    let mut l = bar_layer(vw, h, s);
    let buttons = hud_buttons(ctx, b);
    let (by, bh) = (((h - BTN * s) / 2.0).round(), (BTN * s).round());
    let cy = by + bh / 2.0;

    // i divisori fra i gruppi di destra: dove fra due tasti resta il loro spazio
    for w in buttons.windows(2) {
        let gap = w[1].x - (w[0].x + w[0].w);
        if (12.0 * s..30.0 * s).contains(&gap) {
            let x = (w[0].x + w[0].w + gap / 2.0).round();
            l.rects.push(Rect::new(x, (cy - 9.0 * s).round(), s.round(), (18.0 * s).round(), pal().hair));
        }
    }
    // dopo i tre tasti di sinistra comincia il centro
    let center_start = buttons.get(3).map_or(vw, |b| b.x);

    // il titolo, fra i tasti di sinistra e quelli del centro
    let title_x = buttons[2].x + buttons[2].w + 16.0 * s;
    let room = center_start - 24.0 * s - title_x;
    if room > 60.0 * s {
        let title = Text::new(b.title, Face::Serif, size::CARD * s, pal().ink);
        l.texts.push(fit(m, title, room).on_baseline(title_x, cy + 6.5 * s));
    }

    for btn in &buttons {
        draw_button(&mut l, btn, hover == Some(btn.id()), (by, bh), s);
    }

    // il nome del tasto sotto il mouse, con la sua scorciatoia
    if let Some(btn) = buttons.iter().find(|b| hover == Some(b.id()) && b.cmd.is_some()) {
        tooltip(&mut l, m, &btn.tip, btn.x + btn.w / 2.0, h, vw, s);
    }
    l
}

/// Un'etichetta sotto un tasto della barra, centrata in `cx`.
pub(crate) fn tooltip(l: &mut Layer, m: &mut dyn Measure, tip: &str, cx: f32, bar_h: f32, vw: f32, s: f32) {
    let text = Text::new(tip, Face::Sans, size::SMALL * s, pal().ink).weight(450);
    let w = (m.width(&text) + 24.0 * s).round();
    let x = (cx - w / 2.0).clamp(8.0 * s, vw - w - 8.0 * s).round();
    let y = (bar_h + 8.0 * s).round();
    let th = (30.0 * s).round();
    panel(l, [x, y, w, th], radius::MEDIUM * s, s);
    l.texts.push(text.boxed(w, Align::Center).on_baseline(x, y + th / 2.0 + 4.5 * s));
}

/// Un'icona di tratti sottili, centrata in (cx, cy), in un quadrato di 16
/// punti. I tratti sono spessi 1,5 punti, come le aste delle etichette.
pub(crate) fn draw_icon(l: &mut Layer, icon: Icon, cx: f32, cy: f32, s: f32, color: [f32; 4]) {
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
        // tre pagine in fila, come un provino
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
    }
    if let Some((x, y, d)) = ring {
        l.rects.push(Rect::new(cx + x * s, cy + y * s, d * s, d * s, color).radius(d * s / 2.0).stroke(w));
    }
    for (x, y, bw, bh) in boxes {
        l.rects.push(Rect::new(cx + x * s, cy + y * s, bw * s, bh * s, color).radius(1.5 * s).stroke(w));
    }
}
