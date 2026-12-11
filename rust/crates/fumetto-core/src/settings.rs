//! Le preferenze che valgono per tutti i volumi, in `impostazioni.json`
//! accanto ai progressi. Come i progressi: si scrive un temporaneo e poi lo si
//! rinomina, e un file illeggibile vale come le preferenze di partenza.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// La barra in alto, con i tasti.
    pub hud: bool,
    /// Le cartelle della libreria.
    pub library: Vec<PathBuf>,
    /// I server della libreria (Komga, Kavita), con nome e password.
    pub servers: Vec<crate::remote::Server>,
    /// Riconoscere i webtoon (strisce molto piu' alte che larghe) all'apertura
    /// e leggerli a nastro.
    pub webtoon: bool,
    /// Rifilare i margini uniformi delle scansioni (C).
    pub trim: bool,
    /// Migliorare con Real-ESRGAN le pagine mostrate piu' grandi dei loro
    /// pixel (U). L'ingranditore sta nell'eseguibile.
    pub upscale: bool,
    /// Secondi fra una pagina e la successiva nella presentazione (S).
    pub slideshow: u32,
    /// Luminosita', contrasto e gamma delle pagine, da -100 a 100 (0: come
    /// sono). Li applica la scheda video a ogni fotogramma.
    pub brightness: i32,
    pub contrast: i32,
    pub gamma: i32,
    /// La lente: quante volte ingrandisce, e il suo raggio in punti.
    pub lens_zoom: f32,
    pub lens_size: f32,
    /// I tasti scelti da chi legge, per nome del comando ("lente": ["Z"]);
    /// i comandi che non ci sono hanno i tasti di serie.
    pub keys: BTreeMap<String, Vec<String>>,
    /// Chiedere a GitHub, a ogni avvio, se c'e' una versione nuova.
    pub check_updates: bool,
    /// All'avvio senza un volume da aprire, riaprire l'ultimo letto. Spento
    /// di serie: si comincia dalla libreria (o dagli ultimi letti).
    pub resume_last: bool,
    /// L'ultima versione nuova gia' proposta: non la si ripropone.
    pub update_offered: String,
    /// La versione dell'ultimo avvio: se e' cambiata, NicoReader e' stato
    /// aggiornato e lo dice.
    pub last_version: String,
    /// La libreria per cartelle invece che per serie, e l'ultima cartella
    /// guardata: alla riapertura si ritrova li'.
    pub library_folders: bool,
    pub library_folder: Option<PathBuf>,
    /// Come si ordina la libreria.
    pub library_sort: LibrarySort,
    /// Quanto sono grandi le miniature delle pagine (+ e -), rispetto alla
    /// misura di partenza.
    pub thumb_size: f32,
    /// Le ricerche della libreria salvate con un nome: stanno fra i tag.
    pub saved_searches: Vec<SavedSearch>,
    /// L'aspetto dell'app: i colori dell'interfaccia e del fondo attorno
    /// alle tavole.
    pub theme: Theme,
    /// La grandezza dell'interfaccia (testi, barre, controlli), in percento
    /// di quella di serie: una di [`UI_SIZES`]. Le pagine non cambiano.
    pub ui_size: u32,
    /// Mentre si legge, il fondo attorno alle tavole si tinge appena del
    /// colore della pagina aperta.
    pub ambient: bool,
}

/// Le grandezze dell'interfaccia che si possono scegliere, in percento.
pub const UI_SIZES: [u32; 4] = [90, 100, 115, 130];

/// Una ricerca della libreria con il suo nome ("Wolverine da leggere":
/// "personaggio:wolverine -tag:letto").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSearch {
    pub name: String,
    pub query: String,
}

impl Settings {
    /// Salva una ricerca; una con lo stesso nome (senza badare alle
    /// maiuscole) la sostituisce.
    pub fn save_search(&mut self, name: &str, query: &str) {
        let search = SavedSearch { name: name.trim().to_owned(), query: query.trim().to_owned() };
        match self.saved_searches.iter_mut().find(|s| crate::library::same_name(&s.name, &search.name)) {
            Some(old) => *old = search,
            None => self.saved_searches.push(search),
        }
    }

    /// Toglie una ricerca salvata, per nome.
    pub fn forget_search(&mut self, name: &str) {
        self.saved_searches.retain(|s| s.name != name);
    }

    /// Quanto ingrandire l'interfaccia (1: come di serie). Una grandezza
    /// fuori elenco (un file scritto a mano) vale la piu' vicina.
    pub fn ui_scale(&self) -> f32 {
        let near = UI_SIZES.into_iter().min_by_key(|s| s.abs_diff(self.ui_size)).unwrap_or(100);
        near as f32 / 100.0
    }
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            hud: true,
            library: Vec::new(),
            servers: Vec::new(),
            webtoon: true,
            trim: false,
            upscale: false,
            slideshow: 5,
            brightness: 0,
            contrast: 0,
            gamma: 0,
            lens_zoom: 2.5,
            lens_size: 150.0,
            keys: BTreeMap::new(),
            check_updates: true,
            resume_last: false,
            update_offered: String::new(),
            last_version: String::new(),
            library_folders: false,
            library_folder: None,
            library_sort: LibrarySort::Name,
            thumb_size: 1.0,
            saved_searches: Vec::new(),
            theme: Theme::Black,
            ui_size: 100,
            ambient: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let mut s: Settings =
            std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // le password dei server stanno nel portachiavi (vedi keychain)
        for server in &mut s.servers {
            if server.password.is_empty()
                && !server.user.is_empty()
                && let Some(password) = crate::keychain::load(&server.url, &server.user)
            {
                server.password = password;
            }
        }
        s
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        // nel file le password che il portachiavi non ha preso, e basta
        let mut written = self.clone();
        for server in &mut written.servers {
            if !server.password.is_empty() && crate::keychain::store(&server.url, &server.user, &server.password) {
                server.password.clear();
            }
        }
        // con una password dentro, il file e' solo di chi lo possiede
        crate::files::write_private(path, &serde_json::to_vec_pretty(&written).map_err(io::Error::other)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_ordine_della_libreria() {
        let s: Settings = serde_json::from_str(r#"{"hud": false, "library_sort": "read"}"#).unwrap();
        assert_eq!((s.hud, s.library_sort), (false, LibrarySort::Read));
        let s: Settings = serde_json::from_str(r#"{"hud": false, "library_sort": "da una versione nuova"}"#).unwrap();
        assert_eq!((s.hud, s.library_sort), (false, LibrarySort::Name), "un ordine sconosciuto non perde il resto");
        let json = serde_json::to_string(&Settings { library_sort: LibrarySort::Year, ..Settings::default() }).unwrap();
        assert!(json.contains(r#""library_sort":"year""#), "{json}");
    }

    #[test]
    fn la_grandezza_dell_interfaccia() {
        let s = Settings::default();
        assert_eq!((s.ui_size, s.ui_scale(), s.ambient), (100, 1.0, false), "di serie come prima");
        let old: Settings = serde_json::from_str(r#"{"hud": true}"#).unwrap();
        assert_eq!((old.ui_scale(), old.ambient), (1.0, false), "chi aggiorna non vede cambiare niente");
        let by_hand: Settings = serde_json::from_str(r#"{"ui_size": 120}"#).unwrap();
        assert_eq!(by_hand.ui_scale(), 1.15, "fuori elenco: la piu' vicina");
        let tiny: Settings = serde_json::from_str(r#"{"ui_size": 0}"#).unwrap();
        assert_eq!(tiny.ui_scale(), 0.9, "mai meno della piu' piccola");
    }

    #[test]
    fn il_tema() {
        let s: Settings = serde_json::from_str(r#"{"hud": false, "theme": "paper"}"#).unwrap();
        assert_eq!((s.hud, s.theme), (false, Theme::Paper));
        let s: Settings = serde_json::from_str(r#"{"hud": false, "theme": "da una versione nuova"}"#).unwrap();
        assert_eq!((s.hud, s.theme), (false, Theme::Black), "un tema sconosciuto non perde il resto");
        let old: Settings = serde_json::from_str(r#"{"hud": true}"#).unwrap();
        assert_eq!(old.theme, Theme::Black, "chi aggiorna resta sul nero");
        for theme in Theme::ALL {
            let json = serde_json::to_string(&Settings { theme, ..Settings::default() }).unwrap();
            assert_eq!(serde_json::from_str::<Settings>(&json).unwrap().theme, theme, "{json}");
        }
    }

    #[test]
    fn le_ricerche_salvate() {
        let mut s = Settings::default();
        s.save_search("Wolverine da leggere", "personaggio:wolverine -tag:letto ");
        s.save_search("Manga", "tipo:manga");
        assert_eq!(s.saved_searches[0].query, "personaggio:wolverine -tag:letto", "senza spazi ai lati");
        // lo stesso nome, con altre maiuscole: la si sostituisce
        s.save_search("wolverine DA LEGGERE", "personaggio:wolverine");
        assert_eq!(s.saved_searches.len(), 2);
        assert_eq!(s.saved_searches[0].query, "personaggio:wolverine");
        s.forget_search("Manga");
        assert_eq!(s.saved_searches.len(), 1);
        // un file senza la voce: nessuna
        let old: Settings = serde_json::from_str(r#"{"hud": true}"#).unwrap();
        assert!(old.saved_searches.is_empty());
    }

    #[test]
    fn si_ricorda_la_barra_nascosta() {
        let path = std::env::temp_dir().join(format!("fumetto-impostazioni-{}", std::process::id())).join("i.json");
        assert!(Settings::load(&path).hud, "di partenza la barra c'e'");
        Settings { hud: false, ..Settings::default() }.save(&path).unwrap();
        assert!(!Settings::load(&path).hud);
        std::fs::write(&path, b"rovinato").unwrap();
        assert!(Settings::load(&path).hud, "file illeggibile: preferenze di partenza");
        // un file di una versione precedente, senza le voci nuove: valgono quelle di partenza
        std::fs::write(&path, br#"{"hud": false}"#).unwrap();
        let old = Settings::load(&path);
        assert!(!old.hud && old.webtoon && !old.upscale && old.slideshow == 5);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}

/// Come si ordina la libreria: per nome, dai piu' recenti fra gli aggiunti o
/// fra i letti, per anno di uscita.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    #[default]
    Name,
    Added,
    Read,
    Year,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 4] = [LibrarySort::Name, LibrarySort::Added, LibrarySort::Read, LibrarySort::Year];
}

/// L'aspetto dell'app. Nero e' quello di sempre: le tavole sul nero, come
/// quadri in una galleria.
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

/// Un ordine che questa versione non conosce (scritto da una piu' nuova)
/// vale "per nome": le altre impostazioni non si perdono.
impl<'de> Deserialize<'de> for LibrarySort {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(d)?.as_str() {
            "added" => LibrarySort::Added,
            "read" => LibrarySort::Read,
            "year" => LibrarySort::Year,
            _ => LibrarySort::Name,
        })
    }
}
