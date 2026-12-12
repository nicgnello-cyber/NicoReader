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
use crate::media::{Decoder, Frame, Got, Info, Input, Packet, Params, Stream, seconds};
use crate::orologio::Clock;
use crate::ricampiona::Resampler;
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
    Seek { to: f64, serial: u64 },
}

/// Cosa arriva a un decodificatore.
enum PacketMsg {
    Packet(Packet),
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
    quit: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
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

        let (pictures_tx, pictures) = mpsc::sync_channel(PICTURES);
        let video_route = match video {
            Some(stream) => {
                // i parametri restano al thread: se la scheda video si
                // rompe a meta', rifa' il decodificatore col processore
                let params = input.params(stream).map_err(other)?;
                let decoder = Video::open(ff, &params, hardware::device(ff)).map_err(other)?;
                let (tx, rx) = mpsc::sync_channel(PACKETS);
                let work = move || decode_video(ff, decoder, params, rx, pictures_tx);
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
                let work = move || decode_audio(ff, decoder, stream, rx, sink, quit);
                threads.push(spawn("audio", work).map_err(other)?);
                Some((stream.index, tx))
            }
            _ => None,
        };
        let reader_quit = quit.clone();
        let work = move || read(ff, input, video_route, audio_route, command_rx, reader_quit);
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
            quit,
            threads,
        })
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

/// Chi legge: i pacchetti ai decodificatori, e i salti.
fn read(
    ff: &'static Ffmpeg, mut input: Input, video: Option<(i32, SyncSender<PacketMsg>)>,
    audio: Option<(i32, SyncSender<PacketMsg>)>, commands: Receiver<Command>, quit: Arc<AtomicBool>,
) {
    let routes: Vec<_> = video.into_iter().chain(audio).collect();
    let mut packet = Packet::new(ff);
    let mut eof = false;
    let mut pending = None;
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
        if let Some(Command::Seek { to, serial }) = cmd {
            if let Err(e) = input.seek(to) {
                eprintln!("salto: {e}");
            }
            eof = false;
            for (_, tx) in &routes {
                pending = pending.or(push(tx, PacketMsg::Flush { serial, to }, &commands, &quit, false));
            }
            continue;
        }
        if eof {
            continue;
        }
        match input.read(&mut packet) {
            Ok(true) => match routes.iter().find(|(index, _)| *index == packet.stream()) {
                Some((_, tx)) => {
                    let full = std::mem::replace(&mut packet, Packet::new(ff));
                    pending = push(tx, PacketMsg::Packet(full), &commands, &quit, true);
                }
                None => packet.clear(),
            },
            Ok(false) | Err(_) => {
                eof = true;
                for (_, tx) in &routes {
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
    ff: &'static Ffmpeg, mut decoder: Video, params: Params, packets: Receiver<PacketMsg>, out: SyncSender<VideoMsg>,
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
            };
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
    ff: &'static Ffmpeg, mut decoder: Decoder, stream: Stream, packets: Receiver<PacketMsg>, sink: Sink,
    quit: Arc<AtomicBool>,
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
            PacketMsg::End => {
                let _ = decoder.send(None);
            }
        }
        loop {
            match decoder.receive(&mut frame) {
                Ok(Got::Frame) => {
                    let time = frame.time(stream.time_base).unwrap_or(next);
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
