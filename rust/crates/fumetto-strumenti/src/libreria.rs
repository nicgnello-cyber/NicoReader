//! Una libreria di prova per gli scatti dell'interfaccia (scatti.sh): due
//! serie in due cartelle e qualche volume unico, con pagine che sembrano
//! tavole (vignette dal bordo nero su carta avorio), copertine colorate e la
//! ComicInfo.xml con serie, numero, autore, genere e personaggi, cosi' che
//! la libreria abbia pile, tag da cercare ("god", "pr") e suggerimenti.

use std::io::{self, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;

/// Le misure di una pagina, in pixel: piccole, ma con la forma di una tavola.
const PAGINA: (u32, u32) = (600, 900);
/// Quante pagine ha ogni volume, copertina compresa.
const PAGINE: usize = 6;
const CARTA: [u8; 3] = [0xF1, 0xEA, 0xDA];
const INCHIOSTRO: [u8; 3] = [0x1C, 0x1A, 0x18];

/// Un volume da scrivere: dove, il titolo, la ComicInfo, il colore della
/// copertina.
struct Volume {
    cartella: &'static str,
    titolo: String,
    serie: Option<(&'static str, u32)>,
    autore: &'static str,
    genere: &'static str,
    personaggi: &'static str,
    colore: [u8; 3],
}

fn volumi() -> Vec<Volume> {
    let mut v = Vec::new();
    for n in 1..=4 {
        v.push(Volume {
            cartella: "Nebbia sul Porto",
            titolo: format!("Nebbia sul Porto v{n:02}"),
            serie: Some(("Nebbia sul Porto", n)),
            autore: "Ada Fontana",
            genere: "Giallo",
            personaggi: "Ispettrice Neri, Godwin",
            colore: [0x2E, 0x4A, 0x62],
        });
    }
    for n in 1..=3 {
        v.push(Volume {
            cartella: "Orbita Bassa",
            titolo: format!("Orbita Bassa {n:02}"),
            serie: Some(("Orbita Bassa", n)),
            autore: "Marco Riva",
            genere: "Fantascienza",
            personaggi: "Proteo, Lia",
            colore: [0x8C, 0x3B, 0x2A],
        });
    }
    let unici = [
        ("Acqua Alta", "Avventura", "Proteo", [0x3F, 0x6B, 0x4E]),
        ("Il Gigante d'Argento", "Fantasy", "Professor Vento", [0x6A, 0x5A, 0x8C]),
        ("Lanterne", "Giallo", "Ispettrice Neri", [0xB0, 0x86, 0x2E]),
    ];
    for (titolo, genere, personaggi, colore) in unici {
        v.push(Volume {
            cartella: "",
            titolo: titolo.to_owned(),
            serie: None,
            autore: "Ada Fontana",
            genere,
            personaggi,
            colore,
        });
    }
    v
}

/// Scrive la libreria di prova in `cartella`.
pub fn scrivi(cartella: &Path) -> io::Result<()> {
    for v in volumi() {
        let dir = cartella.join(v.cartella);
        std::fs::create_dir_all(&dir)?;
        let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.join(format!("{}.cbz", v.titolo)))?);
        let senza = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("ComicInfo.xml", senza)?;
        zip.write_all(comicinfo(&v).as_bytes())?;
        for p in 0..PAGINE {
            zip.start_file(format!("{:03}.png", p + 1), senza)?;
            let rgb = if p == 0 { copertina(v.colore) } else { tavola(p, v.colore) };
            zip.write_all(&png(&rgb)?)?;
        }
        zip.finish()?;
    }
    Ok(())
}

fn comicinfo(v: &Volume) -> String {
    let serie = v.serie.map_or(String::new(), |(s, n)| format!("  <Series>{s}</Series>\n  <Number>{n}</Number>\n"));
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ComicInfo>\n  <Title>{}</Title>\n{serie}  <Writer>{}</Writer>\n  \
         <Genre>{}</Genre>\n  <Characters>{}</Characters>\n  <PageCount>{PAGINE}</PageCount>\n</ComicInfo>\n",
        escape(&v.titolo),
        v.autore,
        v.genere,
        v.personaggi
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;")
}

/// Una pagina piena di un colore, in RGB.
fn piena(colore: [u8; 3]) -> Vec<u8> {
    colore.repeat((PAGINA.0 * PAGINA.1) as usize)
}

/// Riempie il rettangolo (x, y, w, h) di `colore`.
fn riempi(rgb: &mut [u8], (x, y, w, h): (u32, u32, u32, u32), colore: [u8; 3]) {
    for yy in y..(y + h).min(PAGINA.1) {
        for xx in x..(x + w).min(PAGINA.0) {
            let i = ((yy * PAGINA.0 + xx) * 3) as usize;
            rgb[i..i + 3].copy_from_slice(&colore);
        }
    }
}

/// Un colore schiarito verso la carta (`quanto` da 0 a 1).
fn schiarito(c: [u8; 3], quanto: f32) -> [u8; 3] {
    std::array::from_fn(|i| (c[i] as f32 + (CARTA[i] as f32 - c[i] as f32) * quanto).round() as u8)
}

/// La copertina: il colore della serie, un riquadro chiaro per il titolo, una
/// fascia scura in basso.
fn copertina(colore: [u8; 3]) -> Vec<u8> {
    let (w, h) = PAGINA;
    let mut rgb = piena(colore);
    riempi(&mut rgb, (40, 60, w - 80, 150), schiarito(colore, 0.8));
    riempi(&mut rgb, (90, 260, w - 180, h - 420), schiarito(colore, 0.35));
    riempi(&mut rgb, (0, h - 110, w, 110), INCHIOSTRO);
    rgb
}

/// Una tavola: tre strisce di vignette dal bordo nero, divise in modo
/// diverso a ogni pagina, tinte appena del colore della serie.
fn tavola(pagina: usize, colore: [u8; 3]) -> Vec<u8> {
    let (w, h) = PAGINA;
    let (margine, spazio, bordo) = (36, 18, 5);
    let mut rgb = piena(CARTA);
    let alta = (h - 2 * margine - 2 * spazio) / 3;
    for riga in 0..3u32 {
        // una, due o tre vignette per striscia
        let quante = 1 + ((pagina as u32 + riga) % 3);
        let larga = (w - 2 * margine - (quante - 1) * spazio) / quante;
        for k in 0..quante {
            let x = margine + k * (larga + spazio);
            let y = margine + riga * (alta + spazio);
            riempi(&mut rgb, (x, y, larga, alta), INCHIOSTRO);
            let tinta = schiarito(colore, 0.55 + 0.1 * ((k + riga) % 3) as f32);
            riempi(&mut rgb, (x + bordo, y + bordo, larga - 2 * bordo, alta - 2 * bordo), tinta);
        }
    }
    rgb
}

fn png(rgb: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, PAGINA.0, PAGINA.1);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(io::Error::other)?;
    w.write_image_data(rgb).map_err(io::Error::other)?;
    w.finish().map_err(io::Error::other)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_libreria_di_prova() {
        let dir = std::env::temp_dir().join(format!("fumetto-libreria-di-prova-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        scrivi(&dir).unwrap();
        let volume = dir.join("Nebbia sul Porto").join("Nebbia sul Porto v02.cbz");
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&volume).unwrap()).unwrap();
        assert_eq!(zip.len(), PAGINE + 1, "le pagine e la ComicInfo");
        let mut info = String::new();
        io::Read::read_to_string(&mut zip.by_name("ComicInfo.xml").unwrap(), &mut info).unwrap();
        assert!(info.contains("<Series>Nebbia sul Porto</Series>") && info.contains("<Number>2</Number>"));
        let mut pagina = Vec::new();
        io::Read::read_to_end(&mut zip.by_name("003.png").unwrap(), &mut pagina).unwrap();
        let img = png::Decoder::new(io::Cursor::new(pagina)).read_info().unwrap();
        assert_eq!((img.info().width, img.info().height), PAGINA);
        assert!(dir.join("Il Gigante d'Argento.cbz").exists(), "i volumi unici stanno in cima");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn i_titoli_nella_comicinfo_sono_xml_valido() {
        assert_eq!(escape("Il Gigante d'Argento & <co>"), "Il Gigante d&apos;Argento &amp; &lt;co&gt;");
    }
}
