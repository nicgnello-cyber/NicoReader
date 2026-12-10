//! I moduli da scrivere: aggiungere un server alla libreria (Komga, Kavita:
//! indirizzo, nome e password; Invio prova il collegamento, il server entra
//! nella libreria solo se risponde), la password di un PDF protetto, i dati
//! di un volume corretti a mano, il nome nuovo di un tag.

use std::path::PathBuf;

use super::*;
use fumetto_core::edits::VolumeEdit;
use fumetto_core::library::GroupKind;
use fumetto_core::remote::Server;

use crate::shelf::kind_label;

/// Quanto puo' essere lungo un campo: un indirizzo con la chiave di Kavita
/// sta largo dentro.
const MAX_FIELD: usize = 2000;

pub(crate) struct Form {
    purpose: Purpose,
    /// I campi scritti: quanti ne usa lo scopo (`Purpose::fields`).
    fields: [String; 3],
    focus: usize,
    /// Si sta provando il collegamento (o salvando): si aspetta.
    busy: bool,
    /// Cosa e' andato storto l'ultima volta.
    error: Option<String>,
}

/// A che serve il modulo.
enum Purpose {
    /// Un server: indirizzo, nome, password.
    Server,
    /// La password di un PDF: il volume e il suo titolo.
    Pdf(PathBuf, String),
    /// I dati di un volume: titolo, serie e numero nei campi, piu' il verso.
    Volume(VolumeData),
    /// Un tag da rinominare in tutta la libreria: la categoria, il nome di adesso.
    Rename(GroupKind, String),
    /// Il nome di una ricerca da salvare.
    SaveSearch(String),
}

impl Purpose {
    /// Quanti campi da scrivere.
    fn fields(&self) -> usize {
        match self {
            Purpose::Pdf(..) | Purpose::Rename(..) | Purpose::SaveSearch(_) => 1,
            Purpose::Server | Purpose::Volume(_) => 3,
        }
    }
}

/// Il volume di cui si correggono i dati.
pub(super) struct VolumeData {
    pub path: PathBuf,
    /// Il nome del file, in testa al modulo.
    pub name: String,
    /// I campi come erano all'apertura: si salva solo cio' che cambia.
    pub initial: [String; 3],
    /// Le correzioni che c'erano gia'.
    pub existing: VolumeEdit,
    /// Il verso scelto: `None` come dice il file.
    pub right_to_left: Option<bool>,
}

/// La riga del verso, dopo i tre campi.
const DIRECTION: usize = 3;

/// Cosa fa un tasto nel modulo.
pub(super) enum Outcome {
    Stay,
    Close,
    Submit(Command),
}

impl Form {
    fn with(purpose: Purpose, fields: [String; 3]) -> Form {
        Form { purpose, fields, focus: 0, busy: false, error: None }
    }

    /// Un server da aggiungere alla libreria.
    pub(super) fn server() -> Form {
        Form::with(Purpose::Server, Default::default())
    }

    /// Il nome nuovo di un tag, a partire da quello di adesso.
    pub(super) fn rename(kind: GroupKind, name: String) -> Form {
        Form::with(Purpose::Rename(kind, name.clone()), [name, String::new(), String::new()])
    }

    /// Il nome di una ricerca da salvare: di partenza, la ricerca stessa.
    pub(super) fn save_search(query: String) -> Form {
        Form::with(Purpose::SaveSearch(query.clone()), [query, String::new(), String::new()])
    }

    /// I dati di un volume da correggere, con i valori di adesso nei campi.
    pub(super) fn volume(data: VolumeData) -> Form {
        let fields = data.initial.clone();
        Form::with(Purpose::Volume(data), fields)
    }

    /// La password per aprire un PDF protetto.
    pub(super) fn pdf(path: PathBuf, title: String) -> Form {
        Form::with(Purpose::Pdf(path, title), Default::default())
    }

    /// E' la richiesta della password di un PDF.
    pub(super) fn is_pdf(&self) -> bool {
        matches!(self.purpose, Purpose::Pdf(..))
    }

    /// Quanti campi da scrivere ha il modulo.
    fn count(&self) -> usize {
        self.purpose.fields()
    }

    /// Quante righe si scelgono con Tab: i campi, e il verso per un volume.
    fn rows(&self) -> usize {
        self.count() + usize::from(matches!(self.purpose, Purpose::Volume(_)))
    }

    /// Il campo si scrive a pallini: le password.
    fn masked(&self, i: usize) -> bool {
        matches!(self.purpose, Purpose::Server | Purpose::Pdf(..)) && i == self.count() - 1
    }

    /// Il verso dopo (o prima): come il file, da sinistra, da destra.
    fn turn_direction(&mut self, forward: bool) {
        let Purpose::Volume(v) = &mut self.purpose else { return };
        const ORDER: [Option<bool>; 3] = [None, Some(false), Some(true)];
        let k = ORDER.iter().position(|d| *d == v.right_to_left).unwrap_or(0);
        v.right_to_left = ORDER[(k + if forward { 1 } else { 2 }) % 3];
    }

    pub(super) fn key(&mut self, key: Key) -> Outcome {
        if key == Key::Escape {
            return Outcome::Close;
        }
        if self.busy {
            return Outcome::Stay;
        }
        if self.focus == DIRECTION {
            match key {
                Key::Left | Key::Right | Key::Char(' ') => {
                    self.turn_direction(key != Key::Left);
                    return Outcome::Stay;
                }
                Key::Char(_) | Key::Digit(_) | Key::Backspace => return Outcome::Stay,
                _ => {}
            }
        }
        match key {
            Key::Char(c) => self.type_text(&c.to_string()),
            Key::Digit(d) => self.type_text(&d.to_string()),
            Key::Backspace => {
                self.fields[self.focus].pop();
            }
            Key::Tab | Key::Down => self.focus = (self.focus + 1) % self.rows(),
            Key::Up => self.focus = (self.focus + self.rows() - 1) % self.rows(),
            Key::Enter => return self.submit(),
            _ => {}
        }
        Outcome::Stay
    }

    /// Testo scritto o incollato, nel campo scelto (senza a capo).
    pub(super) fn type_text(&mut self, text: &str) {
        if self.busy || self.focus >= self.count() {
            return;
        }
        let field = &mut self.fields[self.focus];
        for c in text.chars().filter(|c| !c.is_control()) {
            if field.len() < MAX_FIELD {
                field.push(c);
            }
        }
        self.error = None;
    }

    fn submit(&mut self) -> Outcome {
        let submitted = match &self.purpose {
            Purpose::Volume(v) => self.save_volume(v),
            Purpose::Rename(kind, old) => {
                let new = self.fields[0].trim();
                if new.is_empty() {
                    Err(t("Manca il nome nuovo.", "The new name is missing."))
                } else if new == old {
                    return Outcome::Close;
                } else {
                    Ok(Command::RenameTag(*kind, old.clone(), new.to_owned()))
                }
            }
            Purpose::SaveSearch(query) => {
                let name = self.fields[0].trim();
                if name.is_empty() {
                    Err(t("Manca il nome.", "The name is missing."))
                } else {
                    Ok(Command::SaveSearch(name.to_owned(), query.clone()))
                }
            }
            Purpose::Pdf(path, _) => {
                if self.fields[0].is_empty() {
                    return Outcome::Stay;
                }
                Ok(Command::OpenWithPassword(path.clone(), self.fields[0].clone()))
            }
            Purpose::Server => {
                let url = self.fields[0].trim();
                if url.is_empty() {
                    self.focus = 0;
                    Err(t("Manca l’indirizzo del server.", "The server address is missing."))
                } else {
                    // "casa:25600" vale "http://casa:25600"
                    let url = if url.contains("://") { url.to_owned() } else { format!("http://{url}") };
                    let (user, password) = (self.fields[1].trim().to_owned(), self.fields[2].clone());
                    Ok(Command::AddServer(Server { url, user, password }))
                }
            }
        };
        match submitted {
            Ok(command) => {
                self.busy = true;
                self.error = None;
                Outcome::Submit(command)
            }
            Err(error) => {
                self.error = Some(error.into());
                // il numero sbagliato di un volume: ci si torna
                if matches!(self.purpose, Purpose::Volume(_)) {
                    self.focus = 2;
                }
                Outcome::Stay
            }
        }
    }

    /// Le correzioni ai dati del volume: si cambia solo cio' che si e'
    /// toccato, il resto resta com'era.
    fn save_volume(&self, v: &VolumeData) -> Result<Command, &'static str> {
        let [title, series, number] = &self.fields;
        let number = number.trim();
        let parsed = if number.is_empty() { Some(None) } else { number.parse::<u32>().ok().map(Some) };
        let parsed = parsed.ok_or(t("Il numero dev’essere un numero intero.", "The number must be a whole number."))?;
        let mut edit = v.existing.clone();
        if *title != v.initial[0] {
            // il titolo vuoto: torna quello del file
            edit.title = Some(title.trim().to_owned()).filter(|t| !t.is_empty());
        }
        if *series != v.initial[1] {
            edit.series = Some(series.trim().to_owned());
        }
        if self.fields[2] != v.initial[2] {
            edit.number = Some(parsed);
        }
        edit.right_to_left = v.right_to_left;
        Ok(Command::SaveVolume(v.path.clone(), edit))
    }

    /// La prova del collegamento e' andata male: si dice perche', e si puo'
    /// correggere.
    pub(super) fn failed(&mut self, error: String) {
        self.busy = false;
        self.error = Some(error);
        // la password sbagliata si riscrive da capo
        if self.is_pdf() {
            self.fields[0].clear();
        }
    }

    /// Un clic: sceglie il campo sotto il mouse.
    pub(super) fn click(&mut self, ctx: &Context, x: f32, y: f32) {
        let (x0, w, ys) = geo(ctx);
        let s = ctx.scale;
        if let Some(i) = ys[..self.rows()].iter().position(|&fy| y > fy - 44.0 * s && y < fy + 12.0 * s)
            && x >= x0
            && x <= x0 + w
            && !self.busy
        {
            // un clic sul verso gia' scelto lo cambia (si sceglie anche col dito)
            if i == DIRECTION && self.focus == DIRECTION {
                self.turn_direction(true);
            }
            self.focus = i;
        }
    }

    pub(super) fn layer(&self, ctx: &Context, m: &mut dyn Measure) -> Layer {
        let s = ctx.scale;
        let (vw, vh) = ctx.view;
        let (x0, w, ys) = geo(ctx);
        let mut l = Layer::default();
        // quasi pieno: a 0,96 le copertine dietro si vedevano ancora sotto i campi
        l.rects.push(Rect::new(0.0, 0.0, vw, vh, alpha(pal().ground, 0.99)));
        let top = ys[0] - 178.0 * s;
        let (kind, title, help) = self.heading();
        l.texts.push(caps(kind, size::LABEL * s, pal().muted).on_baseline(x0, top));
        l.texts.push(
            fit(m, Text::new(title, Face::Serif, size::DISPLAY * s, pal().ink), w).on_baseline(x0, top + 46.0 * s),
        );
        for (k, line) in help.into_iter().enumerate() {
            let text = Text::new(line, Face::Sans, size::BODY * s, pal().muted);
            l.texts.push(fit(m, text, w).on_baseline(x0, top + (78.0 + 20.0 * k as f32) * s));
        }
        for ((i, &y), label) in ys[..self.count()].iter().enumerate().zip(self.labels()) {
            self.draw_field(&mut l, (x0, w, y), label, i, s, m);
        }
        if let Purpose::Volume(v) = &self.purpose {
            self.draw_direction(&mut l, (x0, w, ys[DIRECTION]), v.right_to_left, s);
        }
        let (line, color) = self.status();
        let below = ys[self.rows() - 1] + 50.0 * s;
        l.texts.push(fit(m, Text::new(line, Face::Sans, size::SMALL * s, color), w).on_baseline(x0, below));
        l
    }

    /// In testa: che modulo e', il suo titolo, due righe di aiuto.
    fn heading(&self) -> (&'static str, &str, [&'static str; 2]) {
        match &self.purpose {
            Purpose::Rename(_, name) => (
                t("Rinomina il tag", "Rename the tag"),
                name,
                [
                    t(
                        "Il nome nuovo vale su tutti i volumi che hanno il tag.",
                        "The new name applies to every volume with the tag.",
                    ),
                    t(
                        "Se un tag con quel nome c’\u{e8} gi\u{e0}, i due diventano uno.",
                        "If a tag with that name already exists, the two become one.",
                    ),
                ],
            ),
            Purpose::Volume(v) => (
                t("Dati del volume", "Volume details"),
                &v.name,
                [
                    t(
                        "Le correzioni restano in NicoReader: il file non cambia.",
                        "Changes stay in NicoReader: the file isn’t touched.",
                    ),
                    t(
                        "Senza serie \u{e8} un volume unico; il titolo vuoto torna quello del file.",
                        "No series makes it a standalone volume; an empty title goes back to the file’s.",
                    ),
                ],
            ),
            Purpose::SaveSearch(query) => (
                t("Salva la ricerca", "Save the search"),
                query,
                [
                    t(
                        "Con un nome, sta fra i tag: un clic la rifà con i volumi di quel momento.",
                        "With a name, it sits among the tags: a click runs it again on the volumes of the moment.",
                    ),
                    t("Un nome già usato la sostituisce.", "A name already in use replaces that search."),
                ],
            ),
            Purpose::Pdf(_, title) => (
                t("PDF protetto", "Protected PDF"),
                title,
                [
                    t("Per aprirlo serve la sua password.", "It needs its password to open."),
                    t(
                        "Su Windows e macOS resta nel portachiavi; su Linux si chiede a ogni avvio.",
                        "Windows and macOS keep it in the keychain; on Linux it is asked at each launch.",
                    ),
                ],
            ),
            Purpose::Server => (
                t("Aggiungi un server", "Add a server"),
                t("Un server OPDS", "An OPDS server"),
                [
                    t(
                        "Komga: l’indirizzo del server (http://casa:25600), con nome e password.",
                        "Komga: the server address (http://home:25600), with user name and password.",
                    ),
                    t(
                        "Kavita: il link OPDS che c’\u{e8} nelle impostazioni dell’utente; nome e password non servono.",
                        "Kavita: the OPDS link from the user settings; no user name or password needed.",
                    ),
                ],
            ),
        }
    }

    /// I nomi dei campi.
    fn labels(&self) -> Vec<&'static str> {
        match &self.purpose {
            Purpose::Rename(kind, _) => vec![kind_label(*kind, false)],
            Purpose::SaveSearch(_) => vec![t("Nome", "Name")],
            Purpose::Pdf(..) => vec![t("Password", "Password")],
            Purpose::Volume(_) => vec![t("Titolo", "Title"), t("Serie", "Series"), t("Numero", "Number")],
            Purpose::Server => vec![t("Indirizzo", "Address"), t("Nome", "User name"), t("Password", "Password")],
        }
    }

    /// Un campo, con la linea di base in `y`: il nome, il testo (a pallini
    /// per una password; se e' lungo, la fine), la riga sotto, e il cursore
    /// se e' il campo scelto.
    fn draw_field(
        &self, l: &mut Layer, (x0, w, y): (f32, f32, f32), label: &str, i: usize, s: f32, m: &mut dyn Measure,
    ) {
        let focused = i == self.focus && !self.busy;
        l.texts.push(
            caps(label, size::MICRO * s, if focused { pal().ink } else { pal().muted }).on_baseline(x0, y - 30.0 * s),
        );
        let field = &self.fields[i];
        let shown = if self.masked(i) { "\u{2022}".repeat(field.chars().count()) } else { field.clone() };
        let text = Text::new(tail(m, &shown, size::INPUT * s, w - 12.0 * s), Face::Sans, size::INPUT * s, pal().ink);
        let tw = m.width(&text);
        l.texts.push(text.on_baseline(x0, y));
        underline(l, (x0, w, y), focused, s);
        if focused {
            let h = (20.0 * s).round();
            l.rects.push(Rect::new(
                (x0 + tw + 2.0 * s).round(),
                (y - h + 4.0 * s).round(),
                s.round().max(1.0),
                h,
                pal().accent,
            ));
        }
    }

    /// La riga del verso di lettura: si cambia con le frecce.
    fn draw_direction(&self, l: &mut Layer, (x0, w, y): (f32, f32, f32), right_to_left: Option<bool>, s: f32) {
        let focused = self.focus == DIRECTION && !self.busy;
        let label = caps(
            t("Verso di lettura", "Reading direction"),
            size::MICRO * s,
            if focused { pal().ink } else { pal().muted },
        );
        l.texts.push(label.on_baseline(x0, y - 30.0 * s));
        let value = match right_to_left {
            None => t("Come dice il file", "As the file says"),
            Some(false) => t("Da sinistra a destra", "Left to right"),
            Some(true) => t("Da destra a sinistra (manga)", "Right to left (manga)"),
        };
        let shown = format!("\u{2039}   {value}   \u{203a}");
        l.texts.push(Text::new(shown, Face::Sans, size::INPUT * s, pal().ink).on_baseline(x0, y));
        underline(l, (x0, w, y), focused, s);
    }

    /// La riga in fondo: cosa si sta facendo, l'errore, o i tasti.
    fn status(&self) -> (String, [u8; 4]) {
        if let Some(e) = self.error.as_ref().filter(|_| !self.busy) {
            return (e.clone(), pal().accent_text);
        }
        let line = match (&self.purpose, self.busy) {
            (Purpose::Pdf(..), true) => t("Apertura\u{2026}", "Opening\u{2026}"),
            (Purpose::Volume(_) | Purpose::Rename(..) | Purpose::SaveSearch(_), true) => {
                t("Salvataggio\u{2026}", "Saving\u{2026}")
            }
            (Purpose::SaveSearch(_), false) => {
                t("Invio per salvare   \u{00b7}   Esc per lasciar stare", "Enter to save   \u{00b7}   Esc to cancel")
            }
            (Purpose::Server, true) => t("Collegamento in corso\u{2026}", "Connecting\u{2026}"),
            (Purpose::Volume(_), false) => t(
                "Tab per il campo dopo   \u{00b7}   \u{2190} \u{2192} per il verso   \u{00b7}   Invio per salvare   \u{00b7}   Esc per lasciar stare",
                "Tab for the next field   \u{00b7}   \u{2190} \u{2192} for the direction   \u{00b7}   Enter to save   \u{00b7}   Esc to cancel",
            ),
            (Purpose::Rename(..), false) => t(
                "Invio per rinominare   \u{00b7}   Esc per lasciar stare",
                "Enter to rename   \u{00b7}   Esc to cancel",
            ),
            (Purpose::Pdf(..), false) => {
                t("Invio per aprire   \u{00b7}   Esc per lasciar stare", "Enter to open   \u{00b7}   Esc to cancel")
            }
            (Purpose::Server, false) => t(
                "Tab per il campo dopo   \u{00b7}   Invio per aggiungere   \u{00b7}   Esc per lasciar stare",
                "Tab for the next field   \u{00b7}   Enter to add   \u{00b7}   Esc to cancel",
            ),
        };
        (line.to_owned(), pal().muted)
    }
}

/// La riga sotto un campo: piu' spessa e rossa se e' quello scelto.
fn underline(l: &mut Layer, (x0, w, y): (f32, f32, f32), focused: bool, s: f32) {
    let (thick, color) = if focused { ((2.0 * s).round(), pal().accent) } else { (s.round(), pal().hair) };
    l.rects.push(Rect::new(x0, (y + 9.0 * s).round(), w, thick, color));
}

/// Dove sta il modulo: (sinistra, larghezza, linea di base di ogni riga).
fn geo(ctx: &Context) -> (f32, f32, [f32; 4]) {
    let s = ctx.scale;
    let (vw, vh) = ctx.view;
    let w = (560.0 * s).min(vw - 48.0 * s).round();
    let x0 = ((vw - w) / 2.0).round();
    let first = (vh / 2.0 - 20.0 * s).round().max(214.0 * s);
    let gap = (74.0 * s).round();
    (x0, w, [first, first + gap, first + 2.0 * gap, first + 3.0 * gap])
}

/// La fine del testo, se tutto non ci sta: mentre si scrive un indirizzo
/// lungo si vede l'ultimo pezzo, quello che si sta scrivendo.
fn tail(m: &mut dyn Measure, text: &str, size: f32, room: f32) -> String {
    if m.width(&Text::new(text, Face::Sans, size, pal().ink)) <= room {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    // il primo carattere da cui "…resto" ci sta
    while lo < hi {
        let mid = (lo + hi) / 2;
        let candidate: String = std::iter::once('\u{2026}').chain(chars[mid..].iter().copied()).collect();
        if m.width(&Text::new(candidate, Face::Sans, size, pal().ink)) <= room {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    std::iter::once('\u{2026}').chain(chars[lo..].iter().copied()).collect()
}
