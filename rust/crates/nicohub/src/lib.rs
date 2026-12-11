//! NicoHub: le app Nico in un posto solo. Arriva senza app; dal catalogo
//! dell'ultima Release ognuna si installa con un clic e compare fra le tue
//! app, come un'icona che la apre. Si aggiornano una per una, e il tema e la
//! grandezza dell'interfaccia scelti qui valgono per tutte.
//!
//! Le parti, tutte provate senza finestra:
//! - catalogo: le app che si possono installare, dalla Release;
//! - installate: quelle installate, ognuna nella sua cartella;
//! - installa: scaricare, controllare, scompattare, mettere al posto;
//! - stato: cosa c'e' e a che punto e';
//! - ui: cosa sta dove, e dove si clicca.
//!
//! La finestra (winit e la scheda video) sta nell'eseguibile, in finestra.rs.

pub mod catalogo;
pub mod installa;
pub mod installate;
pub mod stato;
pub mod ui;
