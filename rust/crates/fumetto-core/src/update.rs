//! Se c'e' una versione nuova di NicoReader: si chiede a GitHub qual e'
//! l'ultima Release pubblicata e la si confronta con questa (le Release e i
//! loro file stanno in nico-rilasci, comune alle app Nico).
//!
//! Se si puo', la versione nuova si installa da se' (vedi `installa`).

pub mod installa;

pub use nico_rilasci::{Asset, LATEST, Release, newer, parse};

/// Chi chiede, per GitHub.
const AGENT: &str = concat!("NicoReader/", env!("CARGO_PKG_VERSION"));

/// L'ultima Release pubblicata. Puo' metterci qualche secondo (o non
/// riuscire, senza rete): va chiamata da un thread a parte.
pub fn latest() -> Result<Release, String> {
    nico_rilasci::latest(AGENT)
}
