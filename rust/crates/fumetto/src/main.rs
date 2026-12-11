//! NicoReader: un lettore di fumetti, manga e webtoon.
//!
//! La galleria nera: esiste solo la tavola, resa in luce lineare.
//!
//!   fumetto <volume>            apre un archivio (CBZ, CBR, CB7, CBT), un PDF, un EPUB, una cartella o un'immagine
//!   fumetto                     la Home (riapre l'ultimo letto se lo si e' chiesto
//!                               nelle impostazioni)
//!   fumetto <volume> --prova    legge da solo per mezzo minuto e stampa le misure
//!
//! Tasti: frecce, spazio, pagina su/giu' o clic ai lati per sfogliare; Inizio e
//! Fine; D doppia pagina, O copertina da sola; V nastro, [ e ] la sua
//! larghezza; M manga (da destra a sinistra); + e - zoom (o Ctrl + rotella sul
//! puntatore), 0 pagina intera, frecce o trascinamento per spostarsi; F o F11
//! schermo intero; G luce lineare/gamma (per confronto); Ctrl+O apre un volume,
//! Ctrl+Maiusc+O una cartella, Ctrl+W lo chiude e torna alla Home (Cmd su
//! macOS); Ctrl+G vai a pagina; tasto destro, il menu; H mostra o nasconde
//! la barra in alto; 1 larga quanto la finestra, 2 pixel reali; T le
//! miniature di tutte le pagine; R e Maiusc+R girano le pagine; C rifila i
//! margini; S la presentazione; U migliora le scansioni piccole con l'AI
//! (dentro il programma, sulla scheda video); Ctrl+B segna la pagina; Ctrl+S la salva, Ctrl+C la copia; doppio clic al centro,
//! schermo intero; L la lente; Ctrl+, le impostazioni (luminosita',
//! contrasto, gamma, lente, e tutti questi tasti, che si possono cambiare);
//! Esc torna indietro (dalla lettura alla libreria, dalla libreria alla
//! Home) e non chiude mai l'app; Ctrl+Q esce.
//!
//! I webtoon (strisce molto piu' alte che larghe) si riconoscono all'apertura
//! e si leggono a nastro; l'opzione sta nel menu.
//!
//! Ogni volume riapre dove lo si era lasciato. I progressi stanno in
//! `progressi.json` nella cartella dei dati dell'utente (FUMETTO_DATI per
//! cambiarla). FUMETTO_GPU=dedicata usa la scheda video dedicata;
//! FUMETTO_LANG=it o en sceglie la lingua; FUMETTO_AI_SOFTWARE=1 lascia
//! lavorare l'ingrandimento AI anche su una scheda video software (lentissimo:
//! per le prove).

// una finestra, non un programma da console: con il doppio clic non si apre
// anche la finestra nera della console (vedi `attach_console`)
#![windows_subsystem = "windows"]

mod app;
mod cpu_view;
mod crash;
mod dialog;
#[cfg(target_os = "macos")]
mod finder;
mod gpu_start;
mod instance;
mod jumplist;
mod script;
mod stats;
mod system;

use std::path::{Path, PathBuf};
use std::time::Instant;

use fumetto_core::{Progress, Settings};
use winit::event_loop::EventLoop;

fn main() {
    let started = Instant::now();
    attach_console();
    crash::install(data_dir());
    // l'ingranditore che prima si scaricava (Real-ESRGAN, 9 MB): ora e'
    // dentro il programma, e la sua cartella non serve piu'
    let _ = std::fs::remove_dir_all(app_dir(dirs::cache_dir()).join("upscaler"));
    let event_loop = match EventLoop::<app::UserEvent>::with_user_event().build() {
        Ok(l) => l,
        Err(e) => fatal(&e.to_string()),
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let prova = args.iter().any(|a| a == "--prova");
    let asked = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from);
    if !prova && forwarded(&event_loop, asked.as_deref()) {
        return;
    }
    // la prova automatica non tocca i progressi veri, ne' li usa (a meno di
    // darle una cartella tutta sua con FUMETTO_DATI)
    let own_dir = std::env::var_os("FUMETTO_DATI").is_some();
    let progress =
        if prova && !own_dir { Progress::in_memory() } else { Progress::load(data_dir().join("progressi.json")) };
    // l'ultima volta si e' chiuso per un errore: non si riapre da solo cio'
    // che si stava guardando, che potrebbe richiuderlo subito, a ogni avvio
    let crashed = crash::last_crash(&data_dir()).filter(|_| !prova);
    let stored = settings(prova, own_dir, crashed.is_some());
    // l'ultimo letto si riapre solo se lo si e' chiesto nelle impostazioni:
    // di serie si comincia dalla Home
    let reopen = stored.settings.resume_last && !prova && crashed.is_none();
    let volume = asked.clone().or_else(|| if reopen { resume(&progress) } else { None });
    let script = prova.then(script::Script::new);
    let mut app = app::App::new(event_loop.create_proxy(), progress, stored, cache_dir(), started, script);
    if let Some(text) = crashed {
        app.notify(text);
    }
    // macOS: un volume aperto dal Finder non sta fra gli argomenti, arriva
    // dopo (vedi finder.rs). Chi riprendere si decide a finestra aperta,
    // quando si sa se ce n'e' uno: niente volume vecchio aperto per niente
    #[cfg(target_os = "macos")]
    let volume = {
        finder::install(event_loop.create_proxy());
        match (&asked, prova) {
            (None, false) => {
                app.resume_later = volume;
                None
            }
            _ => volume,
        }
    };
    // senza volume si parte dalla Home: da li' si apre, si va in libreria, si aggiunge
    match volume {
        Some(path) if asked.is_none() => app.resume(&path),
        Some(path) => app.open(&path),
        None => {}
    }
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("{e}");
    }
    app.save_progress();
    // il punto di lettura ai server, se aspetta ancora
    fumetto_core::remote::sync::flush();
    if prova {
        println!("{}", app.stats.report(&app.gpu_name()));
    }
}

/// NicoReader e' gia' aperto: il volume (o niente) va a lui, e questa copia
/// si chiude (vedi instance.rs). Il percorso intero: l'altra copia puo' stare
/// in un'altra cartella.
fn forwarded(event_loop: &EventLoop<app::UserEvent>, asked: Option<&Path>) -> bool {
    let proxy = event_loop.create_proxy();
    let open = move |path| {
        let _ = proxy.send_event(app::UserEvent::Forwarded(path));
    };
    let asked = asked.map(fumetto_core::absolute);
    matches!(instance::start(&data_dir(), asked.as_deref(), open), instance::Start::Forwarded)
}

/// Le impostazioni, e dove salvarle. La prova automatica non tocca quelle
/// vere (a meno di darle una cartella sua, `own_dir`) e apre sempre a
/// pagina singola, anche un webtoon: le misure si confrontano fra una prova
/// e l'altra. Dopo una chiusura per errore la libreria riparte dall'inizio,
/// non dalla cartella di prima. Tema e grandezza dell'interfaccia: quelli
/// scelti nelle app Nico, se ce ne sono (anche in NicoHub).
fn settings(prova: bool, own_dir: bool, crashed: bool) -> app::Stored {
    let real = !prova || own_dir;
    let path = real.then(|| data_dir().join("impostazioni.json"));
    let look = if !real {
        None
    } else if own_dir {
        Some(data_dir().join("aspetto.json"))
    } else {
        nico_aspetto::Aspetto::path()
    };
    let mut settings = path.as_deref().map_or_else(Settings::default, Settings::load);
    if let Some(chosen) = look.as_deref().and_then(nico_aspetto::Aspetto::load) {
        settings.theme = chosen.theme;
        settings.ui_size = chosen.ui_size;
    }
    if prova {
        settings.webtoon = false;
    }
    if crashed {
        settings.library_folder = None;
    }
    app::Stored { settings, path, look }
}

/// Avviato senza volume, con "Riapri l'ultimo volume all'avvio": quale
/// riprendere. `None`: si parte dalla Home.
fn resume(progress: &Progress) -> Option<PathBuf> {
    // l'ultimo letto, anche se finito, e nessun altro: riaprirne uno piu'
    // vecchio sorprenderebbe. Se non c'e' piu', la Home
    progress.recent().into_iter().next().map(|(path, _)| path).filter(|p| fumetto_core::exists(p))
}

/// La cartella di NicoReader dentro `base`. Il programma prima si chiamava
/// Fumetto: la cartella vecchia, se c'e' ancora e la nuova no, diventa la
/// nuova, cosi' progressi, libreria e impostazioni restano.
fn app_dir(base: Option<PathBuf>) -> PathBuf {
    let base = base.unwrap_or_else(std::env::temp_dir);
    let dir = base.join("NicoReader");
    let old = base.join("Fumetto");
    if !dir.exists() && old.is_dir() {
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

/// %APPDATA%\NicoReader su Windows, ~/Library/Application Support/NicoReader
/// su macOS, ~/.local/share/NicoReader su Linux.
fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FUMETTO_DATI") {
        return PathBuf::from(dir);
    }
    app_dir(dirs::data_dir())
}

/// Le copertine della libreria: nella cartella della cache del sistema
/// (%LOCALAPPDATA% su Windows), perche' si possono sempre rifare.
fn cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("FUMETTO_DATI") {
        return PathBuf::from(dir).join("copertine");
    }
    app_dir(dirs::cache_dir()).join("copertine")
}

/// Senza console, i messaggi vanno persi. Lanciato da un terminale pero'
/// tornano li' (anche le misure di --prova), a meno che non siano gia'
/// diretti altrove, come in `fumetto --prova > misure.txt`.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
    // SAFETY: nessun puntatore; senza un terminale da cui si e' partiti non fa niente.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_console() {}

/// Un errore che impedisce di andare avanti: senza console va detto in una
/// finestra. Si usa solo quando la nostra finestra non c'e': un dialogo che
/// blocca dentro il ciclo degli eventi e' sicuro solo cosi' (vedi `dialog`).
pub fn fatal(text: &str) -> ! {
    eprintln!("{text}");
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("NicoReader").set_description(text).show();
    std::process::exit(1);
}
