//! Gli scatti di NicoVideo: i fotogrammi veri dei video di prova
//! (crates/nicovideo/prove), decodificati da FFmpeg e convertiti dalla
//! scheda video come nell'app, con l'interfaccia sopra in ogni stato. Senza
//! FFmpeg (rust/ffmpeg.sh) solo gli scatti senza video. Il tema e' quello
//! scelto con --tema.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fumetto_render::{OFFSCREEN_FORMAT, Overlay, Pass, Renderer, wgpu};
use nico_aspetto::Aspetto;
use nicovideo::motore::{OpenError, Player, Sound, Trouble};
use nicovideo::schermo::Screen;
use nicovideo::stato::{Action, Ui};
use nicovideo::ui::{self, Status, View};

/// Un video di prova.
fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../nicovideo/prove").join(name)
}

struct Studio<'a> {
    renderer: &'a Renderer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    overlay: Overlay,
    screen: Screen,
    out: &'a Path,
    size: (u32, u32),
    scale: f32,
}

impl Studio<'_> {
    fn view(&self, ui: &Ui) -> View {
        View { size: (self.size.0 as f32, self.size.1 as f32), scale: self.scale * ui.look.scale() }
    }

    /// Il fotogramma di `name` al secondo `at`, sulla scheda video; torna la
    /// durata del video.
    fn frame(&mut self, name: &str, at: f64) -> Result<Option<f64>, String> {
        let now = Instant::now();
        let mut player = Player::open(&sample(name), Sound::Off).map_err(|e| format!("{name}: {e}"))?;
        player.seek(at, now);
        let start = Instant::now();
        loop {
            let tick = player.tick(now);
            if tick.changed && player.picture().is_some_and(|p| p.time >= at - 0.001) {
                break;
            }
            if start.elapsed() > Duration::from_secs(10) {
                return Err(format!("{name}: nessun fotogramma a {at} s"));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.screen.upload(&self.device, &self.queue, player.picture().expect("appena arrivato"));
        Ok(player.info.duration)
    }

    fn shot(&mut self, name: &str, ui: &Ui, status: Status, controls: bool) -> Result<(), String> {
        let view = self.view(ui);
        let drawn = ui::draw(ui, status, view, controls, &mut self.overlay);
        let (size, overlay, screen, queue) = (self.size, &mut self.overlay, &self.screen, &self.queue);
        let area = [0.0, 0.0, size.0 as f32, size.1 as f32];
        let rgba = self.renderer.render_to_rgba_with(size, &[], Pass::PLAIN, |encoder, target| {
            screen.draw(queue, encoder, target, size, area);
            if let Err(e) = overlay.draw(encoder, target, size, &drawn.scene) {
                eprintln!("{name}: {e}");
            }
        });
        crate::save(&self.out.join(format!("{name}.png")), &rgba, size.0, size.1)?;
        println!("{name}.png");
        Ok(())
    }
}

pub fn video(out: &Path, size: (u32, u32), scale: f32, power: wgpu::PowerPreference) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (gpu, renderer) = crate::gpu(power)?;
    let overlay = Overlay::new(&gpu, OFFSCREEN_FORMAT);
    let screen = Screen::new(&gpu.device, OFFSCREEN_FORMAT);
    let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
    let mut studio = Studio { renderer: &renderer, device, queue, overlay, screen, out, size, scale };
    let look = Aspetto { theme: nico_stile::theme(), ui_size: 100 };
    let ui = |now| Ui::new(look, now);
    let now = Instant::now();

    // senza video: l'invito ad aprirne uno (il mouse sopra il tasto)
    let mut u = ui(now);
    u.hover = Some(Action::Open);
    studio.shot("video-vuoto", &u, Status::default(), true)?;
    let missing = OpenError::new(Trouble::NoFfmpeg, "libavutil.so.61 non c'e'");
    studio.shot("video-senza-ffmpeg", &ui(now), Status { problem: Some(&missing), ..Status::default() }, true)?;
    if let Err(e) = nicovideo::ffmpeg::get() {
        println!("FFmpeg non c'e' ({e}): niente scatti con il video (rust/ffmpeg.sh)");
        return Ok(());
    }

    // in pausa a un secondo, con i controlli
    let duration = studio.frame("prova.mp4", 1.0)?;
    let paused = Status { title: Some("Il porto di notte.mp4"), position: 1.0, duration, ..Status::default() };
    let mut u = ui(now);
    u.hover = Some(Action::PlayPause);
    studio.shot("video-pausa", &u, paused, true)?;
    // guardando: il mouse sulla barra del tempo dice dove si salterebbe
    let playing = Status { playing: true, ..paused };
    let mut u = ui(now);
    u.volume = 0.6;
    let view = studio.view(&u);
    let bar = ui::draw(&u, playing, view, true, &mut studio.overlay).seek.ok_or("la barra del tempo")?;
    u.hover = Some(Action::Seek);
    u.mouse = Some((bar[0] + bar[2] * 0.7, bar[1] + bar[3] / 2.0));
    studio.shot("video-barra", &u, playing, true)?;
    // guardando, col mouse fermo: solo il video
    studio.shot("video-guardando", &ui(now), playing, false)?;
    // zittito, con l'interfaccia piu' grande
    let mut u = ui(now);
    u.muted = true;
    u.look.ui_size = 130;
    studio.shot("video-130", &u, paused, true)?;
    // HEVC a 10 bit (le texture a 16 bit)
    let duration = studio.frame("prova-10bit.mkv", 0.5)?;
    let ten = Status { title: Some("prova-10bit.mkv"), position: 0.5, duration, ..Status::default() };
    studio.shot("video-10bit", &ui(now), ten, true)?;
    // un video che non si apre
    studio.screen.clear();
    let broken = OpenError::new(Trouble::Unreadable, "Invalid data found when processing input");
    let broken = Status { problem: Some(&broken), ..paused };
    let mut u = ui(now);
    u.hover = Some(Action::Open);
    studio.shot("video-errore", &u, broken, true)?;
    // solo audio
    let audio = Status { title: Some("Concerto.flac"), position: 83.0, duration: Some(312.0), ..playing };
    studio.shot("video-audio", &ui(now), Status { audio_only: true, ..audio }, true)
}
