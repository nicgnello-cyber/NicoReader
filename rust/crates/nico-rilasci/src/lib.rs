//! Le Release di GitHub delle app Nico, che stanno tutte nel repository di
//! NicoReader: qual e' l'ultima, i suoi file con l'impronta SHA-256 che da'
//! GitHub, scaricarli controllandoli, confrontare le versioni.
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

/// L'ultima Release pubblicata (le bozze e le "pre-release" non contano).
pub const LATEST: &str = "https://api.github.com/repos/nicgnello-cyber/NicoReader/releases/latest";

/// Le pagine delle Release: solo queste si aprono nel browser.
pub const PAGES: &str = "https://github.com/nicgnello-cyber/NicoReader/releases/";

/// Da dove si scaricano i file delle Release: solo da qui.
pub const DOWNLOADS: &str = "https://github.com/nicgnello-cyber/NicoReader/releases/download/";

/// Il file che NicoHub scrive nella cartella di ogni app che installa.
pub const HUB_RECORD: &str = "nicohub.json";

/// L'app che gira da `exe` l'ha installata NicoHub (accanto, o qualche
/// cartella piu' su, c'e' [`HUB_RECORD`]: su macOS l'eseguibile sta in
/// NicoReader.app/Contents/MacOS): gli aggiornamenti li fa lui.
pub fn managed_by_hub(exe: &Path) -> bool {
    exe.ancestors().skip(1).take(4).any(|dir| dir.join(HUB_RECORD).is_file())
}

/// Una Release: la versione ("0.2.0"), la sua pagina da aprire nel browser, e
/// i suoi file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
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

/// L'ultima Release, chiesta a GitHub da `agent` ("NicoReader/0.7.0"). Puo'
/// metterci qualche secondo (o non riuscire, senza rete): va chiamata da un
/// thread a parte.
pub fn latest(agent: &str) -> Result<Release, String> {
    let mut curl = curl(agent);
    curl.args(["--max-time", "15", "--header", "Accept: application/vnd.github+json"])
        .arg(LATEST)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = curl.output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(curl_error(&out.stderr));
    }
    parse(&out.stdout).ok_or_else(|| "risposta di GitHub senza versione".to_owned())
}

/// La Release dalla risposta di GitHub (tag "v0.2.0" o "0.2.0").
pub fn parse(json: &[u8]) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    if v["draft"].as_bool() == Some(true) || v["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let version = tag.strip_prefix('v').unwrap_or(tag).to_owned();
    numbers(&version)?;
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
    Some(Release { version, url, assets })
}

/// Scarica `asset` nella cartella `dir` e lo controlla: misura e impronta
/// devono essere quelle che dice GitHub (se no, il file si cancella).
/// `progress` riceve i byte arrivati, ogni decimo di secondo circa. Puo'
/// metterci minuti: da un thread a parte.
pub fn download(asset: &Asset, dir: &Path, agent: &str, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, Error> {
    std::fs::create_dir_all(dir).map_err(|e| Error::Disk(e.to_string()))?;
    let file = dir.join(&asset.name);
    let mut curl = curl(agent);
    curl.args(["--globoff", "--proto", "=https", "--proto-redir", "=https"])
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
    let disk = |e: std::io::Error| Error::Disk(e.to_string());
    let mut f = std::fs::File::open(file).map_err(disk)?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 1 << 16];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(disk)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hash.update(&buf[..n]);
    }
    if size != asset.size || hash.finalize()[..] != asset.sha256[..] {
        return Err(Error::Damaged);
    }
    Ok(())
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

/// curl con le opzioni di sempre: segue i rimandi, si ferma sugli errori
/// HTTP, tace ma dice cosa non va.
fn curl(agent: &str) -> Command {
    let mut curl = Command::new("curl");
    curl.args(["--location", "--fail", "--silent", "--show-error", "--user-agent", agent]).stdin(Stdio::null());
    hide_window(&mut curl);
    curl
}

/// Cio' che curl scrive quando qualcosa va storto, senza il suo nome davanti.
fn curl_error(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr).trim().trim_start_matches("curl: ").to_owned()
}

/// 64 cifre esadecimali in 32 byte.
fn hex32(s: &str) -> Option<[u8; 32]> {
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
                version: "0.2.0".into(),
                url: "https://github.com/nicgnello-cyber/NicoReader/releases/tag/v0.2.0".into(),
                assets: Vec::new(),
            })
        );
        let page = |tag: &str| format!(r#"{{"tag_name": "{tag}", "html_url": "{PAGES}tag/{tag}"}}"#).into_bytes();
        assert_eq!(parse(&page("0.3.0")).map(|r| r.version), Some("0.3.0".into()), "anche senza la v");
        assert_eq!(parse(br#"{"tag_name": "v0.3.0", "html_url": "https://example.com/x"}"#), None, "solo GitHub");
        assert_eq!(parse(br#"{"tag_name": "v0.3.0", "html_url": "x", "prerelease": true}"#), None);
        assert_eq!(parse(br#"{"tag_name": "ultima", "html_url": "x"}"#), None);
        assert_eq!(parse(br#"{"message": "Not Found"}"#), None);
        assert_eq!(parse(b"<html>"), None);
    }

    #[test]
    fn i_file_della_release() {
        let digest = "a9ecf37d7c437beebe86a9df6cac3d97cdf63f8be9c92764674b24a4b6669902";
        let json = format!(
            r#"{{"tag_name": "v0.3.0", "html_url": "{PAGES}tag/v0.3.0", "assets": [
                {{"name": "NicoReader-windows-x64-setup.exe", "size": 11665139, "digest": "sha256:{digest}",
                  "browser_download_url": "{DOWNLOADS}v0.3.0/NicoReader-windows-x64-setup.exe"}},
                {{"name": "senza-impronta.zip", "size": 1,
                  "browser_download_url": "{DOWNLOADS}v0.3.0/senza-impronta.zip"}},
                {{"name": "altrove.exe", "size": 1, "digest": "sha256:{digest}",
                  "browser_download_url": "https://example.com/altrove.exe"}}
            ]}}"#
        );
        let r = parse(json.as_bytes()).unwrap();
        assert_eq!(r.assets.len(), 1, "solo i file con l'impronta, e da GitHub");
        let a = r.asset("NicoReader-windows-x64-setup.exe").unwrap();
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
    fn un_app_di_nicohub_si_riconosce() {
        let root = std::env::temp_dir().join(format!("nico-rilasci-hub-{}", std::process::id()));
        let exe = root.join("nicoreader").join("NicoReader.app").join("Contents").join("MacOS").join("nicoreader");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        assert!(!managed_by_hub(&exe));
        std::fs::write(root.join("nicoreader").join(HUB_RECORD), b"{}").unwrap();
        assert!(managed_by_hub(&exe), "quattro cartelle piu' su");
        assert!(managed_by_hub(&root.join("nicoreader").join("NicoReader.exe")), "accanto");
        assert!(!managed_by_hub(&root.join("altro").join("a").join("b").join("c").join("d").join("x")));
        let _ = std::fs::remove_dir_all(root);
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
