//! La finestra di NicoVideo: winit e la scheda video. A ogni giro il video
//! (motore.rs) dice se c'e' un fotogramma nuovo e quando richiamarlo; il
//! fotogramma va sulla scheda video (schermo.rs), l'interfaccia (ui.rs) ci
//! si disegna sopra, e i clic si cercano fra i punti dell'ultimo disegno.
//!
//! I tasti, come negli altri lettori: Spazio (o K) avanti e pausa; le frecce
//! a destra e a sinistra 5 secondi (J e L dieci); su e giu' il volume; M
//! zittisce; F (o un doppio clic) lo schermo intero, Esc ne esce; Ctrl+O (Cmd
//! su macOS) apre un video. Un video si apre anche trascinandolo nella
//! finestra.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fumetto_render::{Gpu, Overlay, wgpu};
use nico_aspetto::Aspetto;
use nico_aspetto::lingua::t;
use nicovideo::motore::{OpenError, Player, Sound, Trouble};
use nicovideo::schermo::Screen;
use nicovideo::sottotitoli::{Bitmap, Content};
use nicovideo::stato::{Action, Drag, Ui, VOLUME_STEP};
use nicovideo::ui::{self, Drawn, Status, Tracks, View, fraction};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Fullscreen, Window, WindowId};

/// Quanto salta il video con le frecce, e con J e L.
const STEP: f64 = 5.0;
const BIG_STEP: f64 = 10.0;
/// Due clic entro questo tempo sono un doppio clic.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// I formati che si propongono aprendo un video.
const EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "asf", "flv", "ts", "m2ts", "mts", "mpg", "mpeg", "vob", "ogv",
    "3gp", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wav", "wma",
];

/// I file di sottotitoli: aperti mentre c'e' un video, vanno con lui.
const SUBTITLES: &[&str] = &["srt", "vtt", "ass", "ssa"];

fn is_subtitles(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| SUBTITLES.contains(&e.to_ascii_lowercase().as_str()))
}

/// La finestra e cio' che serve per disegnarci.
struct Gfx {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    overlay: Overlay,
    screen: Screen,
}

pub struct VideoApp {
    gfx: Option<Gfx>,
    ui: Ui,
    player: Option<Player>,
    /// Cosa non va: un video che non si apre, FFmpeg che manca.
    problem: Option<OpenError>,
    /// Da aprire appena c'e' la finestra (dalla riga di comando).
    first: Option<PathBuf>,
    /// Il file dell'aspetto comune alle app Nico.
    look: Option<PathBuf>,
    drawn: Option<Drawn>,
    cursor: (f32, f32),
    modifiers: ModifiersState,
    last_click: Option<Instant>,
    /// Quando richiamare il video.
    wake: Option<Instant>,
    /// I sottotitoli a immagini sulla scheda video (l'inizio delle loro
    /// battute): si ricaricano solo quando cambiano.
    images: Vec<f64>,
}

impl VideoApp {
    pub fn new(first: Option<PathBuf>) -> VideoApp {
        let look = Aspetto::path();
        let chosen = look.as_deref().and_then(Aspetto::load).unwrap_or_default();
        nico_stile::set_theme(chosen.theme);
        VideoApp {
            gfx: None,
            ui: Ui::new(chosen, Instant::now()),
            player: None,
            problem: None,
            first,
            look,
            images: Vec::new(),
            drawn: None,
            cursor: (0.0, 0.0),
            modifiers: ModifiersState::empty(),
            last_click: None,
            wake: None,
        }
    }

    /// Pixel per punto: quelli dello schermo per la grandezza scelta.
    fn scale(&self) -> f32 {
        self.gfx.as_ref().map_or(1.0, |g| g.window.scale_factor() as f32) * self.ui.look.scale()
    }

    fn request_redraw(&self) {
        if let Some(g) = &self.gfx {
            g.window.request_redraw();
        }
    }

    /// Apre `path` e parte.
    fn open(&mut self, path: &Path) {
        let now = Instant::now();
        self.player = None;
        self.ui.menu = false;
        self.images.clear();
        if let Some(g) = &mut self.gfx {
            g.screen.clear();
        }
        match Player::open(path, Sound::Device) {
            Ok(mut player) => {
                player.set_volume(self.ui.gain());
                player.play(true, now);
                self.problem = None;
                self.player = Some(player);
            }
            Err(e) => {
                eprintln!("NicoVideo: {}: {e}", path.display());
                self.problem = Some(e);
            }
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(g) = &self.gfx {
            g.window.set_title(&format!("{name} \u{2014} NicoVideo"));
        }
        self.ui.moved(now);
        self.request_redraw();
    }

    /// Sceglie un video da aprire.
    fn choose(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter(t("Video e audio", "Video and audio"), EXTENSIONS);
        if self.player.is_some() {
            dialog = dialog.add_filter(t("Sottotitoli", "Subtitles"), SUBTITLES);
        }
        if let Some(dir) = self.player.as_ref().and_then(|p| p.path.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(g) = &self.gfx {
            dialog = dialog.set_parent(&*g.window);
        }
        if let Some(path) = dialog.pick_file() {
            self.take(&path);
        }
    }

    /// Un file scelto o trascinato: un video da aprire, o i sottotitoli per
    /// quello che si sta guardando.
    fn take(&mut self, path: &Path) {
        match &mut self.player {
            Some(p) if is_subtitles(path) => {
                p.add_subtitles(path, Instant::now());
                self.request_redraw();
            }
            _ => self.open(path),
        }
    }

    fn toggle_play(&mut self) {
        let now = Instant::now();
        if let Some(p) = &mut self.player {
            let on = !p.playing();
            p.play(on, now);
        }
        self.ui.moved(now);
        self.request_redraw();
    }

    fn seek_by(&mut self, delta: f64) {
        let now = Instant::now();
        if let Some(p) = &mut self.player {
            let to = p.position(now) + delta;
            p.seek(to, now);
        }
        self.ui.moved(now);
        self.request_redraw();
    }

    /// Salta al punto della barra del tempo sotto `x`.
    fn seek_at(&mut self, x: f32) {
        let now = Instant::now();
        let (Some(bar), Some(p)) = (self.drawn.as_ref().and_then(|d| d.seek), &mut self.player) else { return };
        if let Some(total) = p.info.duration {
            p.seek(fraction(bar, x) as f64 * total, now);
        }
        self.request_redraw();
    }

    fn volume_at(&mut self, x: f32) {
        let Some(bar) = self.drawn.as_ref().and_then(|d| d.volume) else { return };
        self.ui.volume = fraction(bar, x);
        self.ui.muted = false;
        self.apply_volume();
    }

    fn change_volume(&mut self, delta: f32) {
        self.ui.change_volume(delta);
        self.ui.moved(Instant::now());
        self.apply_volume();
    }

    fn apply_volume(&mut self) {
        if let Some(p) = &self.player {
            p.set_volume(self.ui.gain());
        }
        self.request_redraw();
    }

    fn toggle_fullscreen(&mut self) {
        self.ui.fullscreen = !self.ui.fullscreen;
        if let Some(g) = &self.gfx {
            g.window.set_fullscreen(self.ui.fullscreen.then_some(Fullscreen::Borderless(None)));
        }
        self.request_redraw();
    }

    /// Fa cio' che chiede un clic.
    fn act(&mut self, action: Action) {
        match action {
            Action::Open => self.choose(),
            Action::PlayPause => self.toggle_play(),
            Action::Mute => {
                self.ui.muted = !self.ui.muted;
                self.apply_volume();
            }
            Action::Fullscreen => self.toggle_fullscreen(),
            Action::Tracks => self.ui.menu = !self.ui.menu,
            Action::Audio(i) => {
                self.ui.menu = false;
                if let Some(p) = &mut self.player {
                    p.choose_audio(i, Instant::now());
                }
            }
            Action::Subtitles(i) => {
                self.ui.menu = false;
                if let Some(p) = &mut self.player {
                    p.choose_subtitles(i, Instant::now());
                }
            }
            // si trascinano: le fa il mouse premuto
            Action::Seek | Action::Volume => {}
        }
        self.request_redraw();
    }

    fn press(&mut self) {
        let (x, y) = self.cursor;
        match self.drawn.as_ref().and_then(|d| d.hit(x, y)) {
            Some(Action::Seek) => {
                self.ui.drag = Some(Drag::Seek);
                self.seek_at(x);
            }
            Some(Action::Volume) => {
                self.ui.drag = Some(Drag::Volume);
                self.volume_at(x);
            }
            _ => {}
        }
    }

    fn release(&mut self) {
        if self.ui.drag.take().is_some() {
            self.request_redraw();
            return;
        }
        let (x, y) = self.cursor;
        let Some(drawn) = &self.drawn else { return };
        // col menu aperto, un clic fuori lo chiude e basta
        if self.ui.menu && drawn.hit(x, y).is_none() {
            if !drawn.over_menu(x, y) {
                self.ui.menu = false;
                self.request_redraw();
            }
            return;
        }
        match drawn.hit(x, y) {
            Some(action) => self.act(action),
            // sul video: un clic avanti o pausa, due lo schermo intero
            None if self.player.is_some() && !drawn.over_controls(x, y) => {
                let now = Instant::now();
                if self.last_click.is_some_and(|t| now.duration_since(t) < DOUBLE_CLICK) {
                    self.last_click = None;
                    self.toggle_fullscreen();
                } else {
                    self.last_click = Some(now);
                    self.toggle_play();
                }
            }
            None => {}
        }
    }

    fn key(&mut self, event: &KeyEvent, event_loop: &ActiveEventLoop) {
        let command = if cfg!(target_os = "macos") { self.modifiers.super_key() } else { self.modifiers.control_key() };
        match &event.logical_key {
            Key::Named(NamedKey::Space) => self.toggle_play(),
            Key::Named(NamedKey::ArrowRight) => self.seek_by(STEP),
            Key::Named(NamedKey::ArrowLeft) => self.seek_by(-STEP),
            Key::Named(NamedKey::ArrowUp) => self.change_volume(VOLUME_STEP),
            Key::Named(NamedKey::ArrowDown) => self.change_volume(-VOLUME_STEP),
            Key::Named(NamedKey::Home) => self.seek_by(-f64::MAX),
            Key::Named(NamedKey::Escape) if self.ui.menu => {
                self.ui.menu = false;
                self.request_redraw();
            }
            Key::Named(NamedKey::Escape) if self.ui.fullscreen => self.toggle_fullscreen(),
            Key::Character(c) => match c.to_lowercase().as_str() {
                "o" if command => self.choose(),
                "q" | "w" if command => event_loop.exit(),
                "k" => self.toggle_play(),
                "l" => self.seek_by(BIG_STEP),
                "j" => self.seek_by(-BIG_STEP),
                "m" => self.act(Action::Mute),
                "f" => self.toggle_fullscreen(),
                // come in VLC: V i sottotitoli, B la traccia audio, in giro
                "v" => {
                    if let Some(p) = &mut self.player {
                        p.next_subtitles(Instant::now());
                    }
                    self.request_redraw();
                }
                "b" => {
                    if let Some(p) = &mut self.player {
                        p.next_audio(Instant::now());
                    }
                    self.request_redraw();
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Cio' che sta sotto il mouse; la manina sopra cio' che si clicca.
    fn hover_at(&mut self, (x, y): (f32, f32)) {
        let hover = self.drawn.as_ref().and_then(|d| d.hit(x, y));
        if hover != self.ui.hover {
            if let Some(g) = &self.gfx {
                g.window.set_cursor(if hover.is_some() { CursorIcon::Pointer } else { CursorIcon::Default });
            }
            self.ui.hover = hover;
        }
        self.ui.mouse = Some((x, y));
    }

    /// Il tema e la grandezza, se li si e' cambiati in un'altra app.
    fn refresh_look(&mut self) {
        if let Some(chosen) = self.look.as_deref().and_then(Aspetto::load)
            && chosen != self.ui.look
        {
            self.ui.look = chosen;
            nico_stile::set_theme(chosen.theme);
            self.request_redraw();
        }
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let scale = self.scale();
        let tick = self.player.as_mut().map(|p| p.tick(now)).unwrap_or_default();
        let Some(g) = &mut self.gfx else { return };
        if tick.changed
            && let Some(pic) = self.player.as_ref().and_then(Player::picture)
        {
            g.screen.upload(&g.gpu.device, &g.gpu.queue, pic);
        }
        self.wake = tick.wake;
        let size = (g.config.width, g.config.height);
        let view = View { size: (size.0 as f32, size.1 as f32), scale };
        let title = self.player.as_ref().map(|p| {
            p.info
                .title
                .clone()
                .unwrap_or_else(|| p.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
        });
        // le tracce, e i sottotitoli di adesso: il testo all'interfaccia, le
        // immagini alla scheda video (solo quando cambiano)
        let (audio, audio_on) = self.player.as_ref().map(Player::audio_tracks).unwrap_or_default();
        let (subtitles, subtitles_on) = self.player.as_ref().map(Player::subtitle_tracks).unwrap_or_default();
        let cues = self.player.as_ref().map(|p| p.cues(now)).unwrap_or_default();
        let lines: Vec<&str> = cues
            .iter()
            .filter_map(|c| match &c.content {
                Content::Text(t) => Some(t.as_str()),
                Content::Bitmaps(_) => None,
            })
            .collect();
        let text = (!lines.is_empty()).then(|| lines.join("\n"));
        let images: Vec<f64> =
            cues.iter().filter(|c| matches!(c.content, Content::Bitmaps(_))).map(|c| c.start).collect();
        if images != self.images {
            let bitmaps: Vec<&Bitmap> = cues
                .iter()
                .flat_map(|c| match &c.content {
                    Content::Bitmaps(b) => b.iter().collect(),
                    Content::Text(_) => Vec::new(),
                })
                .collect();
            g.screen.set_images(&g.gpu.device, &g.gpu.queue, &bitmaps);
            self.images = images;
        }
        let status = Status {
            title: title.as_deref(),
            position: self.player.as_ref().map_or(0.0, |p| p.position(now)),
            duration: self.player.as_ref().and_then(|p| p.info.duration),
            playing: self.player.as_ref().is_some_and(Player::playing),
            audio_only: self.player.as_ref().is_some_and(|p| p.info.video.is_none()),
            problem: self.problem.as_ref(),
            subtitles: text.as_deref(),
            tracks: self.player.is_some().then_some(Tracks {
                audio: &audio,
                audio_on,
                subtitles: &subtitles,
                subtitles_on,
            }),
        };
        let over = self.drawn.as_ref().is_some_and(|d| d.over_controls(self.cursor.0, self.cursor.1));
        let controls = self.ui.controls(status.playing, over, now);
        // guardando senza controlli, niente puntatore sopra il video
        g.window.set_cursor_visible(controls || self.player.is_none());
        let drawn = ui::draw(&self.ui, status, view, controls, &mut g.overlay);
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
        g.screen.draw(&g.gpu.queue, &mut encoder, &target, size, [0.0, 0.0, view.size.0, view.size.1]);
        if let Err(e) = g.overlay.draw(&mut encoder, &target, size, &drawn.scene) {
            eprintln!("interfaccia: {e}");
        }
        g.gpu.queue.submit([encoder.finish()]);
        g.window.pre_present_notify();
        g.gpu.queue.present(frame);
        self.drawn = Some(drawn);
        // i controlli spariscono da soli: ci si risveglia quando succede
        if status.playing && controls && !over && self.ui.drag.is_none() {
            let hide = self.ui.hide_at();
            self.wake = Some(self.wake.map_or(hide, |w| w.min(hide)));
        }
        if tick.ended {
            self.ui.moved(now);
        }
    }
}

/// La finestra e la scheda video (l'integrata basta: decodifica il
/// processore, la scheda video converte e ridimensiona).
fn gfx(window: Arc<Window>) -> Result<Gfx, String> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        desc.backends = wgpu::Backends::DX12;
    }
    let instance = wgpu::Instance::new(desc.with_env());
    let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
    let wanted = wgpu::Features::TEXTURE_FORMAT_16BIT_NORM;
    let gpu =
        pollster::block_on(Gpu::with_features(&instance, Some(&surface), wgpu::PowerPreference::LowPower, wanted))?;
    let caps = surface.get_capabilities(&gpu.adapter);
    // un formato non sRGB: i colori del video e dello stile sono gia' codificati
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
    let screen = Screen::new(&gpu.device, format);
    Ok(Gfx { window, surface, config, gpu, overlay, screen })
}

impl ApplicationHandler for VideoApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("NicoVideo")
            .with_inner_size(LogicalSize::new(1120.0, 680.0))
            .with_min_inner_size(LogicalSize::new(420.0, 300.0));
        // su Linux il nome con cui il desktop trova nicovideo.desktop (icona e nome)
        #[cfg(all(unix, not(target_os = "macos")))]
        let attrs = winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, "nicovideo", "nicovideo");
        let started = event_loop.create_window(attrs).map_err(|e| e.to_string()).and_then(|w| gfx(Arc::new(w)));
        match started {
            Ok(g) => self.gfx = Some(g),
            Err(e) => {
                eprintln!("NicoVideo: {e}");
                event_loop.exit();
                return;
            }
        }
        if let Err(e) = nicovideo::ffmpeg::get() {
            eprintln!("NicoVideo: {e}");
            self.problem = Some(OpenError::new(Trouble::NoFfmpeg, e));
        } else if let Some(path) = self.first.take() {
            self.open(&path);
        }
        self.request_redraw();
    }

    fn new_events(&mut self, _: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            self.request_redraw();
        }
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
            WindowEvent::Focused(true) => self.refresh_look(),
            WindowEvent::DroppedFile(path) => self.take(&path),
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.ui.moved(Instant::now());
                match self.ui.drag {
                    Some(Drag::Seek) => self.seek_at(self.cursor.0),
                    Some(Drag::Volume) => self.volume_at(self.cursor.0),
                    None => {}
                }
                self.hover_at(self.cursor);
                self.request_redraw();
            }
            WindowEvent::CursorLeft { .. } => {
                self.hover_at((-1.0, -1.0));
                self.ui.mouse = None;
                self.request_redraw();
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => self.press(),
                ElementState::Released => self.release(),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.change_volume(lines.signum() * VOLUME_STEP);
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(&event, event_loop)
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        match self.wake {
            Some(at) => event_loop.set_control_flow(ControlFlow::WaitUntil(at)),
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }
}
