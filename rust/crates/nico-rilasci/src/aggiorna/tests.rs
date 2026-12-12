use super::*;
use sha2::{Digest, Sha256};

const HUB: App = App { name: "NicoHub", exe: "nicohub" };

fn asset(name: &str, bytes: &[u8]) -> Asset {
    let sha256 = Sha256::digest(bytes).into();
    Asset { name: name.into(), url: format!("https://x/{name}"), size: bytes.len() as u64, sha256 }
}

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nico-aggiorna-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn come_si_installa() {
    let release = Release {
        assets: vec![
            asset("NicoHub-windows-x64-setup.exe", b"w"),
            asset("NicoHub-macos.dmg", b"m"),
            asset("NicoHub-linux-x64.tar.gz", b"l"),
        ],
        ..Release::default()
    };
    let root = temp("piano");
    // Windows: con il disinstallatore accanto si', dallo zip no
    let win = root.join("Programs/NicoHub");
    std::fs::create_dir_all(&win).unwrap();
    let exe = win.join("NicoHub.exe");
    assert_eq!(HUB.plan_for(&release, &exe, "NicoHub-windows-x64-setup.exe"), None, "lo zip");
    std::fs::write(win.join("unins000.exe"), b"").unwrap();
    assert!(matches!(HUB.plan_for(&release, &exe, "NicoHub-windows-x64-setup.exe"), Some(Plan::Windows { .. })));
    assert_eq!(HUB.plan_for(&release, &exe, "NicoHub-windows-arm64-setup.exe"), None, "file che manca");
    // macOS: dentro un .app
    let app = root.join("Applications/NicoHub.app/Contents/MacOS");
    std::fs::create_dir_all(&app).unwrap();
    let Some(Plan::Mac { bundle, .. }) = HUB.plan_for(&release, &app.join("nicohub"), "NicoHub-macos.dmg") else {
        panic!("doveva essere un .app")
    };
    assert_eq!(bundle, root.join("Applications/NicoHub.app"));
    assert_eq!(HUB.plan_for(&release, &root.join("bin/nicohub"), "NicoHub-macos.dmg"), None);
    // Linux: la cartella del tar.gz si', altrove no
    let tgz = root.join("NicoHub");
    std::fs::create_dir_all(&tgz).unwrap();
    let exe = tgz.join("nicohub");
    assert_eq!(HUB.plan_for(&release, &exe, "NicoHub-linux-x64.tar.gz"), None, "senza installa.sh");
    std::fs::write(tgz.join("installa.sh"), b"").unwrap();
    std::fs::write(tgz.join("nicoreader.desktop"), b"").unwrap();
    assert_eq!(HUB.plan_for(&release, &exe, "NicoHub-linux-x64.tar.gz"), None, "il .desktop di un'altra app");
    std::fs::write(tgz.join("nicohub.desktop"), b"").unwrap();
    assert_eq!(
        HUB.plan_for(&release, &exe, "NicoHub-linux-x64.tar.gz"),
        Some(Plan::Folder { asset: release.assets[2].clone(), dir: tgz })
    );
    // l'AppImage: dove si puo' scrivere accanto a lui
    let mut with_appimage = release.clone();
    with_appimage.assets.push(asset("NicoHub-linux-x64.AppImage", b"a"));
    let image = root.join("NicoHub-linux-x64.AppImage");
    assert_eq!(plan_appimage(&with_appimage, &image, "NicoHub-linux-x64.AppImage"), None, "il file non c'e'");
    std::fs::write(&image, b"vecchio").unwrap();
    assert_eq!(plan_appimage(&release, &image, "NicoHub-linux-x64.AppImage"), None, "la Release non ce l'ha");
    let Some(Plan::AppImage { file, .. }) = plan_appimage(&with_appimage, &image, "NicoHub-linux-x64.AppImage") else {
        panic!("doveva essere l'AppImage")
    };
    assert_eq!(file, image);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn l_appimage_si_sostituisce() {
    let root = temp("appimage");
    let (old, new) = (root.join("NicoHub.AppImage"), root.join("scaricato"));
    std::fs::write(&old, b"0.7.1").unwrap();
    std::fs::write(&new, b"0.7.2").unwrap();
    install_appimage(&new, &old).unwrap();
    assert_eq!(std::fs::read(&old).unwrap(), b"0.7.2");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&old).unwrap().permissions().mode() & 0o777, 0o755, "eseguibile");
    }
    assert!(!root.join(".NicoHub.AppImage.nuovo").exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn lo_scambio_delle_cartelle() {
    let root = temp("scambio");
    let (old, new) = (root.join("NicoHub"), root.join("nuova"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(old.join("v"), b"0.3").unwrap();
    std::fs::write(new.join("v"), b"0.4").unwrap();
    swap(&old, &new).unwrap();
    assert_eq!(std::fs::read(old.join("v")).unwrap(), b"0.4");
    assert!(!new.exists() && !root.join(".NicoHub.vecchio").exists());
    // la nuova che non c'e': la vecchia resta al suo posto
    assert!(swap(&old, &root.join("manca")).is_err());
    assert_eq!(std::fs::read(old.join("v")).unwrap(), b"0.4");
    let _ = std::fs::remove_dir_all(root);
}

/// La cartella del tar.gz: quella nuova prende il posto della vecchia, e se
/// nel tar.gz manca l'app la vecchia resta.
#[cfg(unix)]
#[test]
fn la_cartella_del_tar_gz() {
    let root = temp("cartella");
    let pack = root.join("pacchetto");
    std::fs::create_dir_all(pack.join("NicoHub")).unwrap();
    std::fs::write(pack.join("NicoHub/nicohub"), b"0.7.2").unwrap();
    let tgz = root.join("NicoHub-linux-x64.tar.gz");
    run(Command::new("tar").arg("-czf").arg(&tgz).arg("-C").arg(&pack).arg("NicoHub")).unwrap();
    let dir = root.join("installata");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("nicohub"), b"0.7.1").unwrap();
    HUB.install_folder(&tgz, &dir).unwrap();
    assert_eq!(std::fs::read(dir.join("nicohub")).unwrap(), b"0.7.2");
    assert!(!root.join(".installata.nuovo").exists());
    let other = App { name: "NicoHub", exe: "altro" };
    assert_eq!(other.install_folder(&tgz, &dir), Err(Failure::Missing));
    assert_eq!(std::fs::read(dir.join("nicohub")).unwrap(), b"0.7.2", "la vecchia resta");
    let _ = std::fs::remove_dir_all(root);
}

/// Dove non si sostituisce da se': il pacchetto si scarica nella cartella
/// Download (al posto di uno uguale di prima) e l'app resta aperta.
#[test]
fn il_pacchetto_nella_cartella_download() {
    let release = Release { assets: vec![asset("NicoHub-linux-x64.AppImage", b"a")], ..Release::default() };
    let root = temp("download");
    let dir = root.join("Download");
    let Some(plan) = save_plan(&release, "NicoHub-linux-x64.AppImage", &dir) else { panic!("c'e' il file") };
    assert!(!plan.replaces(), "l'app resta aperta");
    assert!(Plan::Windows { asset: release.assets[0].clone() }.replaces());
    assert_eq!(save_plan(&release, "NicoHub-macos.dmg", &dir), None, "file che manca: la pagina");
    // scaricato nella cartella temporanea, poi nella cartella Download
    let file = root.join("scaricato");
    std::fs::write(&file, b"0.7.3").unwrap();
    let saved = save(&file, &dir, "NicoHub-linux-x64.AppImage").unwrap();
    assert_eq!(saved, dir.join("NicoHub-linux-x64.AppImage"));
    assert_eq!(std::fs::read(&saved).unwrap(), b"0.7.3");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&saved).unwrap().permissions().mode() & 0o777, 0o755, "eseguibile");
    }
    // di nuovo: sostituisce quello di prima, senza lasciare niente a meta'
    std::fs::write(&file, b"0.7.4").unwrap();
    save(&file, &dir, "NicoHub-linux-x64.AppImage").unwrap();
    assert_eq!(std::fs::read(&saved).unwrap(), b"0.7.4");
    assert!(!dir.join(".NicoHub-linux-x64.AppImage.parziale").exists());
    assert!(save(&root.join("manca"), &dir, "x.dmg").is_err());
    let _ = std::fs::remove_dir_all(root);
}
