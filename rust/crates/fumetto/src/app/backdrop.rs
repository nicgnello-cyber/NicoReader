//! Il fondo attorno alle tavole quando prende il colore della pagina
//! (Impostazioni -> Lettura): la tinta di ogni pagina, presa quando arriva,
//! e il passaggio piano da un colore all'altro girando pagina.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use fumetto_core::Page;
use fumetto_core::tint::Tint;

/// Quanto dura il passaggio da un fondo all'altro.
const FADE: Duration = Duration::from_millis(600);

#[derive(Default)]
pub(super) struct Backdrop {
    /// La tinta di ogni pagina gia' arrivata (`None`: in bianco e nero).
    tints: HashMap<usize, Option<Tint>>,
    /// Il passaggio in corso: da che colore, a che colore, da quando.
    fade: Option<([f32; 3], [f32; 3], Instant)>,
}

impl Backdrop {
    /// Una pagina e' arrivata: se ne prende la tinta, una volta sola.
    pub(super) fn learn(&mut self, index: usize, page: &Page) {
        self.tints.entry(index).or_insert_with(|| Tint::of(page));
    }

    /// Un altro volume (o nessuno): le tinte di prima non valgono piu', e il
    /// fondo riparte da quello del tema.
    pub(super) fn forget(&mut self) {
        self.tints.clear();
        self.fade = None;
    }

    /// La tinta delle pagine a schermo (indice, area che se ne vede).
    pub(super) fn tint(&self, visible: impl IntoIterator<Item = (usize, f32)>) -> Option<Tint> {
        Tint::blend(visible.into_iter().map(|(i, area)| (self.tints.get(&i).copied().flatten(), area)))
    }

    /// Il fondo di adesso, andando verso `target`. La prima volta ci si e'
    /// gia'; se il bersaglio cambia a meta' strada, si riparte da dove si e'.
    pub(super) fn toward(&mut self, target: [f32; 3], now: Instant) -> [f32; 3] {
        match self.fade {
            Some((_, to, _)) if to == target => {}
            Some(_) => self.fade = Some((self.at(now), target, now)),
            None => self.fade = Some((target, target, now)),
        }
        self.at(now)
    }

    /// Il fondo non prende piu' il colore: la prossima volta si comincia
    /// senza passaggio.
    pub(super) fn stop(&mut self) {
        self.fade = None;
    }

    /// Il fondo sta ancora cambiando: serve un altro fotogramma.
    pub(super) fn moving(&self, now: Instant) -> bool {
        self.fade.is_some_and(|(from, to, since)| from != to && now.saturating_duration_since(since) < FADE)
    }

    fn at(&self, now: Instant) -> [f32; 3] {
        let Some((from, to, since)) = self.fade else { return [0.0; 3] };
        let f = (now.saturating_duration_since(since).as_secs_f32() / FADE.as_secs_f32()).min(1.0);
        // parte e arriva piano
        let f = f * f * (3.0 - 2.0 * f);
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [f32; 3] = [0.4, 0.0, 0.0];
    const BLUE: [f32; 3] = [0.0, 0.0, 0.4];

    #[test]
    fn il_fondo_passa_piano_da_un_colore_all_altro() {
        let t0 = Instant::now();
        let mut b = Backdrop::default();
        assert_eq!(b.toward(RED, t0), RED, "la prima volta senza passaggio");
        assert!(!b.moving(t0));
        assert_eq!(b.toward(BLUE, t0), RED, "si parte da dove si era");
        assert!(b.moving(t0));
        let half = b.toward(BLUE, t0 + FADE / 2);
        assert!((half[0] - 0.2).abs() < 1e-5 && (half[2] - 0.2).abs() < 1e-5, "a meta' tempo, a meta': {half:?}");
        assert_eq!(b.toward(BLUE, t0 + FADE), BLUE);
        assert!(!b.moving(t0 + FADE));
        // cambiato a meta' strada: si riparte da li', non dall'inizio
        b.toward(RED, t0 + FADE);
        let mid = b.toward(BLUE, t0 + FADE + FADE / 2);
        assert!(mid[0] > 0.0 && mid[0] < 0.4 && mid[2] < 0.4, "{mid:?}");
        b.stop();
        assert_eq!(b.toward(RED, t0), RED, "spento e riacceso: subito");
    }

    #[test]
    fn le_tinte_delle_pagine_a_schermo() {
        let colored = Page { width: 2, height: 1, rgba: vec![200, 30, 30, 255, 220, 40, 20, 255], opaque: true };
        let gray = Page { width: 1, height: 1, rgba: vec![128, 128, 128, 255], opaque: true };
        let mut b = Backdrop::default();
        b.learn(0, &colored);
        b.learn(1, &gray);
        let red = b.tint([(0, 1.0)]).unwrap();
        assert!(red.rgb[0] > 0.7 && red.rgb[2] < 0.2, "{red:?}");
        assert_eq!(b.tint([(1, 1.0)]), None, "grigia: niente tinta");
        assert_eq!(b.tint([(5, 1.0)]), None, "non ancora arrivata");
        let both = b.tint([(0, 1.0), (1, 1.0)]).unwrap();
        assert!((both.strength - red.strength / 2.0).abs() < 1e-5, "accanto a una grigia, piu' tenue");
        b.forget();
        assert_eq!(b.tint([(0, 1.0)]), None);
    }
}
