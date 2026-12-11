//! La versione: al primo avvio di una versione nuova lo si dice. Le versioni
//! nuove le installa NicoHub, che le vede nel suo catalogo e aggiorna
//! NicoReader con un clic: NicoReader non chiede niente a nessuno.

use super::*;

impl App {
    /// Al primo avvio di una versione nuova: si ricorda, e a finestra aperta
    /// lo si dice.
    pub(super) fn note_version(&mut self) {
        let this = env!("CARGO_PKG_VERSION");
        if self.settings.last_version == this || !self.settings_file.exists() {
            return;
        }
        self.just_updated = nico_rilasci::newer(this, &self.settings.last_version);
        self.settings.last_version = this.to_owned();
        self.save_settings();
    }
}
