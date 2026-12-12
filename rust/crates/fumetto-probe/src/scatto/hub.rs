//! Gli scatti di NicoHub: ogni stato, con il catalogo come lo pubblica la CI
//! ma senza rete e senza installare niente (lo stato si costruisce come lo
//! farebbero gli eventi). Il tema e' quello scelto con --tema.

use std::path::{Path, PathBuf};
use std::time::Instant;

use fumetto_render::{OFFSCREEN_FORMAT, Overlay, Pass, Renderer, wgpu};
use nico_aspetto::Aspetto;
use nico_rilasci::catalogo::{Packed, publish};
use nicohub::catalogo::{self, Catalog};
use nicohub::installa::Step;
use nicohub::installate::Installed;
use nicohub::stato::{Action, CatalogState, Hub, HubWay};
use nicohub::ui::{self, View};

/// Il modello di NicoReader per il catalogo.
const MODEL: &[u8] = include_bytes!("../../../fumetto/catalogo.json");

/// Cio' che serve a ogni scatto: la scheda video, la finestra (finta), dove
/// salvare.
struct Studio<'a> {
    renderer: &'a Renderer,
    overlay: Overlay,
    out: &'a Path,
    size: (u32, u32),
    scale: f32,
    now: Instant,
}

impl Studio<'_> {
    fn view(&self, hub: &Hub) -> View {
        View { size: (self.size.0 as f32, self.size.1 as f32), scale: self.scale * hub.look.scale() }
    }

    fn shot(&mut self, name: &str, hub: &Hub) -> Result<(), String> {
        let drawn = ui::draw(hub, self.view(hub), &mut self.overlay, self.now);
        let (size, overlay) = (self.size, &mut self.overlay);
        let pass = Pass { ground: nico_stile::ground(), ..Pass::PLAIN };
        let rgba = self.renderer.render_to_rgba_with(size, &[], pass, |encoder, target| {
            if let Err(e) = overlay.draw(encoder, target, size, &drawn.scene) {
                eprintln!("{name}: {e}");
            }
        });
        crate::save(&self.out.join(format!("{name}.png")), &rgba, size.0, size.1)?;
        println!("{name}.png");
        Ok(())
    }

    /// Fin dove si scorre la pagina di `hub`.
    fn bottom(&mut self, hub: &Hub) -> f32 {
        let view = self.view(hub);
        ui::draw(hub, view, &mut self.overlay, self.now).max_scroll(view.size.1)
    }
}

pub fn hub(out: &Path, size: (u32, u32), scale: f32, power: wgpu::PowerPreference) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (gpu, renderer) = crate::gpu(power)?;
    let overlay = Overlay::new(&gpu, OFFSCREEN_FORMAT);
    let mut studio = Studio { renderer: &renderer, overlay, out, size, scale, now: Instant::now() };

    // NicoReader pubblicato alla sua versione (quella del workspace), con un
    // file per ogni sistema del suo modello
    let version = env!("CARGO_PKG_VERSION");
    let packed = &mut |_: &str| Ok(Packed { size: 18_437_120, sha256: [0; 32] });
    let json = publish(None, MODEL, version, &format!("nicoreader-v{version}"), packed)?;
    let catalog = Catalog::parse(&json).ok_or("il catalogo non si legge")?;
    let look = Aspetto { theme: nico_stile::theme(), ui_size: 100 };
    // NicoHub con queste app installate e il catalogo arrivato
    let ready = |installed: Vec<Installed>| {
        let mut h = Hub::new(installed, look);
        h.catalog_arrived(Ok(catalog.clone()), catalogo::platform());
        h
    };
    let reader = |version: &str| Installed {
        id: "nicoreader".into(),
        name: "NicoReader".into(),
        version: version.into(),
        icon: "libreria".into(),
        run: "NicoReader/nicoreader".into(),
        dir: PathBuf::new(),
    };
    let id = || "nicoreader".to_owned();

    // appena installato: nessuna app, NicoReader da installare (il mouse sopra)
    let mut h = ready(Vec::new());
    h.hover = Some(Action::Install(id()));
    studio.shot("hub-vuoto", &h)?;
    studio.shot("hub-cerca", &Hub::new(Vec::new(), look))?;
    let mut h = ready(Vec::new());
    h.start(&id());
    h.step(&id(), Step::Download(8_312_000));
    studio.shot("hub-installa", &h)?;
    // appena installato: l'icona fra le tue app (il mouse sopra) e l'avviso
    let mut h = ready(Vec::new());
    h.start(&id());
    h.finished(&id(), Ok(reader(version)), studio.now);
    h.hover = Some(Action::Open(id()));
    studio.shot("hub-installata", &h)?;
    // una versione nuova di NicoReader e di NicoHub
    let mut h = ready(vec![reader("0.6.0")]);
    h.hub_release("0.8.0", "0.7.1", HubWay::Replace { size: 4_412_000 });
    h.hover = Some(Action::Update(id()));
    studio.shot("hub-aggiorna", &h)?;
    // NicoHub che si aggiorna da se'
    let mut h = ready(vec![reader(version)]);
    h.hub_release("0.8.0", "0.7.1", HubWay::Replace { size: 4_412_000 });
    h.start_hub_update(studio.now);
    h.hub_step(Step::Download(1_765_000));
    studio.shot("hub-si-aggiorna", &h)?;
    // dove non si sostituisce da se' (lo zip di Windows): il pacchetto
    // scaricato nella cartella Download, da riaprire
    let mut h = ready(vec![reader(version)]);
    h.hub_release("0.8.0", "0.7.1", HubWay::Save { size: 4_768_290 });
    h.start_hub_update(studio.now);
    h.hub_saved(studio.now);
    h.hover = Some(Action::UpdateHub);
    studio.shot("hub-scaricato", &h)?;
    let mut h = Hub::new(vec![reader(version)], look);
    h.catalog = CatalogState::Failed("Could not resolve host: api.github.com".into());
    studio.shot("hub-errore", &h)?;
    let mut h = ready(vec![reader(version)]);
    h.confirm = Some(id());
    studio.shot("hub-disinstalla", &h)?;
    // l'aspetto, in fondo: il mouse sopra un tema
    let mut h = ready(vec![reader(version)]);
    h.scroll = studio.bottom(&h);
    h.hover = Some(Action::Theme(nico_aspetto::Theme::Night));
    studio.shot("hub-aspetto", &h)?;
    let mut h = ready(vec![reader(version)]);
    h.look.ui_size = 130;
    studio.shot("hub-130", &h)
}
