//! L'ingranditore AI dal punto di vista dell'app: quali pagine gli si sono
//! chieste (per non richiederle a ogni fotogramma) e quali non ha potuto
//! fare (per non richiederle mai piu', finche' non si riaccende).

use std::collections::HashSet;
use std::sync::Arc;

use fumetto_core::upscale::{Job, Upscaler};
use fumetto_core::{Book, Target};

/// Una pagina a una misura.
type Wanted = (usize, Target);

pub(super) struct Upscaling {
    engine: Upscaler,
    wanted: Vec<Wanted>,
    failed: HashSet<Wanted>,
}

impl Upscaling {
    pub(super) fn new(engine: Upscaler) -> Upscaling {
        Upscaling { engine, wanted: Vec::new(), failed: HashSet::new() }
    }

    /// Chiede queste pagine del volume `book` (senza quelle che non ha potuto
    /// fare), se non sono gia' quelle chieste.
    pub(super) fn want(&mut self, pages: impl IntoIterator<Item = Wanted>, book: &Arc<Book>, generation: u64) {
        let wanted: Vec<Wanted> = pages.into_iter().filter(|w| !self.failed.contains(w)).collect();
        if wanted != self.wanted {
            let jobs = wanted.iter().map(|&(index, target)| Job { book: book.clone(), generation, index, target });
            self.engine.request(jobs.collect());
            self.wanted = wanted;
        }
    }

    /// Non chiede piu' niente (spento, o il volume si chiude).
    pub(super) fn stop(&mut self) {
        self.wanted.clear();
        self.engine.request(Vec::new());
    }

    /// Questa pagina non si puo' migliorare: non la si chiede piu'.
    pub(super) fn failed(&mut self, page: Wanted) {
        self.failed.insert(page);
    }

    /// Si riprova tutto: l'ingranditore si riaccende.
    pub(super) fn forget_failures(&mut self) {
        self.failed.clear();
    }

    /// Un altro volume: niente chiesto, niente fallito.
    pub(super) fn reset(&mut self) {
        self.stop();
        self.forget_failures();
    }
}
