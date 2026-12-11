//! Le impostazioni: un foglio sul lato destro della finestra, come la scheda
//! accanto a un quadro. Le pagine restano visibili a sinistra, cosi'
//! luminosita', contrasto e gamma si vedono cambiare mentre li si regola.
//!
//! Quattro sezioni: Immagine, Lettura, Lente, Tasti. Come il resto
//! dell'interfaccia, qui si decide cosa sta dove e cosa fanno tasti e clic;
//! le scelte escono come [`Pref`] e le applica (e salva) l'app.

use std::cell::RefCell;
use std::collections::HashMap;

use fumetto_core::lingua::{italian, t};
use fumetto_core::{Settings, Theme, UI_SIZES};
use fumetto_render::{Align, Face, Layer, Measure, Rect, Text};

use crate::keys::{Bind, Combo, Keymap};
use crate::reader::Action;
use crate::ui::{Command, Handled, Icon, Key, Palette, alpha, caps, draw_icon, fade, fit, pal, radius, size};

mod draw;
mod rows;
#[cfg(test)]
mod tests;

/// Una scelta fatta nelle impostazioni.
#[derive(Clone, Debug, PartialEq)]
pub enum Pref {
    Brightness(i32),
    Contrast(i32),
    Gamma(i32),
    /// Luminosita', contrasto e gamma di serie.
    ResetImage,
    /// Le regolazioni dell'immagine solo per il volume aperto (o di nuovo
    /// quelle di tutti).
    VolumeImage(bool),
    Webtoon(bool),
    Trim(bool),
    Upscale(bool),
    Hud(bool),
    /// Chiedere a GitHub se c'e' una versione nuova.
    CheckUpdates(bool),
    /// Riaprire l'ultimo volume letto all'avvio.
    ResumeLast(bool),
    /// Secondi della presentazione.
    Slideshow(u32),
    LensZoom(f32),
    /// Il raggio della lente, in punti.
    LensSize(f32),
    /// Un tasto per un comando (tolto a chi l'aveva).
    Bind(Bind, Combo),
    /// Il comando resta senza tasti.
    Unbind(Bind),
    /// Tutti i tasti di serie.
    ResetKeys,
    /// L'aspetto dell'app.
    Theme(Theme),
    /// La grandezza dell'interfaccia, in percento.
    UiSize(u32),
    /// Il fondo attorno alle tavole prende il colore della pagina.
    Ambient(bool),
}

/// Cio' che il foglio mostra: le impostazioni, i tasti, e le regolazioni
/// dell'immagine di adesso (quelle del volume aperto, se ha le sue).
pub struct View<'a> {
    pub settings: &'a Settings,
    pub keys: &'a Keymap,
    /// Luminosita', contrasto, gamma.
    pub image: [i32; 3],
    /// Con un volume aperto: se ha regolazioni sue.
    pub volume: Option<bool>,
}

impl<'a> View<'a> {
    /// Senza volume aperto: le regolazioni di tutti.
    pub fn of(settings: &'a Settings, keys: &'a Keymap) -> View<'a> {
        View { settings, keys, image: [settings.brightness, settings.contrast, settings.gamma], volume: None }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Image,
    Reading,
    Lens,
    Keys,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Image, Tab::Reading, Tab::Lens, Tab::Keys];

    fn label(self) -> &'static str {
        match self {
            Tab::Image => t("Immagine", "Image"),
            Tab::Reading => t("Lettura", "Reading"),
            Tab::Lens => t("Lente", "Magnifier"),
            Tab::Keys => t("Tasti", "Keys"),
        }
    }
}

/// Le regolazioni che si fanno scorrendo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slider {
    Brightness,
    Contrast,
    Gamma,
    LensZoom,
    LensSize,
}

impl Slider {
    /// (minimo, massimo, passo di tastiera, dove comincia il riempimento)
    fn range(self) -> (f32, f32, f32, f32) {
        match self {
            Slider::Brightness | Slider::Contrast | Slider::Gamma => (-100.0, 100.0, 5.0, 0.0),
            Slider::LensZoom => (1.5, 6.0, 0.25, 1.5),
            Slider::LensSize => (80.0, 320.0, 10.0, 80.0),
        }
    }

    fn value(self, v: &View) -> f32 {
        let [brightness, contrast, gamma] = v.image;
        match self {
            Slider::Brightness => brightness as f32,
            Slider::Contrast => contrast as f32,
            Slider::Gamma => gamma as f32,
            Slider::LensZoom => v.settings.lens_zoom,
            Slider::LensSize => v.settings.lens_size,
        }
    }

    fn pref(self, v: f32) -> Pref {
        let (lo, hi, step, _) = self.range();
        let v = ((v / step).round() * step).clamp(lo, hi);
        match self {
            Slider::Brightness => Pref::Brightness(v as i32),
            Slider::Contrast => Pref::Contrast(v as i32),
            Slider::Gamma => Pref::Gamma(v as i32),
            Slider::LensZoom => Pref::LensZoom(v),
            Slider::LensSize => Pref::LensSize(v),
        }
    }

    fn shown(self, v: f32) -> String {
        match self {
            Slider::Brightness | Slider::Contrast | Slider::Gamma if v > 0.0 => format!("+{}", v as i32),
            Slider::Brightness | Slider::Contrast | Slider::Gamma => format!("{}", v as i32),
            Slider::LensZoom => {
                let s = format!("{v:.2}");
                let s = s.trim_end_matches('0').trim_end_matches('.');
                let s = if italian() { s.replace('.', ",") } else { s.to_owned() };
                format!("{s}\u{00d7}")
            }
            Slider::LensSize => format!("{}", v as i32),
        }
    }
}

/// Una riga del foglio.
#[derive(Clone, Debug)]
enum Row {
    Head(&'static str),
    Slider {
        label: &'static str,
        which: Slider,
    },
    Toggle {
        label: &'static str,
        on: bool,
        pref: Pref,
    },
    Stepper {
        label: &'static str,
        value: String,
        less: Pref,
        more: Pref,
    },
    Button {
        label: &'static str,
        pref: Pref,
    },
    Key {
        bind: Bind,
        keys: Vec<String>,
    },
    Note(&'static str),
    /// Poche voci una accanto all'altra sotto il nome, una scelta: il clic
    /// su una manda `pick` con il suo posto.
    Choice {
        label: &'static str,
        options: Vec<String>,
        chosen: usize,
        pick: fn(usize) -> Pref,
    },
    /// I temi, uno accanto all'altro: un campione per ognuno; se ne vedono
    /// [`SHOWN`], gli altri si raggiungono con la barra sotto.
    Themes {
        current: Theme,
    },
}

impl Row {
    /// L'altezza in punti; di una nota, con le sue `lines` righe.
    fn height(&self, lines: usize) -> f32 {
        match self {
            Row::Head(_) => 44.0,
            Row::Slider { .. } => 66.0,
            Row::Toggle { .. } | Row::Stepper { .. } | Row::Button { .. } => 46.0,
            Row::Key { .. } => 38.0,
            Row::Note(_) => 40.0 + NOTE_LINE * lines.saturating_sub(1) as f32,
            Row::Choice { .. } => 78.0,
            Row::Themes { .. } => 140.0,
        }
    }

    fn selectable(&self) -> bool {
        !matches!(self, Row::Head(_) | Row::Note(_))
    }
}

/// Cio' che sta sotto il mouse.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Tab(Tab),
    Close,
    Row(usize),
    /// Il meno e il piu' di una riga a passi.
    Less(usize),
    More(usize),
    /// Il campione di un tema, nella sua riga.
    Swatch(usize, Theme),
    /// La barra sotto i temi: la maniglia, o la pista fuori di essa.
    ThemeThumb(usize),
    ThemeTrack(usize),
    /// Una voce (la seconda: il suo posto) di una riga a scelta.
    Pick(usize, usize),
}

const WIDTH: f32 = 440.0;
/// Da una riga all'altra di una nota, in punti.
const NOTE_LINE: f32 = 16.0;
/// Dove cominciano le righe, sotto titolo e sezioni.
const HEADER: f32 = 124.0;
/// Quanti campioni dei temi si vedono insieme.
const SHOWN: usize = 4;
/// Il primo campione che si vede, con la riga dei temi scorsa fino in fondo.
const LAST_FIRST: usize = Theme::ALL.len() - SHOWN;
/// La barra per scorrere i temi, dalla cima della loro riga, in punti.
const THEME_BAR: f32 = 126.0;

/// Le misure del foglio per questa finestra.
struct Geo {
    s: f32,
    view: (f32, f32),
    x: f32,
    w: f32,
    pad: f32,
}

impl Geo {
    fn new(view: (f32, f32), s: f32) -> Geo {
        let w = (WIDTH * s).min(view.0).round();
        Geo { s, view, x: (view.0 - w).round(), w, pad: (32.0 * s).round() }
    }

    /// La pista di una regolazione: (x, larghezza, y).
    fn track(&self, top: f32) -> (f32, f32, f32) {
        (self.x + self.pad, self.w - 2.0 * self.pad, (top + 48.0 * self.s).round())
    }

    /// Il bordo destro del contenuto.
    fn right(&self) -> f32 {
        self.x + self.w - self.pad
    }

    fn tab_x(&self, i: usize) -> (f32, f32) {
        let tw = (self.w - 2.0 * self.pad) / Tab::ALL.len() as f32;
        (self.x + self.pad + i as f32 * tw, tw)
    }

    /// I posti dei campioni nella riga dei temi con la cima in `top`: x, y,
    /// larghezza, altezza di ognuno, da sinistra.
    fn swatches(&self, top: f32) -> [[f32; 4]; SHOWN] {
        let s = self.s;
        let gap = (10.0 * s).round();
        let n = SHOWN as f32;
        let w = ((self.w - 2.0 * self.pad - (n - 1.0) * gap) / n).floor();
        let (y, h) = ((top + 42.0 * s).round(), (48.0 * s).round());
        std::array::from_fn(|i| [self.x + self.pad + i as f32 * (w + gap), y, w, h])
    }

    /// Le voci di una riga a scelta con la cima in `top`: x, y, larghezza,
    /// altezza di ognuna, da sinistra, su tutta la larghezza del foglio.
    fn options(&self, top: f32, n: usize) -> Vec<[f32; 4]> {
        let s = self.s;
        let gap = (6.0 * s).round();
        let k = n.max(1) as f32;
        let w = ((self.w - 2.0 * self.pad - (k - 1.0) * gap) / k).floor();
        let (y, h) = ((top + 38.0 * s).round(), (30.0 * s).round());
        (0..n).map(|i| [self.x + self.pad + i as f32 * (w + gap), y, w, h]).collect()
    }

    /// La pista della barra sotto i temi: x, larghezza, y, altezza.
    fn theme_track(&self, top: f32) -> [f32; 4] {
        let h = (4.0 * self.s).round().max(2.0);
        [self.x + self.pad, self.w - 2.0 * self.pad, (top + THEME_BAR * self.s).round(), h]
    }

    /// La maniglia della barra, con `first` il primo tema che si vede: x e
    /// larghezza. La pista e' divisa in un tratto per tema e la maniglia
    /// copre i tratti dei temi a schermo.
    fn theme_thumb(&self, top: f32, first: usize) -> (f32, f32) {
        let [tx, tw, ..] = self.theme_track(top);
        let each = tw / Theme::ALL.len() as f32;
        ((tx + first as f32 * each).round(), (SHOWN as f32 * each).round())
    }
}

/// Dove sta un tema in `Theme::ALL`.
fn theme_index(theme: Theme) -> usize {
    Theme::ALL.iter().position(|&t| t == theme).unwrap_or(0)
}

/// Il primo campione che si vede, spostato quanto basta (e non di piu')
/// perche' si veda anche il tema `k`.
fn reveal(first: usize, k: usize) -> usize {
    first.clamp((k + 1).saturating_sub(SHOWN), k).min(LAST_FIRST)
}

/// Il nome di un tema.
fn theme_name(theme: Theme) -> &'static str {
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

#[derive(Default)]
pub struct Prefs {
    tab: Tab,
    scroll: f32,
    hover: Option<Hit>,
    /// La riga scelta con la tastiera.
    selected: Option<usize>,
    /// Aspetta il tasto nuovo per questo comando.
    capture: Option<Bind>,
    /// La regolazione che si sta trascinando.
    drag: Option<Slider>,
    /// Il primo tema che si vede nella riga dei campioni; finche' non la si
    /// scorre, quanto basta per vedere quello scelto.
    themes_from: Option<usize>,
    /// Si trascina la maniglia della barra dei temi: il punto dove la si e'
    /// presa, in pixel dal suo bordo sinistro.
    theme_grab: Option<f32>,
    /// Quante righe prende ogni nota, misurate disegnando: le note di una
    /// riga non lasciano il vuoto di due. Finche' non si e' disegnato, due.
    note_lines: RefCell<HashMap<&'static str, usize>>,
}

impl Prefs {
    pub fn open(tab: Tab) -> Prefs {
        Prefs { tab, ..Prefs::default() }
    }

    /// Il comando che aspetta un tasto nuovo.
    pub fn capturing(&self) -> Option<Bind> {
        self.capture
    }

    /// E' arrivato il tasto (o `None`: Esc, si lascia com'era; il tasto
    /// cancella toglie quello che c'era lo decide l'app).
    pub fn captured(&mut self, combo: Option<Combo>) -> Option<Command> {
        let bind = self.capture.take()?;
        combo.map(|c| Command::Pref(Pref::Bind(bind, c)))
    }

    pub fn unbind_captured(&mut self) -> Option<Command> {
        self.capture.take().map(|b| Command::Pref(Pref::Unbind(b)))
    }

    /// Il foglio copre questo punto (i clic li' sono suoi).
    pub fn covers(view: (f32, f32), s: f32, x: f32) -> bool {
        x >= Geo::new(view, s).x
    }

    /// Il primo tema che si vede nella riga dei campioni.
    fn first_theme(&self, current: Theme) -> usize {
        self.themes_from.unwrap_or_else(|| reveal(0, theme_index(current)))
    }

    /// Porta la maniglia della barra dei temi con il bordo sinistro in `x`;
    /// i campioni scorrono a temi interi, al piu' vicino.
    fn scroll_themes(&mut self, g: &Geo, x: f32) {
        let [tx, tw, ..] = g.theme_track(0.0);
        let each = tw / Theme::ALL.len() as f32;
        self.themes_from = Some(((x - tx) / each).round().clamp(0.0, LAST_FIRST as f32) as usize);
    }

    /// L'altezza di una riga, in punti (di una nota, con le righe misurate).
    fn row_h(&self, row: &Row) -> f32 {
        let lines = match row {
            Row::Note(text) => self.note_lines.borrow().get(text).copied().unwrap_or(2),
            _ => 1,
        };
        row.height(lines)
    }

    /// La cima di ogni riga, in pixel della finestra (gia' scorse).
    fn tops(&self, rows: &[Row], g: &Geo) -> Vec<f32> {
        let mut at = HEADER * g.s - self.scroll;
        rows.iter()
            .map(|r| {
                let top = at;
                at += self.row_h(r) * g.s;
                top
            })
            .collect()
    }

    fn max_scroll(&self, rows: &[Row], g: &Geo) -> f32 {
        let content: f32 = rows.iter().map(|r| self.row_h(r)).sum::<f32>() * g.s;
        (content + 40.0 * g.s - (g.view.1 - HEADER * g.s)).max(0.0)
    }

    fn hit(&self, rows: &[Row], g: &Geo, x: f32, y: f32) -> Option<Hit> {
        if x < g.x {
            return None;
        }
        let s = g.s;
        let close_x = g.x + g.w - g.pad - 30.0 * s;
        if y < HEADER * s {
            if x >= close_x - 8.0 * s && y < 70.0 * s {
                return Some(Hit::Close);
            }
            let tab = (0..Tab::ALL.len()).find(|&i| {
                let (tx, tw) = g.tab_x(i);
                x >= tx && x < tx + tw && (72.0 * s..HEADER * s).contains(&y)
            });
            return tab.map(|i| Hit::Tab(Tab::ALL[i]));
        }
        let tops = self.tops(rows, g);
        let i = tops.iter().zip(rows).position(|(&top, r)| y >= top && y < top + self.row_h(r) * s)?;
        if let Row::Stepper { .. } = rows[i] {
            let right = g.x + g.w - g.pad;
            if x >= right - 28.0 * s {
                return Some(Hit::More(i));
            }
            if x >= right - 110.0 * s && x < right - 76.0 * s {
                return Some(Hit::Less(i));
            }
        }
        if let Row::Choice { options, .. } = &rows[i] {
            let found = g
                .options(tops[i], options.len())
                .iter()
                .position(|&[ox, oy, ow, oh]| x >= ox && x < ox + ow && y >= oy - 4.0 * s && y < oy + oh + 4.0 * s);
            if let Some(k) = found {
                return Some(Hit::Pick(i, k));
            }
        }
        if let Row::Themes { current } = rows[i] {
            let first = self.first_theme(current);
            let [tx, tw, ty, _] = g.theme_track(tops[i]);
            if y >= ty - 10.0 * s {
                if x >= tx && x < tx + tw {
                    let (mx, mw) = g.theme_thumb(tops[i], first);
                    return Some(if x >= mx && x < mx + mw { Hit::ThemeThumb(i) } else { Hit::ThemeTrack(i) });
                }
            } else if let Some(k) = g.swatches(tops[i]).iter().position(|&[sx, _, sw, _]| x >= sx && x < sx + sw) {
                return Some(Hit::Swatch(i, Theme::ALL[first + k]));
            }
        }
        rows[i].selectable().then_some(Hit::Row(i))
    }

    pub fn motion(&mut self, v: &View, view: (f32, f32), s: f32, x: f32, y: f32) -> bool {
        let g = Geo::new(view, s);
        let hover = self.hit(&self.rows(v), &g, x, y);
        let changed = hover != self.hover;
        self.hover = hover;
        changed
    }

    /// Il tasto del mouse premuto: su una regolazione, la sposta subito (e
    /// comincia a trascinarla); sulla barra dei temi, prende la maniglia (o
    /// la porta li', se si e' premuto sulla pista).
    pub fn press(&mut self, v: &View, view: (f32, f32), s: f32, x: f32, y: f32) -> Handled {
        let g = Geo::new(view, s);
        let rows = self.rows(v);
        match self.hit(&rows, &g, x, y) {
            Some(Hit::Row(i)) => {
                let Row::Slider { which, .. } = rows[i] else { return Handled::No };
                self.drag = Some(which);
                self.selected = Some(i);
                Handled::Yes(self.slide(&g, &rows, i, x))
            }
            Some(hit @ (Hit::ThemeThumb(i) | Hit::ThemeTrack(i))) => {
                let Row::Themes { current } = rows[i] else { return Handled::No };
                let (mx, mw) = g.theme_thumb(0.0, self.first_theme(current));
                // presa, la maniglia resta sotto il mouse dove la si e' presa;
                // dalla pista, ci arriva con il centro
                let grab = if hit == Hit::ThemeThumb(i) { x - mx } else { mw / 2.0 };
                self.theme_grab = Some(grab);
                self.scroll_themes(&g, x - grab);
                Handled::Yes(None)
            }
            _ => Handled::No,
        }
    }

    /// Il mouse si muove con il tasto premuto.
    pub fn drag(&mut self, v: &View, view: (f32, f32), s: f32, x: f32) -> Handled {
        let g = Geo::new(view, s);
        if let Some(grab) = self.theme_grab {
            self.scroll_themes(&g, x - grab);
            return Handled::Yes(None);
        }
        let Some(which) = self.drag else { return Handled::No };
        let rows = self.rows(v);
        match rows.iter().position(|r| matches!(r, Row::Slider { which: w, .. } if *w == which)) {
            Some(i) => Handled::Yes(self.slide(&g, &rows, i, x)),
            None => Handled::No,
        }
    }

    fn slide(&self, g: &Geo, rows: &[Row], i: usize, x: f32) -> Option<Command> {
        let Row::Slider { which, .. } = rows[i] else { return None };
        let (tx, tw, _) = g.track(0.0);
        let (lo, hi, _, _) = which.range();
        let f = ((x - tx) / tw).clamp(0.0, 1.0);
        Some(Command::Pref(which.pref(lo + f * (hi - lo))))
    }

    /// Il tasto rilasciato: un clic, se non si stava trascinando (una
    /// regolazione o la barra dei temi finisce dove la si lascia).
    pub fn click(&mut self, v: &View, view: (f32, f32), s: f32, x: f32, y: f32) -> Handled {
        let g = Geo::new(view, s);
        let rows = self.rows(v);
        let (slider, themes) = (self.drag.take(), self.theme_grab.take());
        if slider.is_some() || themes.is_some() {
            return Handled::Yes(None);
        }
        let cmd = match self.hit(&rows, &g, x, y) {
            Some(Hit::Close) => Some(Command::Act(Action::ToggleSettings)),
            Some(Hit::Tab(tab)) => {
                self.switch(tab);
                None
            }
            Some(Hit::Less(i)) => match &rows[i] {
                Row::Stepper { less, .. } => Some(Command::Pref(less.clone())),
                _ => None,
            },
            Some(Hit::More(i)) => match &rows[i] {
                Row::Stepper { more, .. } => Some(Command::Pref(more.clone())),
                _ => None,
            },
            Some(Hit::Swatch(i, theme)) => {
                self.selected = Some(i);
                Some(Command::Pref(Pref::Theme(theme)))
            }
            Some(Hit::Pick(i, k)) => match &rows[i] {
                Row::Choice { chosen, pick, .. } => {
                    self.selected = Some(i);
                    (k != *chosen).then(|| Command::Pref(pick(k)))
                }
                _ => None,
            },
            Some(Hit::Row(i)) => {
                self.selected = Some(i);
                self.choose(&rows[i])
            }
            _ => None,
        };
        Handled::Yes(cmd)
    }

    /// Invio (o un clic) su una riga.
    fn choose(&mut self, row: &Row) -> Option<Command> {
        match row {
            Row::Toggle { pref, .. } | Row::Button { pref, .. } => Some(Command::Pref(pref.clone())),
            Row::Key { bind, .. } => {
                self.capture = Some(*bind);
                None
            }
            _ => None,
        }
    }

    fn switch(&mut self, tab: Tab) {
        *self = Prefs { tab, ..Prefs::default() };
    }

    pub fn wheel(&mut self, v: &View, view: (f32, f32), s: f32, pixels: f32) {
        let g = Geo::new(view, s);
        let rows = self.rows(v);
        self.scroll = (self.scroll + pixels).clamp(0.0, self.max_scroll(&rows, &g));
    }

    pub fn key(&mut self, key: Key, v: &View, view: (f32, f32), s: f32) -> Handled {
        let g = Geo::new(view, s);
        let rows = self.rows(v);
        let choosable: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].selectable()).collect();
        let at = self.selected.and_then(|sel| choosable.iter().position(|&i| i == sel));
        let step_tab = |d: isize| {
            let i = Tab::ALL.iter().position(|&x| x == self.tab).unwrap_or(0) as isize;
            Tab::ALL[(i + d).rem_euclid(Tab::ALL.len() as isize) as usize]
        };
        let cmd = match key {
            Key::Down | Key::Up if !choosable.is_empty() => {
                let n = choosable.len() as isize;
                let d = if key == Key::Down { 1 } else { -1 };
                let next = at.map_or(if d > 0 { 0 } else { n - 1 }, |a| (a as isize + d).clamp(0, n - 1));
                self.selected = Some(choosable[next as usize]);
                None
            }
            Key::PageDown => {
                self.switch(step_tab(1));
                None
            }
            Key::PageUp => {
                self.switch(step_tab(-1));
                None
            }
            Key::Left | Key::Right => {
                let more = key == Key::Right;
                match self.selected.map(|i| &rows[i]) {
                    Some(Row::Slider { which, .. }) => {
                        let (_, _, step, _) = which.range();
                        let v = which.value(v) + if more { step } else { -step };
                        Some(Command::Pref(which.pref(v)))
                    }
                    Some(Row::Stepper { less, more: plus, .. }) => {
                        Some(Command::Pref(if more { plus.clone() } else { less.clone() }))
                    }
                    Some(Row::Toggle { on, pref, .. }) if *on != more => Some(Command::Pref(pref.clone())),
                    Some(Row::Choice { options, chosen, pick, .. }) => {
                        let next = if more { (chosen + 1).min(options.len() - 1) } else { chosen.saturating_sub(1) };
                        (next != *chosen).then(|| Command::Pref(pick(next)))
                    }
                    Some(Row::Themes { current }) => {
                        let at = theme_index(*current);
                        let next = if more { (at + 1).min(Theme::ALL.len() - 1) } else { at.saturating_sub(1) };
                        // il tema nuovo si vede sempre: la riga scorre quanto basta
                        self.themes_from = Some(reveal(self.first_theme(*current), next));
                        (next != at).then(|| Command::Pref(Pref::Theme(Theme::ALL[next])))
                    }
                    _ => None,
                }
            }
            Key::Enter => {
                let row = self.selected.map(|i| rows[i].clone());
                row.and_then(|r| self.choose(&r))
            }
            Key::Escape => Some(Command::Act(Action::ToggleSettings)),
            _ => None,
        };
        self.reveal_selected(&rows, &g);
        Handled::Yes(cmd)
    }

    /// La riga scelta con la tastiera si porta tutta a schermo.
    fn reveal_selected(&mut self, rows: &[Row], g: &Geo) {
        let Some(i) = self.selected else { return };
        let top = self.tops(rows, g)[i];
        let h = self.row_h(&rows[i]) * g.s;
        let (lo, hi) = (HEADER * g.s, g.view.1 - 16.0 * g.s);
        let delta = if top < lo {
            top - lo
        } else if top + h > hi {
            top + h - hi
        } else {
            0.0
        };
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll(rows, g));
    }
}
