//! I volumi accanto a quello aperto, e come ci si arriva: andando avanti
//! oltre la fine (o indietro oltre l'inizio) prima si dice quale viene dopo,
//! poi, a un gesto nuovo, lo si apre. Il precedente si apre dall'ultima
//! pagina. Qui ci sono le regole e i tempi; gli avvisi li mostra l'app.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Un volume: dove sta, e come si chiama nell'avviso.
pub(super) type Titled = (PathBuf, String);

/// Quanto resta valida la proposta del volume dopo (e quanto resta l'avviso).
pub(super) const OFFER_HOLD: Duration = Duration::from_secs(8);
/// Un gesto nuovo: almeno tanto dopo l'ultima spinta (il tasto tenuto giu' e
/// la rotella che scorre ancora spingono di continuo)...
const FRESH: Duration = Duration::from_millis(250);
/// ...e almeno tanto dopo la proposta, che si sia fatto in tempo a leggerla.
const SETTLED: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Neighbours {
    /// I volumi da leggere dopo e prima di quello aperto.
    pub(super) next: Option<Titled>,
    pub(super) prev: Option<Titled>,
    offer: Option<Offer>,
    /// Il volume aperto andando indietro dal seguente: si comincia dalla fine.
    open_at_end: Option<PathBuf>,
}

/// La proposta in corso: quale volume si e' finito, quale viene dopo (o
/// prima), quando lo si e' detto, l'ultima spinta.
struct Offer {
    from: PathBuf,
    to: PathBuf,
    forward: bool,
    since: Instant,
    last: Instant,
}

/// Cosa succede a una spinta oltre il bordo del volume.
#[derive(Debug, PartialEq)]
pub(super) enum Push {
    /// Il primo colpo: dire quale viene dopo (o prima), con questo titolo.
    Offer(String),
    /// La proposta c'e' gia', ma il gesto non e' nuovo: niente.
    Wait,
    /// Il secondo colpo: aprire questo volume.
    Open(PathBuf),
    /// Non c'e' un volume da quella parte.
    Nothing,
}

impl Neighbours {
    /// Nessun volume accanto (nessun volume aperto).
    pub(super) fn clear(&mut self) {
        (self.next, self.prev) = (None, None);
    }

    /// La proposta non vale piu' (si e' aperto un altro volume).
    pub(super) fn forget_offer(&mut self) {
        self.offer = None;
    }

    /// Si e' spinto oltre la fine (`forward`) o l'inizio del volume `from`.
    pub(super) fn push(&mut self, from: &Path, forward: bool, now: Instant) -> Push {
        if let Some(offer) = &mut self.offer
            && offer.from == from
            && offer.forward == forward
            && now.duration_since(offer.since) < OFFER_HOLD
        {
            let fresh = now.duration_since(offer.last) >= FRESH;
            let settled = now.duration_since(offer.since) >= SETTLED;
            offer.last = now;
            if !(fresh && settled) {
                return Push::Wait;
            }
            let to = offer.to.clone();
            self.offer = None;
            if !forward {
                self.open_at_end = Some(to.clone());
            }
            return Push::Open(to);
        }
        let neighbour = if forward { &self.next } else { &self.prev };
        let Some((to, title)) = neighbour.clone() else {
            self.offer = None;
            return Push::Nothing;
        };
        self.offer = Some(Offer { from: from.to_path_buf(), to, forward, since: now, last: now });
        Push::Offer(title)
    }

    /// Il volume `path` si e' aperto andando indietro dal seguente: va
    /// cominciato dall'ultima pagina? (Una volta sola.)
    pub(super) fn opens_at_end(&mut self, path: &Path) -> bool {
        self.open_at_end.take().is_some_and(|p| fumetto_core::same_path(&p, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn around() -> Neighbours {
        Neighbours {
            next: Some(("v02.cbz".into(), "Vol. 2".into())),
            prev: Some(("v00.cbz".into(), "Vol. 0".into())),
            ..Neighbours::default()
        }
    }

    #[test]
    fn prima_si_dice_poi_a_un_gesto_nuovo_si_apre() {
        let mut n = around();
        let (from, t0) = (Path::new("v01.cbz"), Instant::now());
        assert_eq!(n.push(from, true, t0), Push::Offer("Vol. 2".into()));
        // il tasto tenuto giu': spinte continue, niente
        assert_eq!(n.push(from, true, t0 + Duration::from_millis(100)), Push::Wait);
        assert_eq!(n.push(from, true, t0 + Duration::from_millis(600)), Push::Open("v02.cbz".into()));
        assert!(!n.opens_at_end(Path::new("v02.cbz")), "il seguente si apre dall'inizio");
    }

    #[test]
    fn indietro_il_precedente_si_apre_dalla_fine() {
        let mut n = around();
        let (from, t0) = (Path::new("v01.cbz"), Instant::now());
        assert_eq!(n.push(from, false, t0), Push::Offer("Vol. 0".into()));
        assert_eq!(n.push(from, false, t0 + Duration::from_secs(1)), Push::Open("v00.cbz".into()));
        assert!(n.opens_at_end(Path::new("v00.cbz")));
        assert!(!n.opens_at_end(Path::new("v00.cbz")), "una volta sola");
    }

    #[test]
    fn la_proposta_scade_e_cambia_con_la_direzione() {
        let mut n = around();
        let (from, t0) = (Path::new("v01.cbz"), Instant::now());
        n.push(from, true, t0);
        // passato il tempo, si ricomincia dalla proposta
        assert_eq!(n.push(from, true, t0 + OFFER_HOLD), Push::Offer("Vol. 2".into()));
        // l'altra direzione e' un'altra proposta
        assert_eq!(n.push(from, false, t0 + OFFER_HOLD), Push::Offer("Vol. 0".into()));
        n.clear();
        assert_eq!(n.push(from, true, t0 + OFFER_HOLD), Push::Nothing);
    }
}
