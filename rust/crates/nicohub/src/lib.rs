//! NicoHub: le app Nico in un posto solo. Arriva senza app; dal catalogo
//! ognuna si installa con un clic e compare fra le tue app, come un'icona
//! che la apre. Ogni app ha la sua versione e si aggiorna da qui, una per
//! una; NicoHub si aggiorna da se'. Il tema e la grandezza dell'interfaccia
//! scelti qui valgono per tutte.
//!
//! Le parti, tutte provate senza finestra:
//! - catalogo: le app che si possono installare (il catalogo sta sempre
//!   nello stesso posto, e lo aggiorna la CI quando si pubblica un'app);
//! - installate: quelle installate, ognuna nella sua cartella;
//! - installa: scaricare, controllare, scompattare, mettere al posto;
//! - stato: cosa c'e' e a che punto e' (anche l'aggiornamento di NicoHub);
//! - ui: cosa sta dove, e dove si clicca.
//!
//! La finestra (winit e la scheda video) sta nell'eseguibile, in finestra.rs.

pub mod catalogo;
pub mod installa;
pub mod installate;
pub mod stato;
pub mod ui;
