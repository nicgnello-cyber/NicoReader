//! L'interfaccia di NicoHub: cosa sta dove, disegnato con lo stile comune
//! alle app Nico, e dove si clicca. Senza finestra: ne esce la scena e i
//! punti che si cliccano; l'app la disegna e ci cerca i clic, il probe ne fa
//! gli scatti, le prove la controllano.
//!
//! Una colonna sola, che scorre:
//! - il titolo;
//! - se c'e', la versione nuova di NicoHub, che si installa da se';
//! - le tue app: un'icona per ognuna, un clic e si apre;
//! - tutte le app: per ognuna Installa, l'avanzamento, Aggiorna,
//!   Disinstalla;
//! - l'aspetto: il tema e la grandezza dell'interfaccia, per tutte le app.

use std::time::Instant;

use fumetto_render::{Align, Face, Layer, Measure, Rect, Scene, Text};
use nico_aspetto::lingua::t;
use nico_aspetto::{Theme, UI_SIZES};
use nico_stile::{Icon, button, caps, draw_choice, draw_icon, draw_swatch, fit, pal, panel, radius, size};

use crate::stato::{Action, CatalogState, Hub, HubWay, Job, Row, RowState, megabytes};

/// La finestra: la sua misura in pixel, e quanti pixel per punto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub size: (f32, f32),
    pub scale: f32,
}

/// Cio' che si e' disegnato: la scena, dove si clicca e quanto e' alta la
/// pagina (in pixel: fin dove si scorre).
pub struct Drawn {
    pub scene: Scene,
    pub spots: Vec<([f32; 4], Action)>,
    pub height: f32,
}

impl Drawn {
    /// Cosa c'e' da cliccare nel punto (x, y).
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.spots.iter().rev().find(|(r, _)| inside(*r, x, y)).map(|(_, a)| a.clone())
    }

    /// Fin dove si puo' scorrere in una finestra alta `view_h`.
    pub fn max_scroll(&self, view_h: f32) -> f32 {
        (self.height - view_h).max(0.0)
    }
}

fn inside([x, y, w, h]: [f32; 4], px: f32, py: f32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

/// L'icona di un'app, dal nome scritto nel catalogo.
pub fn app_icon(name: &str) -> Icon {
    match name {
        "libreria" => Icon::Shelf,
        "video" => Icon::Film,
        _ => Icon::Grid,
    }
}

/// La colonna, al massimo, in punti.
const COLUMN: f32 = 880.0;
/// Il lato dell'icona di un'app fra le tue app, in punti.
const TILE: f32 = 112.0;
/// L'altezza di una riga di tutte le app, in punti.
const ROW: f32 = 80.0;
/// L'altezza di un tasto, in punti.
const BUTTON_H: f32 = 34.0;

/// Disegna NicoHub com'e' adesso.
pub fn draw(hub: &Hub, view: View, m: &mut dyn Measure, now: Instant) -> Drawn {
    let mut page = Page::new(hub, view);
    page.header();
    page.hub_update(m);
    page.launcher(m);
    page.store(m);
    page.appearance(m);
    let height = page.y + hub.scroll + 56.0 * page.s;
    let Page { l, spots, .. } = page;
    let mut scene = Scene { layers: vec![l] };
    if let Some(n) = hub.notice.as_ref().filter(|n| now < n.until) {
        scene.layers.push(notice(&n.text, view, m));
    }
    Drawn { scene, spots, height }
}

/// La pagina mentre la si disegna, dall'alto in basso.
struct Page<'h> {
    hub: &'h Hub,
    s: f32,
    /// Il bordo sinistro e la larghezza della colonna.
    x: f32,
    w: f32,
    /// Dove si e' arrivati (gia' scorso).
    y: f32,
    l: Layer,
    spots: Vec<([f32; 4], Action)>,
}

impl<'h> Page<'h> {
    fn new(hub: &'h Hub, view: View) -> Page<'h> {
        let s = view.scale;
        let w = (view.size.0 - 2.0 * 40.0 * s).min(COLUMN * s).max(200.0 * s).round();
        let x = ((view.size.0 - w) / 2.0).round();
        Page { hub, s, x, w, y: 52.0 * s - hub.scroll, l: Layer::default(), spots: Vec::new() }
    }

    fn lit(&self, action: &Action) -> bool {
        self.hub.hover.as_ref() == Some(action)
    }

    /// Il titolo di una parte, in maiuscolo spaziato.
    fn section(&mut self, title: &str) {
        let s = self.s;
        self.l.texts.push(caps(title, size::LABEL * s, pal().muted).on_baseline(self.x, self.y + 11.0 * s));
        self.y += 30.0 * s;
    }

    /// Un tasto con il bordo destro in `right`, alto `BUTTON_H` dalla cima
    /// `top`; torna il suo bordo sinistro.
    fn button(&mut self, m: &mut dyn Measure, label: &str, right: f32, top: f32, action: Action) -> f32 {
        let s = self.s;
        let text = Text::new(label, Face::Sans, size::LEAD * s, pal().ink).weight(500);
        let w = (m.width(&text) + 36.0 * s).max(96.0 * s).round();
        let rect = [right - w, top, w, (BUTTON_H * s).round()];
        let lit = self.lit(&action);
        button(&mut self.l, m, label, rect, lit, s);
        self.spots.push((rect, action));
        right - w
    }

    /// Un testo piccolo che finisce in `right`, a meta' altezza in `mid`;
    /// torna dove comincia.
    fn note(&mut self, m: &mut dyn Measure, text: Text, right: f32, mid: f32) -> f32 {
        let text = fit(m, text, 280.0 * self.s);
        let w = m.width(&text).ceil();
        let x = right - 14.0 * self.s - w;
        self.l.texts.push(text.boxed(w, Align::Right).on_baseline(x, mid + 4.0 * self.s));
        x
    }

    fn header(&mut self) {
        let (s, x) = (self.s, self.x);
        let p = pal();
        self.l
            .texts
            .push(Text::new("NicoHub", Face::Serif, size::DISPLAY * s, p.ink).on_baseline(x, self.y + 40.0 * s));
        let sub = t("Le tue app, in un posto solo.", "Your apps, all in one place.");
        self.l.texts.push(Text::new(sub, Face::Sans, size::BODY * s, p.muted).on_baseline(x, self.y + 66.0 * s));
        self.y += 108.0 * s;
    }

    /// La versione nuova di NicoHub, se c'e': un riquadro con il tasto per
    /// aggiornarlo (o per scaricarne il pacchetto, dove non si sostituisce
    /// da se'), poi l'avanzamento.
    fn hub_update(&mut self, m: &mut dyn Measure) {
        let hub = self.hub;
        let Some(update) = &hub.hub_update else { return };
        let (s, x, y, w) = (self.s, self.x, self.y, self.w);
        let p = pal();
        let h = (60.0 * s).round();
        self.l.rects.push(Rect::new(x, y, w, h, p.fill_soft).radius(radius::LARGE * s));
        self.l.rects.push(Rect::new(x, y, w, h, p.accent).radius(radius::LARGE * s).stroke(s.round().max(1.0)));
        let (mid, top) = (y + h / 2.0, y + ((h - BUTTON_H * s) / 2.0).round());
        let mut right = x + w - 13.0 * s;
        let small = |text: String, color| Text::new(text, Face::Sans, size::SMALL * s, color).tabular();
        let version = &update.version;
        let saves = matches!(update.way, HubWay::Save { .. });
        let text = match &update.job {
            None if update.saved => {
                right = self.button(m, t("Apri", "Open"), right, top, Action::UpdateHub);
                format!("NicoHub {version} {}", t("è nella cartella Download", "is in the Downloads folder"))
            }
            None => {
                let (label, size) = match update.way {
                    HubWay::Replace { size } => (t("Aggiorna", "Update"), Some(size)),
                    HubWay::Save { size } => (t("Scarica", "Download"), Some(size)),
                    HubWay::Page => (t("Apri la pagina", "Open the page"), None),
                };
                right = self.button(m, label, right, top, Action::UpdateHub);
                if let Some(bytes) = size {
                    right = self.note(m, small(megabytes(bytes), p.muted), right, mid);
                }
                format!("NicoHub {version} {}", t("è disponibile", "is available"))
            }
            Some(Job::Failed(why)) => {
                right = self.button(m, t("Riprova", "Try again"), right, top, Action::UpdateHub);
                right = self.note(m, small(why.clone(), p.accent_text), right, mid);
                if saves {
                    format!("{} {version}", t("Non sono riuscito a scaricare NicoHub", "Couldn’t download NicoHub"))
                } else {
                    format!("{} {version}", t("NicoHub non si è aggiornato alla", "NicoHub didn’t update to"))
                }
            }
            Some(job) => {
                right = self.progress(job, right - 7.0 * s, mid);
                if saves {
                    format!("{} {version}…", t("Scarico NicoHub", "Downloading NicoHub"))
                } else {
                    format!("{} {version}…", t("Aggiorno NicoHub alla", "Updating NicoHub to"))
                }
            }
        };
        let text = Text::new(text, Face::Sans, size::LEAD * s, p.ink).weight(500);
        let room = (right - x - 36.0 * s).max(40.0 * s);
        self.l.texts.push(fit(m, text, room).on_baseline(x + 20.0 * s, mid + 5.0 * s));
        self.y += h + 36.0 * s;
    }

    /// Le tue app: un'icona per ognuna; senza, un invito a installarne una.
    fn launcher(&mut self, m: &mut dyn Measure) {
        self.section(t("Le tue app", "Your apps"));
        let (s, x, w) = (self.s, self.x, self.w);
        let p = pal();
        if self.hub.installed.is_empty() {
            let (y, h) = (self.y, (120.0 * s).round());
            self.l.rects.push(Rect::new(x, y, w, h, p.fill_soft).radius(radius::LARGE * s));
            self.l.rects.push(Rect::new(x, y, w, h, p.hair).radius(radius::LARGE * s).stroke(s.round().max(1.0)));
            draw_icon(&mut self.l, Icon::Grid, x + w / 2.0, y + 44.0 * s, s * 1.5, p.muted_f);
            let invite = t(
                "Ancora nessuna app: installane una qui sotto e comparirà qui.",
                "No apps yet: install one below and it will appear here.",
            );
            let text = Text::new(invite, Face::Sans, size::BODY * s, p.muted);
            self.l.texts.push(fit(m, text, w - 40.0 * s).boxed(w, Align::Center).on_baseline(x, y + 86.0 * s));
            self.y += h + 44.0 * s;
            return;
        }
        let (tile, gap, label) = ((TILE * s).round(), (28.0 * s).round(), (46.0 * s).round());
        let per_row = (((w + gap) / (tile + gap)).floor() as usize).max(1);
        let r = (tile * 0.22).round();
        for (i, app) in self.hub.installed.iter().enumerate() {
            let tx = x + (i % per_row) as f32 * (tile + gap);
            let ty = self.y + (i / per_row) as f32 * (tile + label + gap);
            let action = Action::Open(app.id.clone());
            let lit = self.lit(&action);
            self.l.rects.push(Rect::new(tx, ty, tile, tile, if lit { p.fill_hover } else { p.fill_soft }).radius(r));
            let ring = if lit { p.tick } else { p.hair };
            self.l.rects.push(Rect::new(tx, ty, tile, tile, ring).radius(r).stroke(s.round().max(1.0)));
            draw_icon(&mut self.l, app_icon(&app.icon), tx + tile / 2.0, ty + tile / 2.0, s * 2.5, p.accent);
            let name = Text::new(app.name.as_str(), Face::Sans, size::BODY * s, p.ink).weight(500);
            let (bx, bw) = (tx - gap / 2.0, tile + gap);
            self.l
                .texts
                .push(fit(m, name, bw - 4.0 * s).boxed(bw, Align::Center).on_baseline(bx, ty + tile + 21.0 * s));
            let busy = self.hub.jobs.get(&app.id).is_some_and(Job::running);
            let below = if busy { t("si aggiorna…", "updating…").to_owned() } else { app.version.clone() };
            let below = Text::new(below, Face::Sans, size::SMALL * s, p.muted).tabular();
            self.l.texts.push(below.boxed(bw, Align::Center).on_baseline(bx, ty + tile + 38.0 * s));
            self.spots.push(([tx, ty, tile, tile + label], action));
        }
        let rows = self.hub.installed.len().div_ceil(per_row) as f32;
        self.y += rows * (tile + label) + (rows - 1.0) * gap + 40.0 * s;
    }

    /// Tutte le app: quelle del catalogo e quelle installate.
    fn store(&mut self, m: &mut dyn Measure) {
        self.section(t("Tutte le app", "All apps"));
        let (s, x, w) = (self.s, self.x, self.w);
        let p = pal();
        let rows = self.hub.rows();
        let quiet = |text: &str| Text::new(text, Face::Sans, size::BODY * s, p.muted);
        match &self.hub.catalog {
            CatalogState::Searching => {
                let text = quiet(t("Cerco le app disponibili…", "Looking for available apps…"));
                self.l.texts.push(text.on_baseline(x, self.y + 16.0 * s));
                self.y += 40.0 * s;
            }
            CatalogState::Failed(e) => {
                let top = self.y;
                let left = self.button(m, t("Riprova", "Try again"), x + w, top, Action::RetryCatalog);
                let head = t("Non riesco a sapere quali app ci sono.", "Can’t tell which apps are available.");
                let head = Text::new(head, Face::Sans, size::BODY * s, p.ink);
                self.l.texts.push(fit(m, head, left - x - 16.0 * s).on_baseline(x, top + 14.0 * s));
                let why = Text::new(e.as_str(), Face::Sans, size::SMALL * s, p.muted);
                self.l.texts.push(fit(m, why, left - x - 16.0 * s).on_baseline(x, top + 32.0 * s));
                self.y += 56.0 * s;
            }
            CatalogState::Ready { .. } if rows.is_empty() => {
                let text = quiet(t("Per ora non ci sono app per questo sistema.", "No apps for this system yet."));
                self.l.texts.push(text.on_baseline(x, self.y + 16.0 * s));
                self.y += 40.0 * s;
            }
            CatalogState::Ready { .. } => {}
        }
        for row in &rows {
            self.row(m, row);
        }
        self.y += 28.0 * s;
    }

    /// Una riga di tutte le app: icona, nome e due parole; a destra cosa si
    /// puo' fare, o a che punto e'.
    fn row(&mut self, m: &mut dyn Measure, row: &Row) {
        let (s, x, y, w) = (self.s, self.x, self.y, self.w);
        let p = pal();
        let h = (ROW * s).round();
        self.l.rects.push(Rect::new(x, y, w, h, p.fill_soft).radius(radius::LARGE * s));
        self.l.rects.push(Rect::new(x, y, w, h, p.hair).radius(radius::LARGE * s).stroke(s.round().max(1.0)));
        let (ix, iy, side) = (x + 16.0 * s, y + 16.0 * s, (48.0 * s).round());
        self.l.rects.push(Rect::new(ix, iy, side, side, p.fill_hover).radius(radius::LARGE * s));
        draw_icon(&mut self.l, app_icon(row.icon), ix + side / 2.0, iy + side / 2.0, s * 1.4, p.accent);

        let (mid, top) = (y + h / 2.0, y + ((h - BUTTON_H * s) / 2.0).round());
        let mut right = x + w - 16.0 * s;
        let id = row.id.to_owned();
        let small = |text: String, color| Text::new(text, Face::Sans, size::SMALL * s, color).tabular();
        match &row.state {
            RowState::Available => {
                right = self.button(m, t("Installa", "Install"), right, top, Action::Install(id));
                if let Some(bytes) = row.size {
                    right = self.note(m, small(megabytes(bytes), p.muted), right, mid);
                }
            }
            RowState::Busy(job) => right = self.progress(job, right, mid),
            RowState::Failed(why) => {
                let again = if row.installed { Action::Update(id) } else { Action::Install(id) };
                right = self.button(m, t("Riprova", "Try again"), right, top, again);
                right = self.note(m, small(why.to_string(), p.accent_text), right, mid);
            }
            RowState::Installed { version, update } => {
                right = self.button(m, t("Disinstalla", "Uninstall"), right, top, Action::AskUninstall(id.clone()));
                right = match update {
                    Some(new) => {
                        let label = format!("{} {new}", t("Aggiorna alla", "Update to"));
                        self.button(m, &label, right - 8.0 * s, top, Action::Update(id))
                    }
                    None => {
                        let text = format!("{} · {version}", t("Installata", "Installed"));
                        self.note(m, small(text, p.muted), right, mid)
                    }
                };
            }
            RowState::Confirm => {
                right = self.button(m, t("Annulla", "Cancel"), right, top, Action::Cancel);
                right = self.button(m, t("Disinstalla", "Uninstall"), right - 8.0 * s, top, Action::Uninstall(id));
                let ask = format!("{} {}?", t("Togliere", "Remove"), row.name);
                right = self.note(m, small(ask, p.ink), right, mid);
            }
        }
        let tx = ix + side + 16.0 * s;
        let room = (right - tx - 16.0 * s).max(40.0 * s);
        let name = Text::new(row.name, Face::Sans, size::LEAD * s, p.ink).weight(500);
        self.l.texts.push(fit(m, name, room).on_baseline(tx, y + 35.0 * s));
        if !row.description.is_empty() {
            let about = Text::new(row.description, Face::Sans, size::SMALL * s, p.muted);
            self.l.texts.push(fit(m, about, room).on_baseline(tx, y + 55.0 * s));
        }
        self.y += h + 12.0 * s;
    }

    /// Un'installazione in corso: quanto e' arrivato, e la barra; torna
    /// dove comincia.
    fn progress(&mut self, job: &Job, right: f32, mid: f32) -> f32 {
        let s = self.s;
        let p = pal();
        let (done, text) = match job {
            Job::Download { done, total } => (
                *done as f32 / (*total).max(1) as f32,
                format!("{} {} {}", megabytes(*done), t("di", "of"), megabytes(*total)),
            ),
            _ => (1.0, t("Installazione…", "Installing…").to_owned()),
        };
        let bw = (200.0 * s).round();
        let x = right - bw;
        let text = Text::new(text, Face::Sans, size::SMALL * s, p.muted).tabular();
        self.l.texts.push(text.boxed(bw, Align::Right).on_baseline(x, mid - 4.0 * s));
        let (by, bh) = ((mid + 6.0 * s).round(), (4.0 * s).round().max(2.0));
        self.l.rects.push(Rect::new(x, by, bw, bh, p.hair).radius(bh / 2.0));
        let fill = (bw * done.clamp(0.0, 1.0)).round();
        if fill > 0.0 {
            self.l.rects.push(Rect::new(x, by, fill, bh, p.accent).radius(bh / 2.0));
        }
        x
    }

    /// L'aspetto, per tutte le app: i temi e la grandezza dell'interfaccia.
    fn appearance(&mut self, m: &mut dyn Measure) {
        self.section(t("Aspetto", "Appearance"));
        let (s, x, w) = (self.s, self.x, self.w);
        let p = pal();
        let all = t("Vale per tutte le tue app.", "It applies to all your apps.");
        self.l.texts.push(Text::new(all, Face::Sans, size::SMALL * s, p.muted).on_baseline(x, self.y + 4.0 * s));
        self.y += 26.0 * s;
        let label = |text: &str| Text::new(text, Face::Sans, size::LEAD * s, p.ink).weight(450);
        self.l.texts.push(label(t("Tema", "Theme")).on_baseline(x, self.y + 14.0 * s));
        self.y += 30.0 * s;
        let (cols, gap) = (5, (12.0 * s).round());
        let sw = ((w - (cols - 1) as f32 * gap) / cols as f32).floor();
        let (sh, below) = ((48.0 * s).round(), (40.0 * s).round());
        for (i, &theme) in Theme::ALL.iter().enumerate() {
            let sx = x + (i % cols) as f32 * (sw + gap);
            let sy = self.y + (i / cols) as f32 * (sh + below);
            let action = Action::Theme(theme);
            let (on, lit) = (theme == self.hub.look.theme, self.lit(&action));
            draw_swatch(&mut self.l, m, theme, [sx, sy, sw, sh], on, lit, s);
            self.spots.push(([sx, sy, sw, sh + 28.0 * s], action));
        }
        let rows = Theme::ALL.len().div_ceil(cols) as f32;
        self.y += rows * (sh + below) + 4.0 * s;
        self.l.texts.push(label(t("Grandezza dell’interfaccia", "Interface size")).on_baseline(x, self.y + 14.0 * s));
        self.y += 30.0 * s;
        let total = w.min(440.0 * s);
        let (gap, n) = ((6.0 * s).round(), UI_SIZES.len() as f32);
        let bw = ((total - (n - 1.0) * gap) / n).floor();
        let bh = (30.0 * s).round();
        let boxes: Vec<[f32; 4]> = (0..UI_SIZES.len()).map(|k| [x + k as f32 * (bw + gap), self.y, bw, bh]).collect();
        let options: Vec<String> = UI_SIZES.iter().map(|v| format!("{v}%")).collect();
        let chosen = UI_SIZES.iter().position(|&v| v == (self.hub.look.scale() * 100.0).round() as u32).unwrap_or(1);
        let hover = UI_SIZES.iter().position(|&v| self.hub.hover == Some(Action::Size(v)));
        draw_choice(&mut self.l, &options, &boxes, chosen, hover, s);
        for (rect, &v) in boxes.iter().zip(&UI_SIZES) {
            self.spots.push((*rect, Action::Size(v)));
        }
        self.y += bh;
    }
}

/// L'avviso in basso, al centro, sopra il resto.
fn notice(text: &str, view: View, m: &mut dyn Measure) -> Layer {
    let s = view.scale;
    let mut l = Layer::default();
    let text = Text::new(text, Face::Sans, size::LEAD * s, pal().ink);
    let text = fit(m, text, view.size.0 - 120.0 * s);
    let (w, h) = ((m.width(&text) + 48.0 * s).round(), (46.0 * s).round());
    let (x, y) = (((view.size.0 - w) / 2.0).round(), (view.size.1 - 32.0 * s - h).round());
    panel(&mut l, [x, y, w, h], radius::LARGE * s, s);
    l.texts.push(text.boxed(w, Align::Center).on_baseline(x, y + h / 2.0 + 5.0 * s));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogo::tests::sample;
    use crate::installate::Installed;
    use fumetto_render::Estimate;
    use nico_aspetto::Aspetto;

    const VIEW: View = View { size: (1100.0, 760.0), scale: 1.0 };

    fn hub(installed: Vec<Installed>) -> Hub {
        let mut hub = Hub::new(installed, Aspetto::default());
        hub.catalog_arrived(Ok(sample()), "linux-x64");
        hub
    }

    fn reader() -> Installed {
        Installed {
            id: "nicoreader".into(),
            name: "NicoReader".into(),
            version: "0.8.0".into(),
            icon: "libreria".into(),
            run: "NicoReader/nicoreader".into(),
            dir: Default::default(),
        }
    }

    fn texts(d: &Drawn) -> Vec<String> {
        d.scene.layers.iter().flat_map(|l| l.texts.iter().map(|t| t.text.clone())).collect()
    }

    fn center(d: &Drawn, action: &Action) -> (f32, f32) {
        let [x, y, w, h] = d.spots.iter().find(|(_, a)| a == action).expect("a schermo").0;
        (x + w / 2.0, y + h / 2.0)
    }

    #[test]
    fn senza_app_si_invita_a_installarne_una() {
        let h = hub(Vec::new());
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(texts(&d).iter().any(|t| t.contains("NicoReader")));
        let install = Action::Install("nicoreader".into());
        let (x, y) = center(&d, &install);
        assert_eq!(d.hit(x, y), Some(install), "un clic installa");
        assert!(!d.spots.iter().any(|(_, a)| matches!(a, Action::Open(_))), "niente da aprire");
        // i dieci temi e le quattro grandezze
        assert_eq!(d.spots.iter().filter(|(_, a)| matches!(a, Action::Theme(_))).count(), 10);
        assert_eq!(d.spots.iter().filter(|(_, a)| matches!(a, Action::Size(_))).count(), 4);
        assert_eq!(d.hit(-5.0, -5.0), None);
    }

    #[test]
    fn un_app_installata_e_un_icona_che_si_apre() {
        let h = hub(vec![reader()]);
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        let open = Action::Open("nicoreader".into());
        let (x, y) = center(&d, &open);
        assert_eq!(d.hit(x, y), Some(open));
        assert!(d.spots.iter().any(|(_, a)| *a == Action::AskUninstall("nicoreader".into())));
        assert!(!d.spots.iter().any(|(_, a)| matches!(a, Action::Install(_))), "gia' installata");
    }

    #[test]
    fn la_pagina_scorre_e_gli_avvisi_passano() {
        let mut h = hub(vec![reader()]);
        let small = View { size: (800.0, 400.0), scale: 1.0 };
        let d = draw(&h, small, &mut Estimate, Instant::now());
        let max = d.max_scroll(small.size.1);
        assert!(max > 100.0, "l'aspetto sta sotto: {max}");
        // scorsa, tutto sale della stessa misura
        h.scroll = 50.0;
        let scrolled = draw(&h, small, &mut Estimate, Instant::now());
        let open = Action::Open("nicoreader".into());
        assert_eq!(center(&scrolled, &open).1, center(&d, &open).1 - 50.0);
        assert!((scrolled.height - d.height).abs() < 0.5, "l'altezza della pagina non cambia");
        let now = Instant::now();
        h.say("NicoReader installata".into(), now);
        assert_eq!(draw(&h, small, &mut Estimate, now).scene.layers.len(), 2, "l'avviso sopra");
        assert_eq!(draw(&h, small, &mut Estimate, now + std::time::Duration::from_secs(10)).scene.layers.len(), 1);
    }

    #[test]
    fn la_versione_nuova_di_nicohub() {
        let mut h = hub(Vec::new());
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(!d.spots.iter().any(|(_, a)| *a == Action::UpdateHub), "gia' l'ultima");
        h.hub_release("0.8.0", "0.7.1", HubWay::Replace { size: 4_000_000 });
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        let (x, y) = center(&d, &Action::UpdateHub);
        assert_eq!(d.hit(x, y), Some(Action::UpdateHub), "un clic aggiorna");
        assert!(texts(&d).iter().any(|t| t == "Aggiorna" || t == "Update"));
        assert!(texts(&d).iter().any(|t| t.contains("0.8.0")));
        assert!(h.start_hub_update(Instant::now()));
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(!d.spots.iter().any(|(_, a)| *a == Action::UpdateHub), "in corso: niente tasto");
        h.hub_failed("niente rete".into());
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(d.spots.iter().any(|(_, a)| *a == Action::UpdateHub), "si riprova");
        assert!(texts(&d).iter().any(|t| t.contains("niente rete")));
        // dove non si sostituisce: Scarica, poi Apri il pacchetto scaricato
        let mut h = hub(Vec::new());
        h.hub_release("0.8.0", "0.7.1", HubWay::Save { size: 4_500_000 });
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(texts(&d).iter().any(|t| t == "Scarica" || t == "Download"));
        assert!(h.start_hub_update(Instant::now()));
        h.hub_saved();
        let d = draw(&h, VIEW, &mut Estimate, Instant::now());
        assert!(texts(&d).iter().any(|t| t == "Apri" || t == "Open"));
        assert!(d.spots.iter().any(|(_, a)| *a == Action::UpdateHub), "si riapre");
    }

    #[test]
    fn l_icona_di_un_app() {
        assert_eq!(app_icon("libreria"), Icon::Shelf);
        assert_eq!(app_icon("video"), Icon::Film);
        assert_eq!(app_icon("sconosciuta"), Icon::Grid);
    }
}
