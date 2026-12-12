//! Gli attrezzi degli script dei pacchetti (pacchetto.sh, pacchetto-mac.sh,
//! pacchetto.ps1, prova-finder.sh), uguali su tutti i sistemi:
//!
//!     cargo run -q -p fumetto-strumenti -- licenze <versione> <file> <triple>...
//!     cargo run -q -p fumetto-strumenti -- licenze-hub <versione> <file> <triple>...
//!     cargo run -q -p fumetto-strumenti -- licenze-video <versione> <file> <triple>...
//!     cargo run -q -p fumetto-strumenti -- icona
//!     cargo run -q -p fumetto-strumenti -- icona-hub
//!     cargo run -q -p fumetto-strumenti -- icona-video
//!     cargo run -q -p fumetto-strumenti -- catalogo <modello> <versione> <tag> <cartella> <catalogo>
//!     cargo run -q -p fumetto-strumenti -- volumi-di-prova <cartella> <nome>...
//!     cargo run -q -p fumetto-strumenti -- libreria-di-prova <cartella>
//!
//! `licenze` scrive i testi di licenza delle librerie che finiscono
//! nell'eseguibile di NicoReader e stampa quante sono (`licenze-hub` di
//! NicoHub, `licenze-video` di NicoVideo); `icona` ridisegna le icone da
//! crates/fumetto/risorse/icona.svg (`icona-hub` e `icona-video`, da
//! crates/nicohub/risorse e crates/nicovideo/risorse); `catalogo` scrive nel catalogo
//! delle app di NicoHub (il file `<catalogo>`, che se c'e' e' quello di
//! prima) l'app del `<modello>` (crates/fumetto/catalogo.json) pubblicata con
//! `<tag>`, con i pacchetti in `<cartella>`; `volumi-di-prova` fa dei CBZ di una pagina;
//! `libreria-di-prova` fa una piccola libreria credibile per gli scatti
//! dell'interfaccia (scatti.sh).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod catalogo;
mod icona;
mod libreria;
mod licenze;
mod prova;

const USO: &str = "uso:
  fumetto-strumenti licenze <versione> <file da scrivere> <triple> [<triple>...]
  fumetto-strumenti licenze-hub <versione> <file da scrivere> <triple> [<triple>...]
  fumetto-strumenti licenze-video <versione> <file da scrivere> <triple> [<triple>...]
  fumetto-strumenti icona
  fumetto-strumenti icona-hub
  fumetto-strumenti icona-video
  fumetto-strumenti catalogo <modello> <versione> <tag> <cartella dei pacchetti> <catalogo>
  fumetto-strumenti volumi-di-prova <cartella> <nome> [<nome>...]
  fumetto-strumenti libreria-di-prova <cartella>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fatto = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [comando @ ("licenze" | "licenze-hub" | "licenze-video"), versione, uscita, ref triple @ ..]
            if !triple.is_empty() =>
        {
            let app = match comando {
                "licenze" => licenze::NICOREADER,
                "licenze-hub" => licenze::NICOHUB,
                _ => licenze::NICOVIDEO,
            };
            licenze::scrivi(&workspace().join("Cargo.toml"), app, versione, Path::new(uscita), triple)
                .map(|n| println!("{n}"))
        }
        ["icona"] => icona::scrivi(&workspace().join("crates/fumetto/risorse"), "fumetto.ico", "nicoreader.icns"),
        ["icona-hub"] => icona::scrivi(&workspace().join("crates/nicohub/risorse"), "nicohub.ico", "nicohub.icns"),
        ["icona-video"] => {
            icona::scrivi(&workspace().join("crates/nicovideo/risorse"), "nicovideo.ico", "nicovideo.icns")
        }
        ["catalogo", modello, versione, tag, cartella, uscita] => {
            catalogo::scrivi(Path::new(modello), versione, tag, Path::new(cartella), Path::new(uscita))
                .map_err(std::io::Error::other)
        }
        ["volumi-di-prova", cartella, ref nomi @ ..] if !nomi.is_empty() => prova::scrivi(Path::new(cartella), nomi),
        ["libreria-di-prova", cartella] => libreria::scrivi(Path::new(cartella)),
        _ => {
            eprintln!("{USO}");
            return ExitCode::from(2);
        }
    };
    match fatto {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fumetto-strumenti: {e}");
            ExitCode::FAILURE
        }
    }
}

/// La cartella rust/, da qualunque cartella si lanci.
fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
