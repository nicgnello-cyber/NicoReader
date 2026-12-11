//! Italiano o inglese, come tutte le app Nico (nico-aspetto); qui le
//! scritte che servono solo a NicoReader.

pub use nico_aspetto::lingua::{italian, t};

/// "12 volumi", "1 volume": si dice spesso, nelle due lingue.
pub fn volumes(n: usize) -> String {
    match (n == 1, italian()) {
        (true, _) => "1 volume".to_owned(),
        (false, true) => format!("{n} volumi"),
        (false, false) => format!("{n} volumes"),
    }
}
