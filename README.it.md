# NicoReader

*[English](README.md) · Italiano*

Un lettore di fumetti, manga e webtoon: la galleria nera, dove esiste solo la
tavola. Le pagine si rimpiccioliscono in luce lineare (i retini restano del
loro tono, senza moiré), si girano in un millisecondo e si riaprono dove le si
era lasciate.

Legge cartelle, CBZ/ZIP, CBR/RAR (anche solidi), CB7/7Z, CBT/TAR, PDF ed EPUB
(quelli fatti di immagini: manga e fumetti); pagine
JPEG, PNG, WebP, GIF, BMP, AVIF e JPEG XL. Ha la libreria con le serie
(prese dalla ComicInfo.xml quando il volume ce l'ha: i manga si aprono anche
da destra a sinistra da soli) e i tag (personaggi, autori, categorie... da
aggiungere anche mentre si legge), miniature, segnalibri, doppia pagina, nastro per i webtoon (riconosciuti da
soli), zoom, lente, luminosità/contrasto/gamma, tasti personalizzabili,
dieci temi (da Nero e Carta a Seppia, Notte e Segnale, ad alto contrasto), l'interfaccia più grande o
più piccola, il fondo che prende il colore della pagina (tutto in Impostazioni → Lettura), e un
ingrandimento AI facoltativo (Real-ESRGAN, sulla scheda video, senza niente
da scaricare). La libreria può mostrare anche i volumi di un server Komga o
Kavita, letti pagina per pagina senza scaricarli. In
italiano e in inglese.

## Scarica

NicoReader si installa e si aggiorna da **NicoHub**, che tiene le app Nico in
un posto solo. NicoHub arriva senza app: dal suo elenco si installa
NicoReader (e le app che verranno) con un clic, e compare fra le tue app come
un'icona che lo apre. Ogni app ha la sua versione: quando ne esce una, NicoHub
la mostra e aggiorna con un clic solo quell'app, e allo stesso modo aggiorna
se stesso: scarica la versione nuova, la installa e si riapre. Dove non può
sostituirsi da solo (avviato dallo zip di Windows, o da una cartella in cui
non può scrivere) il tasto scarica l'installer nella cartella Download e lo
apre. Il tema e la grandezza dell'interfaccia scelti lì valgono per tutte le
app.

Le app di NicoHub: **NicoReader**, per fumetti, manga e webtoon (questo
README), e **NicoVideo**, il lettore video: MKV, MP4, WebM, AVI, MOV e quasi
tutto il resto, con un FFmpeg snello (i decodificatori di VLC) e rav1d per
l'AV1. La scheda video decodifica il video dove puo' (D3D11VA su Windows, VideoToolbox su macOS,
Vulkan su Linux; se no il processore, anche se la scheda si arrende a meta'),
poi converte e ridimensiona i fotogrammi. I controlli sono quelli di
sempre: un clic o Spazio avanti e pausa, le frecce saltano di 5 secondi e
cambiano il volume, F o un doppio clic lo schermo intero, e un video si apre
trascinandolo nella finestra. I sottotitoli: quelli dentro il file (a testo, e
le immagini dei Blu-ray e dei DVD) e i file .srt, .ass e .vtt accanto al video,
o trascinati nella finestra; V li fa girare e B le tracce audio, o si scelgono
dal menu accanto al volume.

| Sistema | NicoHub |
|---|---|
| **Windows** (quasi tutti i PC) | [NicoHub-windows-x64-setup.exe](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-x64-setup.exe) |
| **Windows su ARM** (Snapdragon X, Surface Pro 11) | [NicoHub-windows-arm64-setup.exe](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-arm64-setup.exe) |
| **macOS** 10.15 o successivo, Intel e Apple Silicon | [NicoHub-macos.dmg](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-macos.dmg) |
| **Linux**: qualsiasi distribuzione, un file solo | [NicoHub-linux-x64.AppImage](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-linux-x64.AppImage) |
| **Linux**: altre distribuzioni | [NicoHub-linux-x64.tar.gz](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-linux-x64.tar.gz) |

Per usarlo su Windows senza installare niente:
[zip x64](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-x64.zip),
[zip ARM64](https://github.com/nicgnello-cyber/NicoReader/releases/latest/download/NicoHub-windows-arm64.zip).
Cosa è cambiato in ogni versione: [Releases](https://github.com/nicgnello-cyber/NicoReader/releases).

Le app vanno in una cartella loro (`%LOCALAPPDATA%\NicoHub\app` su Windows,
`~/Library/Application Support/NicoHub/app` su macOS,
`~/.local/share/NicoHub/app` su Linux), senza diritti di amministratore.
Disinstallando NicoHub se ne vanno anche loro; i progressi di lettura e le
impostazioni restano.

Avevi NicoReader installato da solo (fino alla 0.7.1)? Installa NicoHub, poi
NicoReader dal suo elenco: le impostazioni, la libreria e i progressi di
lettura sono gli stessi. Il NicoReader di prima si può poi disinstallare.

## Installarlo

**Windows.** Si apre il `-setup.exe`. Non è firmato, quindi la prima volta
Windows SmartScreen avvisa: "Ulteriori informazioni", poi "Esegui comunque".
Installa per l'utente senza chiedere i diritti di amministratore (si può
scegliere "per tutti"), con la voce nel menu Start e l'icona sul desktop se
la si vuole. Si disinstalla da Impostazioni → App. Per aprire i file CBZ,
CBR, CB7, CBT e PDF con un doppio clic: clic destro su uno → Apri con →
Scegli un'altra app → NicoReader (o "Scegli un'app sul PC" e
`%LOCALAPPDATA%\NicoHub\app\nicoreader\NicoReader.exe`).

**macOS.** Si apre il dmg e si trascina NicoHub in Applicazioni. Non è
firmato con un account sviluppatore Apple, quindi la prima volta macOS lo
blocca: lo si apre da Impostazioni di Sistema → Privacy e sicurezza → "Apri
comunque" (una volta sola), o dal Terminale con
`xattr -dr com.apple.quarantine /Applications/NicoHub.app`. Aperto una volta,
NicoReader è fra le app di "Apri con" del Finder per i file CBZ, CBR, CB7, CBT
e PDF, e apre i volumi trascinati sulla sua icona nel Dock.

**Linux.** L'AppImage non s'installa: lo si rende eseguibile (`chmod +x
NicoHub-linux-x64.AppImage`, o Proprietà → Consenti l'esecuzione) e lo si
apre. Con il tar.gz: lo si scompatta dove si vuole, poi `./installa.sh` mette
NicoHub nel menu delle applicazioni (solo per l'utente, senza sudo);
`./installa.sh --rimuovi` lo toglie. Lo stesso `installa.sh`, nella cartella
di NicoReader (`~/.local/share/NicoHub/app/nicoreader/NicoReader`), mette
NicoReader nel menu e fra i programmi che aprono i file CBZ, CBR, CB7, CBT e
PDF. Servono i driver Vulkan (Mesa o quelli di NVIDIA) e libxkbcommon-x11,
che ogni desktop ha già.

Il codice si compila anche per Linux ARM64, ma per ora non ci sono pacchetti.

## Usarlo

NicoReader parte sempre dalla **Home**: i tasti per la libreria, i tag,
aprire un file o una cartella, aggiungere una cartella o un server alla
libreria, le impostazioni; e sotto "Continua a leggere", con gli ultimi
volumi letti. Alla Home si torna dalla casetta in alto a sinistra (nel
lettore e nella libreria), chiudendo un volume, o con Esc dalla libreria.
Per riaprire invece l'ultimo letto all'avvio c'è "Riapri l'ultimo volume
all'avvio" nelle impostazioni.

Si apre un volume dalla Home, con Ctrl+O (Cmd+O sul Mac), dalla libreria o
con doppio clic sul file. Ctrl+, apre le impostazioni (anche i tasti).
**Esc** (o il tasto "indietro" del mouse) torna indietro: dalla lettura alla
libreria, da una serie alla libreria, dalla libreria alla Home; non chiude
mai l'app, che si chiude con **Ctrl+Q** (Cmd+Q sul Mac). Su Windows gli ultimi volumi
letti sono anche nella jump list: tasto destro sull'icona di NicoReader nella
barra delle applicazioni.

All'ultima pagina, andando avanti ancora una volta l'app dice quale volume
viene dopo, e andando avanti di nuovo lo apre; alla prima pagina, andando
indietro due volte si apre il precedente, dalla sua ultima pagina. Quale
dipende da dove lo si è aperto: il seguente della serie (per numero), della
lista di lettura o, nella vista per cartelle, il seguente su disco, passando
alla cartella dopo quando una è finita. Ci sono anche nel menu del tasto
destro, sotto Nella serie.

Su uno schermo touch si tocca ai lati per girare pagina, o si striscia; si
trascina per spostare una pagina ingrandita o per scorrere il nastro, la
libreria e le miniature; si allargano due dita per ingrandire (nel nastro
cambia la larghezza); due tocchi al centro ingrandiscono o tornano alla
pagina intera; un dito tenuto giù apre il menu. Sul trackpad del Mac si
ingrandisce con il pizzico.

Se il nome di un file è disordinato e manca la ComicInfo.xml, tasto destro
sul volume nella libreria → Modifica i dati… per dargli titolo, serie,
numero e verso di lettura. Le correzioni stanno in `correzioni.json` nella
cartella dei dati: i file non si toccano (nemmeno quelli dei server); "Torna
ai dati del file", nello stesso menu, le toglie.

L'icona ad albero nella barra della libreria mostra la libreria per
cartelle, come su disco: prima le sottocartelle (con la copertina del primo
volume che contengono), poi i volumi, in ordine naturale (2 prima di 10), e
in alto il percorso per risalire (anche con Backspace, Esc o il tasto
"indietro" del mouse). Le cartelle con
dentro serie diverse, come quelle di un autore, sono anche raccolte.
NicoReader ricorda la vista e l'ultima cartella aperta.

L'icona a righe accanto ordina la libreria: per nome, per aggiunti di recente,
per letti di recente o per anno di uscita (dalla ComicInfo.xml o dai dati
dell'EPUB). Due serie con lo stesso nome in cartelle diverse, come
`Batman (2011)` e `Batman (2016)`, restano separate.

Ogni volume ha i suoi tag: autori, personaggi, gruppi, categoria, tipologia
(manga, graphic novel...), lingua, luoghi, editore, raccolte, liste di
lettura ed etichette libere. Arrivano dalla ComicInfo.xml (Writer, Penciller,
Characters, Teams, Genre, Format, LanguageISO, Locations, Publisher,
SeriesGroup, StoryArc, Tags), dai dati degli EPUB e da un server Komga o
Kavita; e se ne aggiungono mentre si legge: **E** (o tasto destro → Tag del
volume…, o dal menu di una copertina) apre i tag del volume. Si sceglie la
categoria con ← →, si scrive (i tag già usati in libreria si suggeriscono,
con quanti volumi li hanno) e Invio lo aggiunge; la × lo toglie. I tag messi
a mano stanno in `correzioni.json`, nella cartella dei dati: il file del
volume non si tocca. Se lo sposti o lo rinomini fuori da NicoReader (in
un'altra cartella della libreria), alla scansione dopo lo si riconosce
dalla sua impronta (misura, inizio e fine del file, in `impronte.json`,
presa appena gli dai un tag o lo apri): tag, correzioni, punto di lettura e
segnalibri lo seguono. Un volume spostato prima che l'impronta ci fosse si
riconosce dal nome del file, se nella libreria ce n'è uno solo così. Un clic su un tag porta in libreria fra gli altri volumi
che ce l'hanno ("questo personaggio c'è anche in..."). L'icona degli
scaffali nella barra della libreria mostra tutti i tag, per categoria; e la
ricerca cerca sempre anche fra i tag, in ogni vista: i tag che rispondono
stanno in una riga in testa ai volumi trovati. Mentre si scrive ("azio"),
già dalla prima lettera, sotto si apre una tendina di suggerimenti: le
serie, i tag (Azione..., con la categoria) e i volumi che rispondono, con
quanti volumi hanno; un clic, o ↓ e Invio, apre la serie, porta fra i
volumi del tag o apre il volume. Per
cercare in una categoria sola la si scrive davanti, con i due punti:
`personaggio:wolverine`, `genere:giallo`, `autore: moebius` (`tag:` cerca in
tutte). Una lista di lettura si apre nel suo ordine, anche fra serie diverse.

Per un volume di una serie, in cima al pannello dei tag si sceglie fra
*Questo volume* e *Tutta la serie* (Tab cambia): sulla serie un tag si
aggiunge o si toglie a tutti i suoi volumi in un colpo, e un tag che ne hanno
solo alcuni lo dice ("3/12"). Lo stesso dalla libreria: tasto destro sulla
pila di una serie → Tag della serie…. Nell'elenco dei tag, tasto destro su un
tag: *Rinomina…* gli cambia nome su tutti i volumi (se un tag con il nome
nuovo c'è già, i due diventano uno), *Togli da tutti i volumi…* chiede
conferma e lo toglie.

La ricerca mette insieme più condizioni, che devono valere tutte:
`personaggio:wolverine autore:"chris claremont" -tag:letto` trova i volumi
con Wolverine, di Chris Claremont, che non hai ancora segnato "letto". Fra
virgolette ci sono più parole insieme, e il nome di un tag dev'essere
proprio quello; il meno davanti esclude. La tendina completa l'ultima
condizione fra i volumi che rispondono alle altre.

Per dare dei tag a più volumi insieme, anche di serie diverse: si sceglie
il primo con **Ctrl+clic** (Cmd+clic su macOS), con **Spazio** sulla
copertina evidenziata dalle frecce, o con tasto destro → Seleziona; poi
basta un clic sulle altre copertine. Un clic su una pila la apre, per
scegliere fra i suoi volumi (con Ctrl+clic la si sceglie tutta); la scelta
resta entrando e uscendo dalle serie. In basso una barra dice quanti sono,
e *Tag…* apre il pannello per tutti; la crocetta lascia la scelta. Nel pannello,
mentre scrivi, si suggeriscono anche i tag delle altre categorie, con la
loro categoria accanto. Ogni cambio ai tag (aggiunto, tolto, rinominato,
tolto da tutti) si annulla con **Ctrl+Z** (Cmd+Z), uno dopo l'altro.

Una ricerca che serve spesso si salva: mentre si cerca, il segno nella
barra della ricerca chiede un nome, e la ricerca compare in testa ai tag
("Wolverine da leggere"); un clic la rifà con i volumi di quel momento. Il
segno rosso dice che la ricerca scritta è già salvata: un altro clic la
toglie (o tasto destro sulla sua copertina fra i tag).

Luminosità, contrasto e gamma (impostazioni → Immagine) valgono per tutti
i volumi; con un volume aperto, *Solo per questo volume* li tiene per lui,
per le scansioni troppo chiare o troppo scure, e gli altri restano come
sono.

Per leggere da un server Komga o Kavita: nella libreria, l'icona della
cartella → Aggiungi un server…. Per Komga l'indirizzo del server,
con nome e password; per Kavita il link OPDS che c'è nelle impostazioni
dell'utente (dentro c'è la chiave, la password non serve). Il server entra
nella libreria solo se risponde; serie e volumi compaiono accanto a quelli
dei file, e le pagine si chiedono una alla volta (lo "streaming" delle
pagine di OPDS): il volume si apre subito. Scrivendo nella libreria si cerca
anche sui server, dopo una breve pausa: quello che la libreria non ha (un
server troppo grande per leggerlo tutto, o una parola trovata in un riassunto
o in un'etichetta) compare sotto, in "Sul server".

Il punto di lettura è lo stesso del server: si legge un capitolo sul
telefono con l'app di Komga o Kavita e NicoReader riparte da lì, e
viceversa. Per leggere fuori casa: tasto destro su un volume → Scarica per
leggere senza rete. Nella libreria compare "scaricato", e si apre anche se
il server non si raggiunge (la libreria continua a mostrare i volumi del
server com'erano l'ultima volta). Quello che si legge senza rete arriva al
server appena risponde.

Su Windows e macOS la password va nel portachiavi del sistema (Gestione
credenziali, Portachiavi), non nel file delle impostazioni; su Linux resta
in `impostazioni.json`, leggibile solo da te. In ogni caso curl la riceve
dallo standard input, mai dalla riga di comando.

Un PDF protetto da password la chiede quando lo si apre. Su Windows e
macOS NicoReader la tiene nel portachiavi del sistema e non la richiede; su
Linux la chiede a ogni avvio.

Per i suoi aggiornamenti NicoReader non va mai in rete: li cerca NicoHub a
ogni avvio (chiede a GitHub il catalogo delle app e la sua ultima versione,
non manda nient'altro) e li installa, controllando ogni file scaricato contro
l'impronta SHA-256 scritta nel catalogo. Al primo avvio di una versione nuova,
NicoReader lo dice per qualche secondo.

Da riga di comando, dopo averlo compilato:

    rust\target\release\fumetto.exe [volume]      (Windows)
    rust/target/release/fumetto [volume]            (Linux, macOS)

## Compilarlo

Nella cartella `rust`, con Rust (rustup) e nasm (su ARM64 nasm non serve;
sul Mac servono anche gli strumenti di Xcode, `xcode-select --install`):

    cargo build --release
    cargo test --workspace

Prima di una pull request, `cargo fmt --all` e
`cargo clippy --workspace --all-targets -- -D warnings`: GitHub Actions li
controlla tutti e due.

Su Linux e macOS le prove dei PDF vogliono pdfium in `vendor/pdfium/`: lo
scaricano `pacchetto.sh` e `pacchetto-mac.sh` la prima volta. Su Linux il
suono di NicoVideo vuole gli header di ALSA (`libasound2-dev`). NicoVideo usa
un suo FFmpeg 9.1 snello (LGPL, librerie condivise, 12 MB invece di 80),
caricato mentre gira: `./ffmpeg.sh` lo fa in `vendor/ffmpeg/` per questo
sistema (`./ffmpeg.sh windows-x64` o `windows-arm64` fa quello per Windows da
Linux), e senza le prove di NicoVideo che lo vogliono si saltano.

I pacchetti da distribuire, ogni app con la sua versione (NicoHub: lo zip e
l'installer per Windows, l'AppImage e il tar.gz per Linux, il dmg per macOS;
NicoReader e NicoVideo: lo zip, il tar.gz e il dmg che installa NicoHub):

    powershell -ExecutionPolicy Bypass -File pacchetto.ps1               (Windows x64)
    powershell -ExecutionPolicy Bypass -File pacchetto.ps1 -Arch arm64   (Windows ARM64)
    ./pacchetto.sh                                                       (Linux)
    ./pacchetto-mac.sh                                                   (macOS)

Con `-App nicohub`, `-App nicoreader` o `-App nicovideo` (`nicohub`,
`nicoreader` o `nicovideo` con i due script `.sh`) se ne fa una sola. L'installer di NicoHub per Windows vuole Inno
Setup 6 (`winget install JRSoftware.InnoSetup`); senza, `pacchetto.ps1` lo
dice e fa solo lo zip.

Gli stessi li fa GitHub Actions (`.github/workflows/pacchetti.yml`): a mano da
Actions → Pacchetti → Run workflow (scegliendo i sistemi), per ogni tag di
pubblicazione, e per le pull request che toccano il codice.

### Pubblicare una versione

Ogni app si pubblica da sola, con il suo tag:

| App | Versione in | Tag |
|---|---|---|
| NicoHub | `rust/crates/nicohub/Cargo.toml` | `v0.7.3` |
| NicoReader | `rust/Cargo.toml` (quella del workspace) | `nicoreader-v0.7.1` |
| NicoVideo | `rust/crates/nicovideo/Cargo.toml` | `nicovideo-v0.1.0` |

Si alza la `version` dell'app, e dopo il merge si crea il suo tag, dal sito di
GitHub (Releases → Draft a new release → tag, "create on publish" → Publish
release) oppure con

    git tag nicoreader-v0.7.1
    git push origin nicoreader-v0.7.1

Actions fa i pacchetti di quell'app per tutti i sistemi (se il tag non è la
sua versione si ferma).

- **NicoHub** (`v*`): li pubblica nella Release, con i nomi senza versione dei
  link di "Scarica", e con le note di `.github/note-release.md` se la Release
  non ne ha. Diventa l'ultima Release, e NicoHub già installato propone di
  aggiornarsi. Per riscrivere solo le note della versione attuale: Run
  workflow con "note" spuntato.
- **NicoReader** (`nicoreader-v*`) e **NicoVideo** (`nicovideo-v*`): la
  Release dell'app diventa una pre-release (non è mai l'ultima: da GitHub si
  scarica solo NicoHub), con le note di `.github/note-app.md` se non ne ha.
  Poi Actions scrive la voce dell'app
  (versione, file, misure e impronte SHA-256) nel catalogo, `app.json` nella
  pre-release `catalogo`, creata la prima volta; le voci delle altre app
  restano come sono. NicoHub lo legge a ogni avvio e propone l'aggiornamento.

## Licenza

NicoReader è distribuito con licenza MIT o Apache-2.0, a scelta
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)). Le librerie
che contiene hanno le loro licenze, raccolte nei pacchetti nella cartella
`licenze`.

Il programma prima si chiamava Fumetto: nel codice le cartelle e i moduli
(`rust/crates/fumetto`, ...) hanno ancora quel nome.

## Dove sta il resto

Lo stato del progetto, le decisioni, le misure e i prossimi passi sono in
`LAVORO_E_PROSSIMI_PASSI.txt`.
