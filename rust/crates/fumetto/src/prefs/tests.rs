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
    assert_eq!(p.press(&View::of(&st, &km), VIEW, 1.0, tx + tw * 0.75, ty), Some(Command::Pref(Pref::Brightness(50))));
    assert_eq!(
        p.drag(&View::of(&st, &km), VIEW, 1.0, tx - 100.0),
        Some(Command::Pref(Pref::Brightness(-100))),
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
    st.theme = Theme::Neon;
    assert_eq!(p.key(Key::Right, &View::of(&st, &km), VIEW, 1.0), Handled::Yes(None));
    // i campioni stanno nel foglio, uno accanto all'altro
    assert!(swatches.windows(2).all(|p| p[0][0] + p[0][2] < p[1][0]));
    assert!(swatches[3][0] + swatches[3][2] <= g.x + g.w - g.pad + 0.5);
}
