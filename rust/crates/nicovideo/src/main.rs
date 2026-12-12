//! NicoVideo: l'eseguibile. Apre la finestra e la lascia a finestra.rs; tutto
//! il resto sta nella libreria (lib.rs), provata senza finestra.
//!
//!     nicovideo [video]

// su Windows niente console accanto alla finestra (in debug si', per i messaggi)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod finestra;

use winit::event_loop::EventLoop;

fn main() {
    let first = std::env::args_os().skip(1).find(|a| !a.to_string_lossy().starts_with('-')).map(Into::into);
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(e) => {
            eprintln!("NicoVideo: {e}");
            std::process::exit(1);
        }
    };
    let mut app = finestra::VideoApp::new(first);
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("NicoVideo: {e}");
        std::process::exit(1);
    }
}
