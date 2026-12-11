//! NicoHub: l'eseguibile. Apre la finestra e la lascia a finestra.rs; tutto
//! il resto sta nella libreria (lib.rs), provata senza finestra.

// su Windows niente console accanto alla finestra (in debug si', per i messaggi)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod finestra;

use winit::event_loop::EventLoop;

fn main() {
    let event_loop = match EventLoop::<finestra::Event>::with_user_event().build() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("NicoHub: {e}");
            std::process::exit(1);
        }
    };
    let mut app = finestra::HubApp::new(event_loop.create_proxy());
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("NicoHub: {e}");
        std::process::exit(1);
    }
}
