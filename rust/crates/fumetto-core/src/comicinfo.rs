//! ComicInfo.xml: la scheda che ComicRack, ComicTagger, Komga, Kavita e Mihon
//! mettono dentro i CBZ (o nella cartella del capitolo). Dice serie, numero,
//! titolo, autori e se e' un manga da leggere da destra a sinistra, meglio di
//! quanto si indovini dal nome del file; e i personaggi, i gruppi, i luoghi,
//! la lingua, il tipo di pubblicazione e le etichette, che diventano i tag
//! del volume.
//!
//! Il file e' piatto (un elemento <ComicInfo> con dentro solo testo), quindi
//! basta cercare i tag: niente libreria XML.

use serde::{Deserialize, Serialize};

/// Oltre questa misura non e' una scheda: non si legge.
pub const MAX_BYTES: u64 = 1 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComicInfo {
    pub series: Option<String>,
    /// Com'e' scritto ("12", "12.5", "1/2"): per ordinare, `number_value`.
    pub number: Option<String>,
    /// Il volume, quando manca il numero (nei manga di solito c'e' questo).
    pub volume: Option<u32>,
    pub title: Option<String>,
    /// Sceneggiatori e disegnatori, senza ripetizioni, separati da virgole.
    pub authors: Option<String>,
    /// `Some(true)`: da destra a sinistra (Manga = YesAndRightToLeft).
    /// `Some(false)`: dichiarato non manga, o manga gia' da sinistra a destra.
    pub right_to_left: Option<bool>,
    /// L'editore.
    pub publisher: Option<String>,
    /// I generi (Genre, separati da virgole).
    pub genres: Vec<String>,
    /// Le raccolte di cui fa parte (SeriesGroup: "Universo Marvel").
    pub series_group: Vec<String>,
    /// Le storie lunghe che attraversano piu' serie (StoryArc), con il posto
    /// del volume nella storia (StoryArcNumber): le liste di lettura.
    pub story_arcs: Vec<(String, Option<u32>)>,
    /// L'anno di uscita (Year), per ordinare la libreria.
    pub year: Option<u32>,
    /// I personaggi (Characters), i gruppi (Teams), i luoghi (Locations), le
    /// etichette libere (Tags).
    pub characters: Vec<String>,
    pub teams: Vec<String>,
    pub locations: Vec<String>,
    pub tags: Vec<String>,
    /// Il tipo di pubblicazione (Format: "Graphic Novel", "One-Shot").
    pub format: Option<String>,
    /// La lingua (LanguageISO: "it", "en-US").
    pub language: Option<String>,
    /// Dichiarato manga (Manga = Yes o YesAndRightToLeft).
    pub manga: bool,
}

impl ComicInfo {
    /// La scheda dai byte del file. `None` se non e' una ComicInfo o non dice
    /// niente di utile.
    pub fn parse(bytes: &[u8]) -> Option<ComicInfo> {
        let text = decode_text(bytes)?;
        let root = text.find("<ComicInfo")?;
        let text = &text[root..];
        let tag = |name: &str| {
            element(text, name).map(|s| unescape(&s)).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        };
        let mut authors: Vec<String> = Vec::new();
        for role in ["Writer", "Penciller", "Artist"] {
            for name in tag(role).iter().flat_map(|s| s.split(',')) {
                let name = name.trim();
                if !name.is_empty() && !authors.iter().any(|a| a.eq_ignore_ascii_case(name)) {
                    authors.push(name.to_owned());
                }
            }
        }
        let list = |name: &str| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for v in tag(name).iter().flat_map(|s| s.split(',')).map(str::trim).filter(|v| !v.is_empty()) {
                if !out.iter().any(|o| o.eq_ignore_ascii_case(v)) {
                    out.push(v.to_owned());
                }
            }
            out
        };
        // StoryArc e StoryArcNumber vanno a coppie: "Guerra, Pace" con "3, 1"
        let arc_numbers: Vec<Option<u32>> =
            tag("StoryArcNumber").iter().flat_map(|s| s.split(',')).map(|n| n.trim().parse().ok()).collect();
        let story_arcs = list("StoryArc")
            .into_iter()
            .enumerate()
            .map(|(i, arc)| (arc, arc_numbers.get(i).copied().flatten()))
            .collect();
        let info = ComicInfo {
            series: tag("Series"),
            number: tag("Number"),
            volume: tag("Volume").and_then(|v| v.parse().ok()),
            title: tag("Title"),
            authors: (!authors.is_empty()).then(|| authors.join(", ")),
            right_to_left: tag("Manga").and_then(|m| match m.as_str() {
                "YesAndRightToLeft" => Some(true),
                "No" => Some(false),
                // "Yes" dice manga ma non il verso: chi l'ha tradotto puo'
                // averlo gia' girato; e "Unknown" non dice niente
                _ => None,
            }),
            publisher: tag("Publisher"),
            genres: list("Genre"),
            series_group: list("SeriesGroup"),
            story_arcs,
            year: tag("Year").as_deref().and_then(year_of),
            characters: list("Characters"),
            teams: list("Teams"),
            locations: list("Locations"),
            tags: list("Tags"),
            format: tag("Format"),
            language: tag("LanguageISO"),
            manga: tag("Manga").is_some_and(|m| m.starts_with("Yes")),
        };
        (info != ComicInfo::default()).then_some(info)
    }

    /// Il numero per ordinare: la parte intera ("12.5" -> 12).
    /// Senza numero, il volume.
    pub fn number_value(&self) -> Option<u32> {
        match &self.number {
            Some(n) => {
                let digits: String = n.trim().chars().take_while(char::is_ascii_digit).take(6).collect();
                if digits.is_empty() { None } else { digits.parse().ok() }
            }
            None => self.volume,
        }
    }

    /// Il nome da mostrare: "Serie 12: Titolo", "Serie 12", o il titolo da
    /// solo. Se il titolo ha gia' il numero ("Chapter 12", come lo scrive
    /// Mihon), "Serie: Chapter 12". Se comincia con la serie ("Saga v03",
    /// "Saga - Il ritorno"), la serie non si ripete: "Saga v03", "Saga 3: Il
    /// ritorno". `None` se la scheda non ha ne' serie ne' titolo.
    pub fn display_title(&self) -> Option<String> {
        let number = self.number.clone().or_else(|| self.volume.map(|v| format!("Vol. {v}")));
        let digits = |n: &str| n.trim_start_matches("Vol. ").to_owned();
        if let (Some(s), Some(t)) = (self.series.as_deref(), self.title.as_deref())
            && let Some(rest) = after_series(t, s)
        {
            return Some(match number {
                _ if rest.is_empty() => number.map_or_else(|| s.to_owned(), |n| format!("{s} {n}")),
                Some(n) if !has_number(rest, &digits(&n)) => format!("{s} {n}: {rest}"),
                _ => t.to_owned(),
            });
        }
        let title = self.title.as_deref();
        match (self.series.as_deref(), number, title) {
            (Some(s), Some(n), Some(t)) if has_number(t, &digits(&n)) => Some(format!("{s}: {t}")),
            (Some(s), Some(n), Some(t)) => Some(format!("{s} {n}: {t}")),
            (Some(s), Some(n), None) => Some(format!("{s} {n}")),
            (Some(s), None, Some(t)) => Some(format!("{s}: {t}")),
            (Some(s), None, None) => Some(s.to_owned()),
            (None, _, _) => self.title.clone(),
        }
    }
}

/// Il titolo di un volume dentro la sua serie, dove il nome della serie sta
/// gia' in alto: senza la serie davanti. Se resta solo un numero, detto per
/// bene: "Saga v03" -> "Vol. 3", "Saga 012" -> "N. 12" ("#12" in inglese);
/// se no cio' che resta ("Saga: Il ritorno" -> "Il ritorno"). `None` se il
/// titolo non comincia con la serie, o e' solo la serie.
pub fn in_series(title: &str, series: &str) -> Option<String> {
    let rest = after_series(title, series).filter(|r| !r.is_empty())?;
    let lower = rest.to_lowercase();
    let (volume, digits) = match ["volume", "vol.", "vol", "v"].iter().find_map(|p| lower.strip_prefix(p)) {
        Some(d) => (true, d.trim_start()),
        None => (false, lower.strip_prefix("n.").unwrap_or(&lower).trim_start()),
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Some(rest.to_owned());
    }
    let n = match digits.trim_start_matches('0') {
        "" => "0",
        n => n,
    };
    Some(match (volume, crate::lingua::italian()) {
        (true, _) => format!("Vol. {n}"),
        (false, true) => format!("N. {n}"),
        (false, false) => format!("#{n}"),
    })
}

/// Cio' che resta di `title` dopo la serie, se comincia con la serie come
/// parola intera ("Saga v03" -> "v03", "Saga: Uno" -> "Uno", "Saga" -> "");
/// `None` se non comincia con la serie ("Sagace", "Uno").
fn after_series<'a>(title: &'a str, series: &str) -> Option<&'a str> {
    let head = title.get(..series.len())?;
    let rest = &title[series.len()..];
    if !head.eq_ignore_ascii_case(series) || rest.starts_with(char::is_alphanumeric) {
        return None;
    }
    Some(rest.trim_start_matches(|c: char| c.is_whitespace() || ":-\u{2013}\u{2014}\u{00b7},#".contains(c)))
}

/// `number` dentro `text` come numero a se' ("12" in "Chapter 12", non in
/// "Chapter 120"), anche con zeri davanti ("Ch. 012").
fn has_number(text: &str, number: &str) -> bool {
    let want = number.trim_start_matches('0');
    let mut digits = String::new();
    for c in text.chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if !digits.is_empty() {
            if digits.trim_start_matches('0') == want {
                return true;
            }
            digits.clear();
        }
    }
    false
}

/// Il testo del file: UTF-8 (con o senza BOM) o UTF-16 con il suo BOM, come
/// lo salva qualche programma di Windows.
fn decode_text(bytes: &[u8]) -> Option<String> {
    let utf16 = |be: bool| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| if be { u16::from_be_bytes(c) } else { u16::from_le_bytes(c) })
            .collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xFF, 0xFE, ..] => utf16(false),
        [0xFE, 0xFF, ..] => utf16(true),
        [0xEF, 0xBB, 0xBF, rest @ ..] => Some(String::from_utf8_lossy(rest).into_owned()),
        _ => Some(String::from_utf8_lossy(bytes).into_owned()),
    }
}

/// Il contenuto del primo <name>...</name> (anche con attributi, anche
/// <name/>), cosi' com'e' nel file.
fn element(text: &str, name: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = text[from..].find('<').map(|i| from + i) {
        let after = &text[at + 1..];
        from = at + 1;
        let Some(rest) = after.strip_prefix(name) else { continue };
        // "<Series" non deve prendere "<SeriesGroup"
        match rest.chars().next() {
            Some('>') => {}
            Some(c) if c.is_whitespace() || c == '/' => {}
            _ => continue,
        }
        let open_end = rest.find('>')?;
        if rest[..open_end].ends_with('/') {
            return Some(String::new());
        }
        let body = &rest[open_end + 1..];
        let close = body.find(&format!("</{name}"))?;
        let body = &body[..close];
        return Some(match body.trim().strip_prefix("<![CDATA[").and_then(|b| b.strip_suffix("]]>")) {
            // nel CDATA niente entita': lo si segna perche' unescape non lo tocchi
            Some(raw) => raw.replace('&', "&amp;"),
            None => body.to_owned(),
        });
    }
    None
}

/// Le entita' dell'XML: le cinque con nome e quelle numeriche.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let Some(semi) = rest.find(';').filter(|&i| i <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..semi];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .map(|h| u32::from_str_radix(h, 16))
                .or_else(|| entity.strip_prefix('#').map(str::parse))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Il nome di una ComicInfo dentro un archivio o una cartella: il file, a
/// qualsiasi profondita', con le maiuscole che vuole.
pub fn is_comic_info(name: &str) -> bool {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.eq_ignore_ascii_case("ComicInfo.xml")
}

/// L'anno da una data o da un anno scritto ("1987", "1987-04-01"): le prime
/// quattro cifre, se sono un anno plausibile.
pub fn year_of(text: &str) -> Option<u32> {
    let text = text.trim();
    let year: u32 = text.get(..4)?.parse().ok()?;
    let more = text[4..].chars().next();
    ((1800..=3000).contains(&year) && !more.is_some_and(|c| c.is_ascii_digit())).then_some(year)
}

#[cfg(test)]
mod tests;
