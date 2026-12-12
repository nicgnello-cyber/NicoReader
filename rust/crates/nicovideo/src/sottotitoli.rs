//! I sottotitoli: quelli dentro il file (li decodifica FFmpeg, nel thread
//! che legge: motore.rs) e quelli in un file accanto al video (.srt, .vtt,
//! .ass, .ssa), letti qui. Diventano battute: un testo, o delle immagini
//! (Blu-ray, DVD, TV), da un momento a un altro.
//!
//! I file a parte sono spesso vecchi, e non sempre in UTF-8: si riconoscono
//! UTF-8 e UTF-16 (dal BOM), e quello che non e' UTF-8 si legge come
//! Windows-1252 (l'italiano e le lingue dell'Europa occidentale).

use std::path::{Path, PathBuf};

use nico_aspetto::lingua::t;

/// Un'immagine di sottotitolo e dove sta sulla sua tela (di solito, la
/// misura del video).
#[derive(Clone, Debug, PartialEq)]
pub struct Bitmap {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// RGBA, alfa non premoltiplicata, riga per riga.
    pub rgba: Vec<u8>,
    /// La misura della tela su cui stanno x e y.
    pub canvas: (u32, u32),
}

/// Cosa dice una battuta.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Righe di testo, separate da '\n'.
    Text(String),
    /// Immagini (vuoto: si pulisce lo schermo, come fanno i Blu-ray).
    Bitmaps(Vec<Bitmap>),
}

/// Una battuta: da `start` a `end` (in secondi; senza fine, fino alla
/// prossima).
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: Option<f64>,
    pub content: Content,
}

/// Le battute di una traccia, in ordine di inizio.
#[derive(Default)]
pub struct Cues {
    list: Vec<Cue>,
}

impl Cues {
    pub fn new(mut list: Vec<Cue>) -> Cues {
        list.sort_by(|a, b| a.start.total_cmp(&b.start));
        Cues { list }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// Una battuta in piu' (dal file, mentre si legge). Dopo un salto le
    /// stesse si rileggono: quelle che ci sono gia' non si ripetono.
    pub fn push(&mut self, cue: Cue) {
        let at = self.list.partition_point(|c| c.start < cue.start - 0.001);
        let same =
            self.list[at..].iter().take_while(|c| c.start <= cue.start + 0.001).any(|c| c.content == cue.content);
        if !same {
            let at = self.list.partition_point(|c| c.start <= cue.start);
            self.list.insert(at, cue);
        }
    }

    /// Il prossimo momento, dopo `time`, in cui cambia cosa si mostra.
    pub fn next_change(&self, time: f64) -> Option<f64> {
        let last = self.list.partition_point(|c| c.start <= time);
        let next_start = self.list.get(last).map(|c| c.start);
        let ends = self.at(time).into_iter().filter_map(|c| c.end).filter(|&e| e > time);
        ends.chain(next_start).min_by(f64::total_cmp)
    }

    /// Le battute da mostrare al secondo `time`, in ordine.
    pub fn at(&self, time: f64) -> Vec<&Cue> {
        // l'ultima cominciata; prima di lei, quelle ancora aperte (le
        // battute lunghe si sovrappongono a poche altre: se ne guardano 32)
        let last = self.list.partition_point(|c| c.start <= time);
        let first = last.saturating_sub(32);
        (first..last)
            .filter(|&i| {
                let c = &self.list[i];
                let end = c.end.or_else(|| self.list.get(i + 1).map(|n| n.start)).unwrap_or(f64::INFINITY);
                time < end
            })
            .map(|i| &self.list[i])
            .collect()
    }
}

/// I file di sottotitoli accanto al video: lo stesso nome, anche con la
/// lingua o altro in mezzo ("Film.srt", "Film.it.srt", "Film.ita.forced.ass").
pub fn beside(video: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            matches!(ext.as_deref(), Some("srt" | "vtt" | "ass" | "ssa"))
                && (name == stem || name.strip_prefix(stem).is_some_and(|rest| rest.starts_with('.')))
        })
        .collect();
    found.sort();
    found
}

/// Il nome di un file di sottotitoli nel menu: quello che sta fra il nome
/// del video e l'estensione ("it" in "Film.it.srt"), con la lingua per esteso
/// se la si riconosce; se no il nome del file.
pub fn file_label(video: &Path, file: &Path) -> String {
    let stem = video.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let extra = name.strip_prefix(stem).map(|r| r.trim_start_matches('.')).unwrap_or(name);
    if extra.is_empty() {
        return file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    }
    let words: Vec<String> =
        extra.split('.').map(|w| language_name(w).map(str::to_owned).unwrap_or_else(|| w.to_owned())).collect();
    words.join(" · ")
}

/// Le battute di un file di sottotitoli.
pub fn load(path: &Path) -> Result<Vec<Cue>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = decode_text(&bytes);
    let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    let cues = match ext.as_deref() {
        _ if text.trim_start().starts_with("WEBVTT") => parse_vtt(&text),
        Some("ass" | "ssa") => parse_ass(&text),
        _ if text.contains("[Events]") => parse_ass(&text),
        _ => parse_srt(&text),
    };
    if cues.is_empty() {
        return Err(t("nessuna battuta", "no lines").into());
    }
    Ok(cues)
}

/// Il testo dei byte di un file: UTF-8 o UTF-16 col BOM, UTF-8 se lo e', se
/// no Windows-1252.
pub fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], le: bool| {
        let (pairs, _) = rest.as_chunks::<2>();
        let units = pairs.iter().map(|&p| if le { u16::from_le_bytes(p) } else { u16::from_be_bytes(p) });
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ => match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
        },
    }
}

/// Un byte di Windows-1252: come Latin-1, tranne 0x80..0x9F.
fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘',
        '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }
}

/// Un tempo: "01:02:03,456", "01:02:03.456", "02:03.456" (WebVTT),
/// "1:02:03.45" (ASS, in centesimi).
fn timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec) = match parts.as_slice() {
        [h, m, sec] => (h.parse::<f64>().ok()?, m.parse::<f64>().ok()?, sec.parse::<f64>().ok()?),
        [m, sec] => (0.0, m.parse::<f64>().ok()?, sec.parse::<f64>().ok()?),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// "inizio --> fine", con quel che viene dopo (le impostazioni di WebVTT).
fn times(line: &str) -> Option<(f64, f64)> {
    let (a, b) = line.split_once("-->")?;
    let b = b.split_whitespace().next()?;
    Some((timestamp(a)?, timestamp(b)?))
}

/// SubRip: blocchi separati da righe vuote; il numero, i tempi, il testo.
fn parse_srt(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r')).peekable();
    while let Some(line) = lines.next() {
        let Some((start, end)) = times(line) else { continue };
        let mut body = Vec::new();
        while let Some(l) = lines.peek() {
            if l.trim().is_empty() {
                break;
            }
            body.push(clean_markup(l));
            lines.next();
        }
        push_text(&mut cues, start, end, &body.join("\n"));
    }
    cues
}

/// WebVTT: come SubRip, con l'intestazione e le note da saltare.
fn parse_vtt(text: &str) -> Vec<Cue> {
    // i blocchi NOTE, STYLE e REGION non hanno "-->": li salta parse_srt
    parse_srt(text)
}

/// ASS e SSA: le righe "Dialogue:" della sezione [Events], nell'ordine dei
/// campi dato da "Format:".
fn parse_ass(text: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut events = false;
    let mut format: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            events = line.eq_ignore_ascii_case("[Events]");
            continue;
        }
        if !events {
            continue;
        }
        if let Some(rest) = line.strip_prefix("Format:") {
            format = rest.split(',').map(|f| f.trim().to_ascii_lowercase()).collect();
        } else if let Some(rest) = line.strip_prefix("Dialogue:") {
            let at = |name: &str| format.iter().position(|f| f == name);
            let (Some(s), Some(e), Some(txt)) = (at("start"), at("end"), at("text")) else { continue };
            // il testo e' l'ultimo campo, e puo' contenere virgole
            let fields: Vec<&str> = rest.splitn(format.len(), ',').collect();
            let (Some(start), Some(end)) =
                (fields.get(s).and_then(|v| timestamp(v)), fields.get(e).and_then(|v| timestamp(v)))
            else {
                continue;
            };
            if let Some(body) = fields.get(txt) {
                push_text(&mut cues, start, end, &clean_ass(body));
            }
        }
    }
    cues
}

fn push_text(cues: &mut Vec<Cue>, start: f64, end: f64, text: &str) {
    let text = text.trim();
    if !text.is_empty() && end > start {
        cues.push(Cue { start, end: Some(end), content: Content::Text(text.to_owned()) });
    }
}

/// Il testo di un evento ASS come lo da' FFmpeg ("ReadOrder,Layer,Style,
/// Name,MarginL,MarginR,MarginV,Effect,Testo"), senza le istruzioni di stile.
pub fn ass_event_text(event: &str) -> String {
    clean_ass(event.splitn(9, ',').nth(8).unwrap_or(event))
}

/// Il testo ASS senza le istruzioni fra graffe; \N e \n vanno a capo, \h e'
/// uno spazio. Quello che sta in modo "disegno" ({\p1} ... {\p0}) non e'
/// testo e si salta.
pub fn clean_ass(text: &str) -> String {
    let mut out = String::new();
    let mut drawing = false;
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(block) = rest.strip_prefix('{')
            && let Some(close) = block.find('}')
        {
            let tags = &block[..close];
            for tag in tags.split('\\').filter(|t| t.starts_with('p')) {
                if let Ok(n) = tag[1..].trim().parse::<u32>() {
                    drawing = n > 0;
                }
            }
            rest = &block[close + 1..];
            continue;
        }
        let (piece, next) = match rest.char_indices().skip(1).find(|&(_, c)| c == '{') {
            Some((i, _)) => rest.split_at(i),
            None => (rest, ""),
        };
        if !drawing {
            out.push_str(&piece.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " "));
        }
        rest = next;
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Il testo di SubRip e WebVTT senza i tag (<i>, <b>, <font ...>, <c.x>, <v
/// Nome>), le istruzioni ASS che a volte ci finiscono ({\an8}), e con le
/// entita' piu' comuni.
pub fn clean_markup(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '<' => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = clean_ass(&out);
    out.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ")
}

/// Il nome di una lingua dal suo codice (ISO 639-1 o -2: "it", "ita",
/// "eng", "fre"...), nella lingua dell'interfaccia.
pub fn language_name(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "it" | "ita" => t("Italiano", "Italian"),
        "en" | "eng" => t("Inglese", "English"),
        "fr" | "fre" | "fra" => t("Francese", "French"),
        "de" | "ger" | "deu" => t("Tedesco", "German"),
        "es" | "spa" => t("Spagnolo", "Spanish"),
        "pt" | "por" => t("Portoghese", "Portuguese"),
        "nl" | "dut" | "nld" => t("Olandese", "Dutch"),
        "sv" | "swe" => t("Svedese", "Swedish"),
        "da" | "dan" => t("Danese", "Danish"),
        "no" | "nor" | "nb" | "nob" => t("Norvegese", "Norwegian"),
        "fi" | "fin" => t("Finlandese", "Finnish"),
        "pl" | "pol" => t("Polacco", "Polish"),
        "cs" | "cze" | "ces" => t("Ceco", "Czech"),
        "hu" | "hun" => t("Ungherese", "Hungarian"),
        "ro" | "rum" | "ron" => t("Rumeno", "Romanian"),
        "el" | "gre" | "ell" => t("Greco", "Greek"),
        "tr" | "tur" => t("Turco", "Turkish"),
        "ru" | "rus" => t("Russo", "Russian"),
        "uk" | "ukr" => t("Ucraino", "Ukrainian"),
        "ar" | "ara" => t("Arabo", "Arabic"),
        "he" | "heb" => t("Ebraico", "Hebrew"),
        "hi" | "hin" => "Hindi",
        "ja" | "jpn" => t("Giapponese", "Japanese"),
        "zh" | "chi" | "zho" => t("Cinese", "Chinese"),
        "ko" | "kor" => t("Coreano", "Korean"),
        "th" | "tha" => "Thai",
        "vi" | "vie" => t("Vietnamita", "Vietnamese"),
        "id" | "ind" => t("Indonesiano", "Indonesian"),
        "ca" | "cat" => t("Catalano", "Catalan"),
        "forced" => t("forzati", "forced"),
        "sdh" | "cc" => t("per non udenti", "SDH"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(c: &Cue) -> &str {
        match &c.content {
            Content::Text(t) => t,
            Content::Bitmaps(_) => "",
        }
    }

    #[test]
    fn subrip_con_i_tag_e_gli_a_capo() {
        let srt = "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Ciao</i>, mondo\r\nseconda riga\r\n\r\n\
                   2\n00:01:02.250 --> 00:01:03,000 X1:0\n{\\an8}Sopra &amp; sotto\n\n3\n00:00:09,000 --> 00:00:08,000\nal contrario\n";
        let cues = parse_srt(srt);
        assert_eq!(cues.len(), 2, "quella al contrario si salta");
        assert_eq!((cues[0].start, cues[0].end), (1.0, Some(2.5)));
        assert_eq!(text(&cues[0]), "Ciao, mondo\nseconda riga");
        assert_eq!(cues[1].start, 62.25);
        assert_eq!(text(&cues[1]), "Sopra & sotto");
    }

    #[test]
    fn webvtt_con_intestazione_note_e_voci() {
        let vtt = "WEBVTT\n\nNOTE una nota\n\n00:05.000 --> 00:06.000 align:start\n<v Anna>Eccomi</v>\n";
        let cues = parse_vtt(vtt);
        assert_eq!(cues.len(), 1);
        assert_eq!((cues[0].start, cues[0].end), (5.0, Some(6.0)));
        assert_eq!(text(&cues[0]), "Eccomi");
    }

    #[test]
    fn ass_con_le_virgole_nel_testo_e_gli_stili() {
        let ass = "[Script Info]\nTitle: x\n\n[V4+ Styles]\nFormat: Name\n\n[Events]\n\
                   Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n\
                   Dialogue: 0,0:00:01.50,0:00:03.00,Default,,0,0,0,,{\\i1}Si,{\\i0} certo\\Nva bene\n\
                   Dialogue: 0,0:00:04.00,0:00:05.00,Default,,0,0,0,,{\\p1}m 0 0 l 10 0{\\p0}\n";
        let cues = parse_ass(ass);
        assert_eq!(cues.len(), 1, "il disegno non e' testo");
        assert_eq!((cues[0].start, cues[0].end), (1.5, Some(3.0)));
        assert_eq!(text(&cues[0]), "Si, certo\nva bene");
        // come lo da' FFmpeg per i sottotitoli dentro il file
        assert_eq!(ass_event_text("3,0,Default,,0,0,0,,Riga {\\b1}una{\\b0}\\Ndue"), "Riga una\ndue");
    }

    #[test]
    fn le_codifiche_dei_file_vecchi() {
        assert_eq!(decode_text("perché".as_bytes()), "perché");
        assert_eq!(decode_text(&[0xEF, 0xBB, 0xBF, b'o', b'k']), "ok", "BOM di UTF-8");
        assert_eq!(decode_text(&[0xFF, 0xFE, b'c', 0, 0xE8, 0]), "cè", "UTF-16 little endian");
        assert_eq!(decode_text(&[0xFE, 0xFF, 0, b'c', 0, 0xE8]), "cè", "UTF-16 big endian");
        // Windows-1252: "perché" con é = 0xE9, e le virgolette curve
        assert_eq!(decode_text(&[b'p', b'e', b'r', b'c', b'h', 0xE9, b' ', 0x93, b'x', 0x94]), "perché “x”");
    }

    #[test]
    fn le_battute_al_momento_giusto() {
        let mut cues = Cues::new(vec![
            Cue { start: 1.0, end: Some(3.0), content: Content::Text("a".into()) },
            Cue { start: 2.0, end: Some(2.5), content: Content::Text("b".into()) },
            // senza fine: fino alla prossima (come i Blu-ray)
            Cue { start: 5.0, end: None, content: Content::Bitmaps(Vec::new()) },
            Cue { start: 7.0, end: None, content: Content::Text("c".into()) },
        ]);
        let at = |cues: &Cues, t: f64| cues.at(t).iter().map(|c| text(c).to_owned()).collect::<Vec<_>>();
        assert!(at(&cues, 0.5).is_empty());
        assert_eq!(at(&cues, 2.2), ["a", "b"], "sovrapposte, in ordine");
        assert_eq!(at(&cues, 2.7), ["a"]);
        assert_eq!(at(&cues, 6.9), [""], "aperta fino alla prossima");
        assert_eq!(at(&cues, 100.0), ["c"], "l'ultima resta");
        assert_eq!(cues.next_change(0.0), Some(1.0));
        assert_eq!(cues.next_change(2.2), Some(2.5), "finisce b");
        assert_eq!(cues.next_change(2.7), Some(3.0));
        assert_eq!(cues.next_change(3.5), Some(5.0));
        assert_eq!(cues.next_change(8.0), None);
        // rilette dopo un salto: non si ripetono
        cues.push(Cue { start: 2.0, end: Some(2.5), content: Content::Text("b".into()) });
        cues.push(Cue { start: 2.0, end: Some(2.5), content: Content::Text("b2".into()) });
        assert_eq!(at(&cues, 2.2), ["a", "b", "b2"]);
    }

    #[test]
    fn i_file_accanto_al_video_e_i_loro_nomi() {
        let dir = std::env::temp_dir().join(format!("nicovideo-sottotitoli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["Film.mkv", "Film.srt", "Film.it.srt", "Film.eng.forced.ass", "Filmino.srt", "Altro.srt", "Film.txt"]
        {
            std::fs::write(dir.join(f), "1\n00:00:01,000 --> 00:00:02,000\nx\n").unwrap();
        }
        let video = dir.join("Film.mkv");
        let found: Vec<String> =
            beside(&video).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(found, ["Film.eng.forced.ass", "Film.it.srt", "Film.srt"]);
        assert_eq!(file_label(&video, &dir.join("Film.srt")), "Film.srt");
        assert_eq!(file_label(&video, &dir.join("Film.it.srt")), t("Italiano", "Italian"));
        assert_eq!(
            file_label(&video, &dir.join("Film.eng.forced.ass")),
            format!("{} · {}", t("Inglese", "English"), t("forzati", "forced"))
        );
        assert_eq!(load(&dir.join("Film.it.srt")).unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
