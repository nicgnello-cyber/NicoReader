//! La libreria: cercare i volumi nelle sue cartelle, e dove si e' arrivati
//! in ciascuno.

use super::*;
use std::collections::BTreeSet;

impl App {
    /// La libreria e' a schermo: la si e' aperta (dalla Home o sopra un
    /// volume) e ha qualcosa da mostrare. Senza volume e senza libreria
    /// aperta c'e' la Home.
    pub(super) fn shelf_shown(&self) -> bool {
        self.library_open && self.has_library()
    }

    /// La libreria ha qualcosa da mostrare: delle cartelle o dei server.
    pub(super) fn has_library(&self) -> bool {
        !self.settings.library.is_empty() || !self.settings.servers.is_empty()
    }

    /// Cerca i volumi nelle cartelle della libreria e sui server, in
    /// sottofondo. Prima le cartelle: i server (la rete) possono metterci di
    /// piu', e la libreria intanto c'e' gia'.
    pub(super) fn rescan(&mut self) {
        if !self.has_library() {
            self.lib = Lib::default();
            return;
        }
        self.lib.scanning = true;
        let roots = self.settings.library.clone();
        let servers = self.settings.servers.clone();
        let proxy = self.proxy.clone();
        let cache = self.info_cache.clone();
        // i volumi di cui si ricorda qualcosa: se si sono spostati, li si segue
        let known: BTreeSet<String> = self.edits.keys().chain(self.progress.keys()).cloned().collect();
        let prints = self.prints.clone();
        std::thread::Builder::new()
            .name("libreria".into())
            .spawn(move || {
                let send = |scan: Scan| {
                    let _ = proxy.send_event(UserEvent::Scanned(Box::new(scan)));
                };
                // prima i volumi su disco, subito a schermo
                let local = library::scan_cached(&roots, &cache);
                let found: Vec<PathBuf> = local.iter().map(|e| e.path.clone()).collect();
                let moved = prints.lock().map(|mut p| p.relink(&known, &found)).unwrap_or_default();
                let no_servers = servers.is_empty();
                send(Scan {
                    roots: roots.clone(),
                    servers: servers.clone(),
                    local: local.clone(),
                    // senza server la libreria e' gia' tutta qui
                    remote: no_servers.then(Vec::new),
                    reads: Vec::new(),
                    failed: Vec::new(),
                    moved,
                });
                if no_servers {
                    return;
                }
                // poi quelli dei server, che possono metterci
                let FromServers { volumes, reads, failed } = read_servers(&servers);
                send(Scan { roots, servers, local, remote: Some(volumes), reads, failed, moved: Vec::new() });
            })
            .expect("thread della libreria");
    }

    /// Cosa ha trovato la scansione: le cartelle subito, i server quando
    /// arrivano (fino ad allora restano i volumi trovati la volta prima).
    pub(super) fn scanned(&mut self, scan: Scan) {
        // cartelle o server cambiati nel frattempo: vale la scansione dopo
        if scan.roots != self.settings.library || scan.servers != self.settings.servers {
            return;
        }
        if let Some(remote) = scan.remote {
            self.lib.remote = remote;
            self.lib.scanning = false;
        }
        if !scan.moved.is_empty() {
            self.follow_moved(&scan.moved);
        }
        // dove si e' arrivati letto altrove (sul telefono, nel browser)
        let open = self.book.as_ref().map(|b| b.path.clone());
        let mut moved = false;
        for (reads, fetched) in &scan.reads {
            moved |= remote::sync::incoming(reads, *fetched, &mut self.progress, open.as_deref());
        }
        if moved {
            self.refresh_recent();
        }
        let mut entries = scan.local;
        entries.extend(self.lib.remote.iter().cloned());
        self.lib.raw = entries;
        self.apply_edits();
        if !scan.failed.is_empty() && self.shelf_shown() {
            let head = t("Server non raggiungibile", "Server unreachable");
            self.ui.toast(format!("{head}: {}", scan.failed.join("; ")), Instant::now());
        }
        self.refresh_shelf();
        self.changed();
    }

    /// Prende in sottofondo l'impronta di questi volumi (vedi
    /// fumetto_core::moved), appena se ne ricorda qualcosa: spostati subito
    /// dopo, anche prima di un'altra scansione, si riconoscono lo stesso.
    pub(super) fn remember_prints(&self, paths: Vec<PathBuf>) {
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| !remote::is_remote(p)).collect();
        if paths.is_empty() {
            return;
        }
        let prints = self.prints.clone();
        let _ = std::thread::Builder::new().name("impronte".into()).spawn(move || {
            if let Ok(mut prints) = prints.lock() {
                prints.remember(&paths);
            }
        });
    }

    /// Volumi spostati o rinominati fuori dall'app: correzioni, tag, punto
    /// di lettura e segnalibri passano al percorso nuovo.
    fn follow_moved(&mut self, moved: &[(PathBuf, PathBuf)]) {
        if let Err(e) = self.edits.moved(moved) {
            eprintln!("correzioni dei volumi spostati non salvate: {e}");
        }
        self.progress.moved(moved);
        self.save_progress();
        self.refresh_recent();
        let n = moved.len();
        let note = if fumetto_core::lingua::italian() {
            let what = if n == 1 { "un volume spostato".to_owned() } else { format!("{n} volumi spostati") };
            format!("Ritrovati {what}: tag e letture li seguono")
        } else {
            let what = if n == 1 { "a moved volume".to_owned() } else { format!("{n} moved volumes") };
            format!("Found {what}: tags and reading follow them")
        };
        self.ui.toast(note, Instant::now());
    }

    /// Scarica un volume del server, in sottofondo.
    pub(super) fn download(&mut self, path: PathBuf) {
        let title = fumetto_core::title_of(&path);
        let note = if fumetto_core::lingua::italian() {
            format!("Scarico \u{ab}{title}\u{bb}\u{2026}")
        } else {
            format!("Downloading \u{201c}{title}\u{201d}\u{2026}")
        };
        self.ui.toast(note, Instant::now());
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("scaricamento".into())
            .spawn(move || {
                let result = remote::offline::download(&path).map(|_| ());
                let _ = proxy.send_event(UserEvent::Downloaded(path, result));
            })
            .expect("thread dello scaricamento");
        self.changed();
    }

    pub(super) fn downloaded(&mut self, path: &Path, result: Result<(), String>) {
        let title = fumetto_core::title_of(path);
        match result {
            Ok(()) => {
                let note = if fumetto_core::lingua::italian() {
                    format!("\u{ab}{title}\u{bb} si legge anche senza rete")
                } else {
                    format!("\u{201c}{title}\u{201d} can now be read offline")
                };
                self.ui.toast(note, Instant::now());
                self.refresh_shelf();
            }
            Err(e) => {
                let head = t("Impossibile scaricare", "Can’t download");
                self.notify(format!("{head} \u{ab}{title}\u{bb}.\n\n{e}"));
            }
        }
        self.changed();
    }

    /// Toglie la copia scaricata (il volume resta nella libreria, dal server).
    pub(super) fn forget_download(&mut self, path: &Path) {
        // aperto, il file e' in uso (e Windows non lo lascia cancellare)
        if self.book.as_ref().is_some_and(|b| b.path == path) {
            self.close_book();
        }
        match remote::offline::forget(path) {
            Ok(()) => {
                self.ui.toast(t("Copia scaricata tolta", "Downloaded copy removed"), Instant::now());
                self.refresh_shelf();
            }
            Err(e) => self.notify(format!("{}\n\n{e}", t("Impossibile togliere la copia.", "Can’t remove the copy."))),
        }
        self.changed();
    }

    /// Prova il collegamento a un server, in sottofondo: entra nella
    /// libreria solo se risponde e ha dei volumi.
    pub(super) fn check_server(&mut self, server: Server) {
        let proxy = self.proxy.clone();
        std::thread::Builder::new()
            .name("server".into())
            .spawn(move || {
                // l'elenco dell'ultima volta non vale: deve rispondere adesso
                let found = remote::volumes(&server).and_then(|c| match c.stale {
                    Some(e) => Err(e),
                    None => Ok(c.entries.len()),
                });
                let _ = proxy.send_event(UserEvent::ServerChecked(server, found));
            })
            .expect("thread del server");
    }

    /// Com'e' andata la prova.
    pub(super) fn server_checked(&mut self, server: Server, found: Result<usize, String>) {
        let found = found.and_then(|n| {
            if n > 0 {
                Ok(n)
            } else {
                Err(t(
                    "il server risponde, ma non ha volumi da sfogliare pagina per pagina (OPDS-PSE)",
                    "the server answers, but has no volumes to read page by page (OPDS-PSE)",
                )
                .to_owned())
            }
        });
        match found {
            Ok(n) => {
                self.ui.form_done(Ok(()));
                self.settings.servers.retain(|s| s.url != server.url);
                self.settings.servers.push(server);
                remote::set_servers(&self.settings.servers);
                self.save_settings();
                self.library_open = true;
                self.rescan();
                let note = format!("{}: {}", t("Server aggiunto", "Server added"), fumetto_core::lingua::volumes(n));
                self.ui.toast(note, Instant::now());
            }
            Err(e) => self.ui.form_done(Err(e)),
        }
        self.changed();
    }

    /// Dove si e' arrivati in ogni volume della libreria.
    /// La libreria con i dati corretti a mano, in ordine di titolo.
    pub(super) fn apply_edits(&mut self) {
        let mut entries = self.lib.raw.clone();
        self.edits.apply(&mut entries);
        entries.sort_by(|a, b| fumetto_core::natural_cmp(&a.title, &b.title).then_with(|| a.path.cmp(&b.path)));
        self.lib.found_from = entries.len();
        self.lib.entries = entries;
        // dopo la libreria, i volumi trovati sui server che lei non ha
        self.show_found();
        self.refresh_next();
    }

    /// Apre il modulo per correggere i dati di un volume.
    pub(super) fn edit_volume(&mut self, path: PathBuf) {
        let (title, series, number) = match self.lib.entry(&path) {
            Some(e) => (e.title.clone(), e.series.clone().unwrap_or_default(), e.number),
            None => (fumetto_core::title_of(&path), String::new(), None),
        };
        let existing = self.edits.get(&path).cloned().unwrap_or_default();
        let number = number.map(|n| n.to_string()).unwrap_or_default();
        let name = match &path.file_name() {
            Some(n) if !remote::is_remote(&path) => n.to_string_lossy().into_owned(),
            _ => title.clone(),
        };
        let rtl = existing.right_to_left;
        self.ui.edit_volume(path, name, [title, series, number], existing, rtl);
        self.changed();
    }

    /// Salva i dati corretti di un volume (vuoti: tornano quelli del file).
    pub(super) fn save_volume(&mut self, path: &Path, edit: fumetto_core::edits::VolumeEdit) {
        let reset = !edit.has_details();
        let had_rtl = self.edits.get(path).and_then(|e| e.right_to_left).is_some();
        let rtl = edit.right_to_left;
        match self.edits.set(path, edit) {
            Ok(()) => {
                self.remember_prints(vec![path.to_path_buf()]);
                self.ui.form_done(Ok(()));
                self.apply_edits();
                self.refresh_shelf();
                // il volume aperto: il verso scelto vale subito; tolto, torna quello del file
                if let (Some(book), Some(reader)) = (&self.book, &mut self.reader)
                    && fumetto_core::same_path(&book.path, path)
                    && (rtl.is_some() || had_rtl)
                {
                    reader.manga = rtl.or(book.info.as_ref().and_then(|i| i.right_to_left)).unwrap_or(false);
                }
                let note = if reset {
                    t("Tornati i dati del file", "Back to the file’s details")
                } else {
                    t("Dati del volume salvati", "Volume details saved")
                };
                self.ui.toast(note, Instant::now());
            }
            Err(e) => self.ui.form_done(Err(e.to_string())),
        }
        self.changed();
    }

    /// La vista della libreria (per cartelle, e quale; l'ordine) si ricorda
    /// fra un avvio e l'altro: se e' cambiata, le impostazioni vanno riscritte.
    pub(super) fn keep_library_view(&mut self) {
        let shelf = &self.ui.shelf;
        let (s, now) = (&mut self.settings, (shelf.folders, &shelf.folder, shelf.sort));
        if now != (s.library_folders, &s.library_folder, s.library_sort) {
            (s.library_folders, s.library_folder, s.library_sort) = (shelf.folders, shelf.folder.clone(), shelf.sort);
            self.settings_file.touch();
        }
    }

    /// Un errore nel codice della libreria (un panic, gia' annotato in
    /// errori.txt): la libreria torna all'inizio, per serie e per nome, e il
    /// programma resta aperto. Se l'errore dipendeva dalla vista, non torna.
    pub(super) fn shelf_failed(&mut self) {
        if let Some(dir) = self.settings_file.dir() {
            crate::crash::survived(dir);
        }
        self.ui.shelf = fumetto::shelf::Shelf::default();
        let text = t(
            "Un errore nella libreria: riparte dall’inizio. I dettagli sono in errori.txt",
            "An error in the library: it starts over. The details are in errori.txt",
        );
        self.ui.toast(text, Instant::now());
        self.changed();
    }

    pub(super) fn refresh_shelf(&mut self) {
        let edits = &self.edits;
        // "torna ai dati del file" solo dove i dati sono corretti (non solo i tag)
        self.lib.edited =
            self.lib.entries.iter().map(|e| edits.get(&e.path).is_some_and(|e| e.has_details())).collect();
        let progress = &self.progress;
        self.lib.status = self.lib.entries.iter().map(|e| Status::of(progress, &e.path)).collect();
        self.lib.read_at = self.lib.entries.iter().map(|e| progress.get(&e.path).map_or(0, |s| s.read_at)).collect();
        let downloads = remote::offline::downloads();
        self.lib.offline = self.lib.entries.iter().map(|e| downloads.has(&e.path)).collect();
    }
}

/// La libreria come la vede l'interfaccia.
pub(super) fn shelf_data<'a>(
    lib: &'a Lib, settings: &'a Settings, cover_shown: &'a dyn Fn(&Path) -> f32, reading: bool, searching: bool,
) -> ShelfData<'a> {
    ShelfData {
        entries: &lib.entries,
        found_from: lib.found_from,
        searching,
        status: &lib.status,
        offline: &lib.offline,
        edited: &lib.edited,
        read_at: &lib.read_at,
        scanning: lib.scanning,
        roots: &settings.library,
        cover_shown,
        reading,
        saved: &settings.saved_searches,
    }
}

/// Per i tasti e i clic le copertine non contano.
pub(super) fn always(_: &Path) -> f32 {
    1.0
}

/// Cio' che dicono i server: i loro volumi, dove si e' arrivati secondo ognuno
/// (e quando lo si e' chiesto), quelli che non hanno risposto, con il perche'.
struct FromServers {
    volumes: Vec<Entry>,
    reads: Vec<(Vec<remote::sync::Read>, Instant)>,
    failed: Vec<String>,
}

/// Chiede a ogni server i suoi volumi. Un server senza rete da' quelli
/// dell'ultima volta (gli scaricati si leggono), ma lo si dice.
fn read_servers(servers: &[Server]) -> FromServers {
    let (mut volumes, mut reads, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for s in servers {
        let shown = || remote::shown(&s.url);
        match remote::volumes(s) {
            Ok(catalog) => {
                if let Some(e) = &catalog.stale {
                    failed.push(format!("{}: {e}", shown()));
                }
                volumes.extend(catalog.entries);
                reads.push((catalog.reads, catalog.fetched));
            }
            Err(e) => failed.push(format!("{}: {e}", shown())),
        }
    }
    FromServers { volumes, reads, failed }
}
