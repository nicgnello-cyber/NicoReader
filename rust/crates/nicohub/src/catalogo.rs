//! Il catalogo: le app che NicoHub sa installare. Sta fra i file dell'ultima
//! Release ([`FILE`]), scritto quando si pubblica: per ogni app il nome, due
//! parole per dire cos'e', la versione, l'icona, e per ogni sistema il file
//! della Release da scaricare e cosa avviare una volta scompattato.
//!
//! ```json
//! {"apps": [{"id": "nicoreader", "name": "NicoReader", "version": "0.8.0", "icon": "libreria",
//!   "description": {"it": "Fumetti, manga e webtoon", "en": "Comics, manga and webtoons"},
//!   "files": {"windows-x64": {"asset": "NicoReader-windows-x64.zip", "run": "NicoReader.exe"}}}]}
//! ```
//!
//! Un'app nuova si aggiunge al catalogo, non a NicoHub: compare da sola.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use nico_aspetto::lingua::t;
use nico_rilasci::{Asset, Release};
use serde::Deserialize;

/// Il nome del catalogo fra i file della Release.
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
    /// Per sistema ([`platform`]): il file della Release e cosa avviare.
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

/// Su un sistema: il file della Release, e il percorso (dentro la cartella
/// dell'app, una volta scompattato) di cio' che si avvia.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Files {
    pub asset: String,
    pub run: String,
}

/// Un'app che si puo' installare qui: dal catalogo, con il suo file della
/// Release (misura e impronta comprese) e cosa avviare.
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
    /// Il catalogo da `app.json`; le app con un nome di cartella o un
    /// percorso da avviare che non vanno bene si lasciano fuori.
    pub fn parse(json: &[u8]) -> Option<Catalog> {
        let mut catalog: Catalog = serde_json::from_slice(json).ok()?;
        catalog.apps.retain(|a| safe_id(&a.id) && a.files.values().all(|f| safe_run(&f.run)));
        Some(catalog)
    }

    /// Le app che si possono installare su `platform`, con i loro file in
    /// `release` (quelle senza un file per questo sistema non ci sono).
    pub fn offers(&self, release: &Release, platform: &str) -> Vec<Offer> {
        self.apps
            .iter()
            .filter_map(|app| {
                let files = app.files.get(platform)?;
                let asset = release.asset(&files.asset)?.clone();
                Some(Offer { app: app.clone(), asset, run: files.run.clone() })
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

/// Il catalogo dell'ultima Release, chiesto a GitHub da `agent`: la Release
/// (per i file da scaricare, e per sapere se c'e' un NicoHub nuovo) e le
/// app. Da un thread a parte: ci mette qualche secondo, o non riesce.
pub fn fetch(agent: &str) -> Result<(Release, Catalog), String> {
    let release = nico_rilasci::latest(agent)?;
    let asset = release.asset(FILE).ok_or_else(|| {
        t("l’ultima versione non ha ancora app da installare", "the latest version has no apps to install yet")
            .to_owned()
    })?;
    let dir = std::env::temp_dir().join(format!("NicoHub-catalogo-{}", std::process::id()));
    let file = nico_rilasci::download(asset, &dir, agent, &mut |_| {}).map_err(|e| crate::installa::explain(&e))?;
    let bytes = std::fs::read(&file).map_err(|e| e.to_string());
    let _ = std::fs::remove_dir_all(&dir);
    let catalog = Catalog::parse(&bytes?)
        .ok_or_else(|| t("il catalogo delle app non si legge", "the app catalog can’t be read").to_owned())?;
    Ok((release, catalog))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample() -> Catalog {
        Catalog::parse(
            br#"{"apps": [
                {"id": "nicoreader", "name": "NicoReader", "version": "0.8.0", "icon": "libreria",
                 "description": {"it": "Fumetti, manga e webtoon", "en": "Comics, manga and webtoons"},
                 "files": {"linux-x64": {"asset": "NicoReader-linux-x64.tar.gz", "run": "NicoReader/nicoreader"},
                           "windows-x64": {"asset": "NicoReader-windows-x64.zip", "run": "NicoReader.exe"}}},
                {"id": "../fuori", "name": "Male", "version": "1.0", "description": {"it": "", "en": ""},
                 "files": {}},
                {"id": "furba", "name": "Furba", "version": "1.0", "description": {"it": "", "en": ""},
                 "files": {"linux-x64": {"asset": "x.tar.gz", "run": "../../bin/sh"}}}
            ]}"#,
        )
        .unwrap()
    }

    fn asset(name: &str) -> Asset {
        Asset { name: name.into(), url: format!("https://x/{name}"), size: 10, sha256: [0; 32] }
    }

    #[test]
    fn il_catalogo_si_legge_e_le_app_strane_restano_fuori() {
        let c = sample();
        assert_eq!(c.apps.len(), 1, "fuori dalla sua cartella non si scrive e non si avvia");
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
        let release = Release {
            version: "0.8.0".into(),
            url: String::new(),
            assets: vec![asset("NicoReader-linux-x64.tar.gz"), asset("app.json")],
        };
        let linux = c.offers(&release, "linux-x64");
        assert_eq!(linux.len(), 1);
        assert_eq!(
            (linux[0].asset.name.as_str(), linux[0].run.as_str()),
            ("NicoReader-linux-x64.tar.gz", "NicoReader/nicoreader")
        );
        assert!(c.offers(&release, "macos").is_empty(), "nessun file per macOS nel catalogo");
        assert!(c.offers(&release, "windows-x64").is_empty(), "nel catalogo si', ma non fra i file della Release");
    }

    /// Il catalogo che si pubblica con le Release (la versione la mette la
    /// CI): ogni file che nomina c'e' davvero fra i pacchetti.
    #[test]
    fn il_catalogo_vero() {
        let json = include_str!("../catalogo.json").replace("@VERSIONE@", env!("CARGO_PKG_VERSION"));
        let c = Catalog::parse(json.as_bytes()).expect("si legge");
        assert_eq!(c.apps.len(), 1, "nessuna app lasciata fuori");
        let reader = &c.apps[0];
        assert_eq!((reader.id.as_str(), reader.version.as_str()), ("nicoreader", env!("CARGO_PKG_VERSION")));
        let systems: Vec<&str> = reader.files.keys().map(String::as_str).collect();
        assert_eq!(systems, ["linux-x64", "macos", "windows-arm64", "windows-x64"]);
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
