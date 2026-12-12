//! FFmpeg, caricato mentre NicoVideo gira dalle sue librerie (le fa
//! rust/ffmpeg.sh): accanto all'eseguibile su Windows e Linux, in
//! Contents/Frameworks su macOS. Senza, NicoVideo si apre lo stesso e dice
//! cosa manca.
//!
//! I tipi e le funzioni stanno in `sys`, generato da genera-tipi.sh con
//! bindgen dagli header di FFmpeg 9.1; le sue prove delle misure delle
//! strutture girano a ogni compilazione. Per questo una libreria di un'altra
//! versione principale (le strutture cambiano) non si usa.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, unsafe_op_in_unsafe_fn)]
#[allow(clippy::all, clippy::pedantic)]
mod sys;

pub use sys::*;

/// Le librerie, nell'ordine in cui si caricano (ognuna usa quelle prima), con
/// la versione principale dei tipi di `sys`.
const LIBRARIES: [(&str, u32); 5] =
    [("avutil", 61), ("swresample", 7), ("swscale", 10), ("avcodec", 63), ("avformat", 63)];

/// Le funzioni di FFmpeg, libreria per libreria.
pub struct Ffmpeg {
    pub util: Avutil,
    pub resample: Swresample,
    pub scale: Swscale,
    pub codec: Avcodec,
    pub format: Avformat,
}

/// Il nome del file di una libreria su questo sistema.
fn file_name(lib: &str, major: u32) -> String {
    if cfg!(windows) {
        format!("{lib}-{major}.dll")
    } else if cfg!(target_os = "macos") {
        format!("lib{lib}.{major}.dylib")
    } else {
        format!("lib{lib}.so.{major}")
    }
}

/// Dove cercare le librerie, in ordine: NICOVIDEO_FFMPEG (le prove), accanto
/// all'eseguibile (in Contents/Frameworks su macOS) e, compilando qui,
/// vendor/ffmpeg.
pub fn places() -> Vec<PathBuf> {
    let mut places = Vec::new();
    if let Some(dir) = std::env::var_os("NICOVIDEO_FFMPEG") {
        places.push(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        if cfg!(target_os = "macos") {
            places.push(dir.join("../Frameworks"));
        }
        places.push(dir);
    }
    if cfg!(debug_assertions) {
        let vendor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/ffmpeg");
        let system = if cfg!(windows) {
            if cfg!(target_arch = "aarch64") { "windows-arm64/bin" } else { "windows-x64/bin" }
        } else if cfg!(target_os = "macos") {
            "macos/lib"
        } else if cfg!(target_arch = "aarch64") {
            "linux-arm64/lib"
        } else {
            "linux-x64/lib"
        };
        places.push(vendor.join(system));
    }
    places
}

/// Carica una libreria per intero; su Windows le librerie che usa si cercano
/// prima accanto a lei.
fn open(path: &Path) -> Result<libloading::Library, String> {
    #[cfg(windows)]
    let lib = unsafe {
        use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
        Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH).map(libloading::Library::from)
    };
    // SAFETY: le librerie di FFmpeg non fanno niente quando si caricano
    #[cfg(not(windows))]
    let lib = unsafe { libloading::Library::new(path) };
    lib.map_err(|e| format!("{}: {e}", path.display()))
}

impl Ffmpeg {
    /// FFmpeg dalla prima cartella di [`places`] che lo contiene.
    pub fn load() -> Result<Ffmpeg, String> {
        let first = file_name(LIBRARIES[0].0, LIBRARIES[0].1);
        let places = places();
        let dir = places.iter().find(|d| d.join(&first).is_file()).ok_or_else(|| {
            let looked: Vec<String> = places.iter().map(|d| d.display().to_string()).collect();
            format!("{first} non c'e' (cercato in {})", looked.join(", "))
        })?;
        Ffmpeg::load_from(dir)
    }

    /// FFmpeg dalla cartella `dir`, se le versioni sono quelle dei tipi.
    pub fn load_from(dir: &Path) -> Result<Ffmpeg, String> {
        let path = |i: usize| dir.join(file_name(LIBRARIES[i].0, LIBRARIES[i].1));
        let symbols = |e: libloading::Error| e.to_string();
        // SAFETY: le firme delle funzioni sono quelle degli header della
        // stessa versione (sys.rs), e si controlla la versione qui sotto
        let ffmpeg = unsafe {
            Ffmpeg {
                util: Avutil::from_library(open(&path(0))?).map_err(symbols)?,
                resample: Swresample::from_library(open(&path(1))?).map_err(symbols)?,
                scale: Swscale::from_library(open(&path(2))?).map_err(symbols)?,
                codec: Avcodec::from_library(open(&path(3))?).map_err(symbols)?,
                format: Avformat::from_library(open(&path(4))?).map_err(symbols)?,
            }
        };
        // SAFETY: funzioni senza argomenti
        let versions = unsafe {
            [
                ffmpeg.util.avutil_version(),
                ffmpeg.resample.swresample_version(),
                ffmpeg.scale.swscale_version(),
                ffmpeg.codec.avcodec_version(),
                ffmpeg.format.avformat_version(),
            ]
        };
        for ((name, major), version) in LIBRARIES.iter().zip(versions) {
            if version >> 16 != *major {
                return Err(format!("{name} {}: serve la {major}", version >> 16));
            }
        }
        // solo gli errori veri, sul terminale
        unsafe { ffmpeg.util.av_log_set_level(AV_LOG_ERROR) };
        Ok(ffmpeg)
    }
}

/// FFmpeg, caricato una volta sola alla prima richiesta.
pub fn get() -> Result<&'static Ffmpeg, &'static str> {
    static FFMPEG: OnceLock<Result<Ffmpeg, String>> = OnceLock::new();
    FFMPEG.get_or_init(Ffmpeg::load).as_ref().map_err(String::as_str)
}

/// Un errore di FFmpeg: il codice, e il testo che gli da' lui.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvError {
    pub code: i32,
    pub text: String,
}

impl AvError {
    pub fn new(ff: &Ffmpeg, code: i32) -> AvError {
        AvError { code, text: error_text(ff, code) }
    }
}

impl std::fmt::Display for AvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for AvError {}

/// Il codice d'errore di FFmpeg, come lo dice lui.
pub fn error_text(ff: &Ffmpeg, code: i32) -> String {
    let mut buf = [0 as std::os::raw::c_char; 128];
    // SAFETY: il buffer e' grande quanto gli si dice, e av_strerror lo chiude
    unsafe {
        ff.util.av_strerror(code, buf.as_mut_ptr(), buf.len());
        std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

/// La fine del file (AVERROR_EOF, una macro: non sta nei tipi).
pub const AVERROR_EOF: i32 = -(i32::from_le_bytes(*b"EOF "));

/// Il file non c'e' (AVERROR(ENOENT): 2 su Linux, macOS e Windows).
pub const AVERROR_ENOENT: i32 = -2;

/// Niente permesso di leggerlo (AVERROR(EACCES): 13 su tutti e tre).
pub const AVERROR_EACCES: i32 = -13;

/// Dati senza senso: un formato che non si conosce, o un file rovinato.
pub const AVERROR_INVALIDDATA: i32 = -(i32::from_le_bytes(*b"INDA"));

/// "Riprova dopo": il decodificatore vuole altri pacchetti (AVERROR(EAGAIN);
/// EAGAIN vale 11 dappertutto tranne che su macOS, dove vale 35).
pub const AVERROR_EAGAIN: i32 = if cfg!(target_os = "macos") { -35 } else { -11 };

/// Nessun tempo (AV_NOPTS_VALUE).
pub const AV_NOPTS_VALUE: i64 = i64::MIN;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn i_nomi_delle_librerie() {
        let name = file_name("avcodec", 63);
        assert!(["avcodec-63.dll", "libavcodec.63.dylib", "libavcodec.so.63"].contains(&name.as_str()));
        assert_eq!(AVERROR_EOF, -0x2046_4f45, "FFERRTAG('E','O','F',' ')");
    }

    /// Se FFmpeg c'e' (rust/ffmpeg.sh, o NICOVIDEO_FFMPEG), si carica. Nella
    /// CI (CI=true, come la mette GitHub) deve esserci: ogni job che fa le
    /// prove lo prepara prima, e una prova saltata in silenzio passerebbe.
    pub(crate) fn ffmpeg() -> Option<&'static Ffmpeg> {
        let first = file_name(LIBRARIES[0].0, LIBRARIES[0].1);
        if !places().iter().any(|d| d.join(&first).is_file()) {
            assert!(std::env::var_os("CI").is_none(), "nella CI FFmpeg deve esserci: {first} non c'e'");
            eprintln!("FFmpeg non c'e': prova saltata (rust/ffmpeg.sh)");
            return None;
        }
        Some(get().expect("FFmpeg c'e': deve caricarsi"))
    }

    #[test]
    fn si_carica_dalla_cartella_vendor() {
        let Some(ff) = ffmpeg() else { return };
        assert!(error_text(ff, AVERROR_EOF).contains("End of file"));
        assert!(
            error_text(ff, AVERROR_EAGAIN).contains("again") || error_text(ff, AVERROR_EAGAIN).contains("unavailable")
        );
    }
}
