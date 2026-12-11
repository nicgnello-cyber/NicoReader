//! Lo stile sta in nico-stile, comune alle app Nico; qui resta cio' che e'
//! solo del lettore: il fondo attorno alle tavole che prende il colore della
//! pagina.

use fumetto_core::tint::Tint;
use nico_stile::ground;

/// Il fondo della lettura che prende il colore delle pagine a schermo (sRGB,
/// senza alfa). Della loro tinta conta il colore, non quanto e' chiara: la
/// si porta alla luce piena (il canale piu' forte a 1), e sui temi scuri se
/// ne aggiunge un poco al fondo, sui chiari se ne toglie il complementare,
/// come una carta appena colorata. Quanto, dipende da quanto sono colorate
/// le pagine.
pub fn tinted_ground(tint: Option<Tint>) -> [f32; 3] {
    let g = ground();
    let Some(t) = tint else { return g };
    let peak = t.rgb.iter().copied().fold(0.0, f32::max);
    if peak <= 0.0 {
        return g;
    }
    let hue = t.rgb.map(|c| c / peak);
    let k = t.strength.clamp(0.0, 1.0);
    let light = g.iter().sum::<f32>() / 3.0 > 0.5;
    std::array::from_fn(|i| {
        let c = if light { g[i] - (1.0 - hue[i]) * 0.12 * k } else { g[i] + hue[i] * 0.16 * k };
        c.clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fumetto_core::Theme;
    use nico_stile::set_theme;

    #[test]
    fn il_fondo_si_tinge_appena() {
        let red = Tint { rgb: [0.8, 0.1, 0.1], strength: 1.0 };
        for theme in [Theme::Black, Theme::Paper, Theme::Night] {
            set_theme(theme);
            let g = ground();
            assert_eq!(tinted_ground(None), g, "{theme:?}: una pagina senza tinta, il fondo del tema");
            let tinted = tinted_ground(Some(red));
            let moved: Vec<f32> = (0..3).map(|i| tinted[i] - g[i]).collect();
            assert!(moved.iter().all(|d| d.abs() <= 0.16), "{theme:?}: appena: {moved:?}");
            assert!(moved.iter().any(|d| d.abs() >= 0.08), "{theme:?}: ma si vede: {moved:?}");
            assert!(moved[0] > moved[2], "{theme:?}: verso il rosso: {moved:?}");
            // conta il colore, non quanto e' chiaro: un rosso scuro tinge come uno acceso
            let dark_red = tinted_ground(Some(Tint { rgb: [0.4, 0.05, 0.05], ..red }));
            assert!((0..3).all(|i| (dark_red[i] - tinted[i]).abs() < 1e-5), "{theme:?}");
            let faint = tinted_ground(Some(Tint { strength: 0.25, ..red }));
            let far = |c: [f32; 3]| (0..3).map(|i| (c[i] - g[i]).abs()).sum::<f32>();
            assert!(far(faint) < far(tinted), "{theme:?}: poco colore, poca tinta");
        }
        set_theme(Theme::Black);
    }
}
