//! Le app installate: ognuna in una cartella sua dentro quella delle app di
//! NicoHub ([`root`]), con accanto ai suoi file [`RECORD`], che dice cos'e',
//! che versione e', cosa avviare. Niente registro di sistema e niente
//! permessi da amministratore: si installa e si toglie una cartella.
//!
//! Un'app che trova [`RECORD`] accanto a se' (o qualche cartella piu' su, come
//! NicoReader.app su macOS) sa di essere di NicoHub e lascia a lui gli
//! aggiornamenti.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// Il file che NicoHub scrive nella cartella di ogni app.
pub const RECORD: &str = nico_rilasci::HUB_RECORD;

/// Un'app installata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub icon: String,
    /// Cosa avviare, dentro la sua cartella.
    pub run: String,
    /// La sua cartella (non si scrive: e' dove sta il file).
    #[serde(skip)]
    pub dir: PathBuf,
}

/// La cartella delle app: `NicoHub/app` nella cartella dei dati locali
/// (%LOCALAPPDATA% su Windows, ~/Library/Application Support su macOS,
/// ~/.local/share su Linux); `NICOHUB_DATI/app` per le prove.
pub fn root() -> PathBuf {
    if let Some(dir) = std::env::var_os("NICOHUB_DATI") {
        return PathBuf::from(dir).join("app");
    }
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("NicoHub").join("app")
}

/// Le app installate in `root`, per nome. Le cartelle che cominciano con un
/// punto sono lavori a meta' (un'installazione, una disinstallazione).
pub fn scan(root: &Path) -> Vec<Installed> {
    let mut apps: Vec<Installed> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| Installed::read(&e.path()))
        .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

impl Installed {
    /// Quella nella cartella `dir`, se ha il suo [`RECORD`] e il nome della
    /// cartella e' il suo.
    pub fn read(dir: &Path) -> Option<Installed> {
        let mut app: Installed = serde_json::from_slice(&std::fs::read(dir.join(RECORD)).ok()?).ok()?;
        let named = dir.file_name().is_some_and(|n| n == app.id.as_str());
        let safe = crate::catalogo::safe_id(&app.id) && crate::catalogo::safe_run(&app.run);
        app.dir = dir.to_owned();
        (named && safe).then_some(app)
    }

    /// Scrive il suo [`RECORD`] nella sua cartella.
    pub fn write(&self) -> io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        std::fs::write(self.dir.join(RECORD), json)
    }

    /// Cio' che si avvia.
    pub fn target(&self) -> PathBuf {
        self.dir.join(&self.run)
    }

    /// Avvia l'app, staccata da NicoHub: resta aperta anche se lui si chiude.
    pub fn launch(&self) -> io::Result<()> {
        let target = self.target();
        if !target.exists() {
            return Err(io::Error::new(io::ErrorKind::NotFound, target.display().to_string()));
        }
        let mut cmd = if cfg!(target_os = "macos") && target.extension().is_some_and(|e| e == "app") {
            let mut open = Command::new("open");
            open.arg(&target);
            open
        } else {
            let mut cmd = Command::new(&target);
            if let Some(dir) = target.parent() {
                cmd.current_dir(dir);
            }
            cmd
        };
        let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
        // chi aspetta l'app chiusa, perche' non resti uno zombie finche'
        // NicoHub e' aperto
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Toglie l'app: la sua cartella si sposta da parte, poi si cancella. Se
    /// non si puo' spostare (su Windows: l'app e' aperta) resta com'era.
    pub fn uninstall(&self) -> io::Result<()> {
        let aside = self.dir.with_file_name(format!(".{}.via", self.id));
        let _ = std::fs::remove_dir_all(&aside);
        std::fs::rename(&self.dir, &aside)?;
        std::fs::remove_dir_all(&aside)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nicohub-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn app(root: &Path, id: &str, name: &str) -> Installed {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        let app = Installed {
            id: id.into(),
            name: name.into(),
            version: "1.0.0".into(),
            icon: String::new(),
            run: "app".into(),
            dir,
        };
        app.write().unwrap();
        app
    }

    #[test]
    fn le_app_installate_si_trovano_per_nome() {
        let root = temp("scan");
        let zeta = app(&root, "zeta", "Zeta");
        let alfa = app(&root, "alfa", "alfa");
        // a meta', senza il suo file, o in una cartella non sua: non ci sono
        app(&root, ".nicoreader.nuovo", "Nuovo");
        std::fs::create_dir_all(root.join("vuota")).unwrap();
        let other = Installed { dir: root.join("altro"), ..app(&root, "giusto", "Giusto") };
        std::fs::create_dir_all(&other.dir).unwrap();
        other.write().unwrap();
        let names: Vec<String> = scan(&root).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["alfa", "Giusto", "Zeta"]);
        assert_eq!(Installed::read(&zeta.dir), Some(zeta.clone()));
        assert_eq!(zeta.target(), root.join("zeta").join("app"));
        assert!(scan(&root.join("manca")).is_empty());
        alfa.uninstall().unwrap();
        assert!(!alfa.dir.exists() && !root.join(".alfa.via").exists());
        assert_eq!(scan(&root).len(), 2);
        assert_eq!(app(&root, "x", "X").launch().map_err(|e| e.kind()), Err(io::ErrorKind::NotFound));
        let _ = std::fs::remove_dir_all(root);
    }
}
