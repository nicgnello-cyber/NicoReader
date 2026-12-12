//! Lo stato di NicoHub: le app installate, il catalogo, le installazioni in
//! corso, la versione nuova di NicoHub, cosa aspetta una conferma, l'avviso
//! a schermo, l'aspetto. Senza finestra: l'app lo cambia con gli eventi,
//! l'interfaccia (ui.rs) lo disegna, le prove lo controllano.

use std::collections::BTreeMap;
use std::io;
use std::time::{Duration, Instant};

use nico_aspetto::lingua::{italian, t};
use nico_aspetto::{Aspetto, Theme};

use crate::catalogo::{Catalog, Offer};
use crate::installa::{Failure, Step};
use crate::installate::Installed;

/// Quanto resta a schermo un avviso.
const NOTICE: Duration = Duration::from_millis(3200);

/// Cio' che si fa con un clic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Avvia un'app installata.
    Open(String),
    /// Installa (o riprova a installare) un'app del catalogo.
    Install(String),
    /// Installa la versione nuova di un'app installata.
    Update(String),
    /// Chiede se togliere un'app; poi la toglie davvero.
    AskUninstall(String),
    Uninstall(String),
    /// Lascia stare cio' che chiedeva conferma.
    Cancel,
    /// Richiede il catalogo, che non era arrivato.
    RetryCatalog,
    /// La versione nuova di NicoHub: la installa al posto di questa, o ne
    /// scarica il pacchetto nella cartella Download e lo apre (gia'
    /// scaricato, lo riapre); senza il file per questo sistema apre la sua
    /// pagina.
    UpdateHub,
    Theme(Theme),
    /// La grandezza dell'interfaccia, in percento.
    Size(u32),
}

/// Il catalogo: lo si sta chiedendo, e' arrivato, o non e' arrivato.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogState {
    Searching,
    Ready(Vec<Offer>),
    Failed(String),
}

/// Un'installazione in corso, o finita male.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    Download { done: u64, total: u64 },
    Unpack,
    Failed(String),
}

impl Job {
    pub fn running(&self) -> bool {
        !matches!(self, Job::Failed(_))
    }

    /// Un passo avanti; scaricato, non si torna indietro.
    fn advance(&mut self, step: Step) {
        *self = match (step, &*self) {
            (Step::Download(done), Job::Download { total, .. }) => Job::Download { done, total: *total },
            (Step::Download(_), _) => return,
            (Step::Unpack, _) => Job::Unpack,
        };
    }
}

/// La versione nuova di NicoHub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubUpdate {
    pub version: String,
    pub way: HubWay,
    /// Lo scaricamento in corso, o finito male.
    pub job: Option<Job>,
    /// Il pacchetto e' gia' nella cartella Download (con `HubWay::Save`).
    pub saved: bool,
}

/// Come arriva qui la versione nuova di NicoHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubWay {
    /// Al posto di questa: NicoHub si chiude e si riapre aggiornato.
    Replace { size: u64 },
    /// Qui non si sostituisce da se': il pacchetto (l'installer, il dmg,
    /// l'AppImage) si scarica nella cartella Download e si apre.
    Save { size: u64 },
    /// La Release non ha il file per questo sistema: si apre la sua pagina.
    Page,
}

impl HubUpdate {
    pub fn running(&self) -> bool {
        self.job.as_ref().is_some_and(Job::running)
    }

    /// Si sta installando al posto di questa versione: alla fine NicoHub si
    /// chiude, quindi niente installazioni di app.
    fn replacing(&self) -> bool {
        self.running() && matches!(self.way, HubWay::Replace { .. })
    }
}

/// Un avviso in basso, per qualche secondo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub until: Instant,
}

/// Una riga dell'elenco delle app: dal catalogo, o installata (anche
/// quando il catalogo non c'e').
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub icon: &'a str,
    /// Quanto e' grande da scaricare.
    pub size: Option<u64>,
    pub installed: bool,
    pub state: RowState<'a>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState<'a> {
    /// Si puo' installare.
    Available,
    /// Si sta installando (o aggiornando).
    Busy(&'a Job),
    /// Non e' riuscita: perche'.
    Failed(&'a str),
    /// Installata; `update`: la versione nuova, se c'e'.
    Installed { version: &'a str, update: Option<&'a str> },
    /// Aspetta la conferma per togliere l'app.
    Confirm,
}

pub struct Hub {
    pub installed: Vec<Installed>,
    pub catalog: CatalogState,
    pub jobs: BTreeMap<String, Job>,
    pub hub_update: Option<HubUpdate>,
    /// L'app che aspetta la conferma per essere tolta.
    pub confirm: Option<String>,
    pub notice: Option<Notice>,
    pub look: Aspetto,
    /// Quanto e' scorsa la pagina, in pixel.
    pub scroll: f32,
    /// Cio' che sta sotto il mouse.
    pub hover: Option<Action>,
}

impl Hub {
    pub fn new(installed: Vec<Installed>, look: Aspetto) -> Hub {
        Hub {
            installed,
            catalog: CatalogState::Searching,
            jobs: BTreeMap::new(),
            hub_update: None,
            confirm: None,
            notice: None,
            look,
            scroll: 0.0,
            hover: None,
        }
    }

    /// E' arrivato il catalogo (o non e' arrivato), per `platform`.
    pub fn catalog_arrived(&mut self, result: Result<Catalog, String>, platform: &str) {
        self.catalog = match result {
            Ok(catalog) => CatalogState::Ready(catalog.offers(platform)),
            Err(e) => CatalogState::Failed(e),
        };
    }

    /// Le app del catalogo per questo sistema (nessuna, finche' non arriva).
    pub fn offers(&self) -> &[Offer] {
        match &self.catalog {
            CatalogState::Ready(offers) => offers,
            _ => &[],
        }
    }

    pub fn offer(&self, id: &str) -> Option<&Offer> {
        self.offers().iter().find(|o| o.app.id == id)
    }

    pub fn installed(&self, id: &str) -> Option<&Installed> {
        self.installed.iter().find(|a| a.id == id)
    }

    /// Le righe dell'elenco: le app del catalogo, nel suo ordine, poi quelle
    /// installate che il catalogo non ha (o tutte, se non e' arrivato).
    pub fn rows(&self) -> Vec<Row<'_>> {
        let offers = self.offers();
        let from_catalog = offers.iter().map(|o| {
            let app = &o.app;
            self.row(&app.id, &app.name, app.description.get(), &app.icon, Some(o.asset.size))
        });
        let only_installed = self
            .installed
            .iter()
            .filter(|a| !offers.iter().any(|o| o.app.id == a.id))
            .map(|a| self.row(&a.id, &a.name, "", &a.icon, None));
        from_catalog.chain(only_installed).collect()
    }

    fn row<'a>(
        &'a self, id: &'a str, name: &'a str, description: &'a str, icon: &'a str, size: Option<u64>,
    ) -> Row<'a> {
        let installed = self.installed(id);
        let update = self
            .offer(id)
            .zip(installed)
            .and_then(|(o, i)| nico_rilasci::newer(&o.app.version, &i.version).then_some(o.app.version.as_str()));
        let state = match (self.jobs.get(id), installed) {
            (Some(Job::Failed(e)), _) => RowState::Failed(e),
            (Some(job), _) => RowState::Busy(job),
            (None, Some(_)) if self.confirm.as_deref() == Some(id) => RowState::Confirm,
            (None, Some(app)) => RowState::Installed { version: &app.version, update },
            (None, None) => RowState::Available,
        };
        Row { id, name, description, icon, size, installed: installed.is_some(), state }
    }

    /// Comincia a installare `id`: l'offerta del catalogo, se c'e' e non si
    /// sta gia' installando (ne' aggiornando NicoHub, che alla fine si
    /// chiude).
    pub fn start(&mut self, id: &str) -> Option<Offer> {
        if self.jobs.get(id).is_some_and(Job::running) || self.hub_update.as_ref().is_some_and(HubUpdate::replacing) {
            return None;
        }
        let offer = self.offer(id)?.clone();
        self.jobs.insert(id.to_owned(), Job::Download { done: 0, total: offer.asset.size });
        self.confirm = None;
        Some(offer)
    }

    /// Come va l'installazione di `id`.
    pub fn step(&mut self, id: &str, step: Step) {
        if let Some(job) = self.jobs.get_mut(id) {
            job.advance(step);
        }
    }

    /// E' arrivata l'ultima versione di NicoHub, che qui e' alla `current`,
    /// e arriverebbe in questo modo.
    pub fn hub_release(&mut self, version: &str, current: &str, way: HubWay) {
        if nico_rilasci::newer(version, current) {
            self.hub_update = Some(HubUpdate { version: version.to_owned(), way, job: None, saved: false });
        }
    }

    /// Comincia a scaricare NicoHub: se c'e' il file per questo sistema, se
    /// non lo si sta gia' facendo o non e' gia' scaricato, e (se poi NicoHub
    /// si chiude) se nessuna app si sta installando.
    pub fn start_hub_update(&mut self, now: Instant) -> bool {
        let Some(update) = self.hub_update.as_ref().filter(|u| !u.running() && !u.saved) else { return false };
        let (size, closes) = match update.way {
            HubWay::Replace { size } => (size, true),
            HubWay::Save { size } => (size, false),
            HubWay::Page => return false,
        };
        if closes && self.jobs.values().any(Job::running) {
            let wait = t(
                "Aspetta che finiscano le installazioni, poi aggiorna NicoHub",
                "Wait for the installs to finish, then update NicoHub",
            );
            self.say(wait.to_owned(), now);
            return false;
        }
        if let Some(update) = &mut self.hub_update {
            update.job = Some(Job::Download { done: 0, total: size });
        }
        true
    }

    /// Come va l'aggiornamento di NicoHub.
    pub fn hub_step(&mut self, step: Step) {
        if let Some(job) = self.hub_update.as_mut().and_then(|u| u.job.as_mut()) {
            job.advance(step);
        }
    }

    /// L'aggiornamento di NicoHub non e' riuscito: perche'.
    pub fn hub_failed(&mut self, why: String) {
        if let Some(update) = &mut self.hub_update {
            update.job = Some(Job::Failed(why));
        }
    }

    /// Il pacchetto di NicoHub e' nella cartella Download, aperto.
    pub fn hub_saved(&mut self, now: Instant) {
        let Some(update) = &mut self.hub_update else { return };
        update.job = None;
        update.saved = true;
        let text =
            format!("NicoHub {} {}", update.version, t("è nella cartella Download", "is in the Downloads folder"));
        self.say(text, now);
    }

    /// L'installazione di `id` e' finita.
    pub fn finished(&mut self, id: &str, result: Result<Installed, Failure>, now: Instant) {
        match result {
            Ok(app) => {
                self.jobs.remove(id);
                let text = match self.installed.iter().position(|a| a.id == app.id) {
                    Some(i) => {
                        let text = format!("{} {} {}", app.name, t("aggiornata alla", "updated to"), app.version);
                        self.installed[i] = app;
                        text
                    }
                    None => {
                        let text = format!(
                            "{} {}",
                            app.name,
                            t("installata: è fra le tue app", "installed: it’s among your apps")
                        );
                        self.installed.push(app);
                        self.installed.sort_by_key(|a| a.name.to_lowercase());
                        text
                    }
                };
                self.say(text, now);
            }
            Err(e) => {
                self.jobs.insert(id.to_owned(), Job::Failed(e.explain()));
            }
        }
    }

    /// `id` e' stata tolta (o non si e' potuto).
    pub fn uninstalled(&mut self, id: &str, result: io::Result<()>, now: Instant) {
        self.confirm = None;
        let Some(i) = self.installed.iter().position(|a| a.id == id) else { return };
        let name = self.installed[i].name.clone();
        match result {
            Ok(()) => {
                self.installed.remove(i);
                self.jobs.remove(id);
                self.say(format!("{name} {}", t("disinstallata", "uninstalled")), now);
            }
            Err(e) => {
                let why = if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) {
                    t("è aperta: chiudila e riprova", "it’s open: close it and try again").to_owned()
                } else {
                    e.to_string()
                };
                self.say(format!("{} {name}: {why}", t("Non riesco a togliere", "Can’t remove")), now);
            }
        }
    }

    /// Un avviso in basso, per qualche secondo.
    pub fn say(&mut self, text: String, now: Instant) {
        self.notice = Some(Notice { text, until: now + NOTICE });
    }

    /// Toglie l'avviso scaduto; `true` se c'era.
    pub fn expire(&mut self, now: Instant) -> bool {
        let gone = self.notice.as_ref().is_some_and(|n| now >= n.until);
        if gone {
            self.notice = None;
        }
        gone
    }
}

/// Una misura in MB, come si scrive nella lingua dell'interfaccia ("18,4 MB").
pub fn megabytes(bytes: u64) -> String {
    let text = format!("{:.1} MB", bytes as f64 / 1_000_000.0);
    if italian() { text.replace('.', ",") } else { text }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogo::tests::sample;

    fn reader(version: &str) -> Installed {
        Installed {
            id: "nicoreader".into(),
            name: "NicoReader".into(),
            version: version.into(),
            icon: "libreria".into(),
            run: "NicoReader/nicoreader".into(),
            dir: "/app/nicoreader".into(),
        }
    }

    fn hub(installed: Vec<Installed>) -> Hub {
        let mut hub = Hub::new(installed, Aspetto::default());
        hub.catalog_arrived(Ok(sample()), "linux-x64");
        hub
    }

    #[test]
    fn senza_app_si_puo_installare_nicoreader() {
        let mut h = Hub::new(Vec::new(), Aspetto::default());
        assert!(h.rows().is_empty(), "il catalogo non e' ancora arrivato");
        h.catalog_arrived(Ok(sample()), "linux-x64");
        let rows = h.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].name, rows[0].size, &rows[0].state),
            ("NicoReader", Some(18_400_000), &RowState::Available)
        );
        // su un sistema senza il suo file, niente
        h.catalog_arrived(Ok(sample()), "macos");
        assert!(h.rows().is_empty());
        // un catalogo che non c'e' ancora: nessuna app
        h.catalog_arrived(Ok(Catalog::default()), "linux-x64");
        assert_eq!(h.catalog, CatalogState::Ready(Vec::new()));
    }

    #[test]
    fn installare_passo_per_passo() {
        let mut h = hub(Vec::new());
        let now = Instant::now();
        let offer = h.start("nicoreader").expect("nel catalogo");
        assert_eq!(offer.run, "NicoReader/nicoreader");
        assert_eq!(h.start("nicoreader"), None, "gia' in corso");
        assert_eq!(h.start("manca"), None);
        h.step("nicoreader", Step::Download(9_200_000));
        assert_eq!(h.rows()[0].state, RowState::Busy(&Job::Download { done: 9_200_000, total: 18_400_000 }));
        h.step("nicoreader", Step::Unpack);
        h.step("nicoreader", Step::Download(1));
        assert_eq!(h.rows()[0].state, RowState::Busy(&Job::Unpack), "scaricato: non si torna indietro");
        h.finished("nicoreader", Ok(reader("0.8.0")), now);
        assert_eq!(h.rows()[0].state, RowState::Installed { version: "0.8.0", update: None });
        assert_eq!(h.installed.len(), 1, "fra le tue app");
        assert!(h.notice.as_ref().is_some_and(|n| n.text.starts_with("NicoReader")));
        assert!(!h.expire(now) && h.expire(now + NOTICE), "l'avviso resta qualche secondo");
        assert_eq!(h.notice, None);
    }

    #[test]
    fn un_errore_si_mostra_e_si_riprova() {
        let mut h = hub(Vec::new());
        h.start("nicoreader");
        h.finished("nicoreader", Err(Failure::InUse), Instant::now());
        assert!(matches!(h.rows()[0].state, RowState::Failed(_)));
        assert!(h.start("nicoreader").is_some(), "si riprova");
        assert!(matches!(h.rows()[0].state, RowState::Busy(_)));
    }

    #[test]
    fn la_versione_nuova_di_un_app() {
        let mut h = hub(vec![reader("0.7.0")]);
        assert_eq!(h.rows()[0].state, RowState::Installed { version: "0.7.0", update: Some("0.8.0") });
        h.start("nicoreader");
        h.finished("nicoreader", Ok(reader("0.8.0")), Instant::now());
        assert_eq!(h.rows()[0].state, RowState::Installed { version: "0.8.0", update: None });
        assert_eq!(h.installed.len(), 1, "al posto della vecchia");
    }

    #[test]
    fn nicohub_si_aggiorna_da_se() {
        let now = Instant::now();
        let replace = HubWay::Replace { size: 4_000_000 };
        let mut h = hub(Vec::new());
        h.hub_release("0.7.1", "0.7.1", replace);
        assert_eq!(h.hub_update, None, "gia' l'ultima");
        h.hub_release("0.8.0", "0.7.1", replace);
        // mentre un'app si installa, si aspetta: alla fine NicoHub si chiude
        h.start("nicoreader");
        assert!(!h.start_hub_update(now));
        assert!(h.notice.is_some(), "si dice perche'");
        h.finished("nicoreader", Ok(reader("0.8.0")), now);
        assert!(h.start_hub_update(now));
        assert!(!h.start_hub_update(now), "gia' in corso");
        assert_eq!(h.start("nicoreader"), None, "niente installazioni mentre NicoHub si aggiorna");
        h.hub_step(Step::Download(1_000_000));
        let job = |h: &Hub| h.hub_update.as_ref().and_then(|u| u.job.clone());
        assert_eq!(job(&h), Some(Job::Download { done: 1_000_000, total: 4_000_000 }));
        h.hub_step(Step::Unpack);
        assert_eq!(job(&h), Some(Job::Unpack));
        h.hub_failed("disco pieno".into());
        assert_eq!(job(&h), Some(Job::Failed("disco pieno".into())));
        assert!(h.start_hub_update(now), "si riprova");
        // senza il file per questo sistema: la pagina
        let mut page = hub(Vec::new());
        page.hub_release("0.8.0", "0.7.1", HubWay::Page);
        assert!(!page.start_hub_update(now));
        assert_eq!(page.hub_update.map(|u| u.version), Some("0.8.0".into()));
    }

    #[test]
    fn dove_non_si_sostituisce_si_scarica_il_pacchetto() {
        let now = Instant::now();
        let mut h = hub(Vec::new());
        h.hub_release("0.8.0", "0.7.1", HubWay::Save { size: 4_500_000 });
        // NicoHub resta aperto: le app si installano lo stesso
        h.start("nicoreader");
        assert!(h.start_hub_update(now), "non aspetta le app");
        assert!(h.start("nicoreader").is_none(), "gia' in corso");
        h.finished("nicoreader", Ok(reader("0.8.0")), now);
        assert!(h.start("nicoreader").is_some(), "mentre NicoHub si scarica, le app si installano");
        h.hub_saved(now);
        let update = h.hub_update.clone().unwrap();
        assert!(update.saved && update.job.is_none());
        assert!(h.notice.as_ref().is_some_and(|n| n.text.contains("0.8.0")));
        assert!(!h.start_hub_update(now), "gia' scaricato: si riapre, non si riscarica");
    }

    #[test]
    fn togliere_un_app_chiede_conferma() {
        let mut h = hub(vec![reader("0.8.0")]);
        h.confirm = Some("nicoreader".into());
        assert_eq!(h.rows()[0].state, RowState::Confirm);
        h.uninstalled("nicoreader", Err(io::Error::other("no")), Instant::now());
        assert_eq!(h.installed.len(), 1, "non tolta");
        assert!(h.notice.is_some() && h.confirm.is_none());
        h.uninstalled("nicoreader", Ok(()), Instant::now());
        assert!(h.installed.is_empty());
        assert_eq!(h.rows()[0].state, RowState::Available, "resta da installare");
    }

    #[test]
    fn senza_catalogo_le_app_installate_restano() {
        let mut h = Hub::new(vec![reader("0.8.0")], Aspetto::default());
        h.catalog_arrived(Err("niente rete".into()), "linux-x64");
        let rows = h.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, RowState::Installed { version: "0.8.0", update: None });
        assert_eq!(h.start("nicoreader"), None, "senza catalogo non si installa");
    }

    #[test]
    fn i_megabyte() {
        let text = megabytes(18_400_000);
        assert!(text == "18,4 MB" || text == "18.4 MB", "{text}");
    }
}
