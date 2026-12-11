//! Scrivere il catalogo delle app, quando se ne pubblica una (lo fa la CI con
//! `fumetto-strumenti catalogo`; lo legge NicoHub, in
//! crates/nicohub/src/catalogo.rs).
//!
//! Ogni app ha il suo modello, crates/<app>/catalogo.json: id, nome, due
//! parole per dire cos'e', icona, e per ogni sistema il file da scaricare e
//! cosa avviare. Pubblicandola, la sua voce nel catalogo diventa il modello
//! con la versione, e per ogni file da dove si scarica (la sua Release), la
//! misura e l'impronta SHA-256. Le voci delle altre app restano come sono.

use serde_json::{Map, Value, json};

use crate::DOWNLOADS;

/// Un file pubblicato: la sua misura e la sua impronta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packed {
    pub size: u64,
    pub sha256: [u8; 32],
}

/// Il catalogo `old` (senza, uno vuoto) con l'app di `model` alla `version`,
/// pubblicata con il tag `tag`; `packed` dice misura e impronta di ogni suo
/// file. Se l'app c'era, la sua voce si sostituisce al suo posto; se no va
/// in fondo.
pub fn publish(
    old: Option<&[u8]>, model: &[u8], version: &str, tag: &str, packed: &mut dyn FnMut(&str) -> Result<Packed, String>,
) -> Result<Vec<u8>, String> {
    if crate::version_of(tag) != Some(version) {
        return Err(format!("il tag {tag} non e' della versione {version}"));
    }
    let mut catalog: Value = match old {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|e| format!("il catalogo di prima: {e}"))?,
        None => json!({ "apps": [] }),
    };
    let apps = catalog["apps"].as_array_mut().ok_or("il catalogo di prima non ha \"apps\"")?;
    let entry = entry(model, version, tag, packed)?;
    match apps.iter_mut().find(|a| a["id"] == entry["id"]) {
        Some(app) => *app = entry,
        None => apps.push(entry),
    }
    let mut bytes = serde_json::to_vec_pretty(&catalog).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// La voce dell'app nel catalogo, dal suo modello.
fn entry(
    model: &[u8], version: &str, tag: &str, packed: &mut dyn FnMut(&str) -> Result<Packed, String>,
) -> Result<Value, String> {
    let mut app: Map<String, Value> = serde_json::from_slice(model).map_err(|e| format!("il modello: {e}"))?;
    if !app.get("id").is_some_and(Value::is_string) {
        return Err("il modello non ha \"id\"".into());
    }
    app.insert("version".into(), version.into());
    let files = app.get_mut("files").and_then(Value::as_object_mut).ok_or("il modello non ha \"files\"")?;
    if files.is_empty() {
        return Err("il modello non ha file".into());
    }
    for (system, file) in files.iter_mut() {
        let file = file.as_object_mut().ok_or_else(|| format!("{system}: non e' un oggetto"))?;
        let asset = file.get("asset").and_then(Value::as_str).ok_or_else(|| format!("{system}: manca \"asset\""))?;
        let url = format!("{DOWNLOADS}{tag}/{asset}");
        let Packed { size, sha256 } = packed(asset)?;
        let hex: String = sha256.iter().map(|b| format!("{b:02x}")).collect();
        file.insert("url".into(), url.into());
        file.insert("size".into(), size.into());
        file.insert("sha256".into(), hex.into());
    }
    Ok(Value::Object(app))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &[u8] = br#"{"id": "nicoreader", "name": "NicoReader", "icon": "libreria",
        "description": {"it": "Fumetti", "en": "Comics"},
        "files": {"linux-x64": {"asset": "NicoReader-linux-x64.tar.gz", "run": "NicoReader/nicoreader"},
                  "macos": {"asset": "NicoReader-macos.dmg", "run": "NicoReader.app"}}}"#;

    fn packed(asset: &str) -> Result<Packed, String> {
        Ok(Packed { size: asset.len() as u64, sha256: [0xab; 32] })
    }

    fn read(bytes: &[u8]) -> Value {
        serde_json::from_slice(bytes).unwrap()
    }

    #[test]
    fn la_voce_di_un_app() {
        let out = read(&publish(None, MODEL, "0.7.2", "nicoreader-v0.7.2", &mut packed).unwrap());
        let app = &out["apps"][0];
        assert_eq!(out["apps"].as_array().unwrap().len(), 1);
        assert_eq!(
            (&app["id"], &app["version"], &app["icon"]),
            (&json!("nicoreader"), &json!("0.7.2"), &json!("libreria"))
        );
        let linux = &app["files"]["linux-x64"];
        assert_eq!(linux["url"], format!("{DOWNLOADS}nicoreader-v0.7.2/NicoReader-linux-x64.tar.gz"));
        assert_eq!(linux["size"], "NicoReader-linux-x64.tar.gz".len());
        assert_eq!(linux["sha256"], "ab".repeat(32));
        assert_eq!(linux["run"], "NicoReader/nicoreader");
    }

    #[test]
    fn le_altre_app_restano_come_sono() {
        let old = br#"{"apps": [{"id": "lettore-video", "version": "1.0"},
                                 {"id": "nicoreader", "version": "0.7.1"},
                                 {"id": "altra", "version": "2.0"}]}"#;
        let out = read(&publish(Some(old), MODEL, "0.7.2", "nicoreader-v0.7.2", &mut packed).unwrap());
        let apps = out["apps"].as_array().unwrap();
        let ids: Vec<&str> = apps.iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["lettore-video", "nicoreader", "altra"], "al suo posto");
        assert_eq!(apps[1]["version"], "0.7.2");
        assert_eq!((&apps[0]["version"], &apps[2]["version"]), (&json!("1.0"), &json!("2.0")));
        // un'app nuova va in fondo
        let other = br#"{"id": "nuova", "name": "Nuova", "files": {"macos": {"asset": "N.dmg", "run": "N.app"}}}"#;
        let out = read(&publish(Some(old), other, "1.0.0", "nuova-v1.0.0", &mut packed).unwrap());
        assert_eq!(out["apps"][3]["id"], "nuova");
    }

    #[test]
    fn cio_che_non_va_si_ferma() {
        let publish = |old: Option<&[u8]>, model: &[u8], version, tag| publish(old, model, version, tag, &mut packed);
        assert!(publish(None, MODEL, "0.7.2", "nicoreader-v0.7.1").is_err(), "tag di un'altra versione");
        assert!(publish(None, MODEL, "0.7.2", "catalogo").is_err());
        assert!(publish(Some(b"{}"), MODEL, "0.7.2", "v0.7.2").is_err(), "il catalogo di prima senza app");
        assert!(publish(Some(b"<html>"), MODEL, "0.7.2", "v0.7.2").is_err(), "non si butta via cio' che c'era");
        assert!(publish(None, br#"{"name": "x", "files": {"macos": {"asset": "a"}}}"#, "1.0", "v1.0").is_err());
        assert!(publish(None, br#"{"id": "x", "files": {}}"#, "1.0", "v1.0").is_err());
        assert!(publish(None, br#"{"id": "x", "files": {"macos": {"run": "a"}}}"#, "1.0", "v1.0").is_err());
        let missing = super::publish(None, MODEL, "0.7.2", "v0.7.2", &mut |a| Err(format!("manca {a}")));
        assert_eq!(missing, Err("manca NicoReader-linux-x64.tar.gz".into()));
    }
}
