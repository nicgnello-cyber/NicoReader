//! Il catalogo delle app di NicoHub, quando se ne pubblica una: la sua voce
//! dal suo modello, con la versione e i file della sua Release (misura e
//! impronta li legge dai pacchetti), dentro al catalogo di prima. La logica
//! sta in nico-rilasci (`catalogo::publish`); qui i file.

use std::path::Path;

use nico_rilasci::catalogo::{Packed, publish};

/// Scrive in `catalogo` (che, se c'e', e' quello di prima) l'app di
/// `modello` alla `versione`, pubblicata con `tag`: i suoi pacchetti sono in
/// `cartella`.
pub fn scrivi(modello: &Path, versione: &str, tag: &str, cartella: &Path, catalogo: &Path) -> Result<(), String> {
    let modello = std::fs::read(modello).map_err(|e| format!("{}: {e}", modello.display()))?;
    let prima = match std::fs::read(catalogo) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", catalogo.display())),
    };
    let packed = &mut |asset: &str| {
        let file = cartella.join(asset);
        let (size, sha256) = nico_rilasci::fingerprint(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(Packed { size, sha256 })
    };
    let json = publish(prima.as_deref(), &modello, versione, tag, packed)?;
    std::fs::write(catalogo, json).map_err(|e| format!("{}: {e}", catalogo.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn il_catalogo_dai_pacchetti() {
        let dir = std::env::temp_dir().join(format!("strumenti-catalogo-{}", std::process::id()));
        let pacchetti = dir.join("pacchetti");
        std::fs::create_dir_all(&pacchetti).unwrap();
        let modello = dir.join("catalogo.json");
        std::fs::write(
            &modello,
            br#"{"id": "prova", "name": "Prova", "files": {"macos": {"asset": "P.dmg", "run": "P.app"}}}"#,
        )
        .unwrap();
        let catalogo = dir.join("app.json");
        assert!(scrivi(&modello, "1.0.0", "prova-v1.0.0", &pacchetti, &catalogo).is_err(), "manca il pacchetto");
        assert!(!catalogo.exists());
        std::fs::write(pacchetti.join("P.dmg"), b"dmg").unwrap();
        scrivi(&modello, "1.0.0", "prova-v1.0.0", &pacchetti, &catalogo).unwrap();
        // di nuovo, alla versione dopo: sostituisce la sua voce
        scrivi(&modello, "1.0.1", "prova-v1.0.1", &pacchetti, &catalogo).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&catalogo).unwrap()).unwrap();
        assert_eq!(json["apps"].as_array().unwrap().len(), 1);
        assert_eq!(json["apps"][0]["version"], "1.0.1");
        assert_eq!(json["apps"][0]["files"]["macos"]["size"], 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}
