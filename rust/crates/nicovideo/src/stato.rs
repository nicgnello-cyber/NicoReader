//! Lo stato dell'interfaccia di NicoVideo, senza finestra: il volume, cosa
//! sta sotto il mouse, cosa si trascina, lo schermo intero, quando i
//! controlli si nascondono. Il video (motore.rs) sta a parte.

use std::time::{Duration, Instant};

use nico_aspetto::Aspetto;

/// Dopo quanto, guardando, i controlli e il puntatore spariscono se il mouse
/// sta fermo.
pub const HIDE: Duration = Duration::from_millis(2500);

/// Di quanto cambia il volume con le frecce.
pub const VOLUME_STEP: f32 = 0.05;

/// Cio' che si fa con un clic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Sceglie un video da aprire.
    Open,
    PlayPause,
    /// La barra del tempo: un clic (o un trascinamento) ci salta.
    Seek,
    /// Zittisce, o ridà il suono.
    Mute,
    /// La barra del volume.
    Volume,
    Fullscreen,
    /// Apre (o chiude) il menu delle tracce: audio e sottotitoli.
    Tracks,
    /// La traccia audio n.
    Audio(usize),
    /// I sottotitoli n, o nessuno.
    Subtitles(Option<usize>),
}

/// Cosa si sta trascinando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drag {
    Seek,
    Volume,
}

pub struct Ui {
    pub look: Aspetto,
    /// Da 0 a 1.
    pub volume: f32,
    pub muted: bool,
    pub hover: Option<Action>,
    /// Dove sta il mouse, in pixel (`None`: fuori dalla finestra).
    pub mouse: Option<(f32, f32)>,
    pub drag: Option<Drag>,
    pub fullscreen: bool,
    /// Il menu delle tracce e' aperto.
    pub menu: bool,
    /// L'ultima volta che il mouse si e' mosso.
    moved: Instant,
}

impl Ui {
    pub fn new(look: Aspetto, now: Instant) -> Ui {
        Ui {
            look,
            volume: 1.0,
            muted: false,
            hover: None,
            mouse: None,
            drag: None,
            fullscreen: false,
            menu: false,
            moved: now,
        }
    }

    /// Il volume che si sente: zero se zittito.
    pub fn gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    /// Alza o abbassa il volume (alzandolo, il suono torna).
    pub fn change_volume(&mut self, delta: f32) {
        self.volume = (self.volume + delta).clamp(0.0, 1.0);
        if delta > 0.0 {
            self.muted = false;
        }
    }

    /// Il mouse si e' mosso: i controlli tornano.
    pub fn moved(&mut self, now: Instant) {
        self.moved = now;
    }

    /// I controlli si vedono: sempre da fermi, e guardando finche' il mouse
    /// si muove, sta sopra di loro o trascina.
    pub fn controls(&self, playing: bool, over: bool, now: Instant) -> bool {
        !playing || over || self.menu || self.drag.is_some() || now < self.moved + HIDE
    }

    /// Quando, guardando, i controlli spariranno.
    pub fn hide_at(&self) -> Instant {
        self.moved + HIDE
    }
}

/// Un tempo come si legge: "4:05", o "1:02:03" da un'ora in su (`long`:
/// sempre con le ore, per allinearlo a una durata lunga).
pub fn clock_text(seconds: f64, long: bool) -> String {
    let s = seconds.max(0.0) as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 || long { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_tempi_come_si_leggono() {
        assert_eq!(clock_text(0.0, false), "0:00");
        assert_eq!(clock_text(245.9, false), "4:05");
        assert_eq!(clock_text(3723.0, false), "1:02:03");
        assert_eq!(clock_text(65.0, true), "0:01:05", "allineato a una durata da ore");
        assert_eq!(clock_text(-3.0, false), "0:00");
    }

    #[test]
    fn il_volume() {
        let mut ui = Ui::new(Aspetto::default(), Instant::now());
        ui.change_volume(-0.3);
        assert!((ui.volume - 0.7).abs() < 1e-6);
        ui.muted = true;
        assert_eq!(ui.gain(), 0.0);
        ui.change_volume(-2.0);
        assert_eq!(ui.volume, 0.0);
        assert!(ui.muted, "abbassando resta zittito");
        ui.change_volume(VOLUME_STEP);
        assert!(!ui.muted && ui.gain() > 0.0, "alzando il suono torna");
    }

    #[test]
    fn i_controlli_spariscono_guardando() {
        let t0 = Instant::now();
        let mut ui = Ui::new(Aspetto::default(), t0);
        let later = t0 + HIDE + Duration::from_millis(1);
        assert!(ui.controls(false, false, later), "da fermi si vedono");
        assert!(!ui.controls(true, false, later), "guardando, col mouse fermo, no");
        assert!(ui.controls(true, true, later), "col mouse sopra si'");
        ui.moved(later);
        assert!(ui.controls(true, false, later + Duration::from_millis(100)), "il mouse si muove: tornano");
        assert_eq!(ui.hide_at(), later + HIDE);
        ui.drag = Some(Drag::Seek);
        assert!(ui.controls(true, false, later + HIDE * 2), "trascinando restano");
    }
}
