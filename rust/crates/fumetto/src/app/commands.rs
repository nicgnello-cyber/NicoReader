//! I comandi dell'interfaccia (menu, libreria, moduli) e le scelte fatte
//! nelle impostazioni.

use super::*;

impl App {
    /// Esegue cio' che l'interfaccia ha deciso.
    pub(super) fn run(&mut self, cmd: Command, event_loop: &ActiveEventLoop) {
        match cmd {
            Command::Act(a) => self.act(a, event_loop),
            Command::Open(path) => self.open(&path),
            Command::MarkRead(path, read) => self.mark_read(&path, read),
            Command::Reveal(path) => {
                if let Err(e) = system::reveal(&path) {
                    eprintln!("mostra nella cartella: {e}");
                }
            }
            Command::Trash(path) => self.confirm_trash(path),
            Command::RemoveFolder(root) => self.remove_folder(&root),
            Command::Pref(p) => self.apply_pref(p, event_loop),
            Command::Page(p) => {
                self.thumbs_open = false;
                self.act(Action::GoTo(p), event_loop);
            }
            Command::ThumbSize(size) => {
                self.settings.thumb_size = size;
                self.settings_file.touch();
            }
            Command::AddServer(server) => self.check_server(server),
            Command::OpenWithPassword(path, password) => self.open_with_password(&path, &password),
            Command::RemoveServer(url) => self.remove_server(&url),
            Command::Download(path) => self.download(path),
            Command::ForgetDownload(path) => self.forget_download(&path),
            Command::EditVolume(path) => self.edit_volume(path),
            Command::SaveVolume(path, edit) => self.save_volume(&path, edit),
            // i dati tornano quelli del file; i tag messi a mano restano
            Command::ResetVolume(path) => {
                let tags = self.edits.get(&path).map(fumetto_core::edits::VolumeEdit::only_tags);
                self.save_volume(&path, tags.unwrap_or_default());
            }
            Command::EditTags(of) => self.edit_tags(of),
            Command::AddTag(paths, tag) => _ = self.change_tag(&paths, tags::TagChange::Add(tag)),
            Command::RemoveTag(paths, tag) => self.tag_removed(&paths, tag),
            Command::ShowGroup(kind, name) => self.show_group(kind, name),
            Command::RenameTag(kind, old, new) => self.rename_tag(kind, old, new),
            Command::RemoveTagEverywhere(kind, name) => self.confirm_untag(kind, name),
            Command::SaveSearch(name, query) => self.save_search(&name, &query),
            Command::ForgetSearch(name) => self.forget_search(&name),
            // quelli interni li ha gia' fatti l'interfaccia
            Command::Series(_)
            | Command::Pick(_)
            | Command::OpenTags
            | Command::Group(..)
            | Command::Folder(_)
            | Command::SortMenu(..)
            | Command::Sort(_)
            | Command::FoldersMenu(..)
            | Command::AskServer
            | Command::AskRenameTag(..)
            | Command::AskSaveSearch(_)
            | Command::OpenSearch(_) => {}
        }
        self.request_redraw();
    }

    /// Segna un volume letto o da leggere (anche sul server). Serve sapere
    /// quante pagine ha: dai progressi, o aprendolo.
    fn mark_read(&mut self, path: &Path, read: bool) {
        let pages = self
            .progress
            .get(path)
            .map(|s| s.pages)
            .filter(|&n| n > 0)
            .or_else(|| Book::open(path).ok().map(|b| b.len()));
        let Some(pages) = pages else {
            return self.notify(
                t(
                    "Questo volume non si apre: non so quante pagine abbia.",
                    "This volume doesn’t open: its page count is unknown.",
                )
                .to_owned(),
            );
        };
        self.progress.mark(path, read, pages);
        remote::sync::report_mark(path, read);
        // il volume aperto: da qui il lettore non lo riscrive, finche' non ci si muove
        if let (Some(book), Some(reader)) = (&self.book, &self.reader)
            && fumetto_core::same_path(&book.path, path)
        {
            self.marked = Some((book.path.clone(), reader.snapshot()));
        }
        self.refresh_shelf();
        self.refresh_recent();
        let note =
            if read { t("Segnato come letto", "Marked as read") } else { t("Di nuovo da leggere", "Unread again") };
        self.ui.toast(note, Instant::now());
    }

    /// Prima di spostare un volume nel cestino si chiede (una finestra alla volta).
    fn confirm_trash(&mut self, path: PathBuf) {
        if let Some(window) = &self.window
            && !self.dialog
        {
            dialog::confirm_trash(window, path, self.proxy.clone());
            self.dialog = true;
        }
    }

    fn remove_folder(&mut self, root: &Path) {
        self.settings.library.retain(|r| r != root);
        self.save_settings();
        self.rescan();
        self.ui.toast(t("Cartella tolta dalla libreria", "Folder removed from the library"), Instant::now());
        self.changed();
    }

    /// Toglie un server dalla libreria; la sua password esce anche dal portachiavi.
    fn remove_server(&mut self, url: &str) {
        for s in self.settings.servers.iter().filter(|s| s.url == url && !s.user.is_empty()) {
            fumetto_core::keychain::delete(&s.url, &s.user);
        }
        self.settings.servers.retain(|s| s.url != url);
        remote::set_servers(&self.settings.servers);
        self.save_settings();
        self.rescan();
        self.ui.toast(t("Server tolto dalla libreria", "Server removed from the library"), Instant::now());
        self.changed();
    }

    /// Applica una scelta fatta nelle impostazioni.
    fn apply_pref(&mut self, p: Pref, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let s = &mut self.settings;
        match p {
            Pref::Brightness(v) => self.change_image(|i| i[0] = v),
            Pref::Contrast(v) => self.change_image(|i| i[1] = v),
            Pref::Gamma(v) => self.change_image(|i| i[2] = v),
            Pref::ResetImage => self.change_image(|i| *i = [0; 3]),
            Pref::VolumeImage(on) => self.volume_image(on),
            Pref::LensZoom(v) => s.lens_zoom = v,
            Pref::LensSize(v) => s.lens_size = v,
            Pref::Slideshow(v) => {
                s.slideshow = v;
                let every = self.slide_every();
                self.slideshow.restart_wait(now, every);
            }
            Pref::Webtoon(on) => {
                s.webtoon = on;
                self.save_settings();
            }
            Pref::ResumeLast(on) => {
                s.resume_last = on;
                self.save_settings();
            }
            Pref::CheckUpdates(on) => {
                s.check_updates = on;
                self.save_settings();
                self.check_update();
            }
            // queste passano per le loro azioni: fanno anche il resto
            // (rifare le pagine, spostarle sotto la barra, preparare l'AI)
            Pref::Trim(on) => match &self.reader {
                Some(r) if r.trim != on => self.act(Action::ToggleTrim, event_loop),
                Some(_) => {}
                None => {
                    s.trim = on;
                    self.save_settings();
                }
            },
            Pref::Hud(on) if on != s.hud => self.act(Action::ToggleHud, event_loop),
            Pref::Hud(_) => {}
            Pref::Upscale(on) if on != s.upscale => self.toggle_upscale(),
            Pref::Upscale(_) => {}
            Pref::Bind(bind, combo) => {
                let taken = keys::assign(&mut s.keys, bind, &combo);
                self.keys_changed(bound_note(bind, &combo, taken));
            }
            Pref::Unbind(bind) => {
                keys::clear(&mut s.keys, bind);
                self.keys_changed(format!("{}: {}", bind.label(), t("nessun tasto", "no key")));
            }
            Pref::ResetKeys => {
                s.keys.clear();
                self.keys_changed(t("Tutti i tasti di serie", "All default keys").to_owned());
            }
            Pref::Theme(theme) => {
                s.theme = theme;
                ui::set_theme(theme);
                self.save_settings();
                self.settings_file.share_look(&self.settings);
            }
            Pref::UiSize(size) => {
                s.ui_size = size;
                self.save_settings();
                self.settings_file.share_look(&self.settings);
                // la barra in alto cambia altezza: le pagine vanno rimesse sotto
                self.fit_view();
                self.changed();
            }
            Pref::Ambient(on) => {
                s.ambient = on;
                self.save_settings();
            }
        }
        // le regolazioni trascinate cambiano a ogni movimento: si scrivono dopo
        self.settings_file.touch();
        self.request_redraw();
    }

    /// Cambia luminosita', contrasto e gamma: quelli del volume aperto, se
    /// ha i suoi, se no quelli di tutti.
    fn change_image(&mut self, change: impl FnOnce(&mut [i32; 3])) {
        match self.reader.as_mut().and_then(|r| r.image.as_mut()) {
            Some(image) => {
                change(image);
                self.remember();
            }
            None => {
                let s = &mut self.settings;
                let mut image = [s.brightness, s.contrast, s.gamma];
                change(&mut image);
                [s.brightness, s.contrast, s.gamma] = image;
            }
        }
    }

    /// Le regolazioni solo per il volume aperto (si parte da quelle di
    /// tutti), o di nuovo quelle di tutti.
    fn volume_image(&mut self, on: bool) {
        let s = &self.settings;
        let general = [s.brightness, s.contrast, s.gamma];
        if let Some(reader) = &mut self.reader {
            reader.image = on.then_some(general);
            self.remember();
            let note = if on {
                t("Regolazioni solo per questo volume", "Settings for this volume only")
            } else {
                t("Di nuovo le regolazioni di tutti", "Back to the general settings")
            };
            self.ui.toast(note, Instant::now());
        }
    }

    /// I tasti sono cambiati: la mappa si rifa', si salva, e una riga dice come.
    fn keys_changed(&mut self, note: String) {
        self.keymap = Keymap::new(&self.settings.keys);
        self.save_settings();
        self.ui.toast(note, Instant::now());
    }
}

/// "Ctrl+J ora fa «Avanti», non più «Indietro»"; o, se il tasto era libero,
/// "Avanti: Ctrl+J".
fn bound_note(bind: Bind, combo: &Combo, taken: Option<Bind>) -> String {
    match taken {
        Some(from) if fumetto_core::lingua::italian() => {
            format!("{} ora fa \u{ab}{}\u{bb}, non più \u{ab}{}\u{bb}", combo.shown(), bind.label(), from.label())
        }
        Some(from) => format!(
            "{} now does \u{201c}{}\u{201d}, no longer \u{201c}{}\u{201d}",
            combo.shown(),
            bind.label(),
            from.label()
        ),
        None => format!("{}: {}", bind.label(), combo.shown()),
    }
}
