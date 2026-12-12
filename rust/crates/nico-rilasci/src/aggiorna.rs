//! Un'app che si aggiorna da se' (NicoHub: le app che installa le aggiorna
//! lui). Si scarica il file giusto della sua Release, lo si controlla contro
//! l'impronta SHA-256 che da' GitHub, e lo si installa al posto di questa
//! versione. Poi l'app si chiude e si riapre.
//!
//! Si puo' solo dove si sa come e' stata installata e si puo' scrivere:
//! - Windows, con l'installer (accanto all'eseguibile c'e' il disinstallatore
//!   unins000.exe): si lancia l'installer nuovo, che installa senza domande
//!   sopra a questa e alla fine riapre l'app;
//! - macOS: si sostituisce il .app con quello del dmg nuovo;
//! - Linux, la cartella del tar.gz (quella con installa.sh): si sostituisce
//!   la cartella;
//! - Linux, l'AppImage: si sostituisce il file .AppImage (il programma gira
//!   da una cartella montata in sola lettura, che non si tocca).
//!
//! Altrimenti (lo zip di Windows, un'app in una cartella in sola lettura) il
//! pacchetto per questo sistema si scarica nella cartella Download e si
//! apre: l'installer di Windows, il dmg di macOS, la cartella con l'AppImage
//! su Linux. La pagina della Release resta solo per una Release senza il
//! file per questo sistema.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::{Asset, Error, Release};

/// L'app che si aggiorna: come si chiamano i suoi file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct App {
    /// Il nome dei suoi file nelle Release, del suo .app su macOS e della
    /// cartella del tar.gz ("NicoHub").
    pub name: &'static str,
    /// Il suo eseguibile su macOS e Linux, e il suo file .desktop ("nicohub").
    pub exe: &'static str,
}

/// Come si installa la versione nuova qui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// L'installer di Windows, sopra a questa installazione.
    Windows { asset: Asset },
    /// Il dmg: il suo .app al posto di `bundle`.
    Mac { asset: Asset, bundle: PathBuf },
    /// Il tar.gz di Linux: la sua cartella al posto di `dir`.
    Folder { asset: Asset, dir: PathBuf },
    /// L'AppImage nuovo al posto di `file`.
    AppImage { asset: Asset, file: PathBuf },
    /// Qui non si sostituisce da se': il pacchetto si mette in `dir` (la
    /// cartella Download) e si apre.
    Save { asset: Asset, dir: PathBuf },
}

impl Plan {
    pub fn asset(&self) -> &Asset {
        match self {
            Plan::Windows { asset }
            | Plan::Mac { asset, .. }
            | Plan::Folder { asset, .. }
            | Plan::AppImage { asset, .. }
            | Plan::Save { asset, .. } => asset,
        }
    }

    /// Installata, prende il posto di questa versione: l'app si chiude e si
    /// riapre aggiornata. Se no il pacchetto si scarica e si apre, e l'app
    /// resta aperta.
    pub fn replaces(&self) -> bool {
        !matches!(self, Plan::Save { .. })
    }
}

/// Com'e' andata l'installazione.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// Al posto di questa versione: l'app deve chiudersi subito.
    Replaced,
    /// Il pacchetto e' in questo file, ed e' aperto.
    Saved(PathBuf),
}

/// Perche' la versione nuova non si e' installata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Nel file scaricato manca l'app.
    Missing,
    /// Quello che dice il sistema.
    System(String),
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        Failure::System(e.to_string())
    }
}

/// "x64" o "arm64", come nei nomi dei file.
fn arch() -> &'static str {
    if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }
}

impl App {
    /// Il nome del file della Release per questo sistema.
    fn wanted(&self) -> String {
        let (name, arch) = (self.name, arch());
        if cfg!(windows) {
            format!("{name}-windows-{arch}-setup.exe")
        } else if cfg!(target_os = "macos") {
            format!("{name}-macos.dmg")
        } else {
            format!("{name}-linux-{arch}.tar.gz")
        }
    }

    /// Il pacchetto da scaricare e aprire per questo sistema, quando non si
    /// sostituisce da se'.
    fn package(&self) -> String {
        let (name, arch) = (self.name, arch());
        if cfg!(windows) {
            format!("{name}-windows-{arch}-setup.exe")
        } else if cfg!(target_os = "macos") {
            format!("{name}-macos.dmg")
        } else {
            format!("{name}-linux-{arch}.AppImage")
        }
    }

    /// Come installare `release`: al posto di questa versione se si puo',
    /// se no scaricando il pacchetto in `saved_in` (la cartella Download).
    /// `None` se la Release non ha il file per questo sistema (o non c'e' una
    /// cartella Download): allora si apre la sua pagina.
    pub fn plan(&self, release: &Release, saved_in: Option<&Path>) -> Option<Plan> {
        self.plan_here(release).or_else(|| save_plan(release, &self.package(), saved_in?))
    }

    /// Al posto di questa versione, se si puo'.
    fn plan_here(&self, release: &Release) -> Option<Plan> {
        // dentro un AppImage: il suo file lo dice lui, in APPIMAGE
        if cfg!(target_os = "linux")
            && let Some(file) = std::env::var_os("APPIMAGE")
        {
            let wanted = format!("{}-linux-{}.AppImage", self.name, arch());
            return plan_appimage(release, Path::new(&file), &wanted);
        }
        let exe = std::env::current_exe().ok()?;
        let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
        self.plan_for(release, &exe, &self.wanted())
    }

    fn plan_for(&self, release: &Release, exe: &Path, wanted: &str) -> Option<Plan> {
        let asset = release.asset(wanted)?.clone();
        let dir = exe.parent()?;
        if wanted.ends_with("-setup.exe") {
            let installed = std::fs::read_dir(dir).ok()?.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                name.starts_with("unins") && name.ends_with(".exe")
            });
            return installed.then_some(Plan::Windows { asset });
        }
        if wanted.ends_with(".dmg") {
            // .../NicoHub.app/Contents/MacOS/nicohub
            let bundle = dir.parent()?.parent()?;
            let ok = bundle.extension().is_some_and(|e| e == "app") && writable(bundle.parent()?);
            return ok.then(|| Plan::Mac { asset, bundle: bundle.to_owned() });
        }
        let unpacked = dir.join("installa.sh").is_file() && dir.join(format!("{}.desktop", self.exe)).is_file();
        let ok = unpacked && writable(dir) && writable(dir.parent()?);
        ok.then(|| Plan::Folder { asset, dir: dir.to_owned() })
    }

    /// La cartella degli aggiornamenti scaricati.
    fn downloads(&self) -> PathBuf {
        std::env::temp_dir().join(format!("{}-aggiornamento", self.name))
    }

    /// Toglie gli aggiornamenti scaricati le volte prima (gia' installati, o
    /// lasciati a meta').
    pub fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(self.downloads());
    }

    /// Scarica il file nella cartella temporanea e lo controlla (vedi
    /// [`crate::download`]). Puo' metterci minuti: da un thread a parte.
    pub fn download(&self, asset: &Asset, agent: &str, progress: &mut dyn FnMut(u64)) -> Result<PathBuf, Error> {
        crate::download(asset, &self.downloads(), agent, progress)
    }

    /// Installa il file scaricato. Se torna `Done::Replaced`, l'app deve
    /// chiudersi subito (dopo aver salvato): l'installer di Windows aspetta
    /// di poter sostituire l'eseguibile, e su macOS e Linux un piccolo comando
    /// aspetta che si chiuda per riaprirla, gia' aggiornata. Con
    /// `Done::Saved` il pacchetto e' nella cartella Download, aperto.
    pub fn install(&self, plan: &Plan, file: &Path) -> Result<Done, Failure> {
        match plan {
            Plan::Windows { .. } => {
                // senza domande ma con la sua finestra di avanzamento;
                // "riapri": alla fine riapre l'app (vedi installer/*.iss)
                Command::new(file)
                    .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/NOCANCEL", "/RIAPRI=si"])
                    .spawn()?;
            }
            Plan::Mac { bundle, .. } => {
                self.install_mac(file, bundle)?;
                relaunch_after_exit(&["open", "-n", &bundle.to_string_lossy()])?;
            }
            Plan::Folder { dir, .. } => {
                self.install_folder(file, dir)?;
                relaunch_after_exit(&[&dir.join(self.exe).to_string_lossy()])?;
            }
            Plan::AppImage { file: target, .. } => {
                install_appimage(file, target)?;
                relaunch_after_exit(&[&target.to_string_lossy()])?;
            }
            Plan::Save { asset, dir } => {
                let saved = save(file, dir, &asset.name)?;
                open(&saved)?;
                return Ok(Done::Saved(saved));
            }
        }
        Ok(Done::Replaced)
    }

    fn install_mac(&self, dmg: &Path, bundle: &Path) -> Result<(), Failure> {
        let mount = std::env::temp_dir().join(format!("{}-dmg-{}", self.name, std::process::id()));
        std::fs::create_dir_all(&mount)?;
        run(Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-noautoopen", "-readonly", "-quiet", "-mountpoint"])
            .arg(&mount)
            .arg(dmg))?;
        let packed = mount.join(format!("{}.app", self.name));
        let new = beside(bundle, "nuovo");
        let _ = std::fs::remove_dir_all(&new);
        let copied =
            if packed.is_dir() { run(Command::new("ditto").arg(&packed).arg(&new)) } else { Err(Failure::Missing) };
        let _ = run(Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mount));
        let _ = std::fs::remove_dir(&mount);
        copied?;
        // scaricato con curl non ha la quarantena; per sicurezza, se ce l'avesse
        let _ = run(Command::new("xattr").args(["-dr", "com.apple.quarantine"]).arg(&new));
        let swapped = swap(bundle, &new);
        if swapped.is_err() {
            let _ = std::fs::remove_dir_all(&new);
        }
        swapped
    }

    fn install_folder(&self, tgz: &Path, dir: &Path) -> Result<(), Failure> {
        let work = beside(dir, "nuovo");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work)?;
        let unpacked = run(Command::new("tar").arg("-xzf").arg(tgz).arg("-C").arg(&work)).and_then(|_| {
            let new = work.join(self.name);
            if new.join(self.exe).is_file() { Ok(new) } else { Err(Failure::Missing) }
        });
        let result = unpacked.and_then(|new| swap(dir, &new));
        let _ = std::fs::remove_dir_all(&work);
        result
    }
}

/// Il pacchetto `wanted` della Release, da mettere in `dir` e aprire.
fn save_plan(release: &Release, wanted: &str, dir: &Path) -> Option<Plan> {
    let asset = release.asset(wanted)?.clone();
    Some(Plan::Save { asset, dir: dir.to_owned() })
}

/// Il file scaricato in `dir` con il nome `name` (prima accanto, poi al suo
/// posto in un colpo solo: un pacchetto uguale di prima si sostituisce);
/// l'AppImage, eseguibile.
fn save(file: &Path, dir: &Path, name: &str) -> Result<PathBuf, Failure> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join(name);
    let next = beside(&target, "parziale");
    let placed = std::fs::copy(file, &next).and_then(|_| {
        if name.ends_with(".AppImage") {
            make_executable(&next)?;
        }
        std::fs::rename(&next, &target)
    });
    if placed.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    placed?;
    Ok(target)
}

/// Apre il pacchetto scaricato: l'installer di Windows parte, il dmg si
/// monta e si vede nel Finder, l'AppImage si mostra nella sua cartella.
pub fn open(file: &Path) -> Result<(), Failure> {
    let mut cmd = if cfg!(windows) {
        Command::new(file)
    } else if cfg!(target_os = "macos") {
        let mut open = Command::new("open");
        open.arg(file);
        open
    } else {
        let mut open = Command::new("xdg-open");
        open.arg(file.parent().unwrap_or(file));
        open
    };
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    Ok(())
}

/// L'AppImage si sostituisce se si puo' scrivere accanto a lui.
fn plan_appimage(release: &Release, file: &Path, wanted: &str) -> Option<Plan> {
    let asset = release.asset(wanted)?.clone();
    let ok = file.is_file() && writable(file.parent()?);
    ok.then(|| Plan::AppImage { asset, file: file.to_owned() })
}

/// Si puo' scrivere nella cartella (lo si prova davvero: i permessi da soli
/// non dicono tutto, per esempio su un disco in sola lettura).
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".nico-prova-{}", std::process::id()));
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Accanto a `path`, nascosto: ".NicoHub.app.nuovo".
fn beside(path: &Path, what: &str) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!(".{name}.{what}"))
}

/// Il file nuovo accanto al vecchio (la cartella temporanea puo' stare su un
/// altro disco), eseguibile, poi al suo posto in un colpo solo: il programma
/// che gira ha ancora aperto il vecchio, che sparisce quando si chiude.
fn install_appimage(new: &Path, target: &Path) -> Result<(), Failure> {
    let next = beside(target, "nuovo");
    let placed =
        std::fs::copy(new, &next).and_then(|_| make_executable(&next)).and_then(|_| std::fs::rename(&next, target));
    if placed.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    Ok(placed?)
}

#[cfg(unix)]
fn make_executable(file: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

/// Esegue un comando e aspetta; l'errore e' quello che scrive.
fn run(cmd: &mut Command) -> Result<(), Failure> {
    let out = cmd.stdin(Stdio::null()).output()?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    Err(Failure::System(if err.is_empty() { format!("{:?}: {}", cmd.get_program(), out.status) } else { err }))
}

/// Mette `new` al posto di `old`: il vecchio si sposta da parte, il nuovo va
/// al suo posto, il vecchio si cancella. Se lo scambio non riesce, il vecchio
/// torna dov'era.
fn swap(old: &Path, new: &Path) -> Result<(), Failure> {
    let aside = beside(old, "vecchio");
    let _ = std::fs::remove_dir_all(&aside);
    std::fs::rename(old, &aside)?;
    if let Err(e) = std::fs::rename(new, old) {
        let _ = std::fs::rename(&aside, old);
        return Err(e.into());
    }
    // il programma che gira ha ancora aperti i suoi file: su macOS e Linux
    // cancellarli non lo disturba
    let _ = std::fs::remove_dir_all(&aside);
    Ok(())
}

/// Riapre l'app appena questo processo si e' chiuso: un `sh` che aspetta.
fn relaunch_after_exit(open: &[&str]) -> Result<(), Failure> {
    let script = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; shift; exec "$@""#;
    Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg(std::process::id().to_string())
        .args(open)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests;
