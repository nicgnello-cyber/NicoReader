//! L'interfaccia di NicoVideo sopra il video: cosa sta dove, disegnato con
//! lo stile comune alle app Nico, e dove si clicca. Senza finestra: ne esce
//! la scena e i punti che si cliccano; l'app la disegna sopra il video, il
//! probe ne fa gli scatti, le prove la controllano.
//!
//! - In basso, una barra: avanti o pausa, il tempo, la barra del tempo (sopra
//!   la quale il mouse dice a che punto salterebbe), il volume, lo schermo
//!   intero. Guardando sparisce col mouse fermo.
//! - In alto, il titolo, con la barra.
//! - I sottotitoli a testo, in basso al centro (sopra la barra, se si vede);
//!   il menu delle tracce (audio e sottotitoli) sopra il suo tasto.
//! - Senza video: l'invito a trascinarne uno, o ad aprirlo.
//! - Se qualcosa non va: perche', al centro.

use fumetto_render::{Align, Face, Layer, Measure, Rect, Scene, Text};
use nico_aspetto::lingua::t;
use nico_stile::{Icon, button, caps, draw_icon, fit, pal, panel, radius, size};

use crate::motore::{OpenError, Trouble};
use crate::stato::{Action, Drag, Ui, clock_text};

/// La finestra: la sua misura in pixel, e quanti pixel per punto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub size: (f32, f32),
    pub scale: f32,
}

/// Cosa sta facendo il video.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Status<'a> {
    /// Il nome del video aperto (`None`: nessuno).
    pub title: Option<&'a str>,
    pub position: f64,
    pub duration: Option<f64>,
    pub playing: bool,
    /// Solo audio: niente da vedere.
    pub audio_only: bool,
    /// Cosa non va (un video che non si apre, FFmpeg che manca).
    pub problem: Option<&'a OpenError>,
    /// Le righe dei sottotitoli a testo da mostrare adesso.
    pub subtitles: Option<&'a str>,
    /// Le tracce fra cui scegliere (`None`: niente da scegliere, e niente
    /// tasto).
    pub tracks: Option<Tracks<'a>>,
}

/// Le tracce fra cui scegliere nel menu, per nome, e quelle scelte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracks<'a> {
    pub audio: &'a [String],
    pub audio_on: Option<usize>,
    pub subtitles: &'a [String],
    pub subtitles_on: Option<usize>,
}

impl Tracks<'_> {
    /// C'e' qualcosa da scegliere: piu' di una traccia audio, o dei
    /// sottotitoli.
    pub fn any(&self) -> bool {
        self.audio.len() > 1 || !self.subtitles.is_empty()
    }
}

/// Cio' che si e' disegnato, e dove.
pub struct Drawn {
    pub scene: Scene,
    pub spots: Vec<([f32; 4], Action)>,
    /// La barra del tempo e quella del volume (per trascinarle).
    pub seek: Option<[f32; 4]>,
    pub volume: Option<[f32; 4]>,
    /// La barra dei controlli, se si vede (il mouse sopra la tiene).
    pub controls: Option<[f32; 4]>,
    /// Il menu delle tracce, se e' aperto (un clic fuori lo chiude).
    pub menu: Option<[f32; 4]>,
}

impl Drawn {
    /// Cosa c'e' da cliccare nel punto (x, y).
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.spots.iter().rev().find(|(r, _)| inside(*r, x, y)).map(|(_, a)| *a)
    }

    /// Il mouse sta sopra i controlli (o sopra il menu).
    pub fn over_controls(&self, x: f32, y: f32) -> bool {
        self.controls.is_some_and(|r| inside(r, x, y)) || self.over_menu(x, y)
    }

    /// Il punto sta dentro il menu delle tracce aperto.
    pub fn over_menu(&self, x: f32, y: f32) -> bool {
        self.menu.is_some_and(|r| inside(r, x, y))
    }
}

pub fn inside([x, y, w, h]: [f32; 4], px: f32, py: f32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// Dove cade `x` su una barra, da 0 a 1.
pub fn fraction([x, _, w, _]: [f32; 4], px: f32) -> f32 {
    if w <= 0.0 { 0.0 } else { ((px - x) / w).clamp(0.0, 1.0) }
}

/// La barra dei controlli, al piu', in punti.
const BAR_W: f32 = 960.0;
/// La sua altezza, in punti.
const BAR_H: f32 = 56.0;
/// Il lato di un tasto con l'icona, in punti.
const KEY: f32 = 40.0;

/// Disegna l'interfaccia: i controlli se `controls`, sopra il video.
pub fn draw(ui: &Ui, status: Status, view: View, controls: bool, m: &mut dyn Measure) -> Drawn {
    let mut d =
        Drawn { scene: Scene::default(), spots: Vec::new(), seek: None, volume: None, controls: None, menu: None };
    let mut l = Layer::default();
    // il menu sta sopra tutto: in un altro strato
    let mut top = Layer::default();
    if let Some(problem) = status.problem {
        trouble(&mut l, &mut d, problem, view, ui, m);
    } else if status.title.is_none() {
        welcome(&mut l, &mut d, view, ui, m);
    } else {
        if status.audio_only {
            listening(&mut l, status, view, m);
        }
        if let Some(text) = status.subtitles {
            captions(&mut l, text, view, controls, m);
        }
        if controls {
            let tracks = status.tracks.filter(Tracks::any);
            let key = bar(&mut l, &mut d, ui, status, tracks.is_some(), view, m);
            title(&mut l, status, view, m);
            if ui.menu
                && let (Some(tracks), Some(key)) = (tracks, key)
            {
                menu(&mut top, &mut d, ui, tracks, key, view, m);
            }
        }
    }
    d.scene.layers.push(l);
    d.scene.layers.push(top);
    d
}

/// Un tasto con l'icona: velato sotto il mouse.
fn key(l: &mut Layer, d: &mut Drawn, ui: &Ui, icon: Icon, [x, y]: [f32; 2], s: f32, action: Action) {
    let p = pal();
    let side = (KEY * s).round();
    let rect = [x, y, side, side];
    if ui.hover == Some(action) {
        l.rects.push(Rect::new(x, y, side, side, p.fill_hover).radius(radius::MEDIUM * s));
    }
    draw_icon(l, icon, x + side / 2.0, y + side / 2.0, s * 1.15, p.ink_f);
    d.spots.push((rect, action));
}

/// Una barra (del tempo o del volume): la traccia, la parte fatta e la
/// manopola, piu' grande sotto il mouse o trascinando.
fn track(l: &mut Layer, rect: [f32; 4], done: f32, big: bool, s: f32) {
    let p = pal();
    let [x, y, w, h] = rect;
    let (th, mid) = ((4.0 * s).round().max(2.0), y + h / 2.0);
    let ty = (mid - th / 2.0).round();
    l.rects.push(Rect::new(x, ty, w, th, p.fill_strong).radius(th / 2.0));
    let fill = (w * done.clamp(0.0, 1.0)).round();
    if fill > 0.0 {
        l.rects.push(Rect::new(x, ty, fill, th, p.accent).radius(th / 2.0));
    }
    let knob = if big { 14.0 * s } else { 10.0 * s };
    l.rects.push(Rect::new(x + fill - knob / 2.0, mid - knob / 2.0, knob, knob, p.knob).radius(knob / 2.0));
}

/// La barra dei controlli, in basso al centro; con `tracks` anche il tasto
/// del menu delle tracce, di cui torna il posto.
fn bar(
    l: &mut Layer, d: &mut Drawn, ui: &Ui, status: Status, tracks: bool, view: View, m: &mut dyn Measure,
) -> Option<[f32; 4]> {
    let s = view.scale;
    let p = pal();
    let margin = (16.0 * s).round();
    let w = (view.size.0 - 2.0 * margin).min(BAR_W * s).round();
    let h = (BAR_H * s).round();
    let (x, y) = (((view.size.0 - w) / 2.0).round(), (view.size.1 - margin - h).round());
    panel(l, [x, y, w, h], radius::LARGE * s, s);
    d.controls = Some([x, y, w, h]);
    let pad = (8.0 * s).round();
    let side = (KEY * s).round();
    let top = y + ((h - side) / 2.0).round();
    // a sinistra: avanti o pausa, poi il tempo
    let play = if status.playing { Icon::Pause } else { Icon::Play };
    key(l, d, ui, play, [x + pad, top], s, Action::PlayPause);
    let long = status.duration.is_some_and(|d| d >= 3600.0);
    let now_text = clock_text(status.position, long);
    let text = match status.duration {
        Some(total) => format!("{now_text} / {}", clock_text(total, long)),
        None => now_text,
    };
    let time = Text::new(text, Face::Sans, size::SMALL * s, p.ink).tabular();
    let tw = m.width(&time).ceil();
    let tx = x + pad + side + 10.0 * s;
    l.texts.push(time.on_baseline(tx, y + h / 2.0 + 4.0 * s));
    // a destra: lo schermo intero, il volume
    let full = if ui.fullscreen { Icon::FullExit } else { Icon::Full };
    let fx = x + w - pad - side;
    key(l, d, ui, full, [fx, top], s, Action::Fullscreen);
    let vw = (84.0 * s).round();
    let vx = fx - 12.0 * s - vw;
    let volume = [vx, y, vw, h];
    let big = ui.hover == Some(Action::Volume) || ui.drag == Some(Drag::Volume);
    track(l, volume, ui.gain(), big, s);
    d.spots.push((volume, Action::Volume));
    d.volume = Some(volume);
    let sound = if ui.gain() == 0.0 { Icon::Mute } else { Icon::Sound };
    let mx = vx - 4.0 * s - side;
    key(l, d, ui, sound, [mx, top], s, Action::Mute);
    // le tracce: audio e sottotitoli (acceso col menu aperto)
    let menu_key = tracks.then(|| {
        let kx = mx - 4.0 * s - side;
        if ui.menu {
            l.rects.push(Rect::new(kx, top, side, side, pal().fill_strong).radius(radius::MEDIUM * s));
        }
        key(l, d, ui, Icon::Subtitles, [kx, top], s, Action::Tracks);
        [kx, top, side, side]
    });
    let right = menu_key.map_or(mx, |k| k[0]);
    // in mezzo, la barra del tempo
    let sx = (tx + tw + 18.0 * s).round();
    let sw = (right - 14.0 * s - sx).max(0.0);
    if let Some(total) = status.duration.filter(|t| *t > 0.0)
        && sw > 24.0 * s
    {
        let seek = [sx, y, sw, h];
        let hovering = ui.hover == Some(Action::Seek) || ui.drag == Some(Drag::Seek);
        track(l, seek, (status.position / total) as f32, hovering, s);
        d.spots.push((seek, Action::Seek));
        d.seek = Some(seek);
        // sopra la barra: a che punto si salterebbe
        if let Some((mx, _)) = ui.mouse.filter(|_| hovering) {
            let at = crate::ui::fraction(seek, mx) as f64 * total;
            tip(l, &clock_text(at, long), mx, y - 8.0 * s, view, m);
        }
    }
    menu_key
}

/// Il bianco dei sottotitoli.
const CAPTION: [u8; 4] = [255, 255, 255, 255];

/// Il testo di una riga di sottotitoli, al suo corpo.
fn caption(text: impl Into<String>, size: f32) -> Text {
    Text::new(text, Face::Sans, size, CAPTION).weight(500)
}

/// Una riga troppo lunga, spezzata fra le parole perche' stia in `room`.
fn wrap(m: &mut dyn Measure, line: &str, size: f32, room: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for word in line.split_whitespace() {
        let longer = if current.is_empty() { word.to_owned() } else { format!("{current} {word}") };
        if !current.is_empty() && m.width(&caption(longer.as_str(), size)) > room {
            out.push(std::mem::replace(&mut current, word.to_owned()));
        } else {
            current = longer;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// I sottotitoli a testo: in basso al centro, sopra la barra se si vede,
/// bianchi su una fascia scura che li fa leggere su ogni immagine. Grandi
/// come nei lettori: un ventesimo dell'altezza circa, mai troppo piccoli.
fn captions(l: &mut Layer, text: &str, view: View, controls: bool, m: &mut dyn Measure) {
    let s = view.scale;
    let (w, h) = view.size;
    let size = (h * 0.045).clamp(16.0 * s, 64.0 * s).round();
    let line_h = (size * 1.32).round();
    let pad = (size * 0.4).round();
    let room = w * 0.9 - 2.0 * pad;
    let lines: Vec<String> = text.lines().flat_map(|line| wrap(m, line, size, room)).collect();
    let bottom = if controls { h - (32.0 + BAR_H) * s - 10.0 * s } else { h - (h * 0.06).max(24.0 * s) };
    let mut y = (bottom - lines.len() as f32 * line_h).round();
    for line in lines {
        let text = fit(m, caption(line, size), room);
        let tw = m.width(&text).ceil();
        let x = ((w - tw) / 2.0 - pad).round();
        l.rects.push(Rect::new(x, y, tw + 2.0 * pad, line_h, [0.0, 0.0, 0.0, 0.62]).radius(4.0 * s));
        l.texts.push(text.boxed(w, Align::Center).on_baseline(0.0, (y + (line_h + size * 0.68) / 2.0).round()));
        y += line_h;
    }
}

/// Una voce del menu delle tracce: il nome, se e' quella scelta, cosa fa.
struct Choice<'a> {
    label: &'a str,
    on: bool,
    action: Action,
}

/// Il menu delle tracce, sopra il suo tasto `key`: le tracce audio (se sono
/// piu' d'una) e i sottotitoli, con il segno su quelle scelte.
fn menu(l: &mut Layer, d: &mut Drawn, ui: &Ui, tracks: Tracks, key: [f32; 4], view: View, m: &mut dyn Measure) {
    let s = view.scale;
    let p = pal();
    let (row, head, pad) = ((32.0 * s).round(), (30.0 * s).round(), (8.0 * s).round());
    let mut sections: Vec<(&str, Vec<Choice>)> = Vec::new();
    if tracks.audio.len() > 1 {
        let rows = tracks.audio.iter().enumerate();
        let rows = rows.map(|(i, n)| Choice { label: n, on: tracks.audio_on == Some(i), action: Action::Audio(i) });
        sections.push((t("Audio", "Audio"), rows.collect()));
    }
    if !tracks.subtitles.is_empty() {
        let none = t("Nessuno", "None");
        let mut rows = vec![Choice { label: none, on: tracks.subtitles_on.is_none(), action: Action::Subtitles(None) }];
        rows.extend(tracks.subtitles.iter().enumerate().map(|(i, n)| Choice {
            label: n,
            on: tracks.subtitles_on == Some(i),
            action: Action::Subtitles(Some(i)),
        }));
        sections.push((t("Sottotitoli", "Subtitles"), rows));
    }
    let count: usize = sections.iter().map(|(_, rows)| rows.len()).sum();
    let w = (280.0 * s).round().min(view.size.0 - 16.0 * s);
    let h = 2.0 * pad + sections.len() as f32 * head + count as f32 * row;
    let x = (key[0] + key[2] - w).clamp(8.0 * s, (view.size.0 - w - 8.0 * s).max(8.0 * s)).round();
    let y = (key[1] - 14.0 * s - h).max(8.0 * s).round();
    panel(l, [x, y, w, h], radius::LARGE * s, s);
    d.menu = Some([x, y, w, h]);
    let mut cy = y + pad;
    for (name, rows) in sections {
        l.texts.push(caps(name, size::MICRO * s, p.muted).on_baseline(x + 16.0 * s, cy + head - 10.0 * s));
        cy += head;
        for Choice { label, on, action } in rows {
            let rect = [x + pad, cy, w - 2.0 * pad, row];
            if ui.hover == Some(action) {
                l.rects.push(Rect::new(rect[0], rect[1], rect[2], rect[3], p.fill_hover).radius(radius::MEDIUM * s));
            }
            if on {
                draw_icon(l, Icon::Check, x + 24.0 * s, cy + row / 2.0, s * 0.85, p.accent);
            }
            let text = Text::new(label, Face::Sans, size::BODY * s, if on { p.ink } else { p.muted });
            let text = fit(m, text, w - 56.0 * s);
            l.texts.push(text.on_baseline(x + 40.0 * s, cy + row / 2.0 + 4.5 * s));
            d.spots.push((rect, action));
            cy += row;
        }
    }
}

/// Un'etichetta che sta sopra `(cx, bottom)`.
fn tip(l: &mut Layer, text: &str, cx: f32, bottom: f32, view: View, m: &mut dyn Measure) {
    let s = view.scale;
    let text = Text::new(text, Face::Sans, size::SMALL * s, pal().ink).tabular();
    let (w, h) = ((m.width(&text) + 20.0 * s).round(), (28.0 * s).round());
    let x = (cx - w / 2.0).clamp(4.0 * s, view.size.0 - w - 4.0 * s).round();
    let y = (bottom - h).round();
    panel(l, [x, y, w, h], radius::MEDIUM * s, s);
    l.texts.push(text.boxed(w, Align::Center).on_baseline(x, y + h / 2.0 + 4.0 * s));
}

/// Il titolo del video, in alto a sinistra.
fn title(l: &mut Layer, status: Status, view: View, m: &mut dyn Measure) {
    let Some(name) = status.title else { return };
    let s = view.scale;
    let margin = (16.0 * s).round();
    let text = Text::new(name, Face::Sans, size::LEAD * s, pal().ink).weight(500);
    let text = fit(m, text, (view.size.0 - 2.0 * margin - 32.0 * s).max(40.0 * s));
    let (w, h) = ((m.width(&text) + 32.0 * s).round(), (40.0 * s).round());
    panel(l, [margin, margin, w, h], radius::LARGE * s, s);
    l.texts.push(text.on_baseline(margin + 16.0 * s, margin + h / 2.0 + 5.0 * s));
}

/// Solo audio: un altoparlante e il titolo, al centro.
fn listening(l: &mut Layer, status: Status, view: View, m: &mut dyn Measure) {
    let s = view.scale;
    let p = pal();
    let (cx, cy) = (view.size.0 / 2.0, view.size.1 / 2.0 - 40.0 * s);
    draw_icon(l, Icon::Sound, cx, cy, s * 3.5, p.muted_f);
    if let Some(name) = status.title {
        let text = Text::new(name, Face::Serif, size::TITLE * s, p.ink);
        let text = fit(m, text, view.size.0 - 80.0 * s);
        let w = view.size.0;
        l.texts.push(text.boxed(w, Align::Center).on_baseline(0.0, cy + 70.0 * s));
    }
}

/// Senza video: il nome, l'invito a trascinarne uno, il tasto per aprirlo.
fn welcome(l: &mut Layer, d: &mut Drawn, view: View, ui: &Ui, m: &mut dyn Measure) {
    let s = view.scale;
    let p = pal();
    let w = view.size.0;
    let cy = (view.size.1 / 2.0 - 70.0 * s).round();
    draw_icon(l, Icon::Film, w / 2.0, cy, s * 3.0, p.accent);
    let name = Text::new("NicoVideo", Face::Serif, size::DISPLAY * s, p.ink);
    l.texts.push(name.boxed(w, Align::Center).on_baseline(0.0, cy + 86.0 * s));
    let invite = t("Trascina qui un video, o aprilo.", "Drop a video here, or open one.");
    let invite = fit(m, Text::new(invite, Face::Sans, size::BODY * s, p.muted), w - 40.0 * s);
    l.texts.push(invite.boxed(w, Align::Center).on_baseline(0.0, cy + 118.0 * s));
    let (bw, bh) = ((nico_stile::BUTTON.0 * s).round(), (nico_stile::BUTTON.1 * s).round());
    let rect = [((w - bw) / 2.0).round(), (cy + 144.0 * s).round(), bw, bh];
    button(l, m, t("Apri un video", "Open a video"), rect, ui.hover == Some(Action::Open), s);
    d.spots.push((rect, Action::Open));
}

/// Qualcosa non va: perche', al centro, e il tasto per aprire un altro video
/// (se serve).
fn trouble(l: &mut Layer, d: &mut Drawn, problem: &OpenError, view: View, ui: &Ui, m: &mut dyn Measure) {
    let s = view.scale;
    let p = pal();
    let (head, why) = words(problem);
    // senza FFmpeg un altro video non si apre meglio: niente tasto
    let other = problem.trouble != Trouble::NoFfmpeg;
    let w = (view.size.0 - 48.0 * s).min(560.0 * s).round();
    let h = (if other { 172.0 } else { 108.0 } * s).round();
    let (x, y) = (((view.size.0 - w) / 2.0).round(), ((view.size.1 - h) / 2.0).round());
    panel(l, [x, y, w, h], radius::LARGE * s, s);
    let head = Text::new(head, Face::Serif, size::TITLE * s, p.ink);
    l.texts.push(fit(m, head, w - 48.0 * s).boxed(w, Align::Center).on_baseline(x, y + 48.0 * s));
    let why = Text::new(why, Face::Sans, size::SMALL * s, p.muted);
    l.texts.push(fit(m, why, w - 48.0 * s).boxed(w, Align::Center).on_baseline(x, y + 76.0 * s));
    if !other {
        return;
    }
    let (bw, bh) = ((nico_stile::BUTTON.0 * s).round(), (nico_stile::BUTTON.1 * s).round());
    let rect = [x + ((w - bw) / 2.0).round(), y + h - bh - 24.0 * s, bw, bh];
    button(l, m, t("Apri un altro video", "Open another video"), rect, ui.hover == Some(Action::Open), s);
    d.spots.push((rect, Action::Open));
}

/// Il titolo e il perche' di un problema, nella lingua dell'interfaccia (il
/// dettaglio tecnico solo quando non si sa dire altro).
pub fn words(problem: &OpenError) -> (&'static str, String) {
    let head = t("Questo video non si apre", "This video won’t open");
    let why = |it, en| t(it, en).to_owned();
    match problem.trouble {
        Trouble::NoFfmpeg => (
            t("NicoVideo non è pronto", "NicoVideo isn’t ready"),
            why(
                "Mancano le librerie di FFmpeg: reinstalla NicoVideo da NicoHub.",
                "FFmpeg’s libraries are missing: reinstall NicoVideo from NicoHub.",
            ),
        ),
        Trouble::Missing => (head, why("Non trovo il file.", "Can’t find the file.")),
        Trouble::Denied => (head, why("Non ho il permesso di leggere il file.", "No permission to read the file.")),
        Trouble::Unreadable => (
            head,
            why("Non sembra un video, o il file è rovinato.", "It doesn’t look like a video, or the file is damaged."),
        ),
        Trouble::Unsupported => (head, why("È in un formato che non so leggere.", "Its format isn’t supported.")),
        Trouble::Other => (head, format!("{} ({})", t("Non riesco a leggerlo", "Can’t read it"), problem.detail)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fumetto_render::Estimate;
    use nico_aspetto::Aspetto;
    use std::time::Instant;

    const VIEW: View = View { size: (1280.0, 720.0), scale: 1.0 };

    fn playing() -> Status<'static> {
        Status { title: Some("Il film.mkv"), position: 75.0, duration: Some(300.0), playing: true, ..Status::default() }
    }

    fn texts(d: &Drawn) -> Vec<String> {
        d.scene.layers.iter().flat_map(|l| l.texts.iter().map(|t| t.text.clone())).collect()
    }

    fn center(d: &Drawn, action: Action) -> (f32, f32) {
        let [x, y, w, h] = d.spots.iter().find(|(_, a)| *a == action).expect("a schermo").0;
        (x + w / 2.0, y + h / 2.0)
    }

    #[test]
    fn senza_video_si_invita_ad_aprirne_uno() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let d = draw(&ui, Status::default(), VIEW, true, &mut Estimate);
        let (x, y) = center(&d, Action::Open);
        assert_eq!(d.hit(x, y), Some(Action::Open));
        assert!(texts(&d).iter().any(|t| t == "NicoVideo"));
        assert!(d.controls.is_none(), "niente barra senza video");
    }

    #[test]
    fn la_barra_dei_controlli() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let d = draw(&ui, playing(), VIEW, true, &mut Estimate);
        for action in [Action::PlayPause, Action::Seek, Action::Mute, Action::Volume, Action::Fullscreen] {
            let (x, y) = center(&d, action);
            assert_eq!(d.hit(x, y), Some(action), "{action:?}");
        }
        assert!(texts(&d).iter().any(|t| t == "1:15 / 5:00"), "{:?}", texts(&d));
        assert!(texts(&d).iter().any(|t| t == "Il film.mkv"), "il titolo in alto");
        // la barra del tempo: dove si clicca e' il punto del video
        let seek = d.seek.unwrap();
        assert_eq!(fraction(seek, seek[0] + seek[2] / 4.0), 0.25);
        assert_eq!(fraction(seek, seek[0] - 50.0), 0.0, "prima dell'inizio: l'inizio");
        let (cx, cy) = center(&d, Action::PlayPause);
        assert!(d.over_controls(cx, cy) && !d.over_controls(640.0, 100.0));
        // guardando, col mouse fermo: niente controlli
        let hidden = draw(&ui, playing(), VIEW, false, &mut Estimate);
        assert!(hidden.spots.is_empty() && hidden.controls.is_none());
    }

    #[test]
    fn sopra_la_barra_del_tempo_si_vede_dove_si_salterebbe() {
        let mut ui = Ui::new(Aspetto::default(), Instant::now());
        let d = draw(&ui, playing(), VIEW, true, &mut Estimate);
        let seek = d.seek.unwrap();
        ui.hover = Some(Action::Seek);
        ui.mouse = Some((seek[0] + seek[2] / 2.0, seek[1] + 20.0));
        let d = draw(&ui, playing(), VIEW, true, &mut Estimate);
        assert!(texts(&d).iter().any(|t| t == "2:30"), "a meta' di 5 minuti: {:?}", texts(&d));
    }

    #[test]
    fn un_problema_si_dice() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let broken = OpenError::new(Trouble::Unreadable, "Invalid data found when processing input");
        let d = draw(&ui, Status { problem: Some(&broken), ..playing() }, VIEW, true, &mut Estimate);
        let (head, why) = words(&broken);
        let shown = texts(&d);
        assert!(shown.iter().any(|t| t == head) && shown.contains(&why), "{shown:?}");
        assert!(!shown.iter().any(|t| t.contains("Invalid data")), "il dettaglio di FFmpeg non serve");
        assert!(d.spots.iter().any(|(_, a)| *a == Action::Open), "si apre un altro video");
        assert!(d.controls.is_none());
        // quando non si sa dire altro, il dettaglio
        let odd = OpenError::new(Trouble::Other, "Cannot allocate memory");
        assert!(words(&odd).1.contains("Cannot allocate memory"));
    }

    #[test]
    fn senza_ffmpeg_non_si_offre_un_altro_video() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let missing = OpenError::new(Trouble::NoFfmpeg, "libavutil.so.61 non c'e'");
        let d = draw(&ui, Status { problem: Some(&missing), ..Status::default() }, VIEW, true, &mut Estimate);
        assert!(texts(&d).iter().any(|t| t == words(&missing).0));
        assert!(!texts(&d).iter().any(|t| t.contains("libavutil")));
        assert!(d.spots.is_empty(), "niente da cliccare: {:?}", d.spots);
    }

    #[test]
    fn i_sottotitoli_sopra_la_barra_e_a_capo() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let long = "Una battuta molto lunga che in una finestra stretta non ci sta su una riga sola, davvero";
        let text = format!("Prima riga\n{long}");
        let status = Status { subtitles: Some(&text), ..playing() };
        // con i controlli: sopra la barra
        let d = draw(&ui, status, VIEW, true, &mut Estimate);
        let shown = texts(&d);
        assert!(shown.contains(&"Prima riga".to_owned()));
        let bar = d.controls.unwrap();
        let captions: Vec<_> = d.scene.layers[0].texts.iter().filter(|t| t.color == CAPTION).collect();
        assert!(captions.iter().all(|t| t.y < bar[1]), "sopra la barra");
        // in una finestra stretta la riga lunga va a capo, senza perdere parole
        let narrow = View { size: (480.0, 720.0), scale: 1.0 };
        let d = draw(&ui, status, narrow, false, &mut Estimate);
        let lines: Vec<String> =
            d.scene.layers[0].texts.iter().filter(|t| t.color == CAPTION).map(|t| t.text.clone()).collect();
        assert!(lines.len() > 2, "a capo: {lines:?}");
        assert_eq!(lines[1..].join(" "), long);
    }

    #[test]
    fn il_menu_delle_tracce() {
        let mut ui = Ui::new(Aspetto::default(), Instant::now());
        let (audio, subtitles) = (["Italiano".to_owned(), "Inglese".to_owned()], ["Italiano".to_owned()]);
        let tracks = Tracks { audio: &audio, audio_on: Some(0), subtitles: &subtitles, subtitles_on: None };
        let status = Status { tracks: Some(tracks), ..playing() };
        // il tasto c'e' se c'e' qualcosa da scegliere
        let d = draw(&ui, status, VIEW, true, &mut Estimate);
        let (x, y) = center(&d, Action::Tracks);
        assert_eq!(d.hit(x, y), Some(Action::Tracks));
        assert!(d.menu.is_none());
        let one = ["Italiano".to_owned()];
        let lonely = Tracks { audio: &one, audio_on: Some(0), subtitles: &[], subtitles_on: None };
        let d = draw(&ui, Status { tracks: Some(lonely), ..playing() }, VIEW, true, &mut Estimate);
        assert!(!d.spots.iter().any(|(_, a)| *a == Action::Tracks), "una traccia sola: niente tasto");
        // aperto: le voci, e dentro il menu si resta
        ui.menu = true;
        let d = draw(&ui, status, VIEW, true, &mut Estimate);
        for action in [Action::Audio(0), Action::Audio(1), Action::Subtitles(None), Action::Subtitles(Some(0))] {
            let (x, y) = center(&d, action);
            assert_eq!(d.hit(x, y), Some(action));
            assert!(d.over_menu(x, y) && d.over_controls(x, y));
        }
        let menu = d.menu.unwrap();
        assert!(menu[1] + menu[3] <= d.controls.unwrap()[1], "sopra la barra");
        assert!(texts(&d).contains(&t("Nessuno", "None").to_owned()));
    }

    #[test]
    fn in_una_finestra_piccola_ci_sta_tutto() {
        let ui = Ui::new(Aspetto::default(), Instant::now());
        let small = View { size: (420.0, 300.0), scale: 1.0 };
        let d = draw(&ui, playing(), small, true, &mut Estimate);
        let bar = d.controls.unwrap();
        assert!(bar[0] >= 0.0 && bar[0] + bar[2] <= 420.0);
        for (r, _) in &d.spots {
            assert!(r[0] >= bar[0] && r[0] + r[2] <= bar[0] + bar[2] + 0.5, "{r:?} dentro la barra");
        }
    }
}
