//! Il file delle impostazioni: dove sta, se c'e' qualcosa da riscrivere e
//! quando lo si e' scritto l'ultima volta. Le regolazioni trascinate
//! cambiano a ogni movimento del mouse: si segnano, e si scrivono al piu' una
//! volta per [`SAVE_EVERY`](super::SAVE_EVERY).

use std::path::{Path, PathBuf};
use std::time::Instant;

use fumetto_core::Settings;

pub(super) struct SettingsFile {
    /// `None`: la prova automatica, che non scrive niente su disco.
    path: Option<PathBuf>,
    /// Cambiate dopo l'ultima scrittura.
    dirty: bool,
    written_at: Instant,
}

impl SettingsFile {
    pub(super) fn new(path: Option<PathBuf>) -> SettingsFile {
        SettingsFile { path, dirty: false, written_at: Instant::now() }
    }

    /// La cartella dei dati di NicoReader, quella del file (`None` senza file).
    pub(super) fn dir(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }

    /// C'e' un file vero: non e' la prova automatica.
    pub(super) fn exists(&self) -> bool {
        self.path.is_some()
    }

    /// Le impostazioni sono cambiate: si scriveranno.
    pub(super) fn touch(&mut self) {
        self.dirty = true;
    }

    /// Scrive subito.
    pub(super) fn write(&mut self, settings: &Settings) {
        self.dirty = false;
        self.written_at = Instant::now();
        if let Some(path) = &self.path
            && let Err(e) = settings.save(path)
        {
            eprintln!("impostazioni non salvate: {e}");
        }
    }

    /// Scrive se qualcosa e' cambiato (all'uscita, insieme ai progressi).
    pub(super) fn write_if_changed(&mut self, settings: &Settings) {
        if self.dirty {
            self.write(settings);
        }
    }

    /// Scrive se qualcosa e' cambiato e l'ultima scrittura e' di almeno
    /// `every` fa.
    pub(super) fn write_if_due(&mut self, settings: &Settings, now: Instant, every: std::time::Duration) {
        if self.dirty && now - self.written_at >= every {
            self.write(settings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn si_scrive_solo_se_cambiato_e_non_troppo_spesso() {
        let dir = std::env::temp_dir().join(format!("fumetto-settings-file-{}", std::process::id()));
        let path = dir.join("impostazioni.json");
        let mut file = SettingsFile::new(Some(path.clone()));
        assert_eq!(file.dir(), Some(dir.as_path()));
        let settings = Settings { slideshow: 9, ..Settings::default() };
        let now = Instant::now();
        file.write_if_due(&settings, now + Duration::from_secs(5), Duration::from_secs(1));
        assert!(!path.exists(), "niente da scrivere");
        file.touch();
        file.write_if_due(&settings, file.written_at, Duration::from_secs(1));
        assert!(!path.exists(), "troppo presto");
        file.write_if_due(&settings, file.written_at + Duration::from_secs(1), Duration::from_secs(1));
        assert_eq!(Settings::load(&path).slideshow, 9);
        assert!(!file.dirty);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn la_prova_automatica_non_scrive() {
        let mut file = SettingsFile::new(None);
        assert!(!file.exists() && file.dir().is_none());
        file.touch();
        file.write_if_changed(&Settings::default());
        assert!(!file.dirty);
    }
}
