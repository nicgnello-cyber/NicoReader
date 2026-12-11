//! Le Release di GitHub delle app Nico, che stanno tutte nel repository di
//! NicoReader:
//! - NicoHub si pubblica con i tag "v0.7.1": le sue sono le Release normali,
//!   e l'ultima e' [`LATEST`];
//! - ogni app che NicoHub installa si pubblica con il suo tag
//!   ("nicoreader-v0.7.1"), in una "pre-release" (non e' l'ultima: si scarica
//!   solo da dentro NicoHub);
//! - il catalogo delle app sta sempre nella pre-release "catalogo", e lo
//!   aggiorna la CI a ogni app pubblicata.
//!
//! Qui: chiedere una Release, i suoi file con l'impronta SHA-256 che da'
//! GitHub, scaricarli controllandoli, confrontare le versioni; e per l'app
//! che si aggiorna da se', installare la versione nuova (vedi [`aggiorna`]).
//!
//! Le richieste le fa curl (c'e' in Windows 10 e 11, in macOS e in ogni
//! Linux): niente librerie di rete negli eseguibili per poche domande al
//! giorno. A GitHub arriva solo la richiesta delle pagine pubbliche delle
//! Release, nient'altro.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sha2::{Digest, Sha256};

pub mod aggiorna;
pub mod catalogo;

/// L'ultima Release pubblicata, quella di NicoHub (le bozze e le
/// "pre-release" non contano).
pub const LATEST: &str = "https://api.github.com/repos/nicgnello-cyber/NicoReader/releases/latest";

/// Le Release per tag: si aggiunge il tag.
pub const TAGS: &str = "https://api.github.com/repos/nicgnello-cyber/NicoReader/releases/tags/";

/// Le pagine delle Release: solo queste si aprono nel browser.
pub const PAGES: &str = "https://github.com/nicgnello-cyber/NicoReader/releases/";

/// Da dove si scaricano i file delle Release: solo da qui.
pub const DOWNLOADS: &str = "https://github.com/nicgnello-cyber/NicoReader/releases/download/";

/// Il tag della pre-release con il catalogo delle app.
pub const CATALOG_TAG: &str = "catalogo";

/// Una Release: il suo tag ("nicoreader-v0.7.1"), la versione che dice il
/// tag ("0.7.1"; vuota se non ne dice, come "catalogo"), la sua pagina da
/// aprire nel browser, e i suoi file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: String,
    pub url: String,
    pub assets: Vec<Asset>,
}

impl Release {
    /// Il file della Release con questo nome.
    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Un file della Release, con la misura e l'impronta SHA-256 che da' GitHub:
/// lo scaricato si controlla contro di loro prima di usarlo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// Perche' un file non e' arrivato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// La rete o curl: quello che dice curl.
    Network(String),
    /// Arrivato, ma non e' quello della Release (misura o impronta diverse).
    Damaged,
    /// Il disco: non si e' potuto scrivere o rileggere.
    Disk(String),
}

/// L'ultima Release (quella di NicoHub), chiesta a GitHub da `agent`
/// ("NicoHub/0.7.1"). Puo' metterci qualche secondo (o non riuscire, senza
/// rete): va chiamata da un thread a parte.
pub fn latest(agent: &str) -> Result<Release, String> {
    match ask(LATEST, agent)? {
        Some(release) if !release.version.is_empty() => Ok(release),
        Some(_) => Err("l’ultima Release non ha una versione".to_owned()),
        None => Err("nessuna Release pubblicata".to_owned()),
    }
}

/// La Release con questo tag (anche una pre-release), come [`latest`];
/// `None` se non c'e'.
pub fn tagged(tag: &str, agent: &str) -> Result<Option<Release>, String> {
    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)) {
        return Err(format!("tag che non va: {tag}"));
    }
    ask(&format!("{TAGS}{tag}"), agent)
}

/// Chiede una Release a GitHub; `None` se non c'e'. Senza --fail: anche le
/// risposte d'errore di GitHub dicono cosa non va (il limite di richieste,
/// per esempio).
fn ask(url: &str, agent: &str) -> Result<Option<Release>, String> {
    let mut curl = curl(agent);
    curl.args(["--max-time", "15", "--header", "Accept: application/vnd.github+json"])
        .arg(url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = curl.output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(curl_error(&out.stderr));
    }
    if let Some(release) = parse(&out.stdout) {
        return Ok(Some(release));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    match v["message"].as_str() {
        Some("Not Found") => Ok(None),
        Some(message) => Err(format!("GitHub: {message}")),
        None => Err("risposta di GitHub che non si legge".to_owned()),
    }
}

/// La Release dalla risposta di GitHub (le bozze no).
pub fn parse(json: &[u8]) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    if v["draft"].as_bool() == Some(true) {
        return None;
    }
    let tag = v["tag_name"].as_str().filter(|t| !t.is_empty())?.to_owned();
    let version = version_of(&tag).unwrap_or_default().to_owned();
    let url = v["html_url"].as_str().filter(|u| u.starts_with(PAGES))?.to_owned();
    // i file senza impronta, o da un altro indirizzo, non si usano
    let assets = v["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(DOWNLOADS))?;
            let sha256 = hex32(a["digest"].as_str()?.strip_prefix("sha256:")?)?;
            Some(Asset { name: a["name"].as_str()?.to_owned(), url: url.to_owned(), size: a["size"].as_u64()?, sha256 })
        })
        .collect();
    Some(Release { tag, version, url, assets })
}

/// La versione che dice un tag: "v0.7.1", "nicoreader-v0.7.1" e "0.7.1"
/// dicono "0.7.1"; "catalogo" nessuna.
pub fn version_of(tag: &str) -> Option<&str> {
    let version = match tag.rsplit_once("-v") {
        Some((_, v)) => v,
        None => tag.strip_prefix('v').unwrap_or(tag),
    };
    numbers(version).map(|_| version)
}

/// Scarica `asset` nella cartella `dir` e lo controlla: misura e impronta
/// devono essere quelle che dice GitHub (se no, il file si cancella).
/// `progress` riceve i byte arrivati, ogni decimo di secondo circa. Puo'
/// metterci minuti: da un thread a parte.
pub fn download(asset: &Asset, dir: &Path, agent: &str, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, Error> {
    std::fs::create_dir_all(dir).map_err(|e| Error::Disk(e.to_string()))?;
    let file = dir.join(&asset.name);
    let mut curl = curl(agent);
    curl.args(["--fail", "--globoff", "--proto", "=https", "--proto-redir", "=https"])
        .args(["--connect-timeout", "15", "--speed-limit", "1024", "--speed-time", "60"])
        .arg("--output")
        .arg(&file)
        .arg(&asset.url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut child = curl.spawn().map_err(|e| Error::Network(format!("curl: {e}")))?;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Ok(meta) = std::fs::metadata(&file) {
                    progress(meta.len().min(asset.size));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(Error::Network(e.to_string()));
            }
        }
    };
    if !status.success() {
        let mut err = Vec::new();
        if let Some(mut pipe) = child.stderr.take() {
            let _ = pipe.read_to_end(&mut err);
        }
        let _ = std::fs::remove_file(&file);
        return Err(Error::Network(curl_error(&err)));
    }
    progress(asset.size);
    if let Err(e) = check(&file, asset) {
        let _ = std::fs::remove_file(&file);
        return Err(e);
    }
    Ok(file)
}

/// Il file e' quello che dice GitHub: stessa misura, stessa impronta.
pub fn check(file: &Path, asset: &Asset) -> Result<(), Error> {
    let (size, sha256) = fingerprint(file).map_err(|e| Error::Disk(e.to_string()))?;
    if size != asset.size || sha256 != asset.sha256 {
        return Err(Error::Damaged);
    }
    Ok(())
}

/// La misura e l'impronta SHA-256 di un file.
pub fn fingerprint(file: &Path) -> std::io::Result<(u64, [u8; 32])> {
    let mut f = std::fs::File::open(file)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&buf[..n]);
    }
    Ok((size, hash.finalize().into()))
}

/// `candidate` e' piu' nuova di `current`? Si confrontano i numeri
/// (0.10.0 viene dopo 0.9.0); una versione che non si legge non e' nuova.
pub fn newer(candidate: &str, current: &str) -> bool {
    match (numbers(candidate), numbers(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Un comando da lanciare senza che su Windows si apra la finestra nera
/// della console.
pub fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// curl con le opzioni di sempre: segue i rimandi, tace ma dice cosa non va.
fn curl(agent: &str) -> Command {
    let mut curl = Command::new("curl");
    curl.args(["--location", "--silent", "--show-error", "--user-agent", agent]).stdin(Stdio::null());
    hide_window(&mut curl);
    curl
}

/// Cio' che curl scrive quando qualcosa va storto, senza il suo nome davanti.
fn curl_error(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr).trim().trim_start_matches("curl: ").to_owned()
}

/// 64 cifre esadecimali in 32 byte (un'impronta SHA-256).
pub fn hex32(s: &str) -> Option<[u8; 32]> {
    let s = s.as_bytes();
    if s.len() != 64 {
        return None;
    }
    let mut out = [0; 32];
    for (i, pair) in s.chunks(2).enumerate() {
        out[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

/// "0.2.0" -> [0, 2, 0]; "1.2" vale 1.2.0.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let mut parts = version.trim().split('.');
    for slot in &mut out {
        match parts.next() {
            Some(p) => *slot = p.parse().ok()?,
            None => break,
        }
    }
    parts.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_risposta_di_github() {
        let json =
            br#"{"tag_name": "v0.2.0", "html_url": "https://github.com/nicgnello-cyber/NicoReader/releases/tag/v0.2.0",
                        "draft": false, "prerelease": false, "assets": []}"#;
        assert_eq!(
            parse(json),
            Some(Release {
                tag: "v0.2.0".into(),
                version: "0.2.0".into(),
                url: "https://github.com/nicgnello-cyber/NicoReader/releases/tag/v0.2.0".into(),
                assets: Vec::new(),
            })
        );
        let page = |tag: &str, more: &str| {
            format!(r#"{{"tag_name": "{tag}", "html_url": "{PAGES}tag/{tag}"{more}}}"#).into_bytes()
        };
        let version = |json: Vec<u8>| parse(&json).map(|r| r.version);
        assert_eq!(version(page("0.3.0", "")), Some("0.3.0".into()), "anche senza la v");
        assert_eq!(version(page("nicoreader-v0.8.1", r#", "prerelease": true"#)), Some("0.8.1".into()), "di un'app");
        assert_eq!(version(page("catalogo", r#", "prerelease": true"#)), Some(String::new()), "senza versione");
        assert_eq!(version(page("v0.3.0", r#", "draft": true"#)), None, "le bozze no");
        assert_eq!(parse(br#"{"tag_name": "v0.3.0", "html_url": "https://example.com/x"}"#), None, "solo GitHub");
        assert_eq!(parse(br#"{"message": "Not Found"}"#), None);
        assert_eq!(parse(b"<html>"), None);
    }

    #[test]
    fn la_versione_nel_tag() {
        assert_eq!(version_of("v0.7.1"), Some("0.7.1"));
        assert_eq!(version_of("0.7.1"), Some("0.7.1"));
        assert_eq!(version_of("nicoreader-v0.7.2"), Some("0.7.2"));
        assert_eq!(version_of("lettore-video-v1.0"), Some("1.0"));
        assert_eq!(version_of("catalogo"), None);
        assert_eq!(version_of("lettore-video"), None);
        assert_eq!(version_of("nicoreader-v"), None);
        assert_eq!(version_of("v0.8.0-beta"), None);
    }

    #[test]
    fn i_file_della_release() {
        let digest = "a9ecf37d7c437beebe86a9df6cac3d97cdf63f8be9c92764674b24a4b6669902";
        let json = format!(
            r#"{{"tag_name": "v0.3.0", "html_url": "{PAGES}tag/v0.3.0", "assets": [
                {{"name": "NicoHub-windows-x64-setup.exe", "size": 11665139, "digest": "sha256:{digest}",
                  "browser_download_url": "{DOWNLOADS}v0.3.0/NicoHub-windows-x64-setup.exe"}},
                {{"name": "senza-impronta.zip", "size": 1,
                  "browser_download_url": "{DOWNLOADS}v0.3.0/senza-impronta.zip"}},
                {{"name": "altrove.exe", "size": 1, "digest": "sha256:{digest}",
                  "browser_download_url": "https://example.com/altrove.exe"}}
            ]}}"#
        );
        let r = parse(json.as_bytes()).unwrap();
        assert_eq!(r.assets.len(), 1, "solo i file con l'impronta, e da GitHub");
        let a = r.asset("NicoHub-windows-x64-setup.exe").unwrap();
        assert_eq!(a.size, 11665139);
        assert_eq!(a.sha256[..3], [0xa9, 0xec, 0xf3]);
        assert_eq!(r.asset("senza-impronta.zip"), None);
        assert_eq!(hex32("zz"), None);
    }

    #[test]
    fn quale_e_piu_nuova() {
        assert!(newer("0.2.0", "0.1.1"));
        assert!(newer("0.10.0", "0.9.3"), "i numeri, non le lettere");
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.1.1", "0.1.1"));
        assert!(!newer("0.1.0", "0.1.1"));
        assert!(!newer("0.2.0-beta", "0.1.1"), "non si legge: non e' nuova");
        assert!(!newer("1.2.3.4", "0.1.0"));
    }

    #[test]
    fn il_file_scaricato_si_controlla() {
        let dir = std::env::temp_dir().join(format!("nico-rilasci-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("f");
        std::fs::write(&file, b"NicoReader").unwrap();
        let asset = |bytes: &[u8]| Asset {
            name: "f".into(),
            url: String::new(),
            size: bytes.len() as u64,
            sha256: Sha256::digest(bytes).into(),
        };
        assert_eq!(check(&file, &asset(b"NicoReader")), Ok(()));
        assert_eq!(check(&file, &asset(b"NicoReadeR")), Err(Error::Damaged), "impronta diversa");
        let short = Asset { size: 3, ..asset(b"NicoReader") };
        assert_eq!(check(&file, &short), Err(Error::Damaged), "misura diversa");
        assert!(matches!(check(&dir.join("manca"), &short), Err(Error::Disk(_))));
        let _ = std::fs::remove_dir_all(dir);
    }
}
