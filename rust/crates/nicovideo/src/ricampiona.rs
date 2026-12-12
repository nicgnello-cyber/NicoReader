//! L'audio decodificato nel formato dell'uscita: campioni a virgola mobile,
//! i canali intrecciati, alla sua frequenza e con i suoi canali (swresample:
//! da 5.1 a stereo, da 44,1 a 48 kHz, eccetera).

use std::ptr;

use crate::ffmpeg::{self, AVSampleFormat, Ffmpeg};
use crate::media::Frame;
use crate::suono::Format;

pub struct Resampler {
    ff: &'static Ffmpeg,
    ctx: *mut ffmpeg::SwrContext,
    out: Format,
    /// Il formato d'ingresso per cui e' fatto: (formato, frequenza, canali).
    from: Option<(i32, i32, i32)>,
}

// SAFETY: si usa da un thread alla volta (quello che decodifica l'audio)
unsafe impl Send for Resampler {}

impl Resampler {
    pub fn new(ff: &'static Ffmpeg, out: Format) -> Resampler {
        Resampler { ff, ctx: ptr::null_mut(), out, from: None }
    }

    /// Il pezzo d'audio `frame`, convertito; il contesto si rifa' solo se
    /// cambia il formato d'ingresso.
    pub fn convert(&mut self, frame: &Frame) -> Result<Vec<f32>, String> {
        let ff = self.ff;
        let raw = frame.raw();
        let from = (raw.format, raw.sample_rate, raw.ch_layout.nb_channels);
        if from.1 <= 0 || from.2 <= 0 || raw.nb_samples <= 0 {
            return Ok(Vec::new());
        }
        // SAFETY: contesto di swresample, rifatto con layout validi (quello
        // d'uscita si libera subito dopo: swresample ne tiene una copia)
        unsafe {
            if self.from != Some(from) {
                ff.resample.swr_free(&mut self.ctx);
                let mut layout: ffmpeg::AVChannelLayout = std::mem::zeroed();
                ff.util.av_channel_layout_default(&mut layout, self.out.channels as i32);
                let err = ff.resample.swr_alloc_set_opts2(
                    &mut self.ctx,
                    &layout,
                    AVSampleFormat::AV_SAMPLE_FMT_FLT,
                    self.out.rate as i32,
                    &raw.ch_layout,
                    raw.format,
                    raw.sample_rate,
                    0,
                    ptr::null_mut(),
                );
                ff.util.av_channel_layout_uninit(&mut layout);
                if err < 0 || ff.resample.swr_init(self.ctx) < 0 {
                    ff.resample.swr_free(&mut self.ctx);
                    self.from = None;
                    return Err("audio in un formato che non si sa convertire".into());
                }
                self.from = Some(from);
            }
            // quanti ne usciranno al piu' (con un margine per cio' che tiene
            // dentro tra un pezzo e l'altro)
            let most = raw.nb_samples as i64 * self.out.rate as i64 / raw.sample_rate as i64 + 256;
            let channels = self.out.channels as usize;
            let mut out = vec![0f32; most as usize * channels];
            let dst = [out.as_mut_ptr().cast::<u8>()];
            let n = ff.resample.swr_convert(
                self.ctx,
                dst.as_ptr(),
                most as i32,
                raw.extended_data.cast::<*const u8>(),
                raw.nb_samples,
            );
            if n < 0 {
                return Err(ffmpeg::error_text(ff, n));
            }
            out.truncate(n as usize * channels);
            Ok(out)
        }
    }
}

impl Drop for Resampler {
    fn drop(&mut self) {
        // SAFETY: contesto di swresample (o nullo)
        unsafe { self.ff.resample.swr_free(&mut self.ctx) };
    }
}
