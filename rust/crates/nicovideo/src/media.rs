//! Un video aperto con FFmpeg: il file, i suoi flussi (il video e l'audio
//! migliori), i decodificatori, i pacchetti e i fotogrammi. Ogni oggetto di
//! FFmpeg sta in una struttura che lo libera quando non serve piu': fuori da
//! qui niente puntatori.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr;

use crate::ffmpeg::{self, AVMediaType, AVRational, AvError, Ffmpeg};
use crate::hardware::{self, Device};
use crate::sottotitoli::{self, Bitmap, Content, Cue};
use nico_aspetto::lingua::t;

/// Quanto dura e cosa c'e' dentro.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Info {
    /// In secondi, se il contenitore lo dice.
    pub duration: Option<f64>,
    pub video: Option<VideoInfo>,
    pub audio: Option<AudioInfo>,
    /// Il titolo scritto nel file, se c'e'.
    pub title: Option<String>,
}

/// Di che tipo e' una traccia fra cui scegliere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Audio,
    Subtitles,
}

/// Una traccia audio o di sottotitoli del file.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Il flusso nel file.
    pub stream: i32,
    pub kind: Kind,
    /// Il codice della lingua, se il file lo dice ("ita", "eng").
    pub language: Option<String>,
    pub title: Option<String>,
    pub codec: String,
    /// Segnata come quella da scegliere.
    pub default: bool,
    /// Sottotitoli da mostrare sempre (le scritte in un'altra lingua).
    pub forced: bool,
}

impl Track {
    /// Il nome nel menu: la lingua per esteso (se la si riconosce) e il
    /// titolo; senza niente dei due, "Traccia n".
    pub fn label(&self, n: usize) -> String {
        let language = self.language.as_deref().map(|l| sottotitoli::language_name(l).unwrap_or(l).to_owned());
        let mut parts: Vec<String> = language.into_iter().chain(self.title.clone()).collect();
        if self.forced && self.kind == Kind::Subtitles {
            parts.push(t("forzati", "forced").into());
        }
        if parts.is_empty() {
            return format!("{} {n}", t("Traccia", "Track"));
        }
        parts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        parts.join(" · ")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    /// Larghezza / altezza come si vede (con i pixel non quadrati).
    pub aspect: f64,
    pub codec: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioInfo {
    pub rate: u32,
    pub channels: u32,
    pub codec: String,
}

/// Un tempo di FFmpeg in secondi; `None` se manca.
pub fn seconds(ts: i64, base: AVRational) -> Option<f64> {
    (ts != ffmpeg::AV_NOPTS_VALUE && base.den != 0).then(|| ts as f64 * base.num as f64 / base.den as f64)
}

/// Il file aperto.
pub struct Input {
    ff: &'static Ffmpeg,
    ctx: *mut ffmpeg::AVFormatContext,
}

// SAFETY: il contesto si usa da un thread alla volta (quello che legge)
unsafe impl Send for Input {}

impl Drop for Input {
    fn drop(&mut self) {
        // SAFETY: aperto da avformat_open_input, chiuso una volta sola
        unsafe { self.ff.format.avformat_close_input(&mut self.ctx) };
    }
}

/// Un flusso del file: il suo numero e la sua base dei tempi.
#[derive(Clone, Copy, Debug)]
pub struct Stream {
    pub index: i32,
    pub time_base: AVRational,
}

impl Input {
    /// Apre `path` e ne legge l'inizio per capire cosa contiene.
    pub fn open(ff: &'static Ffmpeg, path: &Path) -> Result<Input, AvError> {
        // uno zero nel nome: un file cosi' non puo' esserci
        let name = CString::new(path.to_string_lossy().as_bytes())
            .map_err(|_| AvError { code: ffmpeg::AVERROR_ENOENT, text: "nome con uno zero".into() })?;
        let mut ctx = ptr::null_mut();
        // SAFETY: ctx nullo, il nome e' una stringa C valida
        let err = unsafe { ff.format.avformat_open_input(&mut ctx, name.as_ptr(), ptr::null(), ptr::null_mut()) };
        if err < 0 {
            return Err(AvError::new(ff, err));
        }
        let input = Input { ff, ctx };
        // SAFETY: contesto appena aperto
        let err = unsafe { ff.format.avformat_find_stream_info(input.ctx, ptr::null_mut()) };
        if err < 0 {
            return Err(AvError::new(ff, err));
        }
        Ok(input)
    }

    /// Il file ha l'indice dei fotogrammi chiave (MP4, MKV, AVI: si salta
    /// dritti al fotogramma chiave giusto).
    fn indexed(&self) -> bool {
        // SAFETY: contesto aperto, flussi suoi
        unsafe {
            (0..(*self.ctx).nb_streams as i32)
                .filter_map(|i| self.stream(i))
                .any(|st| self.ff.format.avformat_index_get_entries_count(st) > 0)
        }
    }

    /// Quando comincia il file, nei tempi dei suoi pacchetti (0 di solito;
    /// nei .ts della TV, e in qualche MP4, piu' avanti): i tempi di NicoVideo
    /// si contano da qui.
    pub fn start(&self) -> f64 {
        // SAFETY: contesto aperto
        let start = unsafe { (*self.ctx).start_time };
        seconds(start, AVRational { num: 1, den: ffmpeg::AV_TIME_BASE }).unwrap_or(0.0)
    }

    /// Le tracce audio e di sottotitoli che si sanno decodificare, in
    /// ordine (senza le copertine, che per FFmpeg sono video).
    pub fn tracks(&self) -> Vec<Track> {
        let ff = self.ff;
        // SAFETY: contesto aperto; flussi e loro parametri letti senza cambiarli
        unsafe {
            (0..(*self.ctx).nb_streams as i32)
                .filter_map(|index| {
                    let st = self.stream(index)?;
                    let par = (*st).codecpar;
                    let kind = match (*par).codec_type {
                        AVMediaType::AVMEDIA_TYPE_AUDIO => Kind::Audio,
                        AVMediaType::AVMEDIA_TYPE_SUBTITLE => Kind::Subtitles,
                        _ => return None,
                    };
                    let codec = ff.codec.avcodec_find_decoder((*par).codec_id);
                    if codec.is_null() || (*st).disposition & ffmpeg::AV_DISPOSITION_ATTACHED_PIC != 0 {
                        return None;
                    }
                    let meta = (*st).metadata;
                    Some(Track {
                        stream: index,
                        kind,
                        language: dict(ff, meta, c"language").filter(|l| !l.is_empty() && l != "und"),
                        title: dict(ff, meta, c"title").filter(|t| !t.trim().is_empty()),
                        codec: cstr((*codec).name),
                        default: (*st).disposition & ffmpeg::AV_DISPOSITION_DEFAULT != 0,
                        forced: (*st).disposition & ffmpeg::AV_DISPOSITION_FORCED != 0,
                    })
                })
                .collect()
        }
    }

    /// Il flusso `index`, con la sua base dei tempi.
    pub fn stream_at(&self, index: i32) -> Option<Stream> {
        let st = self.stream(index)?;
        // SAFETY: flusso del contesto
        Some(Stream { index, time_base: unsafe { (*st).time_base } })
    }

    /// C'e' un flusso di questo tipo, che si sappia decodificare o no.
    pub fn has(&self, kind: AVMediaType::Type) -> bool {
        // SAFETY: contesto aperto; nessun decodificatore richiesto
        unsafe { self.ff.format.av_find_best_stream(self.ctx, kind, -1, -1, ptr::null_mut(), 0) >= 0 }
    }

    /// Il flusso migliore di questo tipo (FFmpeg sceglie: il piu' grande, o
    /// quello segnato come principale), se c'e' e si sa decodificare.
    pub fn best(&self, kind: AVMediaType::Type) -> Option<Stream> {
        // SAFETY: contesto aperto; nessun decodificatore richiesto
        let index = unsafe { self.ff.format.av_find_best_stream(self.ctx, kind, -1, -1, ptr::null_mut(), 0) };
        let stream = self.stream(index)?;
        // SAFETY: flusso del contesto, con i suoi parametri; l'AV1 lo sa
        // sempre rav1d (av1.rs), anche senza il decodificatore di FFmpeg
        let found = unsafe {
            let id = (*(*stream).codecpar).codec_id;
            id == ffmpeg::AVCodecID::AV_CODEC_ID_AV1 || !self.ff.codec.avcodec_find_decoder(id).is_null()
        };
        // SAFETY: come sopra
        found.then(|| Stream { index, time_base: unsafe { (*stream).time_base } })
    }

    fn stream(&self, index: i32) -> Option<*mut ffmpeg::AVStream> {
        // SAFETY: si legge solo dentro nb_streams
        unsafe {
            let n = (*self.ctx).nb_streams as i32;
            (0..n).contains(&index).then(|| *(*self.ctx).streams.add(index as usize))
        }
    }

    /// Cosa c'e' dentro, con i flussi scelti.
    pub fn info(&self, video: Option<Stream>, audio: Option<Stream>) -> Info {
        let ff = self.ff;
        // SAFETY: contesto aperto, flussi suoi, parametri letti senza cambiarli
        unsafe {
            let duration =
                seconds((*self.ctx).duration, AVRational { num: 1, den: ffmpeg::AV_TIME_BASE }).filter(|d| *d > 0.0);
            let codec_name = |id| {
                let codec = ff.codec.avcodec_find_decoder(id);
                if codec.is_null() { String::new() } else { cstr((*codec).name) }
            };
            let video = video.and_then(|s| self.stream(s.index)).map(|st| {
                let par = &*(*st).codecpar;
                let sar = if par.sample_aspect_ratio.num > 0 && par.sample_aspect_ratio.den > 0 {
                    par.sample_aspect_ratio.num as f64 / par.sample_aspect_ratio.den as f64
                } else {
                    1.0
                };
                let (w, h) = (par.width.max(1) as u32, par.height.max(1) as u32);
                VideoInfo { width: w, height: h, aspect: w as f64 * sar / h as f64, codec: codec_name(par.codec_id) }
            });
            let audio = audio.and_then(|s| self.stream(s.index)).map(|st| {
                let par = &*(*st).codecpar;
                AudioInfo {
                    rate: par.sample_rate.max(0) as u32,
                    channels: par.ch_layout.nb_channels.max(0) as u32,
                    codec: codec_name(par.codec_id),
                }
            });
            let title = dict(ff, (*self.ctx).metadata, c"title").filter(|t| !t.trim().is_empty());
            Info { duration, video, audio, title }
        }
    }

    /// I parametri del flusso, copiati: bastano per farne il decodificatore,
    /// anche dopo e lontano dal file.
    pub fn params(&self, stream: Stream) -> Result<Params, String> {
        let st = self.stream(stream.index).ok_or("flusso che non c'e'")?;
        // SAFETY: i parametri del flusso, finche' il file e' aperto
        unsafe { Params::copy(self.ff, (*st).codecpar, stream.time_base) }
    }

    /// Un decodificatore per il flusso, che usa tutti i processori, e la
    /// scheda video `card` se c'e' e se sa il codec (vedi hardware.rs).
    pub fn decoder(&self, stream: Stream, card: Option<&Device>) -> Result<Decoder, String> {
        Decoder::open(&self.params(stream)?, card)
    }

    /// Il pacchetto dopo; `Ok(false)` alla fine del file.
    pub fn read(&mut self, packet: &mut Packet) -> Result<bool, String> {
        // SAFETY: contesto aperto, pacchetto vuoto (lo si svuota dopo l'uso)
        let err = unsafe { self.ff.format.av_read_frame(self.ctx, packet.ptr) };
        match err {
            0 => Ok(true),
            ffmpeg::AVERROR_EOF => Ok(false),
            e => Err(ffmpeg::error_text(self.ff, e)),
        }
    }

    /// Va al fotogramma chiave prima di `at` secondi (poi si decodifica fino
    /// al punto esatto).
    pub fn seek(&mut self, at: f64) -> Result<(), String> {
        // senza indice dei fotogrammi chiave (i .ts della TV) FFmpeg cerca
        // per tempo dentro il file, e atterra dopo il fotogramma chiave: si
        // chiede un po' prima, e fino al punto esatto salta chi decodifica.
        // I tempi del file partono da start()
        let margin = if self.indexed() { 0.0 } else { SEEK_MARGIN };
        let ts = (((at - margin).max(0.0) + self.start()) * ffmpeg::AV_TIME_BASE as f64) as i64;
        // SAFETY: contesto aperto; -1: tempi in AV_TIME_BASE
        let err = unsafe { self.ff.format.avformat_seek_file(self.ctx, -1, i64::MIN, ts, ts, 0) };
        if err < 0 { Err(ffmpeg::error_text(self.ff, err)) } else { Ok(()) }
    }
}

/// Quanto prima del punto chiesto si salta, nei file senza indice: piu' di
/// un gruppo di fotogrammi della TV (mezzo secondo, di solito).
const SEEK_MARGIN: f64 = 1.5;

/// Una voce del dizionario di FFmpeg.
unsafe fn dict(ff: &Ffmpeg, dict: *const ffmpeg::AVDictionary, key: &CStr) -> Option<String> {
    // SAFETY: dizionario di FFmpeg (anche nullo), chiave C valida
    let entry = unsafe { ff.util.av_dict_get(dict, key.as_ptr(), ptr::null(), 0) };
    // SAFETY: voce del dizionario, con valore C valido
    (!entry.is_null()).then(|| unsafe { cstr((*entry).value) })
}

/// Una stringa C di FFmpeg (anche nulla).
unsafe fn cstr(p: *const std::os::raw::c_char) -> String {
    // SAFETY: stringa C valida, o nulla
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

/// Un decodificatore.
/// I parametri di un flusso (il codec, le misure, i suoi dati d'avvio) e la
/// sua base dei tempi: quanto serve a farne un decodificatore.
pub struct Params {
    ff: &'static Ffmpeg,
    ptr: *mut ffmpeg::AVCodecParameters,
    time_base: AVRational,
}

// SAFETY: la copia e' sua, e si legge da un thread alla volta
unsafe impl Send for Params {}

impl Params {
    /// Il codec del flusso.
    pub fn codec(&self) -> ffmpeg::AVCodecID::Type {
        // SAFETY: parametri validi, nostri
        unsafe { (*self.ptr).codec_id }
    }

    /// I suoi dati d'avvio (le intestazioni del codec), anche vuoti.
    pub fn extradata(&self) -> &[u8] {
        // SAFETY: parametri validi; `extradata` lungo `extradata_size`
        unsafe {
            let p = &*self.ptr;
            if p.extradata.is_null() || p.extradata_size <= 0 {
                return &[];
            }
            std::slice::from_raw_parts(p.extradata, p.extradata_size as usize)
        }
    }

    pub fn time_base(&self) -> AVRational {
        self.time_base
    }

    /// Larghezza / altezza di un pixel (1: quadrato, anche se non si sa).
    pub fn pixel_aspect(&self) -> f64 {
        // SAFETY: parametri validi, nostri
        let sar = unsafe { (*self.ptr).sample_aspect_ratio };
        if sar.num > 0 && sar.den > 0 { sar.num as f64 / sar.den as f64 } else { 1.0 }
    }

    /// Una copia di `from`.
    ///
    /// # Safety
    /// `from` sono parametri validi di FFmpeg.
    unsafe fn copy(
        ff: &'static Ffmpeg, from: *const ffmpeg::AVCodecParameters, time_base: AVRational,
    ) -> Result<Params, String> {
        // SAFETY: allocazione, poi copia da parametri validi (per chi chiama)
        unsafe {
            let ptr = ff.codec.avcodec_parameters_alloc();
            if ptr.is_null() {
                return Err("memoria finita".into());
            }
            let params = Params { ff, ptr, time_base };
            let err = ff.codec.avcodec_parameters_copy(ptr, from);
            if err < 0 {
                return Err(ffmpeg::error_text(ff, err));
            }
            Ok(params)
        }
    }
}

impl Drop for Params {
    fn drop(&mut self) {
        // SAFETY: allocati da avcodec_parameters_alloc, liberati una volta
        unsafe { self.ff.codec.avcodec_parameters_free(&mut self.ptr) };
    }
}

pub struct Decoder {
    ff: &'static Ffmpeg,
    pub(crate) ctx: *mut ffmpeg::AVCodecContext,
    /// L'API della scheda video che puo' usare ("vulkan"...), se la usa.
    card: Option<String>,
}

// SAFETY: si usa da un thread alla volta (quello che decodifica)
unsafe impl Send for Decoder {}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: allocato da avcodec_alloc_context3, liberato una volta
        unsafe { self.ff.codec.avcodec_free_context(&mut self.ctx) };
    }
}

/// Com'e' andato un passo del decodificatore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    /// Un fotogramma (o un pezzo di audio) pronto.
    Frame,
    /// Vuole altri pacchetti.
    Hungry,
    /// Ha dato tutto (dopo la fine del file).
    Done,
}

impl Decoder {
    /// Un decodificatore per il flusso di `params`, che usa tutti i
    /// processori, e la scheda video `card` se c'e' e se sa il codec (vedi
    /// hardware.rs).
    pub fn open(params: &Params, card: Option<&Device>) -> Result<Decoder, String> {
        let ff = params.ff;
        // SAFETY: parametri validi (loro copia); il contesto nuovo si libera
        // con Decoder
        unsafe {
            let par = params.ptr;
            let codec = ff.codec.avcodec_find_decoder((*par).codec_id);
            if codec.is_null() {
                return Err("formato che questo NicoVideo non sa leggere".into());
            }
            let ctx = ff.codec.avcodec_alloc_context3(codec);
            if ctx.is_null() {
                return Err("memoria finita".into());
            }
            let mut decoder = Decoder { ff, ctx, card: None };
            let err = ff.codec.avcodec_parameters_to_context(ctx, par);
            if err < 0 {
                return Err(ffmpeg::error_text(ff, err));
            }
            if let Some(device) = card {
                decoder.card = hardware::attach(ff, ctx, codec, device).map(|_| device.name());
            }
            (*ctx).pkt_timebase = params.time_base;
            // 0: tanti thread quanti i processori; a fotogrammi e a fette
            (*ctx).thread_count = 0;
            (*ctx).thread_type = ffmpeg::FF_THREAD_FRAME | ffmpeg::FF_THREAD_SLICE;
            let err = ff.codec.avcodec_open2(ctx, codec, ptr::null_mut());
            if err < 0 {
                return Err(ffmpeg::error_text(ff, err));
            }
            Ok(decoder)
        }
    }

    /// La battuta del pacchetto di sottotitoli `packet`, se ce n'e' una. Le
    /// immagini stanno su una tela grande quanto dice il decodificatore, o
    /// `canvas` (la misura del video) se non lo dice.
    pub fn subtitle(&mut self, packet: &Packet, canvas: (u32, u32)) -> Result<Option<Cue>, String> {
        let ff = self.ff;
        // SAFETY: decodificatore di sottotitoli aperto; `sub` la riempie
        // FFmpeg e la si libera con avsubtitle_free
        unsafe {
            let mut sub: ffmpeg::AVSubtitle = std::mem::zeroed();
            let mut got = 0;
            let err = ff.codec.avcodec_decode_subtitle2(self.ctx, &mut sub, &mut got, packet.ptr);
            if err < 0 {
                return Err(ffmpeg::error_text(ff, err));
            }
            if got == 0 {
                return Ok(None);
            }
            let canvas = match ((*self.ctx).width, (*self.ctx).height) {
                (w, h) if w > 0 && h > 0 => (w as u32, h as u32),
                _ => canvas,
            };
            let base = seconds(sub.pts, AVRational { num: 1, den: ffmpeg::AV_TIME_BASE })
                .or_else(|| seconds(packet.pts(), (*self.ctx).pkt_timebase))
                .unwrap_or(0.0);
            let cue = cue(&sub, base, canvas);
            ff.codec.avsubtitle_free(&mut sub);
            Ok(cue)
        }
    }

    /// L'API della scheda video con cui prova a decodificare (FFmpeg torna
    /// al processore da solo se la scheda non sa quel profilo: lo dicono i
    /// fotogrammi, con [`Frame::on_card`]).
    pub fn card(&self) -> Option<&str> {
        self.card.as_deref()
    }

    /// Gli si da' un pacchetto (o `None`: non ce ne sono altri, si svuota).
    pub fn send(&mut self, packet: Option<&Packet>) -> Result<(), String> {
        let p = packet.map_or(ptr::null(), |p| p.ptr.cast_const());
        // SAFETY: decodificatore aperto, pacchetto valido o nullo
        let err = unsafe { self.ff.codec.avcodec_send_packet(self.ctx, p) };
        // EAGAIN: ha fotogrammi da dare prima; EOF: gia' svuotato
        if err < 0 && err != ffmpeg::AVERROR_EAGAIN && err != ffmpeg::AVERROR_EOF {
            return Err(ffmpeg::error_text(self.ff, err));
        }
        Ok(())
    }

    /// Il fotogramma dopo, in `frame`.
    pub fn receive(&mut self, frame: &mut Frame) -> Result<Got, String> {
        // SAFETY: decodificatore aperto, fotogramma allocato
        let err = unsafe { self.ff.codec.avcodec_receive_frame(self.ctx, frame.ptr) };
        match err {
            0 => Ok(Got::Frame),
            ffmpeg::AVERROR_EAGAIN => Ok(Got::Hungry),
            ffmpeg::AVERROR_EOF => Ok(Got::Done),
            e => Err(ffmpeg::error_text(self.ff, e)),
        }
    }

    /// Dimentica cio' che stava decodificando (dopo un salto).
    pub fn flush(&mut self) {
        // SAFETY: decodificatore aperto
        unsafe { self.ff.codec.avcodec_flush_buffers(self.ctx) };
    }
}

/// Un pacchetto letto dal file.
pub struct Packet {
    ff: &'static Ffmpeg,
    ptr: *mut ffmpeg::AVPacket,
}

// SAFETY: il pacchetto e' suo (lo si passa da un thread all'altro, mai
// insieme)
unsafe impl Send for Packet {}

impl Packet {
    pub fn new(ff: &'static Ffmpeg) -> Packet {
        // SAFETY: allocazione; nullo solo senza memoria
        let ptr = unsafe { ff.codec.av_packet_alloc() };
        assert!(!ptr.is_null(), "memoria finita");
        Packet { ff, ptr }
    }

    /// Lo svuota, per rileggerci dentro.
    pub fn clear(&mut self) {
        // SAFETY: pacchetto allocato
        unsafe { self.ff.codec.av_packet_unref(self.ptr) };
    }

    /// Il flusso a cui appartiene.
    pub fn stream(&self) -> i32 {
        // SAFETY: pacchetto allocato
        unsafe { (*self.ptr).stream_index }
    }

    /// I suoi byte.
    pub fn data(&self) -> &[u8] {
        // SAFETY: pacchetto allocato; `data` lungo `size` (o nullo, vuoto)
        unsafe {
            let p = &*self.ptr;
            if p.data.is_null() || p.size <= 0 {
                return &[];
            }
            std::slice::from_raw_parts(p.data, p.size as usize)
        }
    }

    /// Quando va mostrato, nella base dei tempi del suo flusso (o quando va
    /// decodificato, se il file non lo dice).
    pub fn pts(&self) -> i64 {
        // SAFETY: pacchetto allocato
        let p = unsafe { &*self.ptr };
        if p.pts != ffmpeg::AV_NOPTS_VALUE { p.pts } else { p.dts }
    }

    /// Comincia un fotogramma chiave: da qui si decodifica senza quelli prima.
    pub fn key(&self) -> bool {
        // SAFETY: pacchetto allocato
        unsafe { (*self.ptr).flags & ffmpeg::AV_PKT_FLAG_KEY != 0 }
    }
}

impl Drop for Packet {
    fn drop(&mut self) {
        // SAFETY: allocato da av_packet_alloc, liberato una volta
        unsafe { self.ff.codec.av_packet_free(&mut self.ptr) };
    }
}

/// Un fotogramma decodificato (o un pezzo di audio).
pub struct Frame {
    ff: &'static Ffmpeg,
    pub(crate) ptr: *mut ffmpeg::AVFrame,
}

// SAFETY: il fotogramma e' suo, con i suoi dati (contati da FFmpeg): passa
// da un thread all'altro, mai usato insieme
unsafe impl Send for Frame {}

impl Frame {
    pub fn new(ff: &'static Ffmpeg) -> Frame {
        // SAFETY: allocazione; nullo solo senza memoria
        let ptr = unsafe { ff.util.av_frame_alloc() };
        assert!(!ptr.is_null(), "memoria finita");
        Frame { ff, ptr }
    }

    /// Il suo tempo in secondi, nella base `base`.
    pub fn time(&self, base: AVRational) -> Option<f64> {
        // SAFETY: fotogramma allocato
        let ts = unsafe { (*self.ptr).best_effort_timestamp };
        seconds(ts, base)
    }

    pub fn raw(&self) -> &ffmpeg::AVFrame {
        // SAFETY: fotogramma allocato, vive quanto self
        unsafe { &*self.ptr }
    }

    /// Decodificato dalla scheda video: i pixel stanno ancora la'.
    pub fn on_card(&self) -> bool {
        !self.raw().hw_frames_ctx.is_null()
    }

    /// Porta in `into` i pixel di un fotogramma che sta sulla scheda video
    /// (NV12, P010...), con i suoi tempi e i suoi colori.
    pub fn download(&self, into: &mut Frame) -> Result<(), String> {
        // SAFETY: fotogrammi allocati; `into` si svuota prima
        unsafe {
            self.ff.util.av_frame_unref(into.ptr);
            let err = self.ff.util.av_hwframe_transfer_data(into.ptr, self.ptr, 0);
            if err < 0 {
                return Err(ffmpeg::error_text(self.ff, err));
            }
            let err = self.ff.util.av_frame_copy_props(into.ptr, self.ptr);
            if err < 0 {
                return Err(ffmpeg::error_text(self.ff, err));
            }
        }
        Ok(())
    }
}

/// La battuta di un AVSubtitle (cominciato al secondo `base`): le immagini
/// in RGBA, o il testo senza le istruzioni di stile. Nessuna immagine e
/// nessun testo: si pulisce lo schermo (i Blu-ray chiudono cosi').
///
/// # Safety
/// `sub` l'ha appena riempita avcodec_decode_subtitle2.
unsafe fn cue(sub: &ffmpeg::AVSubtitle, base: f64, canvas: (u32, u32)) -> Option<Cue> {
    use ffmpeg::AVSubtitleType::*;
    let start = base + sub.start_display_time as f64 / 1000.0;
    let end = (sub.end_display_time > sub.start_display_time && sub.end_display_time != u32::MAX)
        .then(|| base + sub.end_display_time as f64 / 1000.0);
    let mut bitmaps = Vec::new();
    let mut lines = Vec::new();
    for i in 0..sub.num_rects as usize {
        // SAFETY: num_rects rettangoli validi
        let r = unsafe { &**sub.rects.add(i) };
        match r.type_ {
            // SAFETY: indici w x h (con il loro passo) e tavolozza di nb_colors colori
            SUBTITLE_BITMAP => bitmaps.extend(unsafe { bitmap(r, canvas) }),
            // SAFETY: stringhe C di FFmpeg (o nulle)
            SUBTITLE_TEXT => lines.push(sottotitoli::clean_markup(&unsafe { cstr(r.text) })),
            SUBTITLE_ASS => lines.push(sottotitoli::ass_event_text(&unsafe { cstr(r.ass) })),
            _ => {}
        }
    }
    let text = lines.join("\n");
    let content = if !bitmaps.is_empty() || (text.trim().is_empty() && sub.num_rects == 0) {
        Content::Bitmaps(bitmaps)
    } else if !text.trim().is_empty() {
        Content::Text(text.trim().to_owned())
    } else {
        return None;
    };
    Some(Cue { start, end, content })
}

/// Un rettangolo a immagine: gli indici nella tavolozza diventano RGBA.
///
/// # Safety
/// `r` e' un rettangolo SUBTITLE_BITMAP valido.
unsafe fn bitmap(r: &ffmpeg::AVSubtitleRect, canvas: (u32, u32)) -> Option<Bitmap> {
    let (w, h, colors) = (r.w.max(0) as usize, r.h.max(0) as usize, r.nb_colors.clamp(0, 256) as usize);
    let stride = r.linesize[0].max(0) as usize;
    if w == 0 || h == 0 || stride < w || r.data[0].is_null() || r.data[1].is_null() {
        return None;
    }
    // SAFETY: la tavolozza ha nb_colors colori a 32 bit (0xAARRGGBB), gli
    // indici h righe di `stride` byte
    let (palette, indices) = unsafe {
        (
            std::slice::from_raw_parts(r.data[1] as *const u32, colors),
            std::slice::from_raw_parts(r.data[0], stride * (h - 1) + w),
        )
    };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for &i in &indices[y * stride..][..w] {
            let c = palette.get(i as usize).copied().unwrap_or(0);
            rgba.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
        }
    }
    Some(Bitmap { x: r.x.max(0) as u32, y: r.y.max(0) as u32, width: w as u32, height: h as u32, rgba, canvas })
}

/// Il primo fotogramma video di `path`, decodificato dal processore, con il
/// suo tempo in secondi (per le prove e il probe).
pub fn first_frame(ff: &'static Ffmpeg, path: &Path) -> Result<(Frame, f64), String> {
    let mut input = Input::open(ff, path).map_err(|e| e.text)?;
    let stream = input.best(AVMediaType::AVMEDIA_TYPE_VIDEO).ok_or("niente video")?;
    let mut decoder = input.decoder(stream, None)?;
    let (mut packet, mut frame) = (Packet::new(ff), Frame::new(ff));
    loop {
        let more = input.read(&mut packet)?;
        if more && packet.stream() != stream.index {
            continue;
        }
        decoder.send(more.then_some(&packet))?;
        match decoder.receive(&mut frame)? {
            Got::Frame => {
                let time = frame.time(stream.time_base).unwrap_or(0.0);
                return Ok((frame, time));
            }
            Got::Done => return Err("nessun fotogramma".into()),
            Got::Hungry => {}
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        // SAFETY: allocato da av_frame_alloc, liberato una volta
        unsafe { self.ff.util.av_frame_free(&mut self.ptr) };
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Un video di prova (crates/nicovideo/prove).
    pub(crate) fn sample(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("prove").join(name)
    }

    #[test]
    fn le_immagini_dei_sottotitoli_in_rgba() {
        // due colori (trasparente, e un blu opaco 0xAARRGGBB), 2 x 2 con il
        // passo di 4 (gli indici 9 sono il margine della riga)
        let palette: [u32; 2] = [0x0000_0000, 0xFF10_2030];
        let indices: [u8; 8] = [0, 1, 9, 9, 1, 0, 9, 9];
        // SAFETY: rettangolo tutto a zero, poi i campi che servono
        let mut r: ffmpeg::AVSubtitleRect = unsafe { std::mem::zeroed() };
        (r.x, r.y, r.w, r.h, r.nb_colors) = (5, 6, 2, 2, 2);
        r.linesize[0] = 4;
        r.data[0] = indices.as_ptr().cast_mut();
        r.data[1] = palette.as_ptr().cast::<u8>().cast_mut();
        r.type_ = ffmpeg::AVSubtitleType::SUBTITLE_BITMAP;
        // SAFETY: indici e tavolozza veri, qui sopra
        let b = unsafe { bitmap(&r, (720, 576)) }.unwrap();
        assert_eq!((b.x, b.y, b.width, b.height, b.canvas), (5, 6, 2, 2, (720, 576)));
        assert_eq!(b.rgba, [0, 0, 0, 0, 0x10, 0x20, 0x30, 0xFF, 0x10, 0x20, 0x30, 0xFF, 0, 0, 0, 0]);
        // una battuta senza niente: si pulisce lo schermo (i Blu-ray)
        // SAFETY: nessun rettangolo
        let empty: ffmpeg::AVSubtitle = unsafe { std::mem::zeroed() };
        let clear = unsafe { cue(&empty, 3.0, (720, 576)) }.unwrap();
        assert_eq!((clear.start, clear.end, clear.content), (3.0, None, Content::Bitmaps(Vec::new())));
    }

    #[test]
    fn i_tempi() {
        assert_eq!(seconds(90_000, AVRational { num: 1, den: 90_000 }), Some(1.0));
        assert_eq!(seconds(ffmpeg::AV_NOPTS_VALUE, AVRational { num: 1, den: 1000 }), None);
        assert_eq!(seconds(5, AVRational { num: 1, den: 0 }), None);
    }

    #[test]
    fn cosa_c_e_dentro() {
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let input = Input::open(ff, &sample("prova.mp4")).unwrap();
        let (v, a) = (input.best(AVMediaType::AVMEDIA_TYPE_VIDEO), input.best(AVMediaType::AVMEDIA_TYPE_AUDIO));
        let info = input.info(v, a);
        assert!((info.duration.unwrap() - 2.0).abs() < 0.05, "{info:?}");
        let video = info.video.unwrap();
        assert_eq!((video.width, video.height, video.codec.as_str()), (320, 180, "h264"));
        assert!((video.aspect - 16.0 / 9.0).abs() < 1e-6);
        let audio = info.audio.unwrap();
        assert_eq!((audio.rate, audio.channels, audio.codec.as_str()), (48_000, 2, "aac"));

        let mkv = Input::open(ff, &sample("prova.mkv")).unwrap();
        let info = mkv.info(mkv.best(AVMediaType::AVMEDIA_TYPE_VIDEO), mkv.best(AVMediaType::AVMEDIA_TYPE_AUDIO));
        assert_eq!(info.video.unwrap().codec, "vp9");
        let audio = info.audio.unwrap();
        assert_eq!((audio.codec.as_str(), audio.channels), ("opus", 1));

        let hevc = Input::open(ff, &sample("prova-10bit.mkv")).unwrap();
        assert!(hevc.best(AVMediaType::AVMEDIA_TYPE_AUDIO).is_none(), "senza audio");
        assert!(hevc.has(AVMediaType::AVMEDIA_TYPE_VIDEO) && !hevc.has(AVMediaType::AVMEDIA_TYPE_AUDIO));
        // perche' non si apre: il codice di FFmpeg
        let code = |path: &Path| Input::open(ff, path).err().map(|e| e.code);
        assert_eq!(code(&sample("non-c-e.mp4")), Some(ffmpeg::AVERROR_ENOENT));
        assert_eq!(code(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")), Some(ffmpeg::AVERROR_INVALIDDATA));
    }

    #[test]
    fn si_decodificano_tutti_i_fotogrammi() {
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let mut input = Input::open(ff, &sample("prova.mp4")).unwrap();
        let stream = input.best(AVMediaType::AVMEDIA_TYPE_VIDEO).unwrap();
        let mut decoder = input.decoder(stream, None).unwrap();
        let (mut packet, mut frame) = (Packet::new(ff), Frame::new(ff));
        let mut times = Vec::new();
        let mut more = true;
        loop {
            if more {
                more = input.read(&mut packet).unwrap();
                if more && packet.stream() != stream.index {
                    packet.clear();
                    continue;
                }
                decoder.send(more.then_some(&packet)).unwrap();
                packet.clear();
            }
            loop {
                match decoder.receive(&mut frame).unwrap() {
                    Got::Frame => times.push(frame.time(stream.time_base).unwrap()),
                    Got::Hungry => break,
                    Got::Done => {
                        assert_eq!(times.len(), 50, "due secondi a 25 al secondo");
                        assert!(times.windows(2).all(|w| w[1] > w[0]), "in ordine");
                        assert!(times[0].abs() < 1e-6 && (times[49] - 1.96).abs() < 1e-6);
                        return;
                    }
                }
            }
        }
    }
}
