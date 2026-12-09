//! I volumi spostati o rinominati fuori dall'app (da Esplora file, dal
//! Finder, da un altro programma). Correzioni, tag e punti di lettura stanno
//! sotto il percorso del volume: senza questo modulo, spostato il file, per
//! l'app sarebbe un volume nuovo e quello che si sapeva di lui resterebbe
//! sotto il percorso vecchio.
//!
//! Per ogni volume di cui si ricorda qualcosa si tiene un'impronta: la
//! misura del file e un hash del suo inizio e della sua fine. Alla
//! scansione, un volume ricordato che non c'e' piu' e un volume nuovo con la
//! stessa impronta sono lo stesso volume, e cio' che si sapeva passa al
//! percorso nuovo. Se l'impronta e' di due volumi spariti, o di due nuovi
//! (copie identiche), non si indovina: si lascia com'e'.
//!
//! L'impronta si prende appena si ricorda qualcosa di un volume (un tag,
//! una correzione, la lettura: `remember`), non solo alla scansione: un
//! volume taggato e subito spostato si riconosce lo stesso. Uno sparito
//! senza impronta (spostato prima che l'app la prendesse) si riconosce dal
//! nome del file, se nella libreria c'e' un solo volume nuovo con quel nome
//! e nessun altro sparito si chiamava cosi'.
//!
//! Le impronte stanno in `impronte.json`, accanto ai progressi. Si legge
//! solo l'inizio e la fine di un file, e solo quando la sua impronta manca o
//! il file e' cambiato (misura o data diverse); un volume nuovo si legge
//! solo se ha la misura di uno sparito.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

/// Quanto si legge dall'inizio e dalla fine del file.
const SAMPLE: u64 = 64 * 1024;

/// L'impronta di un file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Print {
    pub size: u64,
    /// L'ultima modifica, in secondi dal 1970: se cambia, l'impronta si rifa'.
    pub modified: u64,
    pub hash: u64,
}

impl Print {
    /// Due impronte dello stesso contenuto (la data puo' cambiare spostando).
    fn same_content(&self, other: &Print) -> bool {
        self.size == other.size && self.hash == other.hash
    }
}

/// Misura e data di un file; `None` per una cartella, un volume di un
/// server, un file che non c'e'.
fn stat(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Some((meta.len(), modified))
}

/// L'impronta di un file: la misura e l'hash (FNV-1a, che non cambia fra
/// versioni di Rust) dei primi e degli ultimi 64 KB.
pub fn print_of(path: &Path) -> Option<Print> {
    let (size, modified) = stat(path)?;
    let mut file = File::open(path).ok()?;
    let mut hash = Fnv::default();
    hash.write(&size.to_le_bytes());
    let mut buf = vec![0; SAMPLE.min(size) as usize];
    file.read_exact(&mut buf).ok()?;
    hash.write(&buf);
    let tail = SAMPLE.min(size.saturating_sub(SAMPLE));
    if tail > 0 {
        file.seek(SeekFrom::End(-(tail as i64))).ok()?;
        buf.truncate(tail as usize);
        file.read_exact(&mut buf).ok()?;
        hash.write(&buf);
    }
    Some(Print { size, modified, hash: hash.0 })
}

/// FNV-1a a 64 bit.
struct Fnv(u64);

impl Default for Fnv {
    fn default() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// La chiave di un volume, come in correzioni e progressi.
fn key(path: &Path) -> String {
    crate::absolute(path).to_string_lossy().into_owned()
}

/// Le impronte dei volumi di cui si ricorda qualcosa.
pub struct Prints {
    /// `None`: solo in memoria (le prove).
    file: Option<PathBuf>,
    map: BTreeMap<String, Print>,
}

impl Prints {
    /// Un file che manca o non si legge: nessuna impronta (si rifanno).
    pub fn load(file: PathBuf) -> Prints {
        let map = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Prints { file: Some(file), map }
    }

    pub fn in_memory() -> Prints {
        Prints { file: None, map: BTreeMap::new() }
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        let json = serde_json::to_vec_pretty(&self.map).map_err(io::Error::other)?;
        crate::write_atomic(file, &json)
    }

    /// Prende l'impronta di questi volumi (a cui si e' appena dato un tag,
    /// una correzione, una lettura), se manca o il file e' cambiato.
    pub fn remember(&mut self, paths: &[PathBuf]) {
        let mut changed = false;
        for path in paths {
            let k = key(path);
            let Some((size, modified)) = stat(path) else { continue };
            if self.map.get(&k).is_some_and(|p| p.size == size && p.modified == modified) {
                continue;
            }
            if let Some(print) = print_of(path) {
                self.map.insert(k, print);
                changed = true;
            }
        }
        if changed {
            let _ = self.save();
        }
    }

    /// Dopo una scansione: `known` sono le chiavi dei volumi di cui si
    /// ricorda qualcosa (correzioni, tag, letture), `found` i volumi trovati
    /// adesso nella libreria. Tiene aggiornate le impronte e restituisce i
    /// volumi riconosciuti come spostati: (dove erano, dove sono adesso).
    /// L'impronta del percorso vecchio resta finche' lui e' fra i ricordati:
    /// se i dati non passano (la scansione e' scartata), alla prossima lo si
    /// riconosce di nuovo.
    pub fn relink(&mut self, known: &BTreeSet<String>, found: &[PathBuf]) -> Vec<(PathBuf, PathBuf)> {
        let found: HashMap<String, &PathBuf> = found.iter().map(|p| (key(p), p)).collect();
        let mut changed = false;
        // l'impronta di ogni volume ricordato che c'e', se manca o il file e' cambiato
        for k in known {
            let Some(path) = found.get(k) else { continue };
            let Some((size, modified)) = stat(path) else { continue };
            let fresh = self.map.get(k).is_some_and(|p| p.size == size && p.modified == modified);
            if !fresh && let Some(print) = print_of(path) {
                self.map.insert(k.clone(), print);
                changed = true;
            }
        }
        let moves = self.match_moved(known, &found);
        // le impronte di chi non si ricorda piu' niente se ne vanno
        let before = self.map.len();
        self.map.retain(|k, _| known.contains(k));
        changed |= self.map.len() != before;
        if changed {
            let _ = self.save();
        }
        moves
    }

    /// Gli spariti (ricordati, non trovati, non piu' su disco) e i nuovi
    /// (trovati, senza niente di ricordato), uno a uno: con la stessa
    /// impronta, o (per uno sparito senza impronta) con lo stesso nome.
    fn match_moved(&self, known: &BTreeSet<String>, found: &HashMap<String, &PathBuf>) -> Vec<(PathBuf, PathBuf)> {
        // i volumi di un server non si spostano su disco: non sono mai spariti
        let gone: Vec<(&String, Option<&Print>)> = known
            .iter()
            .map(|k| (k, Path::new(k.as_str())))
            .filter(|(k, p)| !found.contains_key(*k) && !crate::remote::is_remote(p) && !p.exists())
            .map(|(k, _)| (k, self.map.get(k)))
            .collect();
        if gone.is_empty() {
            return Vec::new();
        }
        let fresh: Vec<&PathBuf> = found.iter().filter(|(k, _)| !known.contains(*k)).map(|(_, p)| *p).collect();
        // dei nuovi si legge solo chi ha la misura di uno sparito
        let sizes: HashSet<u64> = gone.iter().filter_map(|(_, p)| p.map(|p| p.size)).collect();
        let printed: Vec<(&PathBuf, Print)> = fresh
            .iter()
            .filter(|p| stat(p).is_some_and(|(size, _)| sizes.contains(&size)))
            .filter_map(|p| print_of(p).map(|print| (*p, print)))
            .collect();
        let mut moves = Vec::new();
        let mut taken: HashSet<&PathBuf> = HashSet::new();
        for (old, print) in gone.iter().filter_map(|(k, p)| p.map(|p| (k, p))) {
            let twins = gone.iter().filter(|(_, p)| p.is_some_and(|p| p.same_content(print))).count();
            let mut news = printed.iter().filter(|(_, p)| p.same_content(print));
            if let (1, Some((new, _)), None) = (twins, news.next(), news.next()) {
                moves.push((PathBuf::from(old.as_str()), (*new).clone()));
                taken.insert(*new);
            }
        }
        // senza impronta: il nome del file, se non c'e' dubbio
        let name = |p: &Path| p.file_name().map(|n| n.to_os_string());
        let unprinted: Vec<&String> = gone.iter().filter(|(_, p)| p.is_none()).map(|(k, _)| *k).collect();
        for old in &unprinted {
            let wanted = name(Path::new(old.as_str()));
            let twins = unprinted.iter().filter(|k| name(Path::new(k.as_str())) == wanted).count();
            let mut news = fresh.iter().filter(|p| !taken.contains(*p) && name(p) == wanted);
            if let (1, Some(new), None) = (twins, news.next(), news.next()) {
                moves.push((PathBuf::from(old.as_str()), (*new).clone()));
                taken.insert(*new);
            }
        }
        moves.sort();
        moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fumetto-spostati-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Un volume finto: `len` byte diversi da quelli di `seed`.
    fn volume(path: &Path, seed: u8, len: usize) {
        let bytes: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect();
        std::fs::write(path, bytes).unwrap();
    }

    fn known(paths: &[&Path]) -> BTreeSet<String> {
        paths.iter().map(|p| key(p)).collect()
    }

    #[test]
    fn un_volume_spostato_si_riconosce() {
        let d = dir("uno");
        let (old, new) = (d.join("X-Men 141.cbz"), d.join("serie").join("Uncanny X-Men 141.cbz"));
        volume(&old, 1, 300_000);
        volume(&d.join("altro.cbz"), 2, 300_000);
        let mut prints = Prints::load(d.join("impronte.json"));
        let known = known(&[&old]);
        assert!(prints.relink(&known, &[old.clone(), d.join("altro.cbz")]).is_empty(), "niente di spostato");
        assert!(Prints::load(d.join("impronte.json")).map.contains_key(&key(&old)), "l'impronta e' salvata");
        // spostato e rinominato: lui, non l'altro della stessa misura
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::rename(&old, &new).unwrap();
        let moves = prints.relink(&known, &[new.clone(), d.join("altro.cbz")]);
        assert_eq!(moves, [(PathBuf::from(key(&old)), new.clone())]);
        // finche' i dati non passano, lo si riconosce di nuovo
        assert_eq!(prints.relink(&known, &[new.clone(), d.join("altro.cbz")]), moves);
        // passati: l'impronta e' del percorso nuovo, la vecchia se ne va
        let after = self::known(&[&new]);
        assert!(prints.relink(&after, &[new.clone(), d.join("altro.cbz")]).is_empty());
        assert!(prints.map.contains_key(&key(&new)) && !prints.map.contains_key(&key(&old)));
    }

    #[test]
    fn copie_identiche_non_si_indovinano() {
        let d = dir("copie");
        let (a, b) = (d.join("a.cbz"), d.join("b.cbz"));
        volume(&a, 7, 200_000);
        volume(&b, 7, 200_000);
        let mut prints = Prints::in_memory();
        let both = known(&[&a, &b]);
        prints.relink(&both, &[a.clone(), b.clone()]);
        // spariti tutti e due, arriva una copia: di chi e'?
        let c = d.join("c.cbz");
        std::fs::rename(&a, &c).unwrap();
        std::fs::remove_file(&b).unwrap();
        assert!(prints.relink(&both, std::slice::from_ref(&c)).is_empty());
        // uno sparito, due copie nuove: neanche
        let d2 = dir("copie-due");
        let (x, y, z) = (d2.join("x.cbz"), d2.join("y.cbz"), d2.join("z.cbz"));
        volume(&x, 9, 100_000);
        let mut prints = Prints::in_memory();
        let only_x = known(&[&x]);
        prints.relink(&only_x, std::slice::from_ref(&x));
        std::fs::copy(&x, &y).unwrap();
        std::fs::rename(&x, &z).unwrap();
        assert!(prints.relink(&only_x, &[y, z]).is_empty());
    }

    #[test]
    fn un_file_cambiato_rifa_l_impronta_e_le_vecchie_se_ne_vanno() {
        let d = dir("cambiato");
        let (a, b) = (d.join("a.cbz"), d.join("b.cbz"));
        volume(&a, 3, 150_000);
        volume(&b, 4, 150_000);
        let mut prints = Prints::in_memory();
        prints.relink(&known(&[&a, &b]), &[a.clone(), b.clone()]);
        let first = prints.map[&key(&a)];
        // riscritto con altro dentro (un'altra scheda, un'altra misura)
        volume(&a, 5, 160_000);
        prints.relink(&known(&[&a]), &[a.clone(), b.clone()]);
        assert_ne!(prints.map[&key(&a)], first, "rifatta");
        assert!(!prints.map.contains_key(&key(&b)), "di b non si ricorda piu' niente");
        // un file piccolo, piu' corto del pezzo che si legge
        let small = d.join("piccolo.cbz");
        volume(&small, 6, 1000);
        assert!(print_of(&small).is_some_and(|p| p.size == 1000));
        assert!(print_of(&d).is_none(), "una cartella non ha impronta");
    }

    /// Tutto il giro, come nell'app: un tag, la scansione, il volume
    /// spostato in un'altra cartella della libreria, la scansione dopo.
    #[test]
    fn i_tag_seguono_un_volume_spostato_fra_le_cartelle() {
        use crate::edits::{Edits, VolumeEdit};
        use crate::library::{Group, GroupKind, scan};
        let d = dir("giro");
        let lib = d.join("libreria");
        let (old, new) = (lib.join("Serie A").join("Volume 1.cbz"), lib.join("Serie B").join("Volume 1.cbz"));
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        volume(&old, 11, 90_000);
        let roots = vec![lib.clone()];
        let paths = |entries: &[crate::library::Entry]| entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>();
        let mut edits = Edits::in_memory();
        let tag = Group::new(GroupKind::Tag, "preferiti", None);
        let first = scan(&roots);
        assert_eq!(first.len(), 1, "il volume e' nella libreria");
        edits.set(&first[0].path, VolumeEdit { tags: vec![tag.clone()], ..VolumeEdit::default() }).unwrap();
        let mut prints = Prints::in_memory();
        let known = |edits: &Edits| edits.keys().cloned().collect::<BTreeSet<_>>();
        assert!(prints.relink(&known(&edits), &paths(&first)).is_empty());
        std::fs::rename(&old, &new).unwrap();
        let mut second = scan(&roots);
        let moves = prints.relink(&known(&edits), &paths(&second));
        assert_eq!(moves.len(), 1, "riconosciuto");
        edits.moved(&moves).unwrap();
        edits.apply(&mut second);
        assert!(second[0].groups.iter().any(|g| g.same(&tag)), "il tag e' rimasto: {:?}", second[0].groups);
    }

    /// Spostato prima che si prendesse l'impronta: lo si riconosce dal nome,
    /// se non c'e' dubbio. Con `remember`, anche se lo si rinomina.
    #[test]
    fn senza_impronta_conta_il_nome_e_remember_la_prende_subito() {
        let d = dir("nome");
        let (old, new) = (d.join("A").join("Dylan 12.cbz"), d.join("B").join("Dylan 12.cbz"));
        for p in [&old, &new] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        volume(&old, 21, 50_000);
        let known = known(&[&old]);
        std::fs::rename(&old, &new).unwrap();
        let mut prints = Prints::in_memory();
        assert_eq!(prints.relink(&known, std::slice::from_ref(&new)), [(PathBuf::from(key(&old)), new.clone())]);
        // due nuovi con quel nome (in due cartelle): non si indovina
        let other = d.join("C").join("Dylan 12.cbz");
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        volume(&other, 22, 50_000);
        assert!(prints.relink(&known, &[new.clone(), other.clone()]).is_empty());
        // con l'impronta presa al tag, anche rinominato
        let tagged = d.join("A").join("Zagor 3.cbz");
        volume(&tagged, 23, 70_000);
        prints.remember(std::slice::from_ref(&tagged));
        let renamed = d.join("B").join("Zagor - Il ritorno.cbz");
        std::fs::rename(&tagged, &renamed).unwrap();
        let known = self::known(&[&tagged]);
        assert_eq!(prints.relink(&known, std::slice::from_ref(&renamed)), [(PathBuf::from(key(&tagged)), renamed)]);
    }

    /// Un volume di un server non e' mai "sparito": il suo nome non si
    /// confronta con quelli dei file nuovi.
    #[test]
    fn i_volumi_dei_server_non_spariscono() {
        let d = dir("server");
        // lo stesso nome del file: senza la regola, lo si "ritroverebbe" dal nome
        let local = d.join("Porto v01.cbz");
        volume(&local, 31, 10_000);
        let remote = "http://casa:25600/opds/libri/Porto v01.cbz";
        let known: BTreeSet<String> = [remote.to_owned()].into();
        assert!(Prints::in_memory().relink(&known, std::slice::from_ref(&local)).is_empty());
    }
}
