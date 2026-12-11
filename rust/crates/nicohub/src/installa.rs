//! Installare (o aggiornare) un'app del catalogo: si scarica il suo file
//! della Release controllandolo contro l'impronta di GitHub, lo si scompatta
//! in una cartella accanto, e solo se tutto e' andato bene la cartella nuova
//! prende il posto di quella dell'app. Un'installazione che non riesce non
//! lascia niente a meta', e un aggiornamento che non riesce lascia l'app
//! com'era.
//!
//! I file, per sistema: lo zip di Windows (scompattato qui, in Rust), il
//! tar.gz di Linux (con `tar`, che c'e' sempre), il dmg di macOS (montato con
//! `hdiutil`, le app copiate con `ditto`, come fa il Finder).

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use nico_aspetto::lingua::t;

use crate::catalogo::Offer;
use crate::installate::Installed;

/// A che punto e' un'installazione.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Scaricati tanti byte.
    Download(u64),
    /// Scaricato e controllato: si scompatta.
    Unpack,
}

/// Perche' un'installazione non e' riuscita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Lo scaricamento: la rete, il file diverso da quello della Release, il disco.
    Download(nico_rilasci::Error),
    /// Il file non si scompatta (o non e' di un tipo che si sa scompattare).
    Unpack(String),
    /// Scompattato, ma cio' che si avvia non c'e'.
    Missing(String),
    /// L'app e' aperta (Windows non lascia sostituire i suoi file).
    InUse,
    /// Il disco.
    Disk(String),
}

impl Failure {
    /// Cosa dire a chi installa.
    pub fn explain(&self) -> String {
        match self {
            Failure::Download(e) => explain(e),
            Failure::Unpack(e) => format!("{}: {e}", t("non si scompatta", "it won’t unpack")),
            Failure::Missing(run) => format!("{}: {run}", t("nel pacchetto manca", "the package lacks")),
            Failure::InUse => t("è aperta: chiudila e riprova", "it’s open: close it and try again").to_owned(),
            Failure::Disk(e) => e.clone(),
        }
    }
}

/// Cosa dire quando un file della Release non arriva.
pub fn explain(e: &nico_rilasci::Error) -> String {
    match e {
        nico_rilasci::Error::Network(e) | nico_rilasci::Error::Disk(e) => e.clone(),
        nico_rilasci::Error::Damaged => {
            t("il file scaricato non è quello della Release", "the downloaded file isn’t the Release’s").to_owned()
        }
    }
}

/// Scarica e installa `offer` nella cartella delle app `root`; `step` sente
/// come va. Puo' metterci minuti: da un thread a parte.
pub fn install(offer: &Offer, root: &Path, agent: &str, step: &mut dyn FnMut(Step)) -> Result<Installed, Failure> {
    let downloads = root.join(".scaricati");
    let file = nico_rilasci::download(&offer.asset, &downloads, agent, &mut |n| step(Step::Download(n)))
        .map_err(Failure::Download)?;
    step(Step::Unpack);
    let installed = install_from(offer, &file, root);
    let _ = std::fs::remove_dir_all(&downloads);
    installed
}

/// Installa `offer` dal suo file gia' scaricato e controllato.
pub fn install_from(offer: &Offer, file: &Path, root: &Path) -> Result<Installed, Failure> {
    let id = &offer.app.id;
    let work = root.join(format!(".{id}.nuovo"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(disk)?;
    let ready = unpack(file, &work).and_then(|()| {
        if !work.join(&offer.run).exists() {
            return Err(Failure::Missing(offer.run.clone()));
        }
        let app = Installed {
            id: id.clone(),
            name: offer.app.name.clone(),
            version: offer.app.version.clone(),
            icon: offer.app.icon.clone(),
            run: offer.run.clone(),
            dir: work.clone(),
        };
        app.write().map_err(disk)?;
        Ok(app)
    });
    let placed = ready.and_then(|app| {
        let dir = place(&work, &root.join(id))?;
        Ok(Installed { dir, ..app })
    });
    if placed.is_err() {
        let _ = std::fs::remove_dir_all(&work);
    }
    placed
}

fn disk(e: io::Error) -> Failure {
    Failure::Disk(e.to_string())
}

/// Il tipo di file, dal nome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Archive {
    Zip,
    TarGz,
    Dmg,
}

impl Archive {
    fn of(file: &Path) -> Option<Archive> {
        let name = file.file_name()?.to_string_lossy().to_lowercase();
        if name.ends_with(".zip") {
            Some(Archive::Zip)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Some(Archive::TarGz)
        } else if name.ends_with(".dmg") {
            Some(Archive::Dmg)
        } else {
            None
        }
    }
}

/// Scompatta `file` nella cartella `dir`.
fn unpack(file: &Path, dir: &Path) -> Result<(), Failure> {
    let unpacked = match Archive::of(file) {
        Some(Archive::Zip) => unzip(file, dir),
        Some(Archive::TarGz) => run(Command::new("tar").arg("-xzf").arg(file).arg("-C").arg(dir)),
        Some(Archive::Dmg) => undmg(file, dir),
        None => Err(file.display().to_string()),
    };
    unpacked.map_err(Failure::Unpack)
}

/// Lo zip, in Rust: ogni file al suo posto dentro `dir` (i nomi che ne
/// uscirebbero, come "../x", si saltano), con i permessi che porta (su macOS
/// e Linux: gli eseguibili restano eseguibili).
fn unzip(file: &Path, dir: &Path) -> Result<(), String> {
    let mut zip =
        zip::ZipArchive::new(std::fs::File::open(file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = entry.enclosed_name() else { continue };
        let path = dir.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode & 0o777))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Il dmg: lo si monta, se ne copiano le app (le cartelle .app) e lo si
/// smonta.
fn undmg(file: &Path, dir: &Path) -> Result<(), String> {
    let mount = std::env::temp_dir().join(format!("NicoHub-dmg-{}", std::process::id()));
    std::fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    run(Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-noautoopen", "-readonly", "-quiet", "-mountpoint"])
        .arg(&mount)
        .arg(file))?;
    let apps: Vec<PathBuf> = std::fs::read_dir(&mount)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .collect();
    let copied = if apps.is_empty() {
        Err(t("nel dmg non c’è un’app", "there’s no app in the dmg").to_owned())
    } else {
        apps.iter()
            .try_for_each(|app| run(Command::new("ditto").arg(app).arg(dir.join(app.file_name().unwrap_or_default()))))
    };
    let _ = run(Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mount));
    let _ = std::fs::remove_dir(&mount);
    copied?;
    // scaricato con curl non ha la quarantena; per sicurezza, se ce l'avesse
    let _ = run(Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(dir));
    Ok(())
}

/// Esegue un comando e aspetta; l'errore e' quello che scrive.
fn run(cmd: &mut Command) -> Result<(), String> {
    nico_rilasci::hide_window(cmd);
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| format!("{:?}: {e}", cmd.get_program()))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(if err.is_empty() { format!("{:?}: {}", cmd.get_program(), out.status) } else { err })
}

/// Mette la cartella `new` al posto di `dir` (se c'era): la vecchia si
/// sposta da parte, la nuova va al suo posto, la vecchia si cancella. Se la
/// vecchia non si sposta (su Windows: l'app e' aperta) resta com'era; se e'
/// la nuova a non andare al suo posto, la vecchia torna indietro.
fn place(new: &Path, dir: &Path) -> Result<PathBuf, Failure> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let aside = dir.with_file_name(format!(".{name}.vecchia"));
    let had = dir.exists();
    if had {
        let _ = std::fs::remove_dir_all(&aside);
        // Windows: accesso negato (5) o file in uso (32), perche' l'app e' aperta
        std::fs::rename(dir, &aside).map_err(|e| {
            if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) { Failure::InUse } else { disk(e) }
        })?;
    }
    if let Err(e) = std::fs::rename(new, dir) {
        if had {
            let _ = std::fs::rename(&aside, dir);
        }
        return Err(disk(e));
    }
    if had {
        let _ = std::fs::remove_dir_all(&aside);
    }
    Ok(dir.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    use crate::catalogo::{CatalogApp, Words};
    use nico_rilasci::Asset;
    use zip::write::SimpleFileOptions;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nicohub-installa-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn offer(asset: &str, run: &str) -> Offer {
        let app = CatalogApp {
            id: "nicoreader".into(),
            name: "NicoReader".into(),
            description: Words::default(),
            version: "0.8.0".into(),
            icon: "libreria".into(),
            files: Default::default(),
        };
        let asset = Asset { name: asset.into(), url: String::new(), size: 0, sha256: [0; 32] };
        Offer { app, asset, run: run.into() }
    }

    /// Uno zip come quello di Windows (i file in cima, senza cartella), con
    /// un nome che cercherebbe di uscire.
    fn zip_file(path: &Path, exe: &[u8]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("NicoReader.exe", stored.unix_permissions(0o755)).unwrap();
        zip.write_all(exe).unwrap();
        zip.start_file("licenze/LICENSE.txt", stored).unwrap();
        zip.write_all(b"MIT").unwrap();
        zip.start_file("../fuori.txt", stored).unwrap();
        zip.write_all(b"no").unwrap();
        zip.finish().unwrap();
    }

    #[test]
    fn si_installa_da_uno_zip_e_si_aggiorna() {
        let root = temp("zip");
        let file = root.join("NicoReader-windows-x64.zip");
        zip_file(&file, b"vecchio");
        let app =
            install_from(&offer("NicoReader-windows-x64.zip", "NicoReader.exe"), &file, &root.join("app")).unwrap();
        assert_eq!(app.dir, root.join("app").join("nicoreader"));
        assert_eq!(std::fs::read(app.target()).unwrap(), b"vecchio");
        assert!(app.dir.join("licenze").join("LICENSE.txt").is_file());
        assert!(!root.join("app").join("fuori.txt").exists() && !root.join("fuori.txt").exists(), "zip slip");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(app.target()).unwrap().permissions().mode() & 0o111, 0o111, "eseguibile");
        }
        assert_eq!(crate::installate::scan(&root.join("app")), vec![app.clone()]);
        // la versione nuova al posto della vecchia, senza resti
        zip_file(&file, b"nuovo");
        let new =
            install_from(&offer("NicoReader-windows-x64.zip", "NicoReader.exe"), &file, &root.join("app")).unwrap();
        assert_eq!(std::fs::read(new.target()).unwrap(), b"nuovo");
        let left: Vec<_> = std::fs::read_dir(root.join("app")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["nicoreader"], "niente cartelle a meta'");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_pacchetto_sbagliato_non_lascia_niente() {
        let root = temp("sbagliato");
        let file = root.join("NicoReader-windows-x64.zip");
        zip_file(&file, b"x");
        let apps = root.join("app");
        let missing = install_from(&offer("NicoReader-windows-x64.zip", "NicoReader/nicoreader"), &file, &apps);
        assert_eq!(missing, Err(Failure::Missing("NicoReader/nicoreader".into())));
        std::fs::write(root.join("rotto.zip"), b"non e' uno zip").unwrap();
        let broken = install_from(&offer("rotto.zip", "NicoReader.exe"), &root.join("rotto.zip"), &apps);
        assert!(matches!(broken, Err(Failure::Unpack(_))), "{broken:?}");
        let unknown = install_from(&offer("x.rar", "x"), &root.join("x.rar"), &apps);
        assert!(matches!(unknown, Err(Failure::Unpack(_))));
        assert!(crate::installate::scan(&apps).is_empty());
        assert_eq!(std::fs::read_dir(&apps).unwrap().count(), 0, "niente cartelle a meta'");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Il tar.gz di Linux, fatto con tar come lo fa pacchetto.sh.
    #[cfg(unix)]
    #[test]
    fn si_installa_da_un_tar_gz() {
        let root = temp("tgz");
        let src = root.join("src").join("NicoReader");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("nicoreader"), b"lettore").unwrap();
        let file = root.join("NicoReader-linux-x64.tar.gz");
        run(Command::new("tar").arg("-czf").arg(&file).arg("-C").arg(root.join("src")).arg("NicoReader")).unwrap();
        let app =
            install_from(&offer("NicoReader-linux-x64.tar.gz", "NicoReader/nicoreader"), &file, &root.join("app"))
                .unwrap();
        assert_eq!(std::fs::read(app.target()).unwrap(), b"lettore");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn i_tipi_di_file() {
        assert_eq!(Archive::of(Path::new("a/NicoReader-windows-x64.zip")), Some(Archive::Zip));
        assert_eq!(Archive::of(Path::new("NicoReader-linux-x64.tar.gz")), Some(Archive::TarGz));
        assert_eq!(Archive::of(Path::new("NicoReader-macos.DMG")), Some(Archive::Dmg));
        assert_eq!(Archive::of(Path::new("NicoReader.AppImage")), None);
        assert!(Failure::InUse.explain().len() > 5);
    }
}
