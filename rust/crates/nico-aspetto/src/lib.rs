//! L'aspetto delle app Nico: il tema e la grandezza dell'interfaccia.
//! Solo i dati, come si scrivono nei file delle impostazioni: i colori e il
//! disegno stanno in nico-stile. Cosi' anche le parti senza grafica (il
//! nucleo di NicoReader) li possono tenere.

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
    fn la_grandezza_piu_vicina() {
        assert_eq!(UI_SIZES.map(ui_scale), [0.9, 1.0, 1.15, 1.3]);
        assert_eq!((ui_scale(120), ui_scale(0), ui_scale(1000)), (1.15, 0.9, 1.3));
    }
}
