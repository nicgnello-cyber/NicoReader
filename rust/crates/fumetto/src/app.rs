//! La finestra: la galleria nera, i tasti, il disegno.
//!
//! Cosa leggere e dove metterlo lo decide il `Reader`; qui c'e' solo quello
//! che tocca il mondo fuori: la finestra, la scheda video, le pagine pronte,
//! il file dei progressi. Il filo degli eventi non decodifica e non
//! rimpicciolisce mai niente: riceve pagine gia' alla misura dello schermo e
//! le disegna. Finche' la scheda video non e' pronta le copia nella finestra
//! dal processore (`cpu_view`), e la finestra appare subito.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use fumetto::keys::{self, Bind, Combo, KeyContext, Keymap};
use fumetto::prefs::Pref;
use fumetto::shelf::{CoverSlot, ShelfData};
use fumetto::thumbs::{Thumbs, ThumbsData};
use fumetto::ui::{self, BookInfo, Command, Context, Handled, Recent, Ui};
use fumetto_core::covers::{Cover, CoverLoader};
use fumetto_core::library::{self, Entry, Status};
use fumetto_core::lingua::t;
use fumetto_core::remote::{self, Server};
use fumetto_core::update::Release;
use fumetto_core::upscale::{self, Job, Upscaled, Upscaler};
use fumetto_core::{Book, Content, Fit, Loaded, Loader, Page, Progress, Target};
use fumetto_core::{Saved, Settings};
use fumetto_render::{Adjust, Estimate, Gpu, GpuImage, Measure, Overlay, Pass, Placement, Renderer, Scene, wgpu};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{Fullscreen, Window, WindowId};

use crate::cpu_view::{self, CpuView};
use crate::dialog;
use crate::gpu_start::{self, GpuStart};
use crate::jumplist::{self, JumpList};
use crate::script::{Script, Step};
use crate::stats::Stats;
use crate::system;
use fumetto::reader::{Action, Item, Mode, Pages, Reader, webtoon_width};

/// Il contesto dell'interfaccia per un tasto o un clic: senza le pagine a
/// schermo (non servono) e, nella libreria, senza sapere delle copertine.
macro_rules! input_context {
    ($app:ident) => {
        context(
            $app.window.as_deref(),
            &$app.book,
            $app.reader.as_ref(),
            &$app.recent,
            &[],
            $app.settings.hud,
            $app.shelf_shown()
                .then(|| shelf_data(&$app.lib, &$app.settings, &always, $app.book.is_some(), $app.search.waiting())),
            $app.thumbs_shown()
                .then(|| thumbs_data(&$app.book, $app.reader.as_ref(), &always_ready, $app.settings.thumb_size))
                .flatten(),
            look!($app),
        )
    };
}

/// Cio' che l'interfaccia vede delle preferenze: impostazioni, tasti,
/// presentazione, lente.
macro_rules! look {
    ($app:ident) => {
        Look {
            settings: &$app.settings,
            keys: &$app.keymap,
            slideshow: $app.slideshow.is_some(),
            lens: $app.lens_circle(),
            next: $app.next_volume.as_ref(),
            prev: $app.prev_volume.as_ref(),
        }
    };
}

/// Le preferenze come le vede l'interfaccia.
struct Look<'a> {
    settings: &'a Settings,
    keys: &'a Keymap,
    slideshow: bool,
    lens: Option<(f32, f32, f32)>,
    next: Option<&'a (PathBuf, String)>,
    prev: Option<&'a (PathBuf, String)>,
}

/// Avanti alla fine di un volume (o indietro all'inizio): quale si e'
/// finito, quale viene dopo (o prima), quando lo si e' detto e l'ultima
/// spinta.
struct NextOffer {
    from: PathBuf,
    to: PathBuf,
    forward: bool,
    since: Instant,
    last: Instant,
}

// App e' divisa per temi, un blocco `impl App` per file. I moduli vengono
// dopo le macro, che cosi' le vedono; le funzioni che servono a piu' d'uno si
// importano qui, e da qui (use super::*) le prendono tutti
mod actions;
mod arrivals;
mod commands;
mod covers;
mod draw;
mod events;
mod ready;
mod search;
mod shelf;
mod side;
mod tags;
mod tools;
mod touch;
mod update;
mod volume;

use actions::{combo_of, place, ui_key};
use covers::{CoverImage, Covers};
use draw::{always_ready, context, thumbs_data};
pub use ready::Ready;
use ready::{Uploader, deliver_ready, on_gpu};
use shelf::{always, shelf_data};
use side::SidePages;
use tools::save_page;

/// Quante miniature si tengono sulla scheda video: a 150x225 pesano 135 KB l'una.
const THUMBS_KEPT: usize = 600;

/// Memoria per le pagine pronte (sulla scheda video o, prima che arrivi, in
/// RAM). Alla misura dello schermo una pagina pesa 3 MB: ce ne stanno centinaia.
const BUDGET: usize = 768 << 20;

/// Ogni quanto, al massimo, si riscrive il file dei progressi.
const SAVE_EVERY: Duration = Duration::from_secs(1);

/// Per quanto, alla fine di un volume, avanti apre il seguente (e indietro,
/// all'inizio, il precedente).
const NEXT_OFFER_HOLD: Duration = Duration::from_secs(8);

pub enum UserEvent {
    Loaded(Ready<Loaded>),
    /// La scheda video e' pronta (o non lo sara' mai).
    Gpu(Box<Result<GpuStart, String>>),
    /// macOS: dei volumi aperti dal Finder (in `finder::take`).
    #[cfg(target_os = "macos")]
    Finder,
    /// La risposta della finestra per aprire un volume (`None`: annullata);
    /// `true` se era una cartella da aggiungere alla libreria.
    Chosen(Option<PathBuf>, bool),
    /// Chiuso un avviso.
    DialogClosed,
    /// Si', spostalo nel cestino.
    Confirmed(PathBuf),
    /// Si', togli questo tag da tutti i volumi.
    UntagConfirmed(library::GroupKind, String),
    /// La scansione della libreria: prima le cartelle, poi i server.
    Scanned(Box<Scan>),
    /// Un volume di un server aperto in sottofondo; `true`: se non si apre,
    /// non lo si dice (era la ripresa all'avvio).
    Opened(PathBuf, Box<Result<Book, fumetto_core::Error>>, bool),
    /// Un volume di un server scaricato (o l'errore).
    Downloaded(PathBuf, Result<(), String>),
    /// Un altro NicoReader, aperto con un volume (o senza), l'ha passato a
    /// questo e si e' chiuso (vedi instance.rs).
    Forwarded(Option<PathBuf>),
    /// La ricerca sui server: cosa si cercava, i volumi trovati, i server
    /// che non hanno risposto.
    Searched(String, Vec<Entry>, Vec<String>),
    /// La prova del collegamento a un server: quanti volumi ha, o l'errore.
    ServerChecked(Server, Result<usize, String>),
    /// Una copertina pronta.
    Cover(Ready<Cover>),
    /// Una miniatura pronta.
    Thumb(Ready<Loaded>),
    /// Una pagina ai suoi pixel, per la lente.
    LensPage(Ready<Loaded>),
    /// Una pagina migliorata dall'AI (o non migliorabile).
    Upscaled(Ready<Upscaled>),
    /// L'ultima Release su GitHub (vedi app/update.rs).
    Update(Release),
    /// Si', apri la pagina della versione nuova.
    OpenUpdate(String),
    /// Si', installa la versione nuova.
    InstallUpdate(Release),
    /// La versione nuova scaricata e controllata (o l'errore), da installare.
    UpdateDownloaded(Box<fumetto_core::update::installa::Plan>, Release, Result<PathBuf, String>),
    /// Dove salvare la pagina (`None`: annullato).
    SaveTo(Option<PathBuf>),
    /// Com'e' andato un salvataggio o una copia: la riga da mostrare, o l'errore.
    Done(Result<&'static str, String>),
}

/// Cosa ha trovato una scansione della libreria, e in quali cartelle e
/// server: se nel frattempo sono cambiati, non vale.
pub struct Scan {
    roots: Vec<PathBuf>,
    servers: Vec<Server>,
    local: Vec<Entry>,
    /// I volumi dei server: `None` se non li si e' ancora letti (arrivano
    /// dopo, con una seconda Scan).
    remote: Option<Vec<Entry>>,
    /// Dove si e' arrivati secondo ogni server, e quando lo si e' chiesto.
    reads: Vec<(Vec<remote::sync::Read>, Instant)>,
    /// I server che non hanno risposto, con il perche'.
    failed: Vec<String>,
    /// I volumi spostati fuori dall'app: (dove erano, dove sono adesso).
    moved: Vec<(PathBuf, PathBuf)>,
}

/// La libreria trovata nelle cartelle e sui server, e dove si e' arrivati in
/// ogni volume.
#[derive(Default)]
struct Lib {
    entries: Vec<Entry>,
    /// Come le ha trovate la scansione, senza le correzioni a mano.
    raw: Vec<Entry>,
    /// Allineati con `entries`: il volume ha dei dati corretti a mano.
    edited: Vec<bool>,
    /// Da qui in poi `entries` sono volumi trovati cercando sui server, che
    /// la libreria non ha.
    found_from: usize,
    /// I volumi dei server, a parte: le cartelle si rileggono prima.
    remote: Vec<Entry>,
    /// Quali volumi dei server sono scaricati (si leggono senza rete).
    offline: Vec<bool>,
    status: Vec<Status>,
    read_at: Vec<u64>,
    scanning: bool,
}

impl Lib {
    /// I volumi della libreria, senza quelli trovati cercando sui server.
    fn owned(&self) -> &[Entry] {
        &self.entries[..self.found_from.min(self.entries.len())]
    }

    /// La voce di un volume, con le correzioni a mano.
    fn entry(&self, path: &Path) -> Option<&Entry> {
        find_entry(&self.entries, path)
    }

    /// La voce di un volume come l'ha trovata la scansione.
    fn raw_entry(&self, path: &Path) -> Option<&Entry> {
        find_entry(&self.raw, path)
    }
}

/// La voce di un volume fra queste, per percorso.
fn find_entry<'a>(entries: &'a [Entry], path: &Path) -> Option<&'a Entry> {
    let here = fumetto_core::absolute(path);
    entries.iter().find(|e| fumetto_core::absolute(&e.path) == here)
}

struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Arc<Renderer>,
    overlay: Overlay,
}

struct Shown {
    image: GpuImage,
    target: Target,
    /// Rifatta dall'ingranditore AI: una pagina normale non la sostituisce.
    upscaled: bool,
    /// Da sostituire (l'AI e' stata spenta): resta a schermo finche' non
    /// arriva quella nuova, ma per la lettura anticipata non c'e'.
    stale: bool,
}

/// Un'immagine da disegnare oltre alle pagine: una copertina della libreria
/// o una miniatura.
enum Extra {
    /// Con il raggio degli angoli e quanto si vede.
    Cover {
        path: PathBuf,
        radius: f32,
        opacity: f32,
    },
    Thumb(usize),
}

/// Le pagine pronte, dovunque siano: sulla scheda video, o in RAM prima che
/// la scheda video arrivi (dopo, la RAM si svuota e resta solo l'una).
struct Prepared<'a> {
    shown: &'a HashMap<usize, Shown>,
    cpu: &'a HashMap<usize, (Page, Target)>,
}

impl Pages for Prepared<'_> {
    fn prepared_for(&self, i: usize) -> Option<Target> {
        match self.shown.get(&i) {
            Some(s) if s.stale => None,
            Some(s) => Some(s.target),
            None => self.cpu.get(&i).map(|p| p.1),
        }
    }

    /// Anche una pagina da sostituire si puo' mostrare, intanto.
    fn has(&self, i: usize) -> bool {
        self.shown.contains_key(&i) || self.cpu.contains_key(&i)
    }
}

/// Il giro di pagina che aspetta di arrivare sullo schermo, per misurarlo.
struct PendingTurn {
    since: Instant,
    missed: bool,
}

/// Il tasto sinistro premuto: un clic, o l'inizio di un trascinamento.
struct Press {
    x: f32,
    y: f32,
    dragged: bool,
}

pub struct App {
    loader: Loader,
    book: Option<Arc<Book>>,
    reader: Option<Reader>,
    generation: u64,
    progress: Progress,
    last_save: Instant,
    /// Il volume aperto appena segnato dal menu come letto o da leggere, con
    /// il punto in cui stava il lettore: vedi `keep_position`.
    marked: Option<(PathBuf, Saved)>,

    window: Option<Arc<Window>>,
    gfx: Option<Gfx>,
    /// Il disegnatore per i thread di lavoro, che caricano le pagine sulla
    /// scheda video (ready.rs).
    uploader: Uploader,
    proxy: EventLoopProxy<UserEvent>,
    cpu: Option<CpuView>,
    cpu_pages: HashMap<usize, (Page, Target)>,
    shown: HashMap<usize, Shown>,

    /// Inizio del fotogramma precedente, mentre si scorre.
    last_tick: Option<Instant>,
    /// Consegna del fotogramma precedente, per misurare la fluidita'.
    last_present: Option<Instant>,
    pending_turn: Option<PendingTurn>,
    /// Quando riprovare a disegnare, se la finestra era coperta.
    retry_at: Option<Instant>,
    cursor: (f32, f32),
    press: Option<Press>,
    modifiers: ModifiersState,
    title: String,

    /// Una finestra di sistema e' aperta: la nostra aspetta la risposta.
    dialog: bool,
    /// Avvisi da mostrare, uno alla volta, appena la finestra e' visibile.
    notices: VecDeque<String>,
    /// Il volume da riprendere a finestra aperta, se intanto non se ne e'
    /// chiesto un altro (macOS: dal Finder).
    pub resume_later: Option<PathBuf>,
    /// Una versione nuova da proporre, quando non c'e' altro da mostrare.
    update_offer: Option<Release>,
    /// Si sta scaricando la versione nuova.
    updating: bool,
    /// Appena aggiornato a questa versione: lo si dice a finestra aperta.
    just_updated: bool,
    /// Il salvataggio dei progressi e' gia' fallito: lo si dice una volta sola.
    save_failed: bool,

    /// Didascalia, avvisi, "vai a pagina", menu, la Home.
    ui: Ui,
    /// Gli ultimi letti (senza quello aperto), per il menu e la Home.
    recent: Vec<Recent>,
    settings: Settings,
    /// Dove salvarle; `None` nella prova automatica, che non le tocca.
    settings_path: Option<PathBuf>,

    /// La libreria e' stata aperta (dalla Home, o sopra il volume che si
    /// legge con Ctrl+L): si vede se ha qualcosa da mostrare.
    library_open: bool,
    lib: Lib,
    /// Le schede ComicInfo.xml gia' lette, accanto alla cache delle copertine.
    info_cache: PathBuf,
    /// Le impronte dei volumi ricordati, per seguirli quando si spostano;
    /// le usa (e le scrive) la scansione, in sottofondo.
    prints: Arc<std::sync::Mutex<fumetto_core::moved::Prints>>,
    /// Le copertine della libreria e della schermata iniziale.
    covers: Covers,

    /// Le miniature delle pagine sono a schermo (T).
    thumbs_open: bool,
    thumbs: SidePages,

    upscaler: Upscaler,
    /// Le pagine chieste all'ingranditore, e quelle che non ha potuto fare.
    upscale_wanted: Vec<(usize, Target)>,
    upscale_failed: HashSet<(usize, Target)>,

    /// La presentazione: quando girare la prossima pagina.
    slideshow: Option<Instant>,
    /// Dove si era al giro precedente: se non ci si muove piu', e' finita.
    slide_last: Option<(usize, f32)>,
    /// I volumi da leggere dopo e prima di quello aperto, e come si chiamano.
    next_volume: Option<(PathBuf, String)>,
    prev_volume: Option<(PathBuf, String)>,
    /// Si e' andati avanti alla fine del volume (o indietro all'inizio): il
    /// seguente (o il precedente) e' stato detto.
    next_offer: Option<NextOffer>,
    /// Il volume aperto andando indietro dal seguente: si comincia dalla fine.
    open_at_end: Option<PathBuf>,
    /// Le dita sullo schermo, e il gesto che fanno.
    touches: touch::Touches,
    /// I dati dei volumi corretti a mano.
    edits: fumetto_core::edits::Edits,
    /// I cambi ai tag da annullare con Ctrl+Z, l'ultimo in fondo: come erano
    /// le correzioni prima, e cosa e' cambiato.
    tag_undo: Vec<(fumetto_core::edits::Snapshot, tags::TagChange)>,
    /// Gli ultimi letti anche nella jump list di Windows.
    jumplist: JumpList,
    /// La ricerca della libreria fatta anche sui server.
    search: search::ServerSearch,
    /// L'ultimo clic, per riconoscere il doppio clic.
    last_click: Option<(Instant, f32, f32)>,
    /// Il thread degli appunti: tiene la pagina copiata (su Linux gli appunti
    /// vivono finche' vive chi li ha riempiti).
    copier: Option<mpsc::Sender<(Arc<Book>, usize, Target)>>,
    /// La pagina da salvare, mentre si sceglie dove.
    to_save: Option<(Arc<Book>, usize)>,

    /// I tasti che valgono: quelli di serie con le scelte di chi legge.
    keymap: Keymap,
    /// Le impostazioni cambiate e non ancora scritte (trascinando una
    /// regolazione cambiano a ogni movimento: si scrivono una volta al secondo).
    settings_dirty: bool,
    settings_saved_at: Instant,
    /// La lente e' accesa (L).
    lens: bool,
    /// Il puntatore e' nascosto (dalla lente).
    cursor_hidden: bool,
    /// Le pagine sotto la lente ai loro pixel veri: la lente mostra quelli,
    /// non la pagina rimpicciolita e poi ingrandita.
    lens_pages: SidePages,

    pub stats: Stats,
    script: Option<Script>,
}

/// I file accanto ai progressi: le correzioni ai dati dei volumi, i punti
/// di lettura visti sui server, i volumi scaricati. La prova automatica,
/// senza cartella sua (`data`), tiene le correzioni in memoria.
fn open_data(data: Option<&Path>, covers_dir: &Path) -> fumetto_core::edits::Edits {
    let Some(data) = data else { return fumetto_core::edits::Edits::in_memory() };
    remote::sync::set_file(data.join("server-letture.json"));
    remote::offline::set_folders(data.to_owned(), covers_dir.parent().unwrap_or(covers_dir).to_owned());
    fumetto_core::edits::Edits::load(data.join("correzioni.json"))
}

/// Dove stanno le schede lette dai volumi. "-4": ora dicono anche
/// personaggi, gruppi, luoghi, tipologia, lingua ed etichette (prima, con
/// "-3", l'anno; con "-2", generi, editore e raccolte); quelle vecchie non li
/// hanno, e si rileggono tutte una volta.
fn info_cache_file(covers_dir: &Path) -> PathBuf {
    for old in ["comicinfo.json", "comicinfo-2.json", "comicinfo-3.json"] {
        let _ = std::fs::remove_file(covers_dir.with_file_name(old));
    }
    covers_dir.with_file_name("comicinfo-4.json")
}

impl App {
    pub fn new(
        proxy: EventLoopProxy<UserEvent>, progress: Progress, mut settings: Settings, settings_path: Option<PathBuf>,
        covers_dir: PathBuf, started: Instant, script: Option<Script>,
    ) -> App {
        // nome e password per le pagine dei server, prima di aprire qualsiasi volume
        remote::set_servers(&settings.servers);
        // i punti di lettura visti sui server e i volumi scaricati: accanto ai
        // progressi (la prova automatica, senza cartella sua, non ne ha)
        let data = settings_path.as_deref().and_then(Path::parent);
        let jumplist = JumpList::new(data);
        let edits = open_data(data, &covers_dir);
        let prints = data.map_or_else(fumetto_core::moved::Prints::in_memory, |d| {
            fumetto_core::moved::Prints::load(d.join("impronte.json"))
        });
        let info_cache = info_cache_file(&covers_dir);
        // i tasti scelti con una versione vecchia, rimessi al passo (Esc non esce piu')
        let migrated = keys::migrate(&mut settings.keys);
        ui::set_theme(settings.theme);
        let keymap = Keymap::new(&settings.keys);
        let uploader = Uploader::default();
        let thumb_loader = Loader::new(2, deliver_ready(&proxy, &uploader, UserEvent::Thumb));
        let lens_loader = Loader::new(2, deliver_ready(&proxy, &uploader, UserEvent::LensPage));
        let upscaler = Upscaler::new(esrgan_engine(), deliver_ready(&proxy, &uploader, UserEvent::Upscaled));
        let cover_loader = CoverLoader::new(covers_dir, deliver_ready(&proxy, &uploader, UserEvent::Cover));
        // ponytail: variabile solo per le prove, la scelta vera arriva dalle misure
        let threads =
            std::env::var("FUMETTO_THREADS").ok().and_then(|t| t.parse().ok()).unwrap_or_else(Loader::default_threads);
        let loader = Loader::new(threads, deliver_ready(&proxy, &uploader, UserEvent::Loaded));
        let mut app = App {
            loader,
            book: None,
            reader: None,
            generation: 0,
            progress,
            last_save: Instant::now(),
            marked: None,
            window: None,
            gfx: None,
            uploader,
            proxy,
            cpu: None,
            cpu_pages: HashMap::new(),
            shown: HashMap::new(),
            last_tick: None,
            last_present: None,
            pending_turn: None,
            retry_at: None,
            cursor: (0.0, 0.0),
            press: None,
            modifiers: ModifiersState::empty(),
            title: String::new(),
            dialog: false,
            notices: VecDeque::new(),
            resume_later: None,
            update_offer: None,
            updating: false,
            just_updated: false,
            save_failed: false,
            ui: Ui::new(),
            recent: Vec::new(),
            settings,
            settings_path,
            library_open: false,
            lib: Lib::default(),
            info_cache,
            covers: Covers::new(cover_loader),
            thumbs_open: false,
            thumbs: SidePages::new("miniatura", thumb_loader),
            upscaler,
            upscale_wanted: Vec::new(),
            upscale_failed: HashSet::new(),
            slideshow: None,
            slide_last: None,
            next_volume: None,
            prev_volume: None,
            next_offer: None,
            open_at_end: None,
            touches: touch::Touches::default(),
            edits,
            prints: Arc::new(std::sync::Mutex::new(prints)),
            tag_undo: Vec::new(),
            jumplist,
            search: search::ServerSearch::default(),
            last_click: None,
            copier: None,
            to_save: None,
            keymap,
            settings_dirty: false,
            settings_saved_at: Instant::now(),
            lens: false,
            cursor_hidden: false,
            lens_pages: SidePages::new("lente, pagina", lens_loader),
            stats: Stats::new(started),
            script,
        };
        // la libreria come la si era lasciata: per cartelle, e in quale
        (app.ui.shelf.folders, app.ui.shelf.folder, app.ui.shelf.sort) =
            (app.settings.library_folders, app.settings.library_folder.clone(), app.settings.library_sort);
        if migrated {
            app.save_settings();
        }
        app.refresh_recent();
        app.rescan();
        app.note_version();
        app.check_update();
        app
    }

    fn save_settings(&mut self) {
        if let Some(path) = &self.settings_path
            && let Err(e) = self.settings.save(path)
        {
            eprintln!("impostazioni non salvate: {e}");
        }
    }

    fn scale(&self) -> f32 {
        self.window.as_ref().map_or(1.0, |w| w.scale_factor() as f32)
    }

    /// L'altezza della barra in alto, se c'e': le pagine stanno sotto, mai
    /// coperte.
    fn top(&self) -> u32 {
        if self.settings.hud && self.book.is_some() { ui::hud_height(self.scale()) as u32 } else { 0 }
    }

    /// Lo spazio per le pagine: la finestra meno la barra.
    fn page_view(&self) -> (u32, u32) {
        let (w, h) = self.view_size();
        (w, h.saturating_sub(self.top()).max(1))
    }

    fn fit_view(&mut self) {
        let (w, h) = self.page_view();
        if let Some(r) = &mut self.reader {
            r.set_view(w, h);
        }
    }

    fn view_size(&self) -> (u32, u32) {
        self.window.as_ref().map_or((1, 1), |w| {
            let s = w.inner_size();
            (s.width.max(1), s.height.max(1))
        })
    }

    fn visible(&self) -> bool {
        self.window.as_ref().and_then(|w| w.is_visible()) == Some(true)
    }

    /// Dopo ogni cambiamento: lettura anticipata, titolo, un nuovo fotogramma.
    fn changed(&mut self) {
        self.prefetch();
        self.request_upscale();
        self.update_title();
        self.remember();
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Le regolazioni dell'immagine di adesso.
    /// Quelle del volume aperto, se ha le sue.
    fn adjust(&self) -> Adjust {
        let s = &self.settings;
        let [b, c, g] = self.reader.as_ref().and_then(|r| r.image).unwrap_or([s.brightness, s.contrast, s.gamma]);
        Adjust::from_steps(b, c, g)
    }

    fn prepared(&self) -> Prepared<'_> {
        Prepared { shown: &self.shown, cpu: &self.cpu_pages }
    }

    /// Per la prova automatica, quando qualcosa si incastra.
    pub fn describe_state(&self) -> String {
        let reader = self.reader.as_ref().map_or("nessun volume".into(), |r| r.describe(&self.prepared()));
        format!("{reader}, giro in sospeso {}", self.pending_turn.is_some())
    }

    /// Per la prova automatica: niente giri di pagina o scorrimenti in sospeso.
    pub fn settled(&self) -> bool {
        self.pending_turn.is_none() && !self.reader.as_ref().is_some_and(|r| r.gliding())
    }

    pub fn page_ready(&self) -> bool {
        self.reader.as_ref().is_some_and(|r| r.ready(&self.prepared()))
    }

    pub fn view_height(&self) -> f32 {
        self.view_size().1 as f32
    }
}

/// Il motore dell'ingrandimento: Real-ESRGAN sulla scheda video, preparato al
/// primo uso (dal thread dell'ingrandimento: chiedere la scheda e compilare i
/// programmi richiede un attimo, e chi non lo usa non lo paga).
fn esrgan_engine() -> upscale::Engine {
    let mut net: Option<Result<fumetto_render::esrgan::Esrgan, String>> = None;
    Box::new(move |page, scale, go_on| {
        let software = std::env::var_os("FUMETTO_AI_SOFTWARE").is_some();
        match net.get_or_insert_with(|| pollster::block_on(fumetto_render::esrgan::Esrgan::new(software))) {
            Ok(net) => Ok(net.upscale(page, scale, go_on)),
            Err(e) => Err(e.clone()),
        }
    })
}
