//! Le righe di ogni sezione del foglio.

use super::*;

impl Prefs {
    pub(super) fn rows(&self, v: &View) -> Vec<Row> {
        match self.tab {
            Tab::Image => image_rows(v.volume),
            Tab::Reading => reading_rows(v.settings),
            Tab::Lens => lens_rows(),
            Tab::Keys => key_rows(v.keys),
        }
    }
}

/// Un interruttore: il clic lo gira (`pref` con il valore nuovo).
fn toggle(label: &'static str, on: bool, pref: fn(bool) -> Pref) -> Row {
    Row::Toggle { label, on, pref: pref(!on) }
}

/// Le regolazioni; con un volume aperto, se valgono solo per lui
/// (`volume`: `Some(true)`) o per tutti.
fn image_rows(volume: Option<bool>) -> Vec<Row> {
    let mut rows = vec![
        Row::Slider { label: t("Luminosità", "Brightness"), which: Slider::Brightness },
        Row::Slider { label: t("Contrasto", "Contrast"), which: Slider::Contrast },
        Row::Slider { label: "Gamma", which: Slider::Gamma },
        Row::Button { label: t("Ripristina", "Reset"), pref: Pref::ResetImage },
    ];
    if let Some(on) = volume {
        rows.push(toggle(t("Solo per questo volume", "For this volume only"), on, Pref::VolumeImage));
    }
    rows.push(Row::Note(match volume {
        Some(true) => t(
            "Le regolazioni restano con il volume: gli altri usano quelle di tutti. Spento, torna a quelle.",
            "The settings stay with the volume: the others use the general ones. Off, it goes back to those.",
        ),
        _ => t(
            "Valgono per tutte le pagine e si vedono subito. I file non cambiano.",
            "They apply to every page and show at once. The files don’t change.",
        ),
    }));
    rows
}

fn reading_rows(settings: &Settings) -> Vec<Row> {
    let secs = settings.slideshow.max(1);
    let size = (settings.ui_scale() * 100.0).round() as u32;
    vec![
        Row::Themes { current: settings.theme },
        Row::Choice {
            label: t("Grandezza dell’interfaccia", "Interface size"),
            options: UI_SIZES.iter().map(|s| format!("{s}%")).collect(),
            chosen: UI_SIZES.iter().position(|&s| s == size).unwrap_or(1),
            pick: |i| Pref::UiSize(UI_SIZES[i]),
        },
        toggle(t("Fondo del colore della pagina", "Page-colored backdrop"), settings.ambient, Pref::Ambient),
        Row::Note(t(
            "Mentre leggi, attorno alle tavole il fondo prende appena il colore della pagina aperta.",
            "While you read, the backdrop around the pages takes on a hint of the open page’s color.",
        )),
        toggle(t("Riconosci i webtoon", "Detect webtoons"), settings.webtoon, Pref::Webtoon),
        Row::Note(t(
            "Un volume mai aperto con le pagine a strisce si apre a nastro.",
            "A never-opened volume made of strips opens as a strip.",
        )),
        toggle(t("Rifila i margini", "Trim margins"), settings.trim, Pref::Trim),
        toggle(t("Migliora le scansioni (AI)", "Enhance scans (AI)"), settings.upscale, Pref::Upscale),
        Row::Note(t(
            "Le pagine piccole, mostrate più grandi dei loro pixel, si ridisegnano più nitide. Lavora la \
             scheda video, senza rete.",
            "Small pages, shown larger than their pixels, are redrawn sharper. The graphics card does it, offline.",
        )),
        toggle(t("Barra in alto", "Top bar"), settings.hud, Pref::Hud),
        Row::Stepper {
            label: t("Presentazione, una pagina ogni", "Slideshow, a page every"),
            value: format!("{secs} s"),
            less: Pref::Slideshow(secs.saturating_sub(1).max(1)),
            more: Pref::Slideshow((secs + 1).min(120)),
        },
        toggle(
            t("Riapri l’ultimo volume all’avvio", "Reopen the last volume at launch"),
            settings.resume_last,
            Pref::ResumeLast,
        ),
        toggle(
            t("Avvisa delle versioni nuove", "Tell me about new versions"),
            settings.check_updates,
            Pref::CheckUpdates,
        ),
        Row::Note(t(
            "A ogni avvio chiede a GitHub qual è l’ultima versione. Non manda nient’altro.",
            "At each launch it asks GitHub which version is the latest. Nothing else is sent.",
        )),
    ]
}

fn lens_rows() -> Vec<Row> {
    vec![
        Row::Slider { label: t("Ingrandimento", "Magnification"), which: Slider::LensZoom },
        Row::Slider { label: t("Grandezza", "Size"), which: Slider::LensSize },
        Row::Note(t(
            "La lente mostra i pixel veri della pagina. Con la lente accesa la rotella cambia l’ingrandimento.",
            "The magnifier shows the page’s real pixels. While it is on, the wheel changes the magnification.",
        )),
    ]
}

/// Ogni comando con i suoi tasti, per gruppi.
fn key_rows(keys: &Keymap) -> Vec<Row> {
    let mut rows = vec![Row::Note(t(
        "Fai clic su un comando e premi il tasto nuovo: Esc lascia com’era, Backspace toglie il tasto.",
        "Click a command and press the new key: Esc keeps it, Backspace removes it.",
    ))];
    let mut group = "";
    for b in Bind::ALL {
        if b.group() != group {
            group = b.group();
            rows.push(Row::Head(group));
        }
        rows.push(Row::Key { bind: b, keys: keys.keys(b).iter().map(Combo::shown).collect() });
    }
    rows.push(Row::Button { label: t("Tutti i tasti di serie", "All default keys"), pref: Pref::ResetKeys });
    rows
}
