//! La presentazione: una pagina ogni tanti secondi, finche' il volume non
//! finisce. Qui c'e' solo quando girare e quando fermarsi; girare pagina lo
//! fa l'app.

use std::time::{Duration, Instant};

/// Dove si e' nel volume: la pagina e lo scorrimento nel nastro.
pub(super) type Place = (usize, f32);

#[derive(Default)]
pub(super) struct Slideshow {
    /// Quando girare la prossima pagina; `None`: ferma.
    next: Option<Instant>,
    /// Dove si era all'ultimo giro: se non ci si e' mossi, e' la fine.
    last: Option<Place>,
}

/// Cosa fare adesso.
#[derive(Debug, PartialEq)]
pub(super) enum Tick {
    /// Ferma: niente.
    Off,
    /// Non e' ancora ora: riguardare a quel momento.
    Wait(Instant),
    /// Girare pagina; la prossima volta a quel momento.
    Turn(Instant),
    /// Non ci si muove piu': la fine del volume, la presentazione si ferma.
    End,
}

/// Fra un giro e l'altro, se la pagina a schermo non e' ancora arrivata.
const NOT_READY: Duration = Duration::from_millis(100);

impl Slideshow {
    pub(super) fn running(&self) -> bool {
        self.next.is_some()
    }

    /// Parte: la prima pagina fra `every`.
    pub(super) fn start(&mut self, now: Instant, every: Duration) {
        (self.next, self.last) = (Some(now + every), None);
    }

    /// Si ferma; `true` se era in corso.
    pub(super) fn stop(&mut self) -> bool {
        self.next.take().is_some()
    }

    /// Se e' in corso, il prossimo giro fra `every` da adesso: chi gira
    /// pagina a mano, o cambia i secondi, ha tutto il tempo per la nuova.
    pub(super) fn restart_wait(&mut self, now: Instant, every: Duration) {
        if self.running() {
            self.next = Some(now + every);
        }
    }

    /// E' ora? `here`: dove si e' (`None`: nessun volume aperto); `ready`:
    /// la pagina a schermo e' arrivata.
    pub(super) fn tick(&mut self, now: Instant, here: Option<Place>, ready: bool, every: Duration) -> Tick {
        let Some(at) = self.next else { return Tick::Off };
        if now < at {
            return Tick::Wait(at);
        }
        let Some(here) = here else {
            self.next = None;
            return Tick::Off;
        };
        // niente passo avanti se la pagina a schermo non e' ancora arrivata
        if !ready {
            return Tick::Wait(now + NOT_READY);
        }
        if self.last == Some(here) {
            self.next = None;
            return Tick::End;
        }
        self.last = Some(here);
        let next = now + every;
        self.next = Some(next);
        Tick::Turn(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERY: Duration = Duration::from_secs(5);

    #[test]
    fn gira_finche_il_volume_non_finisce() {
        let t0 = Instant::now();
        let mut s = Slideshow::default();
        assert_eq!(s.tick(t0, Some((0, 0.0)), true, EVERY), Tick::Off, "ferma");
        s.start(t0, EVERY);
        assert!(s.running());
        assert_eq!(s.tick(t0, Some((0, 0.0)), true, EVERY), Tick::Wait(t0 + EVERY));
        let t1 = t0 + EVERY;
        assert_eq!(s.tick(t1, Some((0, 0.0)), false, EVERY), Tick::Wait(t1 + NOT_READY), "la pagina non c'e' ancora");
        assert_eq!(s.tick(t1, Some((0, 0.0)), true, EVERY), Tick::Turn(t1 + EVERY));
        let t2 = t1 + EVERY;
        assert_eq!(s.tick(t2, Some((1, 0.0)), true, EVERY), Tick::Turn(t2 + EVERY));
        // girato, ma si e' ancora li': la fine
        assert_eq!(s.tick(t2 + EVERY, Some((1, 0.0)), true, EVERY), Tick::End);
        assert!(!s.running());
    }

    #[test]
    fn a_mano_si_riparte_da_capo_e_senza_volume_si_ferma() {
        let t0 = Instant::now();
        let mut s = Slideshow::default();
        s.restart_wait(t0, EVERY);
        assert!(!s.running(), "ferma resta ferma");
        s.start(t0, EVERY);
        s.restart_wait(t0 + Duration::from_secs(3), EVERY);
        assert_eq!(s.tick(t0 + EVERY, Some((0, 0.0)), true, EVERY), Tick::Wait(t0 + Duration::from_secs(8)));
        assert_eq!(s.tick(t0 + Duration::from_secs(8), None, true, EVERY), Tick::Off, "il volume e' chiuso");
        assert!(!s.running() && !s.stop());
    }
}
