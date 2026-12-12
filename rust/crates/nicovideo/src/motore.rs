//! Il motore: un video aperto e in riproduzione. Tre thread lavorano per la
//! finestra:
//! - chi legge il file: i pacchetti, smistati fra video e audio, e i salti;
//! - chi decodifica il video: fotogrammi pronti per la scheda video, in una
//!   coda corta (se nessuno li prende, si aspetta: niente memoria sprecata);
//! - chi decodifica l'audio: campioni per l'uscita (suono.rs), mezzo secondo
//!   avanti al piu'.
//!
//! La finestra chiama `Player::tick` a ogni giro: prende il fotogramma il cui
//! momento e' arrivato (secondo l'orologio, che segue l'audio) e sa quando
//! richiamarlo.
//!
//! Un salto ha un numero di turno ("serial"): i pacchetti, i fotogrammi e i
//! campioni di prima del salto, ancora in viaggio, si riconoscono e si
//! buttano. Dopo un salto si decodifica dal fotogramma chiave prima e si
//! mostra dal punto esatto.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::av1::{Av1, Av1Picture};
use crate::ffmpeg::{self, AVCodecID, AVMediaType, AvError, Ffmpeg};
use crate::fotogramma::{Picture, Scaler};
use crate::hardware::{self, Device};
use crate::media::{Decoder, Frame, Got, Info, Input, Kind, Packet, Params, Stream, Track, seconds};
use crate::orologio::Clock;
use crate::ricampiona::Resampler;
use crate::sottotitoli::{self, Cue, Cues};
use crate::suono::{Chunk, Output, Sink};

/// Pacchetti in viaggio verso ogni decodificatore.
const PACKETS: usize = 64;
/// Fotogrammi pronti, in viaggio e in attesa del loro momento.
const PICTURES: usize = 3;
/// L'audio decodificato in anticipo.
const AUDIO_AHEAD: Duration = Duration::from_millis(500);

/// Perche' un file non si apre (le parole per dirlo le sceglie l'interfaccia).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Le librerie di FFmpeg mancano, o non sono quelle giuste.
    NoFfmpeg,
    /// Il file non c'e'.
    Missing,
    /// Niente permesso di leggerlo.
    Denied,
    /// Non sembra un video (un formato che non si conosce), o e' rovinato.
    Unreadable,
    /// Video o audio ci sono, ma in formati che non si sanno decodificare.
    Unsupported,
    /// Altro: lo dice il dettaglio.
    Other,
}

/// Un file che non si apre: perche', e il dettaglio per chi cerca il guasto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenError {
    pub trouble: Trouble,
    pub detail: String,
}

impl OpenError {
    pub fn new(trouble: Trouble, detail: impl Into<String>) -> OpenError {
        OpenError { trouble, detail: detail.into() }
    }
}

impl From<AvError> for OpenError {
    fn from(e: AvError) -> OpenError {
        let trouble = match e.code {
            ffmpeg::AVERROR_ENOENT => Trouble::Missing,
            ffmpeg::AVERROR_EACCES => Trouble::Denied,
            ffmpeg::AVERROR_INVALIDDATA => Trouble::Unreadable,
            _ => Trouble::Other,
        };
        OpenError::new(trouble, e.text)
    }
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl std::error::Error for OpenError {}

/// Cosa chiede la finestra a chi legge.
enum Command {
    Seek {
        to: f64,
        serial: u64,
    },
    /// Un'altra traccia audio (il flusso).
    Audio(i32),
    /// I sottotitoli di un flusso del file, o nessuno.
    Subtitles(Option<i32>),
}

/// Cosa arriva a un decodificatore.
enum PacketMsg {
    Packet(Packet),
    /// Un altro flusso (un'altra traccia audio): il suo decodificatore.
    Switch(Decoder, Stream),
    /// Un salto: dimenticare tutto, mostrare da `to` (turno `serial`).
    Flush {
        serial: u64,
        to: f64,
    },
    /// Il file e' finito.
    End,
}

/// Cosa arriva alla finestra dal video.
enum VideoMsg {
    Picture(Picture, u64),
    /// Non ci sono altri fotogrammi (del turno).
    End(u64),
}

/// Il suono: dall'uscita del sistema, da una coda senza uscita (le prove),
/// o niente.
pub enum Sound {
    Device,
    Sink(Sink),
    Off,
}

/// Cosa e' successo in un giro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// C'e' un fotogramma nuovo da mostrare.
    pub changed: bool,
    /// Il video e' finito (ed e' in pausa alla fine).
    pub ended: bool,
    /// Quando richiamare `tick`; `None`: solo quando succede qualcosa.
    pub wake: Option<Instant>,
}

/// Un video aperto.
pub struct Player {
    pub info: Info,
    pub path: PathBuf,
    commands: Sender<Command>,
    pictures: Option<Receiver<VideoMsg>>,
    /// Fotogrammi arrivati, in attesa del loro momento.
    queue: VecDeque<Picture>,
    shown: Option<Picture>,
    /// Dopo l'apertura o un salto, il primo fotogramma si mostra subito.
    fresh: bool,
    _output: Option<Output>,
    sink: Option<Sink>,
    clock: Clock,
    serial: u64,
    video_done: bool,
    ended: bool,
    /// Le tracce audio e di sottotitoli del file, e i file di sottotitoli
    /// accanto al video.
    tracks: Vec<Track>,
    files: Vec<PathBuf>,
    /// La traccia audio che si sente (il suo flusso).
    audio: Option<i32>,
    /// I sottotitoli scelti, e le loro battute (quelli dentro il file
    /// arrivano da chi legge, man mano).
    subtitles: Option<Chosen>,
    cues: Cues,
    cue_rx: Receiver<(i32, Cue)>,
    /// Le battute mostrate all'ultimo giro (per sapere quando cambiano).
    cues_shown: Vec<f64>,
    quit: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

/// I sottotitoli scelti: un file accanto al video, o un flusso del file.
#[derive(Clone, Debug, PartialEq)]
enum Chosen {
    File(usize),
    Stream(i32),
}

/// I sottotitoli da mostrare all'apertura: un file accanto al video (quello
/// nella lingua dell'interfaccia, se no quello senza lingua, se no il
/// primo); se no una traccia del file segnata da mostrare (i forzati, poi
/// i predefiniti), meglio se nella lingua dell'interfaccia.
fn default_subtitles(video: &Path, files: &[PathBuf], tracks: &[Track], ours: &[&str]) -> Option<Chosen> {
    let words = |f: &PathBuf| -> Vec<String> {
        let stem = video.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let name = f.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let extra = name.strip_prefix(stem).unwrap_or(name);
        extra.split('.').filter(|w| !w.is_empty()).map(str::to_ascii_lowercase).collect()
    };
    let in_ours = |w: &[String]| w.iter().any(|w| ours.contains(&w.as_str()));
    if !files.is_empty() {
        let pick = files
            .iter()
            .position(|f| in_ours(&words(f)))
            .or_else(|| files.iter().position(|f| words(f).is_empty()))
            .unwrap_or(0);
        return Some(Chosen::File(pick));
    }
    let subs: Vec<&Track> = tracks.iter().filter(|t| t.kind == Kind::Subtitles).collect();
    let ours_first = |list: Vec<&&Track>| {
        list.iter()
            .find(|t| t.language.as_deref().is_some_and(|l| ours.contains(&l.to_ascii_lowercase().as_str())))
            .or(list.first())
            .map(|t| Chosen::Stream(t.stream))
    };
    ours_first(subs.iter().filter(|t| t.forced).collect())
        .or_else(|| ours_first(subs.iter().filter(|t| t.default).collect()))
}

/// I codici della lingua dell'interfaccia (per i sottotitoli da scegliere).
fn our_languages() -> &'static [&'static str] {
    if nico_aspetto::lingua::italian() { &["it", "ita"] } else { &["en", "eng"] }
}

impl Player {
    /// Apre `path`, fermo all'inizio (il primo fotogramma arriva subito).
    pub fn open(path: &Path, sound: Sound) -> Result<Player, OpenError> {
        let ff = ffmpeg::get().map_err(|e| OpenError::new(Trouble::NoFfmpeg, e))?;
        let input = Input::open(ff, path)?;
        let (v, a) = (AVMediaType::AVMEDIA_TYPE_VIDEO, AVMediaType::AVMEDIA_TYPE_AUDIO);
        let (video, audio) = (input.best(v), input.best(a));
        let info = input.info(video, audio);
        if video.is_none() && audio.is_none() {
            let trouble = if input.has(v) || input.has(a) { Trouble::Unsupported } else { Trouble::Unreadable };
            return Err(OpenError::new(trouble, "nessun video ne' audio che si sappia leggere"));
        }
        let other = |e: String| OpenError::new(Trouble::Other, e);
        // senza uscita audio si guarda lo stesso, in silenzio
        let (output, sink) = match (audio.is_some(), sound) {
            (false, _) | (true, Sound::Off) => (None, None),
            (true, Sound::Sink(sink)) => (None, Some(sink)),
            (true, Sound::Device) => match Output::open() {
                Ok(out) => {
                    let sink = out.sink().clone();
                    (Some(out), Some(sink))
                }
                Err(e) => {
                    eprintln!("audio: {e}");
                    (None, None)
                }
            },
        };
        let quit = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        let (commands, command_rx) = mpsc::channel();
        // le tracce, e i sottotitoli da mostrare subito
        let tracks = input.tracks();
        let files = sottotitoli::beside(path);
        let mut subtitles = default_subtitles(path, &files, &tracks, our_languages());
        let mut cues = Cues::default();
        if let Some(Chosen::File(i)) = subtitles {
            match sottotitoli::load(&files[i]) {
                Ok(list) => cues = Cues::new(list),
                Err(e) => {
                    eprintln!("sottotitoli {}: {e}", files[i].display());
                    subtitles = None;
                }
            }
        }
        let (cue_tx, cue_rx) = mpsc::channel();
        // i tempi si contano dall'inizio del file (che nei .ts non e' zero)
        let origin = input.start();
        let canvas = info.video.as_ref().map_or((1920, 1080), |v| (v.width, v.height));
        let first_subtitles = match subtitles {
            Some(Chosen::Stream(s)) => Some(s),
            _ => None,
        };

        let (pictures_tx, pictures) = mpsc::sync_channel(PICTURES);
        let video_route = match video {
            Some(stream) => {
                // i parametri restano al thread: se la scheda video si
                // rompe a meta', rifa' il decodificatore col processore
                let params = input.params(stream).map_err(other)?;
                let decoder = Video::open(ff, &params, hardware::device(ff)).map_err(other)?;
                let (tx, rx) = mpsc::sync_channel(PACKETS);
                let work = move || decode_video(ff, decoder, params, origin, rx, pictures_tx);
                threads.push(spawn("video", work).map_err(other)?);
                Some((stream.index, tx))
            }
            None => None,
        };
        let audio_route = match (audio, &sink) {
            (Some(stream), Some(sink)) => {
                let decoder = input.decoder(stream, None).map_err(other)?;
                let (tx, rx) = mpsc::sync_channel(PACKETS);
                let (sink, quit) = (sink.clone(), quit.clone());
                let work = move || decode_audio(ff, decoder, stream, origin, rx, sink, quit);
                threads.push(spawn("audio", work).map_err(other)?);
                Some((stream.index, tx))
            }
            _ => None,
        };
        let audio_stream = audio_route.as_ref().map(|(index, _)| *index);
        let reader = Reader { video: video_route, audio: audio_route, cue_tx, canvas, origin, subtitles: None };
        let reader_quit = quit.clone();
        let work = move || read(ff, input, reader, first_subtitles, command_rx, reader_quit);
        threads.push(spawn("lettura", work).map_err(other)?);
        Ok(Player {
            info,
            path: path.to_owned(),
            commands,
            pictures: Some(pictures),
            queue: VecDeque::new(),
            shown: None,
            fresh: true,
            _output: output,
            sink,
            clock: Clock::new(Instant::now()),
            serial: 0,
            video_done: video.is_none(),
            ended: false,
            tracks,
            files,
            audio: audio_stream,
            subtitles,
            cues,
            cue_rx,
            cues_shown: Vec::new(),
            quit,
            threads,
        })
    }

    /// Le tracce audio fra cui scegliere, per nome, e quella che si sente.
    pub fn audio_tracks(&self) -> (Vec<String>, Option<usize>) {
        let audio: Vec<&Track> = self.tracks.iter().filter(|t| t.kind == Kind::Audio).collect();
        let on = audio.iter().position(|t| Some(t.stream) == self.audio);
        (audio.iter().enumerate().map(|(i, t)| t.label(i + 1)).collect(), on)
    }

    /// I sottotitoli fra cui scegliere (i file accanto al video, poi quelli
    /// dentro), per nome, e quelli scelti.
    pub fn subtitle_tracks(&self) -> (Vec<String>, Option<usize>) {
        let options = self.subtitle_options();
        let on = options.iter().position(|(_, c)| Some(c) == self.subtitles.as_ref());
        (options.into_iter().map(|(label, _)| label).collect(), on)
    }

    fn subtitle_options(&self) -> Vec<(String, Chosen)> {
        let files =
            self.files.iter().enumerate().map(|(i, f)| (sottotitoli::file_label(&self.path, f), Chosen::File(i)));
        let streams = self
            .tracks
            .iter()
            .filter(|t| t.kind == Kind::Subtitles)
            .enumerate()
            .map(|(i, t)| (t.label(i + 1), Chosen::Stream(t.stream)));
        files.chain(streams).collect()
    }

    /// Si sente la traccia audio `i` (di `audio_tracks`), dal punto di adesso.
    pub fn choose_audio(&mut self, i: usize, now: Instant) {
        let Some(track) = self.tracks.iter().filter(|t| t.kind == Kind::Audio).nth(i) else { return };
        if self.sink.is_none() || self.audio == Some(track.stream) {
            return;
        }
        self.audio = Some(track.stream);
        let _ = self.commands.send(Command::Audio(track.stream));
        // si rilegge da qui: l'audio nuovo comincia dove si era
        let at = self.position(now);
        self.seek(at, now);
    }

    /// Si mostrano i sottotitoli `i` (di `subtitle_tracks`), o nessuno.
    pub fn choose_subtitles(&mut self, i: Option<usize>, now: Instant) {
        let chosen = i.and_then(|i| self.subtitle_options().into_iter().nth(i)).map(|(_, c)| c);
        if chosen == self.subtitles {
            return;
        }
        self.cues.clear();
        match &chosen {
            Some(Chosen::File(f)) => match sottotitoli::load(&self.files[*f]) {
                Ok(list) => self.cues = Cues::new(list),
                Err(e) => {
                    eprintln!("sottotitoli {}: {e}", self.files[*f].display());
                    return;
                }
            },
            Some(Chosen::Stream(_)) | None => {}
        }
        let stream = match chosen {
            Some(Chosen::Stream(s)) => Some(s),
            _ => None,
        };
        let embedded_before = matches!(self.subtitles, Some(Chosen::Stream(_)));
        self.subtitles = chosen;
        let _ = self.commands.send(Command::Subtitles(stream));
        // quelli dentro il file si leggono con il resto: si rilegge da qui
        if stream.is_some() || embedded_before {
            let at = self.position(now);
            self.seek(at, now);
        }
    }

    /// Un file di sottotitoli scelto a mano (trascinato sulla finestra): si
    /// aggiunge a quelli accanto al video, e si mostra.
    pub fn add_subtitles(&mut self, file: &Path, now: Instant) {
        let i = match self.files.iter().position(|f| f == file) {
            Some(i) => i,
            None => {
                self.files.push(file.to_owned());
                self.files.len() - 1
            }
        };
        // nella lista i file vengono prima delle tracce del file
        self.choose_subtitles(Some(i), now);
    }

    /// I sottotitoli dopo (o i primi), poi nessuno, poi di nuovo i primi.
    pub fn next_subtitles(&mut self, now: Instant) {
        let (list, on) = self.subtitle_tracks();
        let next = match on {
            None if !list.is_empty() => Some(0),
            Some(i) if i + 1 < list.len() => Some(i + 1),
            _ => None,
        };
        self.choose_subtitles(next, now);
    }

    /// La traccia audio dopo, in giro.
    pub fn next_audio(&mut self, now: Instant) {
        let (list, on) = self.audio_tracks();
        if list.len() > 1 {
            self.choose_audio(on.map_or(0, |i| (i + 1) % list.len()), now);
        }
    }

    /// Le battute da mostrare adesso.
    pub fn cues(&self, now: Instant) -> Vec<&Cue> {
        if self.subtitles.is_none() {
            return Vec::new();
        }
        self.cues.at(self.position(now))
    }

    pub fn playing(&self) -> bool {
        self.clock.running()
    }

    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Parte (dall'inizio, se era finito) o si ferma.
    pub fn play(&mut self, on: bool, now: Instant) {
        if on && self.ended {
            self.seek(0.0, now);
        }
        self.clock.run(on, now);
        if let Some(sink) = &self.sink {
            sink.pause(!on);
        }
    }

    /// Salta a `to` secondi (dentro il video).
    pub fn seek(&mut self, to: f64, now: Instant) {
        let to = match self.info.duration {
            Some(d) => to.clamp(0.0, d),
            None => to.max(0.0),
        };
        self.serial += 1;
        self.queue.clear();
        self.fresh = true;
        self.ended = false;
        self.video_done = self.info.video.is_none();
        self.clock.set(to, now);
        if let Some(sink) = &self.sink {
            sink.flush(self.serial);
        }
        let _ = self.commands.send(Command::Seek { to, serial: self.serial });
    }

    /// Il volume, da 0 a 1.
    pub fn set_volume(&self, volume: f32) {
        if let Some(sink) = &self.sink {
            sink.set_volume(volume);
        }
    }

    /// Dove si e', in secondi.
    pub fn position(&self, now: Instant) -> f64 {
        let t = self.clock.time(now).max(0.0);
        self.info.duration.map_or(t, |d| t.min(d))
    }

    /// Il fotogramma mostrato adesso.
    pub fn picture(&self) -> Option<&Picture> {
        self.shown.as_ref()
    }

    /// Un giro: prende i fotogrammi arrivati, mostra quello del momento,
    /// riconosce la fine.
    pub fn tick(&mut self, now: Instant) -> Tick {
        // le battute dei sottotitoli dentro il file, di quelli scelti
        while let Ok((stream, cue)) = self.cue_rx.try_recv() {
            if self.subtitles == Some(Chosen::Stream(stream)) {
                self.cues.push(cue);
            }
        }
        if let Some(rx) = &self.pictures {
            while self.queue.len() < PICTURES {
                match rx.try_recv() {
                    Ok(VideoMsg::Picture(p, serial)) if serial == self.serial => self.queue.push_back(p),
                    Ok(VideoMsg::End(serial)) if serial == self.serial => self.video_done = true,
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        if self.clock.running()
            && let Some(heard) = self.sink.as_ref().and_then(|s| s.heard(now))
        {
            self.clock.follow(heard, now);
        }
        let t = self.clock.time(now);
        let mut changed = false;
        if self.fresh
            && let Some(p) = self.queue.pop_front()
        {
            self.shown = Some(p);
            self.fresh = false;
            changed = true;
        }
        while self.queue.front().is_some_and(|p| p.time <= t) {
            self.shown = self.queue.pop_front();
            changed = true;
        }
        let audio_left = self.sink.as_ref().is_some_and(|s| !s.drained());
        let past_last = self.shown.as_ref().is_none_or(|p| t >= p.time);
        if self.clock.running() && self.video_done && self.queue.is_empty() && !audio_left && past_last {
            self.ended = true;
            self.clock.run(false, now);
            if let Some(sink) = &self.sink {
                sink.pause(true);
            }
            if let Some(d) = self.info.duration {
                self.clock.set(d, now);
            }
        }
        let wake = if !self.clock.running() {
            // fermo, ma dopo un salto il fotogramma nuovo deve ancora arrivare
            (self.fresh && !self.video_done).then(|| now + Duration::from_millis(10))
        } else {
            match self.queue.front() {
                Some(p) => self.clock.when(p.time, now),
                // solo audio: quanto basta per il tempo a schermo
                None if self.info.video.is_none() => Some(now + Duration::from_millis(250)),
                // aspettando i fotogrammi (o la fine dell'audio)
                None => Some(now + Duration::from_millis(10)),
            }
        };
        // i sottotitoli cambiano anche senza un fotogramma nuovo (un
        // fotogramma fermo, solo audio): si ridisegna, e si torna qui quando
        // cambiano di nuovo
        let cues: Vec<f64> = self.cues(now).iter().map(|c| c.start).collect();
        if cues != self.cues_shown {
            self.cues_shown = cues;
            changed = true;
        }
        let next_cue = if self.clock.running() && self.subtitles.is_some() {
            self.cues.next_change(t).and_then(|at| self.clock.when(at, now))
        } else {
            None
        };
        let wake = match (wake, next_cue) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        Tick { changed, ended: self.ended, wake }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
        // chi aspetta di consegnare un fotogramma si sblocca
        self.pictures = None;
        if let Some(sink) = &self.sink {
            sink.pause(true);
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, String> {
    std::thread::Builder::new().name(name.into()).spawn(work).map_err(|e| e.to_string())
}

/// Consegna `msg` a un decodificatore, aspettando se la sua coda e' piena.
/// Se intanto arriva un comando (un salto) e `stop` dice di si', ci si ferma
/// e lo si torna: il pacchetto non serve piu'.
fn push(
    tx: &SyncSender<PacketMsg>, mut msg: PacketMsg, commands: &Receiver<Command>, quit: &AtomicBool, stop: bool,
) -> Option<Command> {
    loop {
        match tx.try_send(msg) {
            Ok(()) | Err(TrySendError::Disconnected(_)) => return None,
            Err(TrySendError::Full(m)) => msg = m,
        }
        if quit.load(Ordering::Relaxed) {
            return None;
        }
        if stop && let Ok(cmd) = commands.try_recv() {
            return Some(cmd);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Dove vanno i pacchetti letti: ai decodificatori video e audio (il flusso
/// e la sua coda); quelli dei sottotitoli scelti si decodificano qui, che
/// costano poco, e le battute vanno al Player.
struct Reader {
    video: Option<(i32, SyncSender<PacketMsg>)>,
    audio: Option<(i32, SyncSender<PacketMsg>)>,
    cue_tx: Sender<(i32, Cue)>,
    /// La misura del video: la tela delle immagini dei sottotitoli, se il
    /// file non la dice.
    canvas: (u32, u32),
    /// L'inizio del file: i tempi delle battute si contano da qui.
    origin: f64,
    subtitles: Option<(i32, Decoder)>,
}

/// Chi legge: i pacchetti ai decodificatori, i salti, le tracce.
fn read(
    ff: &'static Ffmpeg, mut input: Input, mut r: Reader, first_subtitles: Option<i32>, commands: Receiver<Command>,
    quit: Arc<AtomicBool>,
) {
    let mut packet = Packet::new(ff);
    let mut eof = false;
    // i sottotitoli di partenza si aprono come quelli scelti dopo
    let mut pending = first_subtitles.map(|s| Command::Subtitles(Some(s)));
    while !quit.load(Ordering::Relaxed) {
        let cmd = match pending.take() {
            Some(cmd) => Some(cmd),
            // finito: si aspetta un salto (o la chiusura)
            None if eof => match commands.recv_timeout(Duration::from_millis(50)) {
                Ok(cmd) => Some(cmd),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match commands.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => return,
            },
        };
        match cmd {
            Some(Command::Seek { to, serial }) => {
                if let Err(e) = input.seek(to) {
                    eprintln!("salto: {e}");
                }
                eof = false;
                if let Some((_, d)) = &mut r.subtitles {
                    d.flush();
                }
                for (_, tx) in r.video.iter().chain(&r.audio) {
                    pending = pending.or(push(tx, PacketMsg::Flush { serial, to }, &commands, &quit, false));
                }
                continue;
            }
            Some(Command::Audio(index)) => {
                if let Some((current, tx)) = &mut r.audio
                    && let Some(stream) = input.stream_at(index)
                {
                    match input.decoder(stream, None) {
                        Ok(d) => {
                            *current = index;
                            pending = pending.or(push(tx, PacketMsg::Switch(d, stream), &commands, &quit, false));
                        }
                        Err(e) => eprintln!("audio: {e}"),
                    }
                }
                continue;
            }
            Some(Command::Subtitles(index)) => {
                let stream = index.and_then(|i| input.stream_at(i));
                r.subtitles = stream.and_then(|stream| match input.decoder(stream, None) {
                    Ok(d) => Some((stream.index, d)),
                    Err(e) => {
                        eprintln!("sottotitoli: {e}");
                        None
                    }
                });
                continue;
            }
            None => {}
        }
        if eof {
            continue;
        }
        match input.read(&mut packet) {
            Ok(true) => {
                let index = packet.stream();
                if let Some((stream, d)) = &mut r.subtitles
                    && *stream == index
                {
                    match d.subtitle(&packet, r.canvas) {
                        Ok(Some(mut cue)) => {
                            cue.start -= r.origin;
                            cue.end = cue.end.map(|e| e - r.origin);
                            let _ = r.cue_tx.send((index, cue));
                        }
                        Ok(None) => {}
                        Err(e) => eprintln!("sottotitoli: {e}"),
                    }
                    packet.clear();
                    continue;
                }
                match r.video.iter().chain(&r.audio).find(|(i, _)| *i == index) {
                    Some((_, tx)) => {
                        let full = std::mem::replace(&mut packet, Packet::new(ff));
                        pending = push(tx, PacketMsg::Packet(full), &commands, &quit, true);
                    }
                    None => packet.clear(),
                }
            }
            Ok(false) | Err(_) => {
                eof = true;
                for (_, tx) in r.video.iter().chain(&r.audio) {
                    pending = pending.or(push(tx, PacketMsg::End, &commands, &quit, true));
                }
            }
        }
    }
}

/// Chi decodifica il video: FFmpeg (col processore, o con la scheda video),
/// o rav1d per l'AV1 col processore.
enum Video {
    Ffmpeg(Decoder, Frame),
    Av1(Av1),
}

/// Cosa da' il decodificatore video.
enum Out {
    /// Un fotogramma di FFmpeg (forse ancora sulla scheda video).
    Frame(Frame),
    /// Un fotogramma di rav1d.
    Av1(Av1Picture),
    /// Vuole altri pacchetti.
    Hungry,
    /// Ha dato tutto.
    Done,
}

impl Video {
    /// Il decodificatore per `params`: con la scheda video `card`, se c'e' e
    /// sa il codec; l'AV1 col processore lo fa rav1d (FFmpeg lo sa solo con
    /// la scheda).
    fn open(ff: &'static Ffmpeg, params: &Params, card: Option<&Device>) -> Result<Video, String> {
        if params.codec() == AVCodecID::AV_CODEC_ID_AV1 {
            if let Some(device) = card
                && let Ok(d) = Decoder::open(params, Some(device))
                && d.card().is_some()
            {
                return Ok(Video::Ffmpeg(d, Frame::new(ff)));
            }
            return Ok(Video::Av1(Av1::open(params)?));
        }
        Ok(Video::Ffmpeg(Decoder::open(params, card)?, Frame::new(ff)))
    }

    /// L'API della scheda video con cui prova a decodificare.
    fn card(&self) -> Option<&str> {
        match self {
            Video::Ffmpeg(d, _) => d.card(),
            Video::Av1(_) => None,
        }
    }

    fn send(&mut self, packet: Option<&Packet>) -> Result<(), String> {
        match self {
            Video::Ffmpeg(d, _) => d.send(packet),
            Video::Av1(a) => a.send(packet),
        }
    }

    fn receive(&mut self, ff: &'static Ffmpeg) -> Result<Out, String> {
        Ok(match self {
            Video::Ffmpeg(d, frame) => match d.receive(frame)? {
                Got::Frame => Out::Frame(std::mem::replace(frame, Frame::new(ff))),
                Got::Hungry => Out::Hungry,
                Got::Done => Out::Done,
            },
            Video::Av1(a) => match a.receive()? {
                (Got::Frame, Some(pic)) => Out::Av1(pic),
                (Got::Done, _) => Out::Done,
                _ => Out::Hungry,
            },
        })
    }

    fn flush(&mut self) {
        match self {
            Video::Ffmpeg(d, _) => d.flush(),
            Video::Av1(a) => a.flush(),
        }
    }
}

/// Errori di fila della scheda video prima di tornare al processore (un
/// pacchetto rovinato ne da' uno, un driver che non va tutti).
const CARD_FAILURES: u32 = 3;

/// I primi fotogrammi della scheda video sono una prova: finche' dura si
/// tengono i pacchetti dall'ultimo fotogramma chiave, e se la scheda non va
/// il processore riparte da li', senza salti.
const TRIAL: u32 = 50;
/// ...ma non piu' di tanti pacchetti (una scheda che non da' niente e non
/// dice niente): poi la prova finisce.
const TRIAL_PACKETS: usize = 600;

/// La prova della scheda video: i pacchetti tenuti, e i fotogrammi riusciti.
#[derive(Default)]
struct Trial {
    kept: Vec<Packet>,
    good: u32,
}

/// Da dove mostrare dopo che il processore ha preso il posto della scheda:
/// dopo l'ultimo fotogramma gia' mostrato (quelli prima si rivedrebbero), o
/// dal punto del salto in corso, se e' piu' avanti.
fn resume(from: Option<f64>, shown: Option<f64>) -> Option<f64> {
    match (from, shown) {
        (from, None) => from,
        (None, Some(shown)) => Some(shown + 0.001),
        (Some(from), Some(shown)) => Some(from.max(shown + 0.001)),
    }
}

/// Chi decodifica il video: fotogrammi alla finestra, in ordine.
fn decode_video(
    ff: &'static Ffmpeg, mut decoder: Video, params: Params, origin: f64, packets: Receiver<PacketMsg>,
    out: SyncSender<VideoMsg>,
) {
    let base = params.time_base();
    let mut scaler = Scaler::new(ff);
    let (mut serial, mut from) = (0, None::<f64>);
    let mut last = 0.0;
    // l'ultimo fotogramma mandato alla finestra, in questo turno
    let mut shown = None::<f64>;
    // si dice una volta sola chi decodifica davvero
    let mut told = false;
    // la scheda video: in prova, ed errori di fila
    let mut trial = decoder.card().is_some().then(Trial::default);
    let mut failures = 0;
    // i pacchetti da ridare al processore, se la scheda non va
    let mut replay = VecDeque::new();
    loop {
        let msg = match replay.pop_front() {
            Some(p) => PacketMsg::Packet(p),
            None => match packets.recv() {
                Ok(msg) => msg,
                Err(_) => return,
            },
        };
        // la scheda video non va: si rifa' il decodificatore col processore
        // e gli si ridanno i pacchetti tenuti; i fotogrammi gia' mostrati
        // non si rimostrano
        let mut fail = |decoder: &mut Video, why: &str, trial: &mut Option<Trial>| {
            eprintln!("NicoVideo: la scheda video non va ({why}): si decodifica col processore");
            match Video::open(ff, &params, None) {
                Ok(d) => *decoder = d,
                Err(e) => eprintln!("video: {e}"),
            }
            replay.extend(trial.take().map(|t| t.kept).unwrap_or_default());
        };
        match msg {
            PacketMsg::Packet(p) => {
                // un pacchetto rovinato si salta: il resto si vede lo stesso
                let sent = decoder.send(Some(&p));
                if let Some(t) = &mut trial {
                    if p.key() {
                        t.kept.clear();
                    }
                    t.kept.push(p);
                    if t.kept.len() > TRIAL_PACKETS {
                        trial = None;
                    }
                }
                if let Err(e) = sent
                    && decoder.card().is_some()
                {
                    failures += 1;
                    if failures >= CARD_FAILURES {
                        fail(&mut decoder, &e, &mut trial);
                        from = resume(from, shown);
                        continue;
                    }
                }
            }
            // le tracce si cambiano solo per l'audio
            PacketMsg::Switch(..) => continue,
            PacketMsg::Flush { serial: s, to } => {
                decoder.flush();
                if let Some(t) = &mut trial {
                    t.kept.clear();
                }
                replay.clear();
                (serial, from, shown) = (s, Some(to), None);
                continue;
            }
            PacketMsg::End => {
                let _ = decoder.send(None);
            }
        }
        loop {
            let got = match decoder.receive(ff) {
                Ok(Out::Hungry) => break,
                Ok(Out::Done) => {
                    // svuotato: per ripartire (dopo un salto) va dimenticato
                    decoder.flush();
                    if out.send(VideoMsg::End(serial)).is_err() {
                        return;
                    }
                    break;
                }
                Ok(got) => got,
                Err(e) => {
                    if decoder.card().is_some() {
                        failures += 1;
                        if failures >= CARD_FAILURES {
                            fail(&mut decoder, &e, &mut trial);
                            from = resume(from, shown);
                        }
                    } else {
                        eprintln!("video: {e}");
                    }
                    break;
                }
            };
            failures = 0;
            if let Some(t) = &mut trial {
                t.good += 1;
                if t.good >= TRIAL {
                    trial = None;
                }
            }
            let stamp = match &got {
                Out::Frame(f) => f.time(base),
                Out::Av1(pic) => seconds(pic.timestamp(), base),
                _ => None,
            }
            .map(|t| t - origin);
            let time = stamp.unwrap_or(last + 0.04);
            last = time;
            // dopo un salto, dal punto esatto (mezzo millesimo di tolleranza)
            if from.is_some_and(|to| time < to - 0.0005) {
                continue;
            }
            from = None;
            if !told {
                told = true;
                match (&got, decoder.card()) {
                    (Out::Frame(f), Some(card)) if f.on_card() => {
                        eprintln!("NicoVideo: video decodificato dalla scheda ({card})")
                    }
                    (Out::Frame(_), Some(card)) => eprintln!("NicoVideo: la scheda ({card}) non sa questo video"),
                    (Out::Av1(_), _) => eprintln!("NicoVideo: AV1 decodificato dal processore (rav1d)"),
                    _ => eprintln!("NicoVideo: video decodificato dal processore"),
                }
            }
            let picture = match got {
                // dalla scheda: i pixel tornano in memoria (e la sua
                // superficie torna libera per il prossimo)
                Out::Frame(done) if done.on_card() => {
                    let mut copy = Frame::new(ff);
                    if let Err(e) = done.download(&mut copy) {
                        fail(&mut decoder, &e, &mut trial);
                        from = resume(from, shown);
                        break;
                    }
                    Picture::new(ff, copy, time, &mut scaler)
                }
                Out::Frame(done) => Picture::new(ff, done, time, &mut scaler),
                Out::Av1(pic) => Picture::from_av1(pic, time, params.pixel_aspect()),
                Out::Hungry | Out::Done => continue,
            };
            match picture {
                Ok(p) => {
                    if out.send(VideoMsg::Picture(p, serial)).is_err() {
                        return;
                    }
                    shown = Some(time);
                }
                Err(e) => eprintln!("fotogramma: {e}"),
            }
        }
    }
}

/// Chi decodifica l'audio: campioni all'uscita, nel suo formato, mai troppo
/// avanti.
fn decode_audio(
    ff: &'static Ffmpeg, mut decoder: Decoder, mut stream: Stream, origin: f64, packets: Receiver<PacketMsg>,
    sink: Sink, quit: Arc<AtomicBool>,
) {
    let mut resampler = Resampler::new(ff, sink.format);
    let mut frame = Frame::new(ff);
    let (mut serial, mut from) = (0, None::<f64>);
    let mut next = 0.0;
    let channels = sink.format.channels as usize;
    let rate = sink.format.rate as f64;
    for msg in packets {
        match msg {
            PacketMsg::Packet(p) => {
                let _ = decoder.send(Some(&p));
            }
            PacketMsg::Flush { serial: s, to } => {
                decoder.flush();
                (serial, from) = (s, Some(to));
                continue;
            }
            // un'altra traccia: il resampler si adatta da se' al formato
            PacketMsg::Switch(d, s) => {
                (decoder, stream) = (d, s);
                continue;
            }
            PacketMsg::End => {
                let _ = decoder.send(None);
            }
        }
        loop {
            match decoder.receive(&mut frame) {
                Ok(Got::Frame) => {
                    let time = frame.time(stream.time_base).map_or(next, |t| t - origin);
                    let mut samples = match resampler.convert(&frame) {
                        Ok(s) => s,
                        Err(e) => {
                            eprintln!("audio: {e}");
                            continue;
                        }
                    };
                    let mut time = time;
                    next = time + (samples.len() / channels) as f64 / rate;
                    // dopo un salto, dal punto esatto: via i campioni prima
                    if let Some(to) = from {
                        if next <= to {
                            continue;
                        }
                        let skip = (((to - time) * rate).max(0.0) as usize * channels).min(samples.len());
                        samples.drain(..skip);
                        time = time.max(to);
                        from = None;
                    }
                    // mai troppo avanti: si aspetta che l'uscita consumi
                    while sink.queued() > AUDIO_AHEAD && !quit.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    if quit.load(Ordering::Relaxed) {
                        return;
                    }
                    sink.push(Chunk { serial, time, samples });
                }
                Ok(Got::Hungry) => break,
                Ok(Got::Done) => {
                    decoder.flush();
                    sink.finish(serial);
                    break;
                }
                Err(e) => {
                    eprintln!("audio: {e}");
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::tests::sample;

    /// Gira finche' `done` dice di si' (al piu' 5 secondi veri).
    fn until(player: &mut Player, now: Instant, mut done: impl FnMut(&Player, Tick) -> bool) -> Tick {
        let start = Instant::now();
        loop {
            let tick = player.tick(now);
            if done(player, tick) {
                return tick;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "troppo tempo");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn si_apre_fermo_sul_primo_fotogramma() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let now = Instant::now();
        let mut p = Player::open(&sample("prova.mp4"), Sound::Off).unwrap();
        assert_eq!(p.info.video.as_ref().unwrap().width, 320);
        assert!(!p.playing());
        let tick = until(&mut p, now, |p, _| p.picture().is_some());
        assert_eq!(p.picture().unwrap().time, 0.0);
        assert!(!tick.ended);
        // fermo: il tempo passa ma il fotogramma resta
        let later = until(&mut p, now + Duration::from_secs(1), |_, t| t.wake.is_none());
        assert!(!later.changed);
        assert_eq!(p.picture().unwrap().time, 0.0);
    }

    #[test]
    fn va_a_tempo_e_finisce() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let t0 = Instant::now();
        let mut p = Player::open(&sample("prova.mp4"), Sound::Off).unwrap();
        until(&mut p, t0, |p, _| p.picture().is_some());
        p.play(true, t0);
        // a meta' (un secondo): il fotogramma di 1,00 s
        let half = t0 + Duration::from_millis(1000);
        until(&mut p, half, |p, _| p.picture().is_some_and(|f| f.time >= 0.999));
        let time = p.picture().unwrap().time;
        assert!((time - 1.0).abs() < 0.001, "a meta' il fotogramma di meta', non oltre: {time}");
        assert!((p.position(half) - 1.0).abs() < 1e-9);
        // dopo la fine: fermo alla fine, sull'ultimo
        let tick = until(&mut p, t0 + Duration::from_secs(3), |_, t| t.ended);
        assert!(tick.ended && !p.playing());
        assert!((p.picture().unwrap().time - 1.96).abs() < 0.001);
        assert!((p.position(t0 + Duration::from_secs(9)) - 2.0).abs() < 0.01, "fermo alla fine");
        // di nuovo: dall'inizio
        let again = t0 + Duration::from_secs(10);
        p.play(true, again);
        until(&mut p, again, |p, _| p.picture().is_some_and(|f| f.time == 0.0));
        assert!(p.playing() && !p.ended());
    }

    #[test]
    fn i_tempi_partono_da_zero_anche_se_il_file_no() {
        // in un .ts (come quelli della TV: senza indice, un fotogramma chiave
        // ogni 12) i tempi partono da 1,47 s: si contano dall'inizio del
        // file, e il video comincia subito
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let t0 = Instant::now();
        let mut p = Player::open(&sample("prova.ts"), Sound::Off).unwrap();
        until(&mut p, t0, |p, _| p.picture().is_some());
        let first = p.picture().unwrap().time;
        assert!((0.0..0.05).contains(&first), "il primo quasi a zero: {first}");
        assert!((p.info.duration.unwrap() - 2.0).abs() < 0.05);
        p.play(true, t0);
        // a un secondo, l'ultimo fotogramma prima del secondo
        let half = t0 + Duration::from_millis(1000);
        until(&mut p, half, |p, _| p.picture().is_some_and(|f| f.time >= 0.95));
        let time = p.picture().unwrap().time;
        assert!((0.95..=1.0).contains(&time), "a un secondo, non un secondo e mezzo dopo: {time}");
        // il salto al punto esatto anche senza indice: non al fotogramma
        // chiave dopo (1,93)
        p.seek(1.5, half);
        until(&mut p, half, |p, t| t.changed && p.picture().is_some());
        let time = p.picture().unwrap().time;
        assert!((1.5..1.54).contains(&time), "il salto dove si e' chiesto: {time}");
    }

    #[test]
    fn un_salto_mostra_il_punto_esatto() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let now = Instant::now();
        let mut p = Player::open(&sample("prova.mp4"), Sound::Off).unwrap();
        until(&mut p, now, |p, _| p.picture().is_some());
        // fermo: si salta a 1,5 s e si vede quel fotogramma, non il chiave prima
        p.seek(1.5, now);
        until(&mut p, now, |p, t| t.changed && p.picture().is_some());
        // a 25 al secondo non c'e' un fotogramma a 1,50: il primo dopo, 1,52
        let time = p.picture().unwrap().time;
        assert!((time - 1.52).abs() < 0.001, "dal punto esatto, non dal fotogramma chiave: {time}");
        // due salti di fila: conta l'ultimo
        p.seek(0.4, now);
        p.seek(0.8, now);
        until(&mut p, now, |p, t| t.changed && p.picture().is_some_and(|f| f.time >= 0.7995));
        assert!((p.position(now) - 0.8).abs() < 1e-9);
        // oltre la fine: si resta dentro
        p.seek(99.0, now);
        assert!((p.position(now) - 2.0).abs() < 0.01);
    }

    #[test]
    fn l_audio_arriva_all_uscita_dal_punto_giusto() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let now = Instant::now();
        let sink = crate::suono::tests::sink(48_000, 2);
        let mut p = Player::open(&sample("prova.mkv"), Sound::Sink(sink.clone())).unwrap();
        // senza nessuno che lo consumi si ferma a mezzo secondo avanti
        until(&mut p, now, |_, _| sink.queued() >= AUDIO_AHEAD);
        std::thread::sleep(Duration::from_millis(50));
        let queued = sink.queued();
        assert!(queued < AUDIO_AHEAD + Duration::from_millis(100), "non oltre: {queued:?}");
        // dopo un salto la coda riparte dal punto nuovo
        p.seek(1.0, now);
        until(&mut p, now, |_, _| sink.queued() > Duration::ZERO);
        assert!(!sink.drained());
    }

    #[test]
    fn l_av1_lo_decodifica_rav1d_anche_dopo_un_salto() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let now = Instant::now();
        let mut p = Player::open(&sample("prova-av1.mp4"), Sound::Off).unwrap();
        assert_eq!(p.info.video.as_ref().unwrap().codec, "av1");
        until(&mut p, now, |p, _| p.picture().is_some());
        let pic = p.picture().unwrap();
        assert_eq!((pic.width, pic.height, pic.planes, pic.bytes), (320, 180, 3, 1));
        assert_eq!(pic.time, 0.0);
        assert_eq!(pic.color.matrix, crate::fotogramma::Matrix::Bt709, "dall'intestazione di AV1");
        assert!(pic.plane(0).data.iter().any(|&v| v > 100), "c'e' l'immagine");
        // il salto al punto esatto, dal fotogramma chiave prima
        p.seek(1.5, now);
        until(&mut p, now, |p, t| t.changed && p.picture().is_some());
        let time = p.picture().unwrap().time;
        assert!((time - 1.52).abs() < 0.001, "dal punto esatto: {time}");
        // fino alla fine
        p.play(true, now);
        let tick = until(&mut p, now + Duration::from_secs(3), |_, t| t.ended);
        assert!(tick.ended);
        assert!((p.picture().unwrap().time - 1.96).abs() < 0.001);
    }

    /// Il testo delle battute da mostrare adesso.
    fn cue_text(p: &Player, now: Instant) -> Vec<String> {
        use crate::sottotitoli::Content;
        p.cues(now)
            .iter()
            .filter_map(|c| match &c.content {
                Content::Text(t) => Some(t.clone()),
                Content::Bitmaps(_) => None,
            })
            .collect()
    }

    #[test]
    fn le_tracce_audio_e_i_sottotitoli_dentro_il_file() {
        use crate::sottotitoli::language_name;
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let now = Instant::now();
        let sink = crate::suono::tests::sink(48_000, 2);
        let mut p = Player::open(&sample("prova-tracce.mkv"), Sound::Sink(sink.clone())).unwrap();
        let (ita, eng) = (language_name("ita").unwrap(), language_name("eng").unwrap());
        let (audio, on) = p.audio_tracks();
        assert_eq!(audio, [ita.to_owned(), format!("{eng} · Originale")]);
        assert_eq!(on, Some(0), "quella predefinita");
        let (subs, on) = p.subtitle_tracks();
        assert_eq!(subs, [ita, eng]);
        assert_eq!(on, Some(1), "quelli segnati come predefiniti");
        // le battute arrivano con il resto, e si vedono al loro momento
        p.seek(0.5, now);
        until(&mut p, now, |p, _| !p.cues(now).is_empty());
        assert_eq!(cue_text(&p, now), ["Hello, world"], "senza gli stili di ASS");
        // gli altri: si rilegge da dove si era
        p.choose_subtitles(Some(0), now);
        assert_eq!(p.subtitle_tracks().1, Some(0));
        until(&mut p, now, |p, _| !p.cues(now).is_empty());
        assert_eq!(cue_text(&p, now), ["Ciao, sono un sottotitolo"]);
        // nessuno
        p.choose_subtitles(None, now);
        p.tick(now);
        assert!(p.cues(now).is_empty());
        // l'altra traccia audio: si sente da qui
        p.choose_audio(1, now);
        assert_eq!(p.audio_tracks().1, Some(1));
        until(&mut p, now, |_, _| sink.queued() > Duration::ZERO);
    }

    #[test]
    fn i_sottotitoli_in_un_file_accanto_si_mostrano_subito() {
        use crate::sottotitoli::language_name;
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let dir = std::env::temp_dir().join(format!("nicovideo-accanto-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(sample("prova.mp4"), dir.join("Film.mp4")).unwrap();
        std::fs::write(dir.join("Film.it.srt"), "1\n00:00:00,500 --> 00:00:01,500\nDal file\n").unwrap();
        let now = Instant::now();
        let mut p = Player::open(&dir.join("Film.mp4"), Sound::Off).unwrap();
        assert_eq!(p.subtitle_tracks(), (vec![language_name("it").unwrap().to_owned()], Some(0)));
        p.seek(1.0, now);
        assert_eq!(cue_text(&p, now), ["Dal file"]);
        // il tasto dei sottotitoli: nessuno, poi di nuovo il file
        p.next_subtitles(now);
        assert_eq!(p.subtitle_tracks().1, None);
        assert!(p.cues(now).is_empty());
        p.next_subtitles(now);
        assert_eq!(p.subtitle_tracks().1, Some(0));
        assert_eq!(cue_text(&p, now), ["Dal file"]);
        // uno trascinato, con un altro nome: si aggiunge e si mostra
        std::fs::write(dir.join("altro.srt"), "1\n00:00:00,000 --> 00:00:05,000\nTrascinato\n").unwrap();
        p.add_subtitles(&dir.join("altro.srt"), now);
        assert_eq!(p.subtitle_tracks().0.len(), 2);
        assert_eq!(p.subtitle_tracks().1, Some(1));
        assert_eq!(cue_text(&p, now), ["Trascinato"]);
        drop(p);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quali_sottotitoli_all_apertura() {
        let track = |stream, language: &str, default, forced| Track {
            stream,
            kind: Kind::Subtitles,
            language: Some(language.into()),
            title: None,
            codec: "subrip".into(),
            default,
            forced,
        };
        let video = Path::new("/v/Film.mkv");
        let ours = ["it", "ita"];
        // niente da mostrare
        assert_eq!(default_subtitles(video, &[], &[track(2, "eng", false, false)], &ours), None);
        // i forzati prima dei predefiniti, meglio se nella nostra lingua
        let tracks = [track(2, "eng", true, false), track(3, "eng", false, true), track(4, "ita", false, true)];
        assert_eq!(default_subtitles(video, &[], &tracks, &ours), Some(Chosen::Stream(4)));
        assert_eq!(default_subtitles(video, &[], &tracks[..2], &ours), Some(Chosen::Stream(3)));
        assert_eq!(default_subtitles(video, &[], &tracks[..1], &ours), Some(Chosen::Stream(2)));
        // un file accanto vince: quello nella nostra lingua, o quello senza lingua
        let files = [PathBuf::from("/v/Film.en.srt"), PathBuf::from("/v/Film.it.srt"), PathBuf::from("/v/Film.srt")];
        assert_eq!(default_subtitles(video, &files, &tracks, &ours), Some(Chosen::File(1)));
        assert_eq!(default_subtitles(video, &files, &tracks, &["xx"]), Some(Chosen::File(2)));
        assert_eq!(default_subtitles(video, &files[..1], &tracks, &["xx"]), Some(Chosen::File(0)));
    }

    #[test]
    fn dopo_la_scheda_il_processore_non_rimostra_niente() {
        // niente mostrato: da dove si era (o dal salto)
        assert_eq!(resume(None, None), None);
        assert_eq!(resume(Some(10.0), None), Some(10.0));
        // dopo l'ultimo mostrato
        assert_eq!(resume(None, Some(4.0)), Some(4.001));
        // un salto in avanti ancora in corso vince
        assert_eq!(resume(Some(30.0), Some(4.0)), Some(30.0));
    }

    #[test]
    fn perche_un_file_non_si_apre() {
        let Some(_) = crate::ffmpeg::tests::ffmpeg() else { return };
        let trouble = |path: &Path| Player::open(path, Sound::Off).err().map(|e| e.trouble);
        let not = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert_eq!(trouble(&not), Some(Trouble::Unreadable));
        assert_eq!(trouble(&sample("non-c-e.mp4")), Some(Trouble::Missing));
    }
}
