//! La tinta di una pagina, per tingere appena il fondo attorno alle tavole
//! mentre si legge (Impostazioni -> Lettura).
//!
//! Non la media dei pixel: in un fumetto la carta e l'inchiostro la
//! porterebbero sempre verso un grigio. I pixel pesano per quanto sono
//! colorati, cosi' resta la tinta che si vede: il blu di un cielo, il rosso
//! di un costume. Una pagina in bianco e nero non ha tinta.

use crate::Page;

/// La tinta di una pagina: il colore (sRGB, da 0 a 1) e quanto la pagina e'
/// colorata (da 0 a 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub rgb: [f32; 3],
    pub strength: f32,
}

/// Quanti pixel guardare per lato, su una griglia: bastano per la tinta e
/// costano pochi microsecondi anche su una pagina grande.
const GRID: usize = 64;

/// Sotto questa colorazione media una pagina e' in bianco e nero (o quasi,
/// come una scansione ingiallita): niente tinta.
const GRAY: f32 = 0.04;

/// La colorazione media da cui la tinta vale tutta.
const VIVID: f32 = 0.24;

impl Tint {
    /// La tinta di una pagina, se ne ha una.
    pub fn of(page: &Page) -> Option<Tint> {
        let (w, h) = (page.width as usize, page.height as usize);
        let (cols, rows) = (GRID.min(w), GRID.min(h));
        let mut sum = [0f32; 3];
        let (mut weight, mut chroma_sum, mut seen) = (0f32, 0f32, 0usize);
        for j in 0..rows {
            // al centro di ogni cella della griglia
            let y = (2 * j + 1) * h / (2 * rows);
            for i in 0..cols {
                let x = (2 * i + 1) * w / (2 * cols);
                let at = (y * w + x) * 4;
                let Some(&[r, g, b, a]) = page.rgba.get(at..at + 4).and_then(|p| <&[u8; 4]>::try_from(p).ok()) else {
                    continue;
                };
                if a < 128 {
                    continue; // trasparente: non e' la pagina
                }
                let c = [r, g, b].map(|v| f32::from(v) / 255.0);
                let chroma = c.iter().copied().fold(0.0, f32::max) - c.iter().copied().fold(1.0, f32::min);
                // al quadrato: i pixel vivi contano molto piu' di quelli spenti
                let k = chroma * chroma;
                for (s, v) in sum.iter_mut().zip(c) {
                    *s += v * k;
                }
                weight += k;
                chroma_sum += chroma;
                seen += 1;
            }
        }
        let mean = if seen == 0 { 0.0 } else { chroma_sum / seen as f32 };
        (mean >= GRAY && weight > 0.0)
            .then(|| Tint { rgb: sum.map(|s| s / weight), strength: ((mean - GRAY) / (VIVID - GRAY)).clamp(0.0, 1.0) })
    }

    /// La tinta di piu' pagine a schermo insieme (due affiancate, il
    /// nastro): ognuna per quanto se ne vede (`area`); una senza tinta la
    /// spegne in proporzione.
    pub fn blend(pages: impl IntoIterator<Item = (Option<Tint>, f32)>) -> Option<Tint> {
        let (mut rgb, mut strength, mut colored, mut area) = ([0f32; 3], 0f32, 0f32, 0f32);
        for (tint, a) in pages {
            let a = a.max(0.0);
            area += a;
            if let Some(t) = tint {
                let k = a * t.strength;
                for (s, v) in rgb.iter_mut().zip(t.rgb) {
                    *s += v * k;
                }
                colored += k;
                strength += k;
            }
        }
        (colored > 0.0 && area > 0.0).then(|| Tint { rgb: rgb.map(|s| s / colored), strength: strength / area })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Una pagina di `w` x `h` colorata da `paint` (x, y) -> rgb.
    fn page(w: u32, h: u32, paint: impl Fn(u32, u32) -> [u8; 3]) -> Page {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend(paint(x, y));
                rgba.push(255);
            }
        }
        Page { width: w, height: h, rgba, opaque: true }
    }

    #[test]
    fn una_pagina_in_bianco_e_nero_non_ha_tinta() {
        let ink = page(300, 400, |x, y| if (x / 10 + y / 10) % 2 == 0 { [250, 248, 244] } else { [20, 20, 20] });
        assert_eq!(Tint::of(&ink), None);
        assert_eq!(Tint::of(&page(0, 0, |_, _| [0, 0, 0])), None, "una pagina vuota");
    }

    #[test]
    fn la_tinta_e_quella_dei_colori_vivi() {
        // un terzo di cielo blu, il resto carta e inchiostro
        let sky = page(300, 450, |x, y| match (y < 150, x % 7 == 0) {
            (true, _) => [40, 90, 200],
            (false, true) => [15, 15, 15],
            (false, false) => [245, 240, 230],
        });
        let t = Tint::of(&sky).unwrap();
        let [r, g, b] = t.rgb;
        assert!(b > 0.7 && r < 0.25 && g < 0.45, "blu, non grigio: {:?}", t.rgb);
        assert!(t.strength > 0.5 && t.strength <= 1.0, "{}", t.strength);
    }

    #[test]
    fn le_pagine_a_schermo_si_mescolano() {
        let red = Some(Tint { rgb: [1.0, 0.0, 0.0], strength: 1.0 });
        let blue = Some(Tint { rgb: [0.0, 0.0, 1.0], strength: 1.0 });
        let both = Tint::blend([(red, 1.0), (blue, 3.0)]).unwrap();
        assert_eq!((both.rgb, both.strength), ([0.25, 0.0, 0.75], 1.0));
        // accanto a una in bianco e nero, la tinta e' la stessa ma piu' tenue
        let half = Tint::blend([(red, 1.0), (None, 1.0)]).unwrap();
        assert_eq!((half.rgb, half.strength), ([1.0, 0.0, 0.0], 0.5));
        assert_eq!(Tint::blend([(None, 1.0)]), None);
        assert_eq!(Tint::blend([]), None);
    }
}
