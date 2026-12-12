//! Il catalogo: le app che NicoHub sa installare. Sta sempre nello stesso
//! posto, il file [`FILE`] della pre-release "catalogo", e lo aggiorna la CI
//! ogni volta che si pubblica un'app (con il suo tag, "nicoreader-v0.7.2"):
//! cosi' ogni app ha la sua versione, e se ne aggiorna una le altre restano
//! come sono. Per ogni app il nome, due parole per dire cos'e', la versione,
//! l'icona, e per ogni sistema il file da scaricare (con la misura e
//! l'impronta SHA-256) e cosa avviare una volta scompattato.
//!
//! ```json
//! {"apps": [{"id": "nicoreader", "name": "NicoReader", "version": "0.7.2", "icon": "libreria",
//!   "description": {"it": "Fumetti, manga e webtoon", "en": "Comics, manga and webtoons"},
//!   "files": {"windows-x64": {"asset": "NicoReader-windows-x64.zip", "run": "NicoReader.exe",
//!     "url": "https://github.com/nicgnello-cyber/NicoReader/releases/download/nicoreader-v0.7.2/NicoReader-windows-x64.zip",
//!     "size": 3712345, "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"}}}]}
//! ```
//!
//! Un'app nuova si aggiunge al catalogo, non a NicoHub: compare da sola.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use nico_aspetto::lingua::t;
use nico_rilasci::{Asset, CATALOG_TAG, DOWNLOADS};
use serde::Deserialize;

/// Il nome del catalogo fra i file della pre-release "catalogo".
pub const FILE: &str = "app.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Catalog {
    pub apps: Vec<CatalogApp>,
}

/// Un'app del catalogo.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CatalogApp {
    /// Il nome della sua cartella: lettere minuscole, cifre e trattini.
    pub id: String,
    pub name: String,
    pub description: Words,
    pub version: String,
    /// Il nome della sua icona (vedi `ui::app_icon`); se manca, una generica.
    #[serde(default)]
    pub icon: String,
    /// Per sistema ([`platform`]): il file da scaricare e cosa avviare.
    pub files: BTreeMap<String, Files>,
}

/// Le stesse parole in italiano e in inglese.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Words {
    pub it: String,
    pub en: String,
}

impl Words {
    /// Nella lingua dell'interfaccia.
    pub fn get(&self) -> &str {
        t(&self.it, &self.en)
    }
}

/// Su un sistema: il file da scaricare (il nome, da dove, la misura e
/// l'impronta), e il percorso (dentro la cartella dell'app, una volta
/// scompattato) di cio' che si avvia.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Files {
    pub asset: String,
    pub run: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl Files {
    /// Il file da scaricare, se e' come deve essere: da una Release di
    /// NicoReader su GitHub, con il suo nome in fondo e un'impronta vera.
    fn download(&self) -> Option<Asset> {
        let tail = self.url.strip_prefix(DOWNLOADS)?.split_once('/')?.1;
        let named = tail == self.asset && !self.asset.contains(['/', '\\']);
        let sha256 = nico_rilasci::hex32(&self.sha256)?;
        (named && self.size > 0).then(|| Asset {
            name: self.asset.clone(),
            url: self.url.clone(),
            size: self.size,
            sha256,
        })
    }
}

/// Un'app che si puo' installare qui: dal catalogo, con il suo file da
/// scaricare (misura e impronta comprese) e cosa avviare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub app: CatalogApp,
    pub asset: Asset,
    pub run: String,
}

/// Questo sistema, come lo chiama il catalogo.
pub fn platform() -> &'static str {
    let arm = cfg!(target_arch = "aarch64");
    if cfg!(windows) {
        if arm { "windows-arm64" } else { "windows-x64" }
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if arm {
        "linux-arm64"
    } else {
        "linux-x64"
    }
}

impl Catalog {
    /// Il catalogo da `app.json`. Le app con qualcosa che non va (il nome
    /// della cartella, il percorso da avviare, un file da scaricare da
    /// altrove o senza impronta) si lasciano fuori.
    pub fn parse(json: &[u8]) -> Option<Catalog> {
        let mut catalog: Catalog = serde_json::from_slice(json).ok()?;
        catalog.apps.retain(|a| safe_id(&a.id) && a.files.values().all(|f| safe_run(&f.run) && f.download().is_some()));
        Some(catalog)
    }

    /// Le app che si possono installare su `platform` (quelle senza un file
    /// per questo sistema non ci sono).
    pub fn offers(&self, platform: &str) -> Vec<Offer> {
        self.apps
            .iter()
            .filter_map(|app| {
                let files = app.files.get(platform)?;
                Some(Offer { app: app.clone(), asset: files.download()?, run: files.run.clone() })
            })
            .collect()
    }
}

/// Un nome di cartella sicuro: lettere minuscole, cifre e trattini, non
/// vuoto e non piu' lungo di 40.
pub fn safe_id(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Un percorso che resta dentro la cartella dell'app: relativo, senza "..".
pub fn safe_run(run: &str) -> bool {
    !run.is_empty() && Path::new(run).components().all(|c| matches!(c, Component::Normal(_)))
}

/// Il catalogo, chiesto a GitHub da `agent`. Se non c'e' ancora (nessuna app
/// pubblicata) e' vuoto. Da un thread a parte: ci mette qualche secondo, o
/// non riesce.
pub fn fetch(agent: &str) -> Result<Catalog, String> {
    let Some(release) = nico_rilasci::tagged(CATALOG_TAG, agent)? else {
        return Ok(Catalog::default());
    };
    let asset = release
        .asset(FILE)
        .ok_or_else(|| t("il catalogo delle app non c’è", "the app catalog is missing").to_owned())?;
    let dir = std::env::temp_dir().join(format!("NicoHub-catalogo-{}", std::process::id()));
    let file = nico_rilasci::download(asset, &dir, agent, &mut |_| {}).map_err(|e| crate::installa::explain(&e))?;
    let bytes = std::fs::read(&file).map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&dir);
    Catalog::parse(&bytes?)
        .ok_or_else(|| t("il catalogo delle app non si legge", "the app catalog can’t be read").to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Un file del catalogo: `asset` pubblicato con il tag `tag`.
    pub(crate) fn file(tag: &str, asset: &str, run: &str, size: u64) -> String {
        format!(
            r#"{{"asset": "{asset}", "run": "{run}", "url": "{DOWNLOADS}{tag}/{asset}", "size": {size},
                "sha256": "{}"}}"#,
            "ab".repeat(32)
        )
    }

    pub(crate) fn sample() -> Catalog {
        let tag = "nicoreader-v0.8.0";
        let json = format!(
            r#"{{"apps": [
                {{"id": "nicoreader", "name": "NicoReader", "version": "0.8.0", "icon": "libreria",
                 "description": {{"it": "Fumetti, manga e webtoon", "en": "Comics, manga and webtoons"}},
                 "files": {{"linux-x64": {}, "windows-x64": {}}}}},
                {{"id": "../fuori", "name": "Male", "version": "1.0", "description": {{"it": "", "en": ""}},
                 "files": {{}}}},
                {{"id": "furba", "name": "Furba", "version": "1.0", "description": {{"it": "", "en": ""}},
                 "files": {{"linux-x64": {}}}}},
                {{"id": "altrove", "name": "Altrove", "version": "1.0", "description": {{"it": "", "en": ""}},
                 "files": {{"linux-x64": {{"asset": "a.zip", "run": "a", "url": "https://example.com/a.zip",
                                           "size": 1, "sha256": "{}"}}}}}}
            ]}}"#,
            file(tag, "NicoReader-linux-x64.tar.gz", "NicoReader/nicoreader", 18_400_000),
            file(tag, "NicoReader-windows-x64.zip", "NicoReader.exe", 19_000_000),
            file("furba-v1.0", "x.tar.gz", "../../bin/sh", 1),
            "ab".repeat(32),
        );
        Catalog::parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn il_catalogo_si_legge_e_le_app_strane_restano_fuori() {
        let c = sample();
        assert_eq!(c.apps.len(), 1, "fuori dalla sua cartella non si scrive e non si avvia, e si scarica da GitHub");
        let reader = &c.apps[0];
        assert_eq!(
            (reader.id.as_str(), reader.version.as_str(), reader.icon.as_str()),
            ("nicoreader", "0.8.0", "libreria")
        );
        assert_eq!(Catalog::parse(b"non json"), None);
        assert_eq!(Catalog::parse(br#"{"apps": []}"#), Some(Catalog::default()));
    }

    #[test]
    fn si_offre_solo_cio_che_ha_un_file_per_questo_sistema() {
        let c = sample();
        let linux = c.offers("linux-x64");
        assert_eq!(linux.len(), 1);
        let offer = &linux[0];
        assert_eq!(
            (offer.asset.name.as_str(), offer.run.as_str()),
            ("NicoReader-linux-x64.tar.gz", "NicoReader/nicoreader")
        );
        assert_eq!(offer.asset.url, format!("{DOWNLOADS}nicoreader-v0.8.0/NicoReader-linux-x64.tar.gz"));
        assert_eq!((offer.asset.size, offer.asset.sha256), (18_400_000, [0xab; 32]));
        assert!(c.offers("macos").is_empty(), "nessun file per macOS");
    }

    #[test]
    fn i_file_da_scaricare() {
        let good = Files {
            asset: "A.zip".into(),
            run: "A.exe".into(),
            url: format!("{DOWNLOADS}a-v1.0/A.zip"),
            size: 10,
            sha256: "00".repeat(32),
        };
        assert!(good.download().is_some());
        let bad = |f: Files| f.download().is_none();
        assert!(bad(Files { url: format!("{DOWNLOADS}a-v1.0/B.zip"), ..good.clone() }), "un altro nome");
        assert!(bad(Files { url: format!("{DOWNLOADS}A.zip"), ..good.clone() }), "senza tag");
        assert!(bad(Files { url: "https://example.com/a-v1.0/A.zip".into(), ..good.clone() }), "da altrove");
        assert!(bad(Files { sha256: "00".into(), ..good.clone() }), "impronta corta");
        assert!(bad(Files { size: 0, ..good.clone() }), "vuoto");
        assert!(bad(Files { asset: "x/A.zip".into(), url: format!("{DOWNLOADS}a-v1.0/x/A.zip"), ..good }));
    }

    /// Il modello di NicoReader (crates/fumetto/catalogo.json), come lo
    /// pubblica la CI: NicoHub lo legge, e su ogni sistema che nomina c'e'
    /// NicoReader da installare.
    #[test]
    fn il_modello_di_nicoreader_pubblicato() {
        let model = include_bytes!("../../fumetto/catalogo.json");
        let packed = &mut |_: &str| Ok(nico_rilasci::catalogo::Packed { size: 18_000_000, sha256: [7; 32] });
        let json = nico_rilasci::catalogo::publish(None, model, "0.7.2", "nicoreader-v0.7.2", packed).unwrap();
        let c = Catalog::parse(&json).expect("si legge");
        assert_eq!(c.apps.len(), 1, "nessuna app lasciata fuori");
        assert_eq!((c.apps[0].id.as_str(), c.apps[0].version.as_str()), ("nicoreader", "0.7.2"));
        let systems: Vec<&str> = c.apps[0].files.keys().map(String::as_str).collect();
        assert_eq!(systems, ["linux-x64", "macos", "windows-arm64", "windows-x64"]);
        for system in systems {
            let offers = c.offers(system);
            assert_eq!(offers.len(), 1, "{system}");
            assert!(offers[0].asset.url.contains("/nicoreader-v0.7.2/NicoReader-"), "{}", offers[0].asset.url);
        }
    }

    /// Il modello di NicoVideo (crates/nicovideo/catalogo.json), pubblicato
    /// nel catalogo dove c'e' gia' NicoReader: ci sono tutte e due.
    #[test]
    fn il_modello_di_nicovideo_accanto_a_nicoreader() {
        let packed = &mut |_: &str| Ok(nico_rilasci::catalogo::Packed { size: 9_000_000, sha256: [3; 32] });
        let reader = include_bytes!("../../fumetto/catalogo.json");
        let video = include_bytes!("../../nicovideo/catalogo.json");
        let json = nico_rilasci::catalogo::publish(None, reader, "0.7.1", "nicoreader-v0.7.1", packed).unwrap();
        let json = nico_rilasci::catalogo::publish(Some(&json), video, "0.1.0", "nicovideo-v0.1.0", packed).unwrap();
        let c = Catalog::parse(&json).expect("si legge");
        let ids: Vec<&str> = c.apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["nicoreader", "nicovideo"]);
        for system in ["linux-x64", "macos", "windows-arm64", "windows-x64"] {
            let offers = c.offers(system);
            assert_eq!(offers.len(), 2, "{system}");
            assert!(offers[1].asset.url.contains("/nicovideo-v0.1.0/NicoVideo-"));
        }
        assert_eq!(c.apps[1].icon, "video");
    }

    #[test]
    fn nomi_e_percorsi_sicuri() {
        assert!(safe_id("nicoreader") && safe_id("lettore-video-2"));
        assert!(!safe_id("") && !safe_id("Nico") && !safe_id("a/b") && !safe_id("..") && !safe_id(&"a".repeat(41)));
        assert!(safe_run("NicoReader.exe") && safe_run("NicoReader/nicoreader") && safe_run("NicoReader.app"));
        assert!(!safe_run("") && !safe_run("../x") && !safe_run("/bin/sh") && !safe_run("a/../../b"));
        assert!(["windows-x64", "windows-arm64", "macos", "linux-x64", "linux-arm64"].contains(&platform()));
    }
}
