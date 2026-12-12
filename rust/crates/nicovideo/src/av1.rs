//! AV1 col processore: rav1d (dav1d riscritto in Rust, con le sue routine
//! SIMD), come le pagine AVIF di NicoReader. FFmpeg ha il suo decodificatore
//! AV1 solo per la scheda video (hardware.rs): dove la scheda non sa AV1, o
//! non c'e', decodifica rav1d, su tutti i processori.
//!
//! Si usa come il decodificatore di FFmpeg (media.rs): gli si danno i
//! pacchetti del file, se ne prendono i fotogrammi, gia' a piani come li
//! vuole la scheda video (fotogramma.rs), senza copie.

use std::mem::MaybeUninit;
use std::ptr::NonNull;

use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dSettings};
use rav1d::include::dav1d::picture::Dav1dPicture;
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_flush, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data,
};

use crate::ffmpeg;
use crate::media::{Got, Packet, Params};

/// rav1d risponde "riprova" con -EAGAIN, quello del sistema: 11, ma 35 su
/// macOS (come FFmpeg).
const EAGAIN: i32 = -ffmpeg::AVERROR_EAGAIN;

/// Un fotogramma di rav1d: i suoi piani, finche' non lo si lascia (in una
/// scatola: la struttura di dav1d e' grande, e viaggia fra i thread).
pub struct Av1Picture(pub(crate) Box<Dav1dPicture>);

// SAFETY: l'immagine e' contata con riferimenti atomici (come in dav1d): la
// si legge e la si lascia da un thread alla volta, anche diverso da quello
// che l'ha decodificata
unsafe impl Send for Av1Picture {}

impl Av1Picture {
    /// Quando va mostrato, nella base dei tempi del flusso.
    pub fn timestamp(&self) -> i64 {
        self.0.m.timestamp
    }
}

impl Drop for Av1Picture {
    fn drop(&mut self) {
        // SAFETY: l'immagine l'ha data dav1d_get_picture e si lascia una volta
        unsafe { dav1d_picture_unref(NonNull::new(&mut *self.0)) };
    }
}

/// Il decodificatore AV1.
pub struct Av1 {
    ctx: Option<Dav1dContext>,
    /// I dati mandati che rav1d non ha ancora preso tutti.
    pending: Dav1dData,
    /// La configurazione del flusso (l'intestazione della sequenza), da
    /// ridare dopo ogni salto.
    config: Vec<u8>,
    /// Dopo l'ultimo pacchetto: si svuota.
    draining: bool,
}

// SAFETY: il contesto si usa da un thread alla volta (quello che decodifica
// il video); dav1d lo permette, e i suoi thread li gestisce da se'
unsafe impl Send for Av1 {}

impl Av1 {
    /// Un decodificatore per il flusso AV1 di `params`, su tutti i processori.
    pub fn open(params: &Params) -> Result<Av1, String> {
        let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
        let mut ctx: Option<Dav1dContext> = None;
        // SAFETY: dav1d_default_settings scrive tutta la struttura, poi la si
        // legge; dav1d_open scrive il contesto
        unsafe {
            dav1d_default_settings(NonNull::new(settings.as_mut_ptr()).ok_or("impostazioni")?);
            let mut settings = settings.assume_init();
            // 0: tanti thread quanti i processori, e i fotogrammi in volo che
            // sceglie lui
            settings.n_threads = 0;
            settings.max_frame_delay = 0;
            let r = dav1d_open(NonNull::new(&mut ctx), NonNull::new(&mut settings));
            if r.0 != 0 || ctx.is_none() {
                return Err(format!("rav1d non parte ({})", r.0));
            }
        }
        let mut av1 = Av1 {
            ctx,
            pending: Dav1dData::default(),
            config: config_obus(params.extradata()).to_vec(),
            draining: false,
        };
        av1.configure();
        Ok(av1)
    }

    /// Gli si da' la configurazione del flusso, se c'e' (l'intestazione
    /// della sequenza: di solito sta anche nei fotogrammi chiave, ma non e'
    /// detto). rav1d la legge e non da' immagini: non si aspetta niente.
    fn configure(&mut self) {
        if self.config.is_empty() {
            return;
        }
        let config = std::mem::take(&mut self.config);
        if self.load(&config, ffmpeg::AV_NOPTS_VALUE).is_ok() {
            let _ = self.push();
        }
        self.config = config;
    }

    /// Prepara `bytes` da dare a rav1d, al tempo `pts`.
    fn load(&mut self, bytes: &[u8], pts: i64) -> Result<(), String> {
        // quelli di prima, se rav1d non li ha ancora presi tutti
        self.push()?;
        if self.pending.sz > 0 {
            return Err("dati ancora da dare".into());
        }
        // SAFETY: dav1d_data_create riempie `pending` e da' un buffer lungo
        // `bytes.len()`, in cui si copiano i byte
        unsafe {
            let buf = dav1d_data_create(NonNull::new(&mut self.pending), bytes.len());
            if buf.is_null() {
                return Err("memoria finita".into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        }
        self.pending.m.timestamp = pts;
        Ok(())
    }

    /// Da' a rav1d i dati in attesa, quanti ne prende.
    fn push(&mut self) -> Result<(), String> {
        if self.pending.sz == 0 {
            return Ok(());
        }
        // SAFETY: contesto aperto, dati creati da dav1d_data_create
        let r = unsafe { dav1d_send_data(self.ctx, NonNull::new(&mut self.pending)) }.0;
        if r < 0 && r != -EAGAIN {
            self.drop_pending();
            return Err(format!("AV1 rovinato ({r})"));
        }
        Ok(())
    }

    fn drop_pending(&mut self) {
        if self.pending.sz > 0 || self.pending.r#ref.is_some() {
            // SAFETY: dati creati da dav1d_data_create, lasciati una volta
            unsafe { dav1d_data_unref(NonNull::new(&mut self.pending)) };
        }
        self.pending = Dav1dData::default();
    }

    /// Gli si da' un pacchetto (o `None`: non ce ne sono altri, si svuota).
    pub fn send(&mut self, packet: Option<&Packet>) -> Result<(), String> {
        match packet {
            Some(p) => self.load(p.data(), p.pts()),
            None => {
                self.draining = true;
                Ok(())
            }
        }
    }

    /// Il fotogramma dopo, se c'e'.
    pub fn receive(&mut self) -> Result<(Got, Option<Av1Picture>), String> {
        // due "riprova" di fila con dati in attesa: rav1d non vuole ne' dare
        // ne' prendere (non dovrebbe succedere: si evita di girare a vuoto)
        for _ in 0..2 {
            self.push()?;
            let mut pic = Box::<Dav1dPicture>::default();
            // SAFETY: contesto aperto; `pic` e' nostra, rav1d la scrive
            let r = unsafe { dav1d_get_picture(self.ctx, NonNull::new(&mut *pic)) }.0;
            if r == 0 {
                return Ok((Got::Frame, Some(Av1Picture(pic))));
            }
            if r != -EAGAIN {
                return Err(format!("AV1 rovinato ({r})"));
            }
            if self.pending.sz == 0 {
                let got = if self.draining { Got::Done } else { Got::Hungry };
                return Ok((got, None));
            }
        }
        Err("rav1d non prende i dati".into())
    }

    /// Dimentica tutto (dopo un salto).
    pub fn flush(&mut self) {
        self.drop_pending();
        if let Some(ctx) = self.ctx {
            // SAFETY: contesto aperto
            unsafe { dav1d_flush(ctx) };
        }
        self.draining = false;
        self.configure();
    }
}

impl Drop for Av1 {
    fn drop(&mut self) {
        self.drop_pending();
        if self.ctx.is_some() {
            // SAFETY: il contesto e' nostro, aperto da dav1d_open
            unsafe { dav1d_close(NonNull::new(&mut self.ctx)) };
        }
    }
}

/// Le OBU di configurazione dentro i dati d'avvio del flusso: dopo i 4 byte
/// dell'intestazione "av1C" (MP4, MKV), o tutto se sono gia' OBU.
fn config_obus(extradata: &[u8]) -> &[u8] {
    match extradata {
        // av1C: il primo byte ha il bit "marker" e la versione 1
        [0x81, _, _, _, rest @ ..] => rest,
        [0x81, ..] => &[],
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_configurazione_dentro_av1c() {
        assert_eq!(config_obus(&[0x81, 1, 2, 3, 0x0a, 0x0b]), &[0x0a, 0x0b]);
        assert_eq!(config_obus(&[0x81, 1, 2, 3]), &[] as &[u8]);
        assert_eq!(config_obus(&[0x81, 1]), &[] as &[u8]);
        assert_eq!(config_obus(&[0x0a, 0x0b]), &[0x0a, 0x0b], "gia' OBU");
        assert_eq!(config_obus(&[]), &[] as &[u8]);
    }
}
