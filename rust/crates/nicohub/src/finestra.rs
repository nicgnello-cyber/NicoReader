//! La finestra di NicoHub: winit e la scheda video. Gli eventi diventano
//! azioni sullo stato (stato.rs), lo stato si disegna (ui.rs) e i clic si
//! cercano fra i punti dell'ultimo disegno. Il catalogo, l'ultima versione
//! di NicoHub, le installazioni e l'aggiornamento di NicoHub lavorano in
//! thread a parte e tornano qui come eventi.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use fumetto_render::{Gpu, Overlay, wgpu};
use nico_aspetto::Aspetto;
use nico_aspetto::lingua::t;
use nico_rilasci::Release;
use nico_rilasci::aggiorna::{self, Done, Plan};
use nicohub::catalogo::{self, Catalog};
use nicohub::installa::{self, Failure, Step};
use nicohub::installate::{self, Installed};
use nicohub::stato::{Action, CatalogState, Hub, HubWay};
use nicohub::ui::{self, Drawn, View};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

/// Chi chiede, per GitHub.
const AGENT: &str = concat!("NicoHub/", env!("CARGO_PKG_VERSION"));

/// NicoHub si aggiorna da se': i nomi dei suoi file.
const SELF: aggiorna::App = aggiorna::App { name: "NicoHub", exe: "nicohub" };

/// Quanto scorre la pagina per una tacca della rotella o una freccia, in punti.
const STEP: f32 = 60.0;

/// Cio' che arriva dai thread di lavoro.
pub enum Event {
    Catalog(Result<Catalog, String>),
    Step(String, Step),
    Done(String, Result<Installed, Failure>),
    /// L'ultima Release di NicoHub.
    HubRelease(Release),
    HubStep(Step),
    /// NicoHub aggiornato (si chiude: lo riapre l'installer o chi aspetta),
    /// o il suo pacchetto scaricato e aperto; o perche' no.
    HubDone(Result<Done, String>),
}

/// La finestra e cio' che serve per disegnarci.
struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    overlay: Overlay,
}

pub struct HubApp {
    proxy: EventLoopProxy<Event>,
    gfx: Option<Gfx>,
    hub: Hub,
    /// La cartella delle app.
    root: PathBuf,
    /// Il file dell'aspetto comune alle app Nico.
    look: Option<PathBuf>,
    /// L'ultimo disegno: dove si clicca, quanto e' alta la pagina.
    drawn: Option<Drawn>,
    cursor: (f32, f32),
    /// La versione nuova di NicoHub, e come si installa qui (se si puo').
    hub_release: Option<(Release, Option<Plan>)>,
    /// Il suo pacchetto, gia' nella cartella Download.
    hub_saved: Option<PathBuf>,
}

impl HubApp {
    pub fn new(proxy: EventLoopProxy<Event>) -> HubApp {
        // per le prove, tutto in una cartella sola
        let look = match std::env::var_os("NICOHUB_DATI") {
            Some(dir) => Some(PathBuf::from(dir).join("aspetto.json")),
            None => Aspetto::path(),
        };
        let chosen = look.as_deref().and_then(Aspetto::load).unwrap_or_default();
        nico_stile::set_theme(chosen.theme);
        let root = installate::root();
        let hub = Hub::new(installate::scan(&root), chosen);
        HubApp {
            proxy,
            gfx: None,
            hub,
            root,
            look,
            drawn: None,
            cursor: (0.0, 0.0),
            hub_release: None,
            hub_saved: None,
        }
    }

    /// Pixel per punto: quelli dello schermo per la grandezza scelta.
    fn scale(&self) -> f32 {
        self.gfx.as_ref().map_or(1.0, |g| g.window.scale_factor() as f32) * self.hub.look.scale()
    }

    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    /// Chiede il catalogo, in un thread a parte.
    fn fetch_catalog(&mut self) {
        self.hub.catalog = CatalogState::Searching;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("catalogo".into()).spawn(move || {
            let _ = proxy.send_event(Event::Catalog(catalogo::fetch(AGENT)));
        });
    }

    /// Chiede l'ultima versione di NicoHub, in un thread a parte (prima toglie
    /// cio' che era rimasto dagli aggiornamenti di prima). Senza rete non
    /// dice niente: lo dice gia' il catalogo.
    fn check_hub(&self) {
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("nicohub".into()).spawn(move || {
            SELF.cleanup();
            if let Ok(release) = nico_rilasci::latest(AGENT) {
                let _ = proxy.send_event(Event::HubRelease(release));
            }
        });
    }

    /// E' arrivata l'ultima Release: se e' di NicoHub (il tag "v0.7.2"; non
    /// quella di un'app, pubblicata per sbaglio come ultima) ed e' piu' nuova,
    /// come si installa qui.
    fn hub_arrived(&mut self, release: Release) {
        let current = env!("CARGO_PKG_VERSION");
        if release.tag != format!("v{}", release.version) || !nico_rilasci::newer(&release.version, current) {
            return;
        }
        let plan = SELF.plan(&release, dirs::download_dir().as_deref());
        let way = match &plan {
            Some(p) if p.replaces() => HubWay::Replace { size: p.asset().size },
            Some(p) => HubWay::Save { size: p.asset().size },
            None => HubWay::Page,
        };
        self.hub.hub_release(&release.version, current, way);
        self.hub_release = Some((release, plan));
    }

    /// Aggiorna NicoHub, in un thread a parte: scarica, controlla, installa
    /// al posto di questa versione, o mette il pacchetto nella cartella
    /// Download e lo apre (gia' scaricato, lo riapre). Senza il file per
    /// questo sistema apre la pagina della versione nuova.
    fn update_hub(&mut self) {
        let now = Instant::now();
        if let Some(file) = &self.hub_saved {
            if let Err(e) = aggiorna::open(file) {
                let text = format!("{} {}: {}", t("Non riesco ad aprire", "Can’t open"), file.display(), failure(e));
                self.hub.say(text, now);
            }
            return;
        }
        let Some((release, plan)) = &self.hub_release else { return };
        let Some(plan) = plan.clone() else {
            if let Err(e) = open_url(&release.url) {
                self.hub.say(e, now);
            }
            return;
        };
        if !self.hub.start_hub_update(now) {
            return;
        }
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("aggiorna".into()).spawn(move || {
            let step = |step| {
                let _ = proxy.send_event(Event::HubStep(step));
            };
            let result = SELF
                .download(plan.asset(), AGENT, &mut |n| step(Step::Download(n)))
                .map_err(|e| installa::explain(&e))
                .and_then(|file| {
                    step(Step::Unpack);
                    SELF.install(&plan, &file).map_err(failure)
                });
            let _ = proxy.send_event(Event::HubDone(result));
        });
    }

    /// Installa (o aggiorna) un'app, in un thread a parte.
    fn install(&mut self, id: &str) {
        let Some(offer) = self.hub.start(id) else { return };
        let (proxy, root, id) = (self.proxy.clone(), self.root.clone(), id.to_owned());
        let _ = std::thread::Builder::new().name("installa".into()).spawn(move || {
            let result = installa::install(&offer, &root, AGENT, &mut |step| {
                let _ = proxy.send_event(Event::Step(id.clone(), step));
            });
            let _ = proxy.send_event(Event::Done(id, result));
        });
    }

    /// Fa cio' che chiede un clic.
    fn act(&mut self, action: Action) {
        let now = Instant::now();
        match action {
            Action::Open(id) => {
                if let Some(app) = self.hub.installed(&id)
                    && let Err(e) = app.launch()
                {
                    let text = format!("{} {}: {e}", t("Non riesco ad aprire", "Can’t open"), app.name);
                    self.hub.say(text, now);
                }
            }
            Action::Install(id) | Action::Update(id) => self.install(&id),
            Action::AskUninstall(id) => self.hub.confirm = Some(id),
            Action::Uninstall(id) => {
                if let Some(app) = self.hub.installed(&id).cloned() {
                    let result = app.uninstall();
                    self.hub.uninstalled(&id, result, now);
                }
            }
            Action::Cancel => self.hub.confirm = None,
            Action::RetryCatalog => self.fetch_catalog(),
            Action::UpdateHub => self.update_hub(),
            Action::Theme(theme) => {
                self.hub.look.theme = theme;
                nico_stile::set_theme(theme);
                self.save_look();
            }
            Action::Size(size) => {
                self.hub.look.ui_size = size;
                self.save_look();
            }
        }
        self.request_redraw();
    }

    /// Il tema e la grandezza scelti valgono per tutte le app.
    fn save_look(&self) {
        if let Some(path) = &self.look
            && let Err(e) = self.hub.look.save(path)
        {
            eprintln!("aspetto non salvato: {e}");
        }
    }

    /// Tornata in primo piano: le app (installate o tolte a mano) e l'aspetto
    /// (cambiato in un'altra app) come sono adesso.
    fn refresh(&mut self) {
        if let Some(chosen) = self.look.as_deref().and_then(Aspetto::load)
            && chosen != self.hub.look
        {
            self.hub.look = chosen;
            nico_stile::set_theme(chosen.theme);
        }
        if self.hub.jobs.values().all(|j| !j.running()) {
            self.hub.installed = installate::scan(&self.root);
        }
        self.request_redraw();
    }

    /// Scorre la pagina di `pixels` (in giu' se positivi), non oltre i bordi.
    fn scroll_by(&mut self, pixels: f32) {
        let (Some(drawn), Some(g)) = (&self.drawn, &self.gfx) else { return };
        let max = drawn.max_scroll(g.config.height as f32);
        let scroll = (self.hub.scroll + pixels).clamp(0.0, max);
        if scroll != self.hub.scroll {
            self.hub.scroll = scroll;
            self.hover_at(self.cursor);
            self.request_redraw();
        }
    }

    /// Cio' che sta sotto il mouse; la manina sopra cio' che si clicca.
    fn hover_at(&mut self, (x, y): (f32, f32)) {
        let hover = self.drawn.as_ref().and_then(|d| d.hit(x, y));
        if hover != self.hub.hover {
            if let Some(g) = &self.gfx {
                g.window.set_cursor(if hover.is_some() { CursorIcon::Pointer } else { CursorIcon::Default });
            }
            self.hub.hover = hover;
            self.request_redraw();
        }
    }

    fn key(&mut self, event: &KeyEvent) {
        let page = self.gfx.as_ref().map_or(600.0, |g| g.config.height as f32 * 0.85);
        let step = STEP * self.scale();
        match &event.logical_key {
            Key::Named(NamedKey::Escape) if self.hub.confirm.is_some() => self.act(Action::Cancel),
            Key::Named(NamedKey::ArrowDown) => self.scroll_by(step),
            Key::Named(NamedKey::ArrowUp) => self.scroll_by(-step),
            Key::Named(NamedKey::PageDown | NamedKey::Space) => self.scroll_by(page),
            Key::Named(NamedKey::PageUp) => self.scroll_by(-page),
            Key::Named(NamedKey::Home) => self.scroll_by(-f32::INFINITY),
            Key::Named(NamedKey::End) => self.scroll_by(f32::INFINITY),
            _ => {}
        }
    }

    fn redraw(&mut self) {
        let scale = self.scale();
        let Some(g) = &mut self.gfx else { return };
        let size = (g.config.width, g.config.height);
        let view = View { size: (size.0 as f32, size.1 as f32), scale };
        let mut drawn = ui::draw(&self.hub, view, &mut g.overlay, Instant::now());
        // la pagina si e' accorciata (finestra piu' alta, interfaccia piu'
        // piccola): non si resta scorsi oltre il fondo
        let max = drawn.max_scroll(view.size.1);
        if self.hub.scroll > max {
            self.hub.scroll = max;
            drawn = ui::draw(&self.hub, view, &mut g.overlay, Instant::now());
        }
        let frame = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                g.surface.configure(&g.gpu.device, &g.config);
                g.window.request_redraw();
                return;
            }
            // coperta o ridotta a icona: si ridisegna quando torna
            _ => return,
        };
        let target = frame.texture.create_view(&Default::default());
        let mut encoder = g.gpu.device.create_command_encoder(&Default::default());
        let [r, gr, b] = nico_stile::ground().map(f64::from);
        // il fondo del tema (lo schermo non e' sRGB: il colore e' gia' codificato)
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("fondo"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g: gr, b, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if let Err(e) = g.overlay.draw(&mut encoder, &target, size, &drawn.scene) {
            eprintln!("interfaccia: {e}");
        }
        g.gpu.queue.submit([encoder.finish()]);
        g.window.pre_present_notify();
        g.gpu.queue.present(frame);
        self.drawn = Some(drawn);
    }
}

/// La finestra e la scheda video: la scheda integrata basta e consuma meno.
fn gfx(window: Arc<Window>) -> Result<Gfx, String> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    // su Windows solo DX12, come NicoReader: si apre prima
    if cfg!(windows) {
        desc.backends = wgpu::Backends::DX12;
    }
    let instance = wgpu::Instance::new(desc.with_env());
    let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
    let gpu = pollster::block_on(Gpu::new(&instance, Some(&surface), wgpu::PowerPreference::LowPower))?;
    let caps = surface.get_capabilities(&gpu.adapter);
    // un formato non sRGB: i colori dello stile sono gia' codificati
    let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).ok_or("nessun formato di schermo adatto")?;
    let size = window.inner_size();
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: Default::default(),
        width: size.width.max(1),
        height: size.height.max(1),
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: caps.alpha_modes[0],
        view_formats: vec![],
    };
    surface.configure(&gpu.device, &config);
    let overlay = Overlay::new(&gpu, format);
    Ok(Gfx { window, surface, config, gpu, overlay })
}

/// Perche' NicoHub non si e' installato, da dire.
fn failure(e: aggiorna::Failure) -> String {
    match e {
        aggiorna::Failure::Missing => {
            t("nel file scaricato manca NicoHub", "NicoHub is missing from the download").to_owned()
        }
        aggiorna::Failure::System(e) => e,
    }
}

/// Apre un indirizzo nel browser di sistema.
fn open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    let spawned = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(url).spawn();
    spawned.map(|_| ()).map_err(|e| e.to_string())
}

impl ApplicationHandler<Event> for HubApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("NicoHub")
            .with_inner_size(LogicalSize::new(1040.0, 760.0))
            .with_min_inner_size(LogicalSize::new(520.0, 420.0));
        // su Linux il nome con cui il desktop trova nicohub.desktop (icona e nome)
        #[cfg(all(unix, not(target_os = "macos")))]
        let attrs = winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, "nicohub", "nicohub");
        let started = event_loop.create_window(attrs).map_err(|e| e.to_string()).and_then(|w| gfx(Arc::new(w)));
        match started {
            Ok(g) => self.gfx = Some(g),
            Err(e) => {
                eprintln!("NicoHub: {e}");
                event_loop.exit();
                return;
            }
        }
        self.fetch_catalog();
        self.check_hub();
        self.request_redraw();
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) && self.hub.expire(Instant::now()) {
            self.request_redraw();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        match event {
            Event::Catalog(result) => self.hub.catalog_arrived(result, catalogo::platform()),
            Event::Step(id, step) => self.hub.step(&id, step),
            Event::Done(id, result) => self.hub.finished(&id, result, Instant::now()),
            Event::HubRelease(release) => self.hub_arrived(release),
            Event::HubStep(step) => self.hub.hub_step(step),
            Event::HubDone(Ok(Done::Replaced)) => event_loop.exit(),
            Event::HubDone(Ok(Done::Saved(file))) => {
                self.hub_saved = Some(file);
                self.hub.hub_saved(Instant::now());
            }
            Event::HubDone(Err(why)) => self.hub.hub_failed(why),
        }
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(g) = &mut self.gfx {
                    g.config.width = size.width.max(1);
                    g.config.height = size.height.max(1);
                    g.surface.configure(&g.gpu.device, &g.config);
                }
                self.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => self.request_redraw(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Focused(true) => self.refresh(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.hover_at(self.cursor);
            }
            WindowEvent::CursorLeft { .. } => self.hover_at((-1.0, -1.0)),
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                if let Some(action) = self.drawn.as_ref().and_then(|d| d.hit(self.cursor.0, self.cursor.1)) {
                    self.act(action);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let pixels = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => -lines * STEP * self.scale(),
                    MouseScrollDelta::PixelDelta(p) => -p.y as f32,
                };
                self.scroll_by(pixels);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.key(&event),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // l'avviso sparisce da solo: ci si risveglia quando scade
        match &self.hub.notice {
            Some(n) => event_loop.set_control_flow(ControlFlow::WaitUntil(n.until)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}
