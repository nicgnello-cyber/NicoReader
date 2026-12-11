use super::*;

const VIEW: (f32, f32) = (1920.0, 1080.0);

fn open(tab: Tab) -> (Prefs, Settings, Keymap) {
    (Prefs::open(tab), Settings::default(), Keymap::default())
}

#[test]
fn trascinare_la_luminosita() {
    let (mut p, st, km) = open(Tab::Image);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    let top = p.tops(&rows, &g)[0];
    let (tx, tw, ty) = g.track(top);
    // tre quarti della pista: +50
    assert_eq!(
        p.press(&View::of(&st, &km), VIEW, 1.0, tx + tw * 0.75, ty),
        Handled::Yes(Some(Command::Pref(Pref::Brightness(50))))
    );
    assert_eq!(
        p.drag(&View::of(&st, &km), VIEW, 1.0, tx - 100.0),
        Handled::Yes(Some(Command::Pref(Pref::Brightness(-100)))),
        "oltre il bordo: il minimo"
    );
    assert_eq!(p.click(&View::of(&st, &km), VIEW, 1.0, tx, ty), Handled::Yes(None), "rilasciando non cambia altro");
}

#[test]
fn l_avviso_delle_versioni_nuove_si_spegne() {
    let (p, mut st, km) = open(Tab::Reading);
    let toggle = |p: &Prefs, st: &Settings| {
        p.rows(&View::of(st, &km)).into_iter().find_map(|r| match r {
            Row::Toggle { on, pref: pref @ Pref::CheckUpdates(_), .. } => Some((on, pref)),
            _ => None,
        })
    };
    assert_eq!(toggle(&p, &st), Some((true, Pref::CheckUpdates(false))), "acceso di serie");
    st.check_updates = false;
    assert_eq!(toggle(&p, &st), Some((false, Pref::CheckUpdates(true))));
}

#[test]
fn l_ultimo_volume_non_si_riapre_di_serie() {
    let (p, mut st, km) = open(Tab::Reading);
    let toggle = |p: &Prefs, st: &Settings| {
        p.rows(&View::of(st, &km)).into_iter().find_map(|r| match r {
            Row::Toggle { on, pref: pref @ Pref::ResumeLast(_), .. } => Some((on, pref)),
            _ => None,
        })
    };
    assert_eq!(toggle(&p, &st), Some((false, Pref::ResumeLast(true))), "spento di serie");
    st.resume_last = true;
    assert_eq!(toggle(&p, &st), Some((true, Pref::ResumeLast(false))));
}

#[test]
fn con_la_tastiera() {
    let (mut p, st, km) = open(Tab::Image);
    p.key(Key::Down, &View::of(&st, &km), VIEW, 1.0); // luminosita'
    assert_eq!(
        p.key(Key::Right, &View::of(&st, &km), VIEW, 1.0),
        Handled::Yes(Some(Command::Pref(Pref::Brightness(5))))
    );
    p.key(Key::PageDown, &View::of(&st, &km), VIEW, 1.0); // Lettura
    p.key(Key::Down, &View::of(&st, &km), VIEW, 1.0); // il tema
    p.key(Key::Down, &View::of(&st, &km), VIEW, 1.0); // la grandezza dell'interfaccia
    p.key(Key::Down, &View::of(&st, &km), VIEW, 1.0); // il fondo del colore della pagina
    p.key(Key::Down, &View::of(&st, &km), VIEW, 1.0); // webtoon, acceso di serie
    assert_eq!(
        p.key(Key::Enter, &View::of(&st, &km), VIEW, 1.0),
        Handled::Yes(Some(Command::Pref(Pref::Webtoon(false))))
    );
    assert_eq!(
        p.key(Key::Escape, &View::of(&st, &km), VIEW, 1.0),
        Handled::Yes(Some(Command::Act(Action::ToggleSettings)))
    );
}

#[test]
fn un_tasto_nuovo_per_un_comando() {
    let (mut p, st, km) = open(Tab::Keys);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    let i = rows.iter().position(|r| matches!(r, Row::Key { bind: Bind::Lens, .. })).unwrap();
    let top = p.tops(&rows, &g)[i];
    p.click(&View::of(&st, &km), VIEW, 1.0, g.x + 60.0, top + 10.0);
    assert_eq!(p.capturing(), Some(Bind::Lens));
    let k = Combo::parse("Z").unwrap();
    assert_eq!(p.captured(Some(k.clone())), Some(Command::Pref(Pref::Bind(Bind::Lens, k))));
    assert_eq!(p.capturing(), None);
}

#[test]
fn la_presentazione_a_passi() {
    let (mut p, st, km) = open(Tab::Reading);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    let i = rows.iter().position(|r| matches!(r, Row::Stepper { .. })).unwrap();
    let top = p.tops(&rows, &g)[i];
    let right = g.x + g.w - g.pad;
    assert_eq!(
        p.click(&View::of(&st, &km), VIEW, 1.0, right - 10.0, top + 20.0),
        Handled::Yes(Some(Command::Pref(Pref::Slideshow(6))))
    );
    assert_eq!(
        p.click(&View::of(&st, &km), VIEW, 1.0, right - 95.0, top + 20.0),
        Handled::Yes(Some(Command::Pref(Pref::Slideshow(4))))
    );
}

#[test]
fn i_tasti_scorrono() {
    let (mut p, st, km) = open(Tab::Keys);
    p.wheel(&View::of(&st, &km), VIEW, 1.0, 99_999.0);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    let last = *p.tops(&rows, &g).last().unwrap();
    assert!(last < VIEW.1 && last > VIEW.1 - 200.0, "in fondo si vede l'ultima riga: {last}");
}

#[test]
fn le_regolazioni_solo_per_un_volume() {
    let (p, st, km) = open(Tab::Image);
    // senza volume aperto l'interruttore non c'e'
    let toggle = |v: &View| {
        p.rows(v).into_iter().find_map(|r| match r {
            Row::Toggle { on, pref: pref @ Pref::VolumeImage(_), .. } => Some((on, pref)),
            _ => None,
        })
    };
    assert_eq!(toggle(&View::of(&st, &km)), None);
    // con un volume: spento, e lo si accende
    let general = View { volume: Some(false), ..View::of(&st, &km) };
    assert_eq!(toggle(&general), Some((false, Pref::VolumeImage(true))));
    // acceso, le regolazioni sono quelle del volume
    let mine = View { volume: Some(true), image: [30, -10, 5], ..View::of(&st, &km) };
    assert_eq!(toggle(&mine), Some((true, Pref::VolumeImage(false))));
    assert_eq!(Slider::Brightness.value(&mine), 30.0);
    assert_eq!(Slider::Contrast.value(&mine), -10.0);
}

#[test]
fn il_tema_si_sceglie_dai_campioni() {
    let (mut p, mut st, km) = open(Tab::Reading);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    assert!(matches!(rows[0], Row::Themes { current: Theme::Black }), "in cima alla lettura, il nero di serie");
    let swatches = g.swatches(p.tops(&rows, &g)[0]);
    // un clic sul terzo campione: Carta
    let [x, y, w, h] = swatches[2];
    assert_eq!(
        p.click(&View::of(&st, &km), VIEW, 1.0, x + w / 2.0, y + h / 2.0),
        Handled::Yes(Some(Command::Pref(Pref::Theme(Theme::Paper))))
    );
    // da tastiera: la riga e' scelta, le frecce passano al tema accanto (non oltre l'ultimo)
    st.theme = Theme::Paper;
    let v = View::of(&st, &km);
    assert_eq!(p.key(Key::Right, &v, VIEW, 1.0), Handled::Yes(Some(Command::Pref(Pref::Theme(Theme::Neon)))));
    assert_eq!(p.key(Key::Left, &v, VIEW, 1.0), Handled::Yes(Some(Command::Pref(Pref::Theme(Theme::Graphite)))));
    st.theme = Theme::Signal;
    assert_eq!(p.key(Key::Right, &View::of(&st, &km), VIEW, 1.0), Handled::Yes(None));
    // i campioni stanno nel foglio, uno accanto all'altro
    assert!(swatches.windows(2).all(|p| p[0][0] + p[0][2] < p[1][0]));
    assert!(swatches[SHOWN - 1][0] + swatches[SHOWN - 1][2] <= g.x + g.w - g.pad + 0.5);
}

#[test]
fn la_barra_scorre_i_temi() {
    let (mut p, mut st, km) = open(Tab::Reading);
    let g = Geo::new(VIEW, 1.0);
    let top = p.tops(&p.rows(&View::of(&st, &km)), &g)[0];
    let swatch = |p: &mut Prefs, st: &Settings, k: usize| {
        let [x, y, w, h] = g.swatches(top)[k];
        p.click(&View::of(st, &km), VIEW, 1.0, x + w / 2.0, y + h / 2.0)
    };
    // si apre con il tema scelto a schermo
    assert_eq!(p.first_theme(Theme::Black), 0);
    assert_eq!(p.first_theme(Theme::Night), 3, "quanto basta: Notte a destra");
    assert_eq!(p.first_theme(Theme::Signal), LAST_FIRST);

    // la maniglia, presa e portata oltre la fine della pista: in fondo
    let [tx, tw, ty, th] = g.theme_track(top);
    let (mx, mw) = g.theme_thumb(top, 0);
    assert_eq!((mx, mw), (tx, (tw * SHOWN as f32 / Theme::ALL.len() as f32).round()));
    let v = View::of(&st, &km);
    assert_eq!(p.press(&v, VIEW, 1.0, mx + 10.0, ty + th / 2.0), Handled::Yes(None));
    assert_eq!(p.first_theme(st.theme), 0, "presa senza spostarla non scorre");
    assert_eq!(p.drag(&v, VIEW, 1.0, tx + tw + 200.0), Handled::Yes(None));
    assert_eq!(p.first_theme(st.theme), LAST_FIRST);
    assert_eq!(p.click(&v, VIEW, 1.0, tx + tw, ty), Handled::Yes(None), "lasciandola non si sceglie niente");
    // ora il primo campione e' Notte
    assert_eq!(swatch(&mut p, &st, 0), Handled::Yes(Some(Command::Pref(Pref::Theme(Theme::Night)))));

    // un clic sulla pista porta li' il centro della maniglia
    let each = tw / Theme::ALL.len() as f32;
    p.press(&v, VIEW, 1.0, tx + 3.0 * each, ty + th / 2.0);
    p.click(&v, VIEW, 1.0, tx + 3.0 * each, ty + th / 2.0);
    assert_eq!(p.first_theme(st.theme), 1, "centro sul quarto tratto: dal secondo tema");
    assert_eq!(g.theme_thumb(top, 1).0, (tx + each).round());

    // le frecce (la riga e' scelta dal clic sul campione) scorrono quanto
    // basta per vedere il tema nuovo
    st.theme = Theme::Sakura; // fuori, a destra
    assert_eq!(
        p.key(Key::Right, &View::of(&st, &km), VIEW, 1.0),
        Handled::Yes(Some(Command::Pref(Pref::Theme(Theme::Night))))
    );
    assert_eq!(p.first_theme(st.theme), 3);
    st.theme = Theme::Neon; // a sinistra, dal quarto
    p.key(Key::Left, &View::of(&st, &km), VIEW, 1.0);
    assert_eq!(p.first_theme(st.theme), 2, "Carta a sinistra");
}

#[test]
fn la_grandezza_dell_interfaccia_si_sceglie() {
    let (mut p, mut st, km) = open(Tab::Reading);
    let g = Geo::new(VIEW, 1.0);
    let rows = p.rows(&View::of(&st, &km));
    let i = rows.iter().position(|r| matches!(r, Row::Choice { .. })).unwrap();
    let Row::Choice { options, chosen, .. } = &rows[i] else { unreachable!() };
    assert_eq!((options.join(" "), *chosen), ("90% 100% 115% 130%".to_owned(), 1), "di serie il 100%");
    let boxes = g.options(p.tops(&rows, &g)[i], options.len());
    assert!(boxes.windows(2).all(|b| b[0][0] + b[0][2] < b[1][0]), "una accanto all'altra");
    assert!(boxes[3][0] + boxes[3][2] <= g.x + g.w - g.pad + 0.5, "nel foglio");
    // un clic sulla quarta: 130%; su quella gia' scelta, niente
    let click = |p: &mut Prefs, st: &Settings, k: usize| {
        let [x, y, w, h] = boxes[k];
        p.click(&View::of(st, &km), VIEW, 1.0, x + w / 2.0, y + h / 2.0)
    };
    assert_eq!(click(&mut p, &st, 3), Handled::Yes(Some(Command::Pref(Pref::UiSize(130)))));
    assert_eq!(click(&mut p, &st, 1), Handled::Yes(None));
    // da tastiera (la riga e' scelta dal clic): le frecce, non oltre i bordi
    st.ui_size = 130;
    let v = View::of(&st, &km);
    assert_eq!(p.key(Key::Left, &v, VIEW, 1.0), Handled::Yes(Some(Command::Pref(Pref::UiSize(115)))));
    assert_eq!(p.key(Key::Right, &v, VIEW, 1.0), Handled::Yes(None));
}

#[test]
fn il_fondo_del_colore_della_pagina() {
    let (p, mut st, km) = open(Tab::Reading);
    let toggle = |st: &Settings| {
        p.rows(&View::of(st, &km)).into_iter().find_map(|r| match r {
            Row::Toggle { on, pref: pref @ Pref::Ambient(_), .. } => Some((on, pref)),
            _ => None,
        })
    };
    assert_eq!(toggle(&st), Some((false, Pref::Ambient(true))), "spento di serie");
    st.ambient = true;
    assert_eq!(toggle(&st), Some((true, Pref::Ambient(false))));
}
