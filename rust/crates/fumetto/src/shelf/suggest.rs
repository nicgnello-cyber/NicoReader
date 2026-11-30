//! Mentre si scrive nella ricerca, in ogni vista e dalla prima lettera, sotto
//! si apre una tendina con cio' che risponde: le serie, i tag ("azio" ->
//! Azione, Azioni di guerra...) e i volumi che non stanno in una serie gia'
//! proposta. Prima quelli che cominciano cosi', poi serie, tag e volumi, i
//! piu' grandi in testa; ognuno dice cos'e' e quanti volumi ha. Un clic, o
//! le frecce e Invio, porta nella serie o fra i volumi del tag, o apre il
//! volume. I volumi trovati restano sotto, come prima. Con una categoria
//! davanti ("personaggio:") solo i tag di quella. Con piu' condizioni
//! ("personaggio:wolverine aut") si completa l'ultima, fra i volumi che
//! rispondono alle altre: gli autori dei volumi con Wolverine.

use std::collections::HashSet;

use super::draw::BarGeo;
use super::*;
use crate::ui::rgb;

/// Quanti tag nella tendina, al massimo.
const SHOWN: usize = 8;
/// Da quante lettere scritte compare.
const FROM: usize = 1;

/// Cosa si propone.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Series,
    Tag(GroupKind),
    Volume(PathBuf),
}

impl Target {
    /// Nell'ordine, a parita' di inizio: serie, tag, volumi.
    fn rank(&self) -> u8 {
        match self {
            Target::Series => 0,
            Target::Tag(_) => 1,
            Target::Volume(_) => 2,
        }
    }
}

/// Un suggerimento: cos'e', il nome, quanti volumi ha.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Suggestion {
    pub target: Target,
    pub name: String,
    pub count: usize,
}

/// Dove sta la tendina: a destra allineata alla ricerca, sotto la barra.
pub(super) struct DropGeo {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// L'altezza di una riga, e lo spazio sopra la prima (il titolo).
    pub row: f32,
    pub head: f32,
}

impl Shelf {
    /// Cio' che completa la condizione che si sta scrivendo: serie, tag e
    /// volumi; con una categoria davanti, solo i suoi tag.
    pub(super) fn suggestions(&self, d: &ShelfData) -> Vec<Suggestion> {
        let mut query = Query::parse(&self.search);
        let Some(term) = query.typing().cloned() else { return Vec::new() };
        // con una categoria davanti bastano i due punti: "personaggio:" li mostra tutti
        let words = term.scope == Scope::Everywhere;
        if words && term.text.chars().count() < FROM {
            return Vec::new();
        }
        // fra i volumi che rispondono alle altre condizioni
        query.terms.pop();
        let needle = term.text.as_str();
        let has = |text: &str| text.to_lowercase().contains(needle);
        let entries: Vec<&Entry> = d.entries[..d.library_len()].iter().filter(|e| query.matches(e)).collect();
        // per cosa e nome, senza badare alle maiuscole
        let mut found: HashMap<(u8, Option<GroupKind>, String), Suggestion> = HashMap::new();
        let mut add = |target: Target, name: &str| {
            let kind = match &target {
                Target::Tag(k) => Some(*k),
                _ => None,
            };
            found
                .entry((target.rank(), kind, name.to_lowercase()))
                .or_insert_with(|| Suggestion { target, name: name.to_owned(), count: 0 })
                .count += 1;
        };
        for e in &entries {
            for g in e.groups.iter().filter(|g| term.takes(g)) {
                add(Target::Tag(g.kind), &g.name);
            }
            if let Some(series) = e.series.as_deref().filter(|s| words && has(s)) {
                add(Target::Series, series);
            }
        }
        let series: HashSet<String> =
            found.values().filter(|s| s.target == Target::Series).map(|s| s.name.to_lowercase()).collect();
        // i volumi, se la loro serie non e' gia' proposta
        if words {
            for e in entries.iter().filter(|e| has(&e.title)) {
                if !e.series.as_deref().is_some_and(|s| series.contains(&s.to_lowercase())) {
                    found.insert(
                        (2, None, e.path.to_string_lossy().into_owned()),
                        Suggestion { target: Target::Volume(e.path.clone()), name: e.title.clone(), count: 1 },
                    );
                }
            }
        }
        let starts = |s: &Suggestion| s.name.to_lowercase().starts_with(needle);
        let mut v: Vec<Suggestion> = found.into_values().collect();
        v.sort_by(|a, b| {
            starts(b)
                .cmp(&starts(a))
                .then(a.target.rank().cmp(&b.target.rank()))
                .then(b.count.cmp(&a.count))
                .then_with(|| natural_cmp(&a.name, &b.name))
        });
        v.truncate(SHOWN);
        v
    }

    /// Il suggerimento scelto. Un tag: con una condizione sola porta fra i
    /// suoi volumi (la ricerca ha fatto il suo); con piu' condizioni prende
    /// il posto di quella che si scriveva, e si continua a cercare. Una serie
    /// la apre; un volume si legge (il comando per l'app).
    pub(super) fn open_suggestion(&mut self, s: Suggestion) -> Option<Command> {
        self.suggested = None;
        let query = Query::parse(&self.search);
        match s.target {
            Target::Volume(path) => return Some(Command::Open(path)),
            Target::Series => {
                self.search.clear();
                self.enter_series(s.name);
            }
            Target::Tag(kind) => match query.typing() {
                Some(term) if query.terms.len() > 1 => {
                    let condition = term.with_tag(kind, &s.name);
                    self.search = format!("{}{condition} ", &self.search[..term.start]);
                    self.reset_view();
                }
                _ => {
                    self.search.clear();
                    self.enter_group(kind, s.name);
                }
            },
        }
        None
    }

    /// La tendina, se ci sono suggerimenti.
    pub(super) fn dropdown(&self, d: &ShelfData, g: &Geo, m: &mut dyn Measure) -> Option<Layer> {
        let found = self.suggestions(d);
        if found.is_empty() {
            return None;
        }
        let s = g.s;
        let geo = drop_geo(d, self, g.view, s);
        let h = geo.head + found.len() as f32 * geo.row + 8.0 * s;
        let mut l = Layer::default();
        // un'ombra morbida, il fondo, un filo attorno
        l.rects.push(Rect::new(geo.x, geo.y + 6.0 * s, geo.w, h, [0.0, 0.0, 0.0, 0.6]).radius(10.0 * s).blur(14.0 * s));
        l.rects.push(Rect::new(geo.x, geo.y, geo.w, h, alpha(rgb(0x16, 0x15, 0x13), 0.99)).radius(10.0 * s));
        l.rects.push(Rect::new(geo.x, geo.y, geo.w, h, HAIR).radius(10.0 * s).stroke(s.round().max(1.0)));
        let pad = 14.0 * s;
        let head = t("Suggerimenti", "Suggestions");
        l.texts.push(caps(head, 9.5 * s, MUTED).on_baseline(geo.x + pad, geo.y + geo.head - 9.0 * s));
        for (i, sug) in found.iter().enumerate() {
            let y = geo.y + geo.head + i as f32 * geo.row;
            let on = self.suggested == Some(i) || self.hover == Some(Hit::Suggestion(i));
            if on {
                let fill = [1.0, 1.0, 1.0, 0.07];
                l.rects.push(Rect::new(geo.x + 6.0 * s, y, geo.w - 12.0 * s, geo.row, fill).radius(6.0 * s));
            }
            let kind = match &sug.target {
                Target::Tag(kind) => format!("{} \u{00b7} {}", kind_label(*kind, false), sug.count),
                Target::Series => format!("{} \u{00b7} {}", t("Serie", "Series"), sug.count),
                Target::Volume(_) => t("Volume", "Volume").to_owned(),
            };
            let kind = caps(&kind, 9.0 * s, MUTED).tabular();
            let kind_w = m.width(&kind);
            l.texts.push(kind.on_baseline(geo.x + geo.w - pad - kind_w, y + geo.row * 0.62));
            let room = geo.w - 2.0 * pad - kind_w - 12.0 * s;
            let name = fit(
                m,
                Text::new(sug.name.as_str(), Face::Sans, 14.0 * s, if on { INK } else { fade(INK, 0.85) }),
                room,
            );
            l.texts.push(name.on_baseline(geo.x + pad, y + geo.row * 0.64));
        }
        Some(l)
    }

    /// Il suggerimento sotto il punto, se la tendina e' aperta.
    pub(super) fn suggestion_at(&self, d: &ShelfData, view: (f32, f32), s: f32, x: f32, y: f32) -> Option<Hit> {
        let n = self.suggestions(d).len();
        if n == 0 {
            return None;
        }
        let geo = drop_geo(d, self, view, s);
        let top = geo.y + geo.head;
        let inside = x >= geo.x && x < geo.x + geo.w && y >= geo.y && y < top + n as f32 * geo.row + 8.0 * s;
        if !inside {
            return None;
        }
        // sul titolo o sul bordo: la tendina, ma nessun tag
        let i = ((y - top) / geo.row).floor();
        Some(if i >= 0.0 && (i as usize) < n { Hit::Suggestion(i as usize) } else { Hit::Bar })
    }
}

fn drop_geo(d: &ShelfData, shelf: &Shelf, view: (f32, f32), s: f32) -> DropGeo {
    let bar = BarGeo::new(d, view.0, s, !shelf.search.is_empty());
    let w = (380.0 * s).max(bar.search_w).min(view.0 - 16.0 * s).round();
    let x = (bar.search_x + bar.search_w - w).clamp(8.0 * s, (view.0 - w - 8.0 * s).max(8.0 * s)).round();
    DropGeo { x, y: (ui::hud_height(s) + 6.0 * s).round(), w, row: (36.0 * s).round(), head: (30.0 * s).round() }
}
