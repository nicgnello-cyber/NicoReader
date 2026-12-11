//! Gli scatti di NicoHub: ogni stato, con il catalogo vero ma senza rete e
//! senza installare niente (lo stato si costruisce come lo farebbero gli
//! eventi). Il tema e' quello scelto con --tema.

use std::path::{Path, PathBuf};
use std::time::Instant;

use fumetto_render::{OFFSCREEN_FORMAT, Overlay, Pass, Renderer, wgpu};
use nico_aspetto::Aspetto;
use nico_rilasci::{Asset, PAGES, Release};
use nicohub::catalogo::{self, Catalog};
use nicohub::installa::Step;
use nicohub::installate::Installed;
use nicohub::stato::{Action, CatalogState, Hub};
use nicohub::ui::{self, View};

/// Il catalogo che si pubblica con le Release.
const CATALOG: &str = include_str!("../../../nicohub/catalogo.json");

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

    let version = env!("CARGO_PKG_VERSION");
    let catalog = Catalog::parse(CATALOG.replace("@VERSIONE@", version).as_bytes()).ok_or("catalogo.json")?;
    // la Release con un file per ogni sistema del catalogo
    let release = Release {
        version: version.into(),
        url: format!("{PAGES}tag/v{version}"),
        assets: catalog
            .apps
            .iter()
            .flat_map(|a| a.files.values())
            .map(|f| Asset { name: f.asset.clone(), url: String::new(), size: 18_437_120, sha256: [0; 32] })
            .collect(),
    };
    let look = Aspetto { theme: nico_stile::theme(), ui_size: 100 };
    // NicoHub `hub` con queste app installate e il catalogo arrivato
    let ready = |installed: Vec<Installed>, hub: &str| {
        let mut h = Hub::new(installed, look);
        h.catalog_arrived(Ok((release.clone(), catalog.clone())), catalogo::platform(), hub);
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
    let mut h = ready(Vec::new(), version);
    h.hover = Some(Action::Install(id()));
    studio.shot("hub-vuoto", &h)?;
    studio.shot("hub-cerca", &Hub::new(Vec::new(), look))?;
    let mut h = ready(Vec::new(), version);
    h.start(&id());
    h.step(&id(), Step::Download(8_312_000));
    studio.shot("hub-installa", &h)?;
    // installato: l'icona fra le tue app (il mouse sopra) e l'avviso
    let mut h = ready(vec![reader(version)], version);
    h.hover = Some(Action::Open(id()));
    h.say("NicoReader installata: è fra le tue app".into(), studio.now);
    studio.shot("hub-installata", &h)?;
    // una versione nuova di NicoReader e di NicoHub
    let mut h = ready(vec![reader("0.6.0")], "0.6.0");
    h.hover = Some(Action::Update(id()));
    studio.shot("hub-aggiorna", &h)?;
    let mut h = Hub::new(vec![reader(version)], look);
    h.catalog = CatalogState::Failed("Could not resolve host: api.github.com".into());
    studio.shot("hub-errore", &h)?;
    let mut h = ready(vec![reader(version)], version);
    h.confirm = Some(id());
    studio.shot("hub-disinstalla", &h)?;
    // l'aspetto, in fondo: il mouse sopra un tema
    let mut h = ready(vec![reader(version)], version);
    h.scroll = studio.bottom(&h);
    h.hover = Some(Action::Theme(nico_aspetto::Theme::Night));
    studio.shot("hub-aspetto", &h)?;
    let mut h = ready(vec![reader(version)], version);
    h.look.ui_size = 130;
    studio.shot("hub-130", &h)
}
