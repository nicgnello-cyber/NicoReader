//! Tasti, clic, rotella e scorrimento morbido della libreria.

use super::*;
use crate::ui::TagsOf;

impl Shelf {
    fn hit(&self, d: &ShelfData, view: (f32, f32), s: f32, x: f32, y: f32) -> Option<Hit> {
        let g = Geo::new(view, s);
        // la tendina della ricerca sta sopra le celle
        if let Some(hit) = self.suggestion_at(d, view, s, x, y).or_else(|| self.pick_hit(view, s, x, y)) {
            return Some(hit);
        }
        if y < g.top {
            return Some(bar_hit(d, self, view, s, x).unwrap_or(Hit::Bar));
        }
        let lay = self.layout(d, &g);
        if let Some(top) = lay.head
            && y >= top
            && y < top + 40.0 * s
        {
            // per cartelle, ogni pezzo del percorso porta piu' su
            if self.browsing() {
                let crumbs = self.crumbs.borrow();
                return crumbs.iter().position(|c| x >= c.x0 && x < c.x1).map(Hit::Crumb);
            }
            if x < g.pad - 14.0 * s + BACK_W * s {
                return Some(Hit::Back);
            }
        }
        if lay.placed.is_empty() {
            return self
                .empty_buttons(d, &g)
                .iter()
                .position(|([bx, by, bw, bh], ..)| x >= *bx && x < bx + bw && y >= *by && y < by + bh)
                .map(Hit::Empty);
        }
        lay.placed
            .iter()
            .position(|p| x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + g.row_h - 12.0 * s)
            .map(Hit::Tile)
    }

    /// La cella sotto il mouse, per il menu del tasto destro.
    pub fn tile_at(&self, d: &ShelfData, view: (f32, f32), s: f32, x: f32, y: f32) -> Option<Tile> {
        let Some(Hit::Tile(k)) = self.hit(d, view, s, x, y) else { return None };
        let g = Geo::new(view, s);
        self.layout(d, &g).placed.into_iter().nth(k).map(|p| p.tile)
    }

    pub fn motion(&mut self, d: &ShelfData, view: (f32, f32), s: f32, x: f32, y: f32) -> bool {
        let hover = self.hit(d, view, s, x, y).filter(|h| *h != Hit::Bar);
        let changed = hover != self.hover;
        self.hover = hover;
        changed
    }

    pub fn click(&mut self, d: &ShelfData, view: (f32, f32), s: f32, x: f32, y: f32) -> Handled {
        match self.hit(d, view, s, x, y) {
            Some(Hit::Tile(k)) => {
                let g = Geo::new(view, s);
                let Some(p) = self.layout(d, &g).placed.into_iter().nth(k) else { return Handled::Yes(None) };
                // mentre si sceglie, un clic su un volume lo sceglie o lo lascia
                if !self.picked.is_empty() && matches!(p.tile, Tile::Volume(_)) {
                    self.pick_tile(d, &p.tile);
                    return Handled::Yes(None);
                }
                Handled::Yes(self.choose(d, p.tile))
            }
            Some(Hit::Filter(f)) => {
                self.filter = f;
                self.reset_view();
                Handled::Yes(None)
            }
            Some(Hit::ClearSearch) => {
                self.search.clear();
                self.reset_view();
                Handled::Yes(None)
            }
            Some(Hit::Folders) => Handled::Yes(Some(Command::FoldersMenu(x, ui::hud_height(s)))),
            Some(Hit::Sort) => Handled::Yes(Some(Command::SortMenu(x, ui::hud_height(s)))),
            Some(Hit::Groups) => {
                // dai gruppi si torna alla libreria; da dentro, all'elenco dei gruppi
                let home = self.groups && self.group.is_none() && self.series.is_none();
                (self.groups, self.group, self.series) = (!home, None, None);
                self.reset_view();
                Handled::Yes(None)
            }
            Some(Hit::Browse) => {
                // per cartelle o per serie; la cartella in cui si era resta
                (self.folders, self.groups, self.group, self.series) = (!self.browsing(), false, None, None);
                self.reset_view();
                Handled::Yes(None)
            }
            Some(Hit::Crumb(k)) => {
                let to = self.crumbs.borrow().get(k).map(|c| c.to.clone());
                if let Some(to) = to {
                    self.folder = to;
                    self.reset_view();
                }
                Handled::Yes(None)
            }
            Some(Hit::Empty(k)) => {
                let g = Geo::new(view, s);
                Handled::Yes(self.empty_buttons(d, &g).into_iter().nth(k).map(|(.., cmd)| cmd))
            }
            Some(Hit::Return) => Handled::Yes(Some(Command::Act(Action::ToggleLibrary))),
            Some(Hit::Home) => Handled::Yes(Some(Command::Act(Action::Home))),
            Some(Hit::Back) => {
                self.back(d);
                Handled::Yes(None)
            }
            Some(Hit::Suggestion(i)) => {
                let sug = self.suggestions(d).into_iter().nth(i);
                Handled::Yes(sug.and_then(|sug| self.open_suggestion(sug)))
            }
            Some(Hit::SaveSearch) => {
                let query = self.search.trim().to_owned();
                Handled::Yes(Some(match d.saved.iter().find(|s| s.query == query) {
                    Some(saved) => Command::ForgetSearch(saved.name.clone()),
                    None => Command::AskSaveSearch(query),
                }))
            }
            Some(Hit::PickTags) => Handled::Yes(Some(Command::EditTags(TagsOf::Volumes(self.picked.clone())))),
            Some(Hit::PickClear) => {
                self.picked.clear();
                Handled::Yes(None)
            }
            Some(Hit::Bar) | None => Handled::Yes(None),
        }
    }

    /// Aprire una cella: il volume si legge, la serie si apre.
    pub(super) fn choose(&mut self, d: &ShelfData, tile: Tile) -> Option<Command> {
        match tile {
            Tile::Volume(i) => Some(Command::Open(d.entries[i].path.clone())),
            Tile::Series { name, .. } => {
                self.enter_series(name);
                None
            }
            Tile::Group { kind, name, .. } => {
                self.enter_group(kind, name);
                None
            }
            Tile::Folder { path, .. } => {
                self.enter_folder(path);
                None
            }
            Tile::Saved { query, .. } => {
                self.open_search(query);
                None
            }
        }
    }

    pub fn wheel(&mut self, pixels: f32) {
        self.glide.push(pixels);
    }

    pub fn key(&mut self, key: Key, d: &ShelfData, view: (f32, f32), s: f32) -> Handled {
        let g = Geo::new(view, s);
        let lay = self.layout(d, &g);
        let n = lay.placed.len();
        if let Some(handled) = self.suggestions_key(key, d) {
            return handled;
        }
        if matches!(key, Key::Char(_) | Key::Digit(_) | Key::Backspace | Key::Escape) {
            self.suggested = None;
        }
        match key {
            Key::Right => self.selected = nearest(&lay.placed, self.selected, Dir::Right),
            Key::Left => self.selected = nearest(&lay.placed, self.selected, Dir::Left),
            Key::Down => self.selected = nearest(&lay.placed, self.selected, Dir::Down),
            Key::Up => self.selected = nearest(&lay.placed, self.selected, Dir::Up),
            Key::PageDown => self.glide.push(g.view.1 * 0.8),
            Key::PageUp => self.glide.push(-g.view.1 * 0.8),
            Key::Home => {
                (self.scroll, self.selected) = (0.0, (n > 0).then_some(0));
                self.glide.stop();
            }
            Key::End => {
                (self.scroll, self.selected) = (self.max_scroll(d, &g), n.checked_sub(1));
                self.glide.stop();
            }
            // la libreria vuota: Invio fa il primo dei suoi tasti (aggiungere una cartella)
            Key::Enter if lay.placed.is_empty() => {
                return Handled::Yes(self.empty_buttons(d, &g).into_iter().next().map(|(.., cmd)| cmd));
            }
            Key::Enter => {
                let tile = self.selected.and_then(|k| lay.placed.into_iter().nth(k)).map(|p| p.tile);
                return Handled::Yes(tile.and_then(|t| self.choose(d, t)));
            }
            Key::Escape => {
                if let Some(cmd) = self.escape(d) {
                    return Handled::Yes(Some(cmd));
                }
            }
            Key::Backspace => {
                if self.search.pop().is_some() {
                    self.reset_view();
                } else if self.inside(d) {
                    self.back(d);
                }
            }
            // Spazio, a ricerca vuota, sceglie la copertina evidenziata
            Key::Char(' ') if self.search.is_empty() => {
                if let Some(p) = self.selected.and_then(|k| lay.placed.into_iter().nth(k)) {
                    self.pick_tile(d, &p.tile);
                }
            }
            Key::Char(c) if !c.is_control() => {
                self.search.push(c);
                self.reset_view();
            }
            Key::Digit(dg) => {
                self.search.push((b'0' + dg) as char);
                self.reset_view();
            }
            Key::Char(_) | Key::Tab => {}
        }
        self.reveal_selected(d, &g);
        Handled::Yes(None)
    }

    /// Con la tendina dei tag aperta, su e giu' e Invio sono suoi.
    fn suggestions_key(&mut self, key: Key, d: &ShelfData) -> Option<Handled> {
        let tags = self.suggestions(d).len();
        match key {
            Key::Down if tags > 0 => {
                self.suggested = Some(self.suggested.map_or(0, |i| (i + 1).min(tags - 1)));
                Some(Handled::Yes(None))
            }
            Key::Up if self.suggested.is_some() => {
                self.suggested = self.suggested.and_then(|i| i.checked_sub(1));
                Some(Handled::Yes(None))
            }
            Key::Enter if self.suggested.is_some_and(|i| i < tags) => {
                let picked = self.suggested.and_then(|i| self.suggestions(d).into_iter().nth(i));
                Some(Handled::Yes(picked.and_then(|sug| self.open_suggestion(sug))))
            }
            _ => None,
        }
    }

    /// Esc, un passo indietro alla volta: si svuota la ricerca, si esce dalla
    /// serie (la scelta resta: si sceglie anche da un'altra), si lascia la
    /// scelta; in cima, si torna al volume aperto o alla Home.
    fn escape(&mut self, d: &ShelfData) -> Option<Command> {
        if !self.search.is_empty() {
            self.search.clear();
            self.reset_view();
        } else if self.inside(d) {
            self.back(d);
        } else if !self.picked.is_empty() {
            self.picked.clear();
        } else if d.reading {
            return Some(Command::Act(Action::ToggleLibrary));
        } else {
            return Some(Command::Act(Action::Home));
        }
        None
    }

    /// La cella scelta con la tastiera si porta tutta a schermo.
    fn reveal_selected(&mut self, d: &ShelfData, g: &Geo) {
        let Some(k) = self.selected else { return };
        let lay = self.layout(d, g);
        let Some(p) = lay.placed.get(k) else { return };
        let (lo, hi) = (g.top + 20.0 * g.s, g.view.1 - 20.0 * g.s);
        let delta = if p.y < lo {
            p.y - lo
        } else if p.y + g.row_h > hi {
            p.y + g.row_h - hi
        } else {
            0.0
        };
        self.scroll = (self.scroll + delta).clamp(0.0, self.max_scroll(d, g));
        self.glide.stop();
    }

    /// Fa avanzare lo scorrimento morbido e le celle che si alzano; `true`
    /// se c'e' ancora movimento.
    pub fn advance(&mut self, d: &ShelfData, view: (f32, f32), s: f32, now: Instant) -> bool {
        let lifting = self.advance_lifts(now);
        self.advance_glide(d, view, s, now) || lifting
    }

    fn advance_glide(&mut self, d: &ShelfData, view: (f32, f32), s: f32, now: Instant) -> bool {
        let max = self.max_scroll(d, &Geo::new(view, s));
        self.glide.advance(&mut self.scroll, max, now)
    }

    /// Qualcosa si muove ancora: serve il prossimo fotogramma.
    pub fn moving(&self) -> bool {
        self.glide.moving() || self.lifting()
    }

    /// La cella sotto il mouse sale, le altre tornano giu', in `LIFT_TIME`.
    fn advance_lifts(&mut self, now: Instant) -> bool {
        let hovered = match self.hover {
            Some(Hit::Tile(k)) => Some(k),
            _ => None,
        };
        if let Some(k) = hovered
            && !self.lifts.iter().any(|l| l.0 == k)
        {
            self.lifts.push((k, 0.0));
        }
        let dt = self.lifted_at.map_or(1.0 / 60.0, |t| now.saturating_duration_since(t).as_secs_f32());
        let step = dt / LIFT_TIME;
        for (k, a) in &mut self.lifts {
            *a = if Some(*k) == hovered { (*a + step).min(1.0) } else { (*a - step).max(0.0) };
        }
        self.lifts.retain(|&(k, a)| a > 0.0 || Some(k) == hovered);
        let lifting = self.lifting();
        self.lifted_at = lifting.then_some(now);
        lifting
    }

    fn lifting(&self) -> bool {
        self.lifts.iter().any(|&(k, a)| if self.hover == Some(Hit::Tile(k)) { a < 1.0 } else { a > 0.0 })
    }

    /// Di quanto e' alzata la cella `k`, in pixel interi (la copertina si
    /// copia texel per texel).
    pub(super) fn lift(&self, k: usize, s: f32) -> f32 {
        let a = self.lifts.iter().find(|l| l.0 == k).map_or(0.0, |l| l.1);
        (LIFT * s * a * a * (3.0 - 2.0 * a)).round()
    }
}

/// Quanto sale la cella sotto il mouse, e in quanto tempo.
pub(super) const LIFT: f32 = 5.0;
const LIFT_TIME: f32 = 0.14;

#[derive(Clone, Copy)]
enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// La cella da scegliere con una freccia: la piu' vicina nella direzione
/// voluta (a destra e a sinistra, nella stessa fila). Se non ce n'e' si resta
/// dove si e'; senza una cella scelta si parte dalla prima.
fn nearest(placed: &[Placed], from: Option<usize>, dir: Dir) -> Option<usize> {
    let Some(c) = from.and_then(|k| placed.get(k)) else { return (!placed.is_empty()).then_some(0) };
    placed
        .iter()
        .enumerate()
        .filter(|(_, p)| match dir {
            Dir::Right => p.y == c.y && p.x > c.x,
            Dir::Left => p.y == c.y && p.x < c.x,
            Dir::Down => p.y > c.y,
            Dir::Up => p.y < c.y,
        })
        .min_by(|(_, a), (_, b)| {
            let da = ((a.y - c.y).abs(), (a.x - c.x).abs());
            let db = ((b.y - c.y).abs(), (b.x - c.x).abs());
            da.partial_cmp(&db).unwrap_or(Ordering::Equal)
        })
        .map(|(k, _)| k)
        .or(from)
}
