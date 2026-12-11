//! L'aspetto delle app Nico: il tema e la grandezza dell'interfaccia, e la
//! lingua. Solo i dati, come si scrivono nei file delle impostazioni: i
//! colori e il disegno stanno in nico-stile. Cosi' anche le parti senza
//! grafica (il nucleo di NicoReader) li possono tenere.
//!
//! Il tema e la grandezza scelti in un'app valgono per tutte: stanno anche
//! in un file comune, [`Aspetto`], che ogni app rilegge quando torna in
//! primo piano.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub mod lingua;

/// Il tema delle app Nico. Nero e' quello di sempre di NicoReader: le tavole
/// sul nero, come quadri in una galleria.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Black,
    /// Scuro morbido: grigio antracite al posto del nero, meno contrasto.
    Graphite,
    /// Chiaro: fondo avorio e testi scuri, per leggere di giorno.
    Paper,
    /// Scuro con l'accento fucsia acceso, su un nero bluastro.
    Neon,
    /// Chiaro e caldo, come la carta ingiallita.
    Sepia,
    /// Chiaro, rosa tenue, l'accento ciliegia.
    Sakura,
    /// Blu notte, l'accento azzurro.
    Night,
    /// Verde scuro di bosco, l'accento verde.
    Forest,
    /// Nero con i testi color ambra, come un vecchio terminale.
    Amber,
    /// Nero, bianco e giallo come i cartelli: il massimo contrasto, per chi
    /// vede poco.
    Signal,
}

impl Theme {
    pub const ALL: [Theme; 10] = [
        Theme::Black,
        Theme::Graphite,
        Theme::Paper,
        Theme::Neon,
        Theme::Sepia,
        Theme::Sakura,
        Theme::Night,
        Theme::Forest,
        Theme::Amber,
        Theme::Signal,
    ];
}

/// Un tema che questa versione non conosce (scritto da una piu' nuova) vale
/// Nero: le altre impostazioni non si perdono.
impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "graphite" => Theme::Graphite,
            "paper" => Theme::Paper,
            "neon" => Theme::Neon,
            "sepia" => Theme::Sepia,
            "sakura" => Theme::Sakura,
            "night" => Theme::Night,
            "forest" => Theme::Forest,
            "amber" => Theme::Amber,
            "signal" => Theme::Signal,
            _ => Theme::Black,
        })
    }
}

/// Le grandezze dell'interfaccia che si possono scegliere, in percento.
pub const UI_SIZES: [u32; 4] = [90, 100, 115, 130];

/// L'aspetto scelto, comune alle app Nico: in `aspetto.json` nella cartella
/// dei dati di tutte (vedi [`Aspetto::path`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aspetto {
    pub theme: Theme,
    /// In percento, una di [`UI_SIZES`].
    pub ui_size: u32,
}

impl Default for Aspetto {
    fn default() -> Aspetto {
        Aspetto { theme: Theme::Black, ui_size: 100 }
    }
}

impl Aspetto {
    /// Dove sta: `Nico/aspetto.json` nella cartella dei dati del sistema
    /// (%APPDATA% su Windows, ~/Library/Application Support su macOS,
    /// ~/.local/share su Linux).
    pub fn path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("Nico").join("aspetto.json"))
    }

    /// Quello scritto in `path`; `None` se non c'e' (nessuna app l'ha ancora
    /// scelto) o non si legge.
    pub fn load(path: &Path) -> Option<Aspetto> {
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// Lo scrive in `path`: prima in un file accanto, poi al suo posto, cosi'
    /// un'altra app non ne legge mai uno a meta'.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        std::fs::rename(&tmp, path)
    }

    /// Quanto ingrandire l'interfaccia.
    pub fn scale(&self) -> f32 {
        ui_scale(self.ui_size)
    }
}

/// Quanto ingrandire l'interfaccia (1: come di serie) per una grandezza in
/// percento. Una fuori elenco (un file scritto a mano) vale la piu' vicina.
pub fn ui_scale(size: u32) -> f32 {
    let near = UI_SIZES.into_iter().min_by_key(|s| s.abs_diff(size)).unwrap_or(100);
    near as f32 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_temi_si_scrivono_e_si_rileggono() {
        for theme in Theme::ALL {
            let json = serde_json::to_string(&theme).unwrap();
            assert_eq!(serde_json::from_str::<Theme>(&json).unwrap(), theme, "{json}");
        }
        assert_eq!(serde_json::from_str::<Theme>(r#""da una versione nuova""#).unwrap(), Theme::Black);
    }

    #[test]
    fn l_aspetto_comune_si_scrive_e_si_rilegge() {
        let dir = std::env::temp_dir().join(format!("nico-aspetto-{}", std::process::id()));
        let path = dir.join("Nico").join("aspetto.json");
        assert_eq!(Aspetto::load(&path), None, "nessuna app l'ha ancora scelto");
        let chosen = Aspetto { theme: Theme::Night, ui_size: 115 };
        chosen.save(&path).unwrap();
        assert_eq!(Aspetto::load(&path), Some(chosen));
        assert_eq!(chosen.scale(), 1.15);
        // scritto da una versione con piu' campi, o con meno
        std::fs::write(&path, br#"{"theme": "paper", "altro": 1}"#).unwrap();
        assert_eq!(Aspetto::load(&path), Some(Aspetto { theme: Theme::Paper, ui_size: 100 }));
        std::fs::write(&path, b"non json").unwrap();
        assert_eq!(Aspetto::load(&path), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn la_grandezza_piu_vicina() {
        assert_eq!(UI_SIZES.map(ui_scale), [0.9, 1.0, 1.15, 1.3]);
        assert_eq!((ui_scale(120), ui_scale(0), ui_scale(1000)), (1.15, 0.9, 1.3));
    }
}
