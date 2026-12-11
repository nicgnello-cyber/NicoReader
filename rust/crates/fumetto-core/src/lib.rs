//! Il nucleo di Fumetto: aprire un volume, leggerne le pagine, decodificarle,
//! prepararle in anticipo. Niente grafica: si prova e si misura da solo.

pub mod adjust;
mod avif;
mod book;
pub mod comicinfo;
pub mod covers;
mod decode;
pub mod edits;
pub mod epub;
mod files;
mod icc;
pub mod keychain;
pub mod library;
pub mod lingua;
mod loader;
pub mod moved;
mod natural;
mod pdf;
mod pool;
mod progress;
pub mod remote;
mod resize;
mod settings;
pub mod tint;
pub mod update;
pub mod upscale;
mod xml;

pub use book::{Book, Content, Error, absolute, exists, is_image, read_info, same_path, title_of};
pub use decode::{DecodeError, MAX_PIXELS, Page, decode, dimensions};
pub use files::write_atomic;
pub use loader::{Decoded, Fit, Loaded, Loader, Target, decode_page, prefetch_order, to_screen};
pub use natural::natural_cmp;
pub use nico_aspetto::{Theme, UI_SIZES};
pub use progress::{Progress, Saved};
pub use resize::{enlarge, resize};
pub use settings::{LibrarySort, SavedSearch, Settings};
