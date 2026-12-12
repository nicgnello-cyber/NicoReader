//! Il suono: l'uscita del sistema (WASAPI, CoreAudio, ALSA, con cpal) prende
//! i campioni da una coda corta, riempita dal thread che decodifica l'audio.
//! Ogni volta che li prende annota quale istante del video si sentira', e
//! quando: e' l'orologio che il video segue (vedi orologio.rs).
//!
//! I pezzi in coda portano il "turno" del salto in cui sono nati: dopo un
//! salto nel video quelli vecchi si buttano.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

/// Un pezzo d'audio decodificato: campioni a virgola mobile, i canali
/// intrecciati, alla frequenza dell'uscita.
pub struct Chunk {
    /// Il turno (vedi `Sink::flush`).
    pub serial: u64,
    /// Il tempo del primo campione, nel video.
    pub time: f64,
    pub samples: Vec<f32>,
}

/// Cio' che condividono l'uscita e chi decodifica.
struct Shared {
    chunks: VecDeque<Chunk>,
    /// Il primo campione non ancora uscito, nel pezzo in testa.
    pos: usize,
    serial: u64,
    paused: bool,
    /// Guadagno, da 0 a 1.
    gain: f32,
    /// L'istante del video che si sente in `.1`.
    heard: Option<(f64, Instant)>,
    /// Pezzi finiti: non ne arriveranno altri (fino al prossimo salto).
    done: bool,
}

impl Shared {
    fn queued(&self) -> usize {
        self.chunks.iter().map(|c| c.samples.len()).sum::<usize>() - self.pos
    }
}

/// Il formato dell'uscita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub rate: u32,
    pub channels: u16,
}

/// Il lato di chi decodifica: mette i pezzi in coda.
#[derive(Clone)]
pub struct Sink {
    shared: Arc<Mutex<Shared>>,
    pub format: Format,
}

/// L'uscita aperta.
pub struct Output {
    _stream: cpal::Stream,
    sink: Sink,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    // un thread caduto non rovina la coda: si continua
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

impl Output {
    /// L'uscita predefinita del sistema, nel suo formato preferito.
    pub fn open() -> Result<Output, String> {
        let device = cpal::default_host().default_output_device().ok_or("nessuna uscita audio")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = Format { rate: config.sample_rate(), channels: config.channels() };
        let sink = Sink::new(format);
        let stream = match config.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config.config(), &sink),
            SampleFormat::I16 => build::<i16>(&device, config.config(), &sink),
            SampleFormat::U16 => build::<u16>(&device, config.config(), &sink),
            SampleFormat::I32 => build::<i32>(&device, config.config(), &sink),
            other => return Err(format!("formato dell'uscita audio non previsto: {other}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Output { _stream: stream, sink })
    }

    pub fn sink(&self) -> &Sink {
        &self.sink
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device, config: cpal::StreamConfig, sink: &Sink,
) -> Result<cpal::Stream, String> {
    let shared = sink.shared.clone();
    let channels = sink.format.channels as usize;
    let rate = sink.format.rate as f64;
    device
        .build_output_stream::<T, _, _>(
            config,
            move |out, info| {
                let ts = info.timestamp();
                let delay = ts.playback.duration_since(ts.callback);
                fill(out, &mut lock(&shared), channels, rate, Instant::now() + delay);
            },
            |e| eprintln!("audio: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Riempie `out` dalla coda (silenzio in pausa o se manca); i suoi campioni
/// si sentiranno in `heard_at`.
fn fill<T: SizedSample + FromSample<f32>>(
    out: &mut [T], s: &mut Shared, channels: usize, rate: f64, heard_at: Instant,
) {
    let mut written = 0;
    if !s.paused {
        // via i pezzi di prima dell'ultimo salto
        while s.chunks.front().is_some_and(|c| c.serial != s.serial) {
            s.chunks.pop_front();
            s.pos = 0;
        }
        if let Some(c) = s.chunks.front() {
            s.heard = Some((c.time + (s.pos / channels) as f64 / rate, heard_at));
        }
        while written < out.len() {
            let Some(c) = s.chunks.front() else { break };
            let n = (c.samples.len() - s.pos).min(out.len() - written);
            for (o, v) in out[written..written + n].iter_mut().zip(&c.samples[s.pos..s.pos + n]) {
                *o = T::from_sample(v * s.gain);
            }
            written += n;
            s.pos += n;
            if s.pos == c.samples.len() {
                s.chunks.pop_front();
                s.pos = 0;
            }
        }
    }
    for o in &mut out[written..] {
        *o = T::EQUILIBRIUM;
    }
}

impl Sink {
    fn new(format: Format) -> Sink {
        let shared =
            Shared { chunks: VecDeque::new(), pos: 0, serial: 0, paused: true, gain: 1.0, heard: None, done: false };
        Sink { shared: Arc::new(Mutex::new(shared)), format }
    }

    /// Un pezzo in coda (se e' del turno giusto).
    pub fn push(&self, chunk: Chunk) {
        let mut s = lock(&self.shared);
        if chunk.serial == s.serial {
            s.chunks.push_back(chunk);
        }
    }

    /// Quanto audio c'e' in coda.
    pub fn queued(&self) -> Duration {
        let s = lock(&self.shared);
        let frames = s.queued() / self.format.channels.max(1) as usize;
        Duration::from_secs_f64(frames as f64 / self.format.rate.max(1) as f64)
    }

    /// Un salto nel video: via la coda; si accettano solo pezzi del turno
    /// `serial`.
    pub fn flush(&self, serial: u64) {
        let mut s = lock(&self.shared);
        s.chunks.clear();
        s.pos = 0;
        s.serial = serial;
        s.heard = None;
        s.done = false;
    }

    /// Non arriveranno altri pezzi del turno `serial` (fine del file).
    pub fn finish(&self, serial: u64) {
        let mut s = lock(&self.shared);
        if s.serial == serial {
            s.done = true;
        }
    }

    /// Finito e tutto suonato.
    pub fn drained(&self) -> bool {
        let s = lock(&self.shared);
        s.done && s.queued() == 0
    }

    pub fn pause(&self, paused: bool) {
        let mut s = lock(&self.shared);
        s.paused = paused;
        s.heard = None;
    }

    /// Il volume, da 0 a 1: il guadagno va col quadrato, come si sente.
    pub fn set_volume(&self, volume: f32) {
        let v = volume.clamp(0.0, 1.0);
        lock(&self.shared).gain = v * v;
    }

    /// L'istante del video che si sente in `now`, se l'audio sta andando (e
    /// l'ultima volta che l'uscita ha preso campioni e' recente).
    pub fn heard(&self, now: Instant) -> Option<f64> {
        let s = lock(&self.shared);
        let (time, at) = s.heard?;
        let late = now.checked_duration_since(at).unwrap_or_default();
        // l'uscita non chiede piu' (finito, o in pausa da poco): non conta
        if late > Duration::from_millis(200) || s.paused {
            return None;
        }
        Some(if now >= at { time + late.as_secs_f64() } else { time - at.duration_since(now).as_secs_f64() })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Una coda senza uscita, da svuotare a mano.
    pub(crate) fn sink(rate: u32, channels: u16) -> Sink {
        Sink::new(Format { rate, channels })
    }

    fn pull(sink: &Sink, n: usize, at: Instant) -> Vec<f32> {
        let mut out = vec![9.0f32; n];
        let ch = sink.format.channels as usize;
        fill(&mut out, &mut lock(&sink.shared), ch, sink.format.rate as f64, at);
        out
    }

    #[test]
    fn la_coda_e_l_istante_che_si_sente() {
        let now = Instant::now();
        let s = sink(1000, 2);
        s.pause(false);
        s.push(Chunk { serial: 0, time: 5.0, samples: vec![0.5; 200] });
        assert_eq!(s.queued(), Duration::from_millis(100), "100 campioni per canale a 1000 al secondo");
        assert_eq!(pull(&s, 50, now), vec![0.5; 50]);
        // 25 campioni per canale gia' usciti: il prossimo e' a 5,025 s
        let _ = pull(&s, 2, now);
        let heard = s.heard(now).unwrap();
        assert!((heard - 5.025).abs() < 1e-9, "{heard}");
        // il resto, poi silenzio
        let rest = pull(&s, 400, now);
        assert_eq!(&rest[..148], &[0.5; 148][..]);
        assert!(rest[148..].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn dopo_un_salto_i_pezzi_vecchi_si_buttano() {
        let now = Instant::now();
        let s = sink(1000, 1);
        s.pause(false);
        s.push(Chunk { serial: 0, time: 0.0, samples: vec![0.1; 10] });
        s.flush(1);
        s.push(Chunk { serial: 0, time: 0.0, samples: vec![0.1; 10] });
        assert_eq!(s.queued(), Duration::ZERO, "del turno vecchio: non entra");
        s.push(Chunk { serial: 1, time: 30.0, samples: vec![0.2; 10] });
        assert_eq!(pull(&s, 10, now), vec![0.2; 10]);
        assert!(!s.drained(), "non e' finito");
        s.finish(0);
        assert!(!s.drained(), "fine di un turno vecchio");
        s.finish(1);
        assert!(s.drained());
    }

    #[test]
    fn pausa_e_volume() {
        let now = Instant::now();
        let s = sink(1000, 1);
        s.push(Chunk { serial: 0, time: 0.0, samples: vec![1.0; 10] });
        assert_eq!(pull(&s, 4, now), vec![0.0; 4], "in pausa: silenzio");
        assert_eq!(s.heard(now), None);
        s.pause(false);
        s.set_volume(0.5);
        assert_eq!(pull(&s, 2, now), vec![0.25; 2], "il guadagno va col quadrato");
        assert!(s.heard(now + Duration::from_secs(1)).is_none(), "troppo tempo fa: l'audio non va");
    }
}
