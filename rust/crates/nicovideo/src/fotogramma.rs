//! Il fotogramma da mostrare: i suoi piani (la luminosita' Y e i due colori
//! U e V, di solito piu' piccoli) cosi' come li da' il decodificatore, e come
//! leggerne i colori. La conversione in RGB la fa la scheda video
//! (schermo.rs): qui non si copia niente, se non per i pochi formati che
//! non sono "YUV a piani" (quelli li converte swscale).

use std::ptr;

use crate::ffmpeg::{self, AVColorRange, AVColorSpace, AVPixelFormat, Ffmpeg};
use crate::media::Frame;

/// swscale: bilineare (SWS_BILINEAR, ora un enum: non sta nei tipi).
const SWS_BILINEAR: i32 = 2;

/// La matrice che porta da YUV a RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Matrix {
    /// La TV di prima (PAL, NTSC, i DVD).
    Bt601,
    /// L'alta definizione.
    Bt709,
    /// L'altissima definizione.
    Bt2020,
}

/// Come leggere i colori: la matrice, se i valori vanno da 0 al massimo
/// (`full`) o da 16 a 235 come in TV, e quanti bit ha ogni valore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub matrix: Matrix,
    pub full: bool,
    pub bits: u8,
}

/// Un piano: i suoi byte, riga per riga.
#[derive(Clone, Copy, Debug)]
pub struct Plane<'a> {
    pub data: &'a [u8],
    /// Byte da una riga alla successiva.
    pub stride: usize,
    /// In campioni.
    pub width: u32,
    pub height: u32,
}

/// Da dove vengono i dati dei piani.
enum Data {
    /// Quelli del decodificatore, senza copie.
    Av(Frame),
    /// Convertiti da swscale (in YUV 4:2:0 a 8 bit).
    Owned([Vec<u8>; 3]),
}

/// Un fotogramma pronto per la scheda video.
pub struct Picture {
    /// Quando va mostrato, in secondi dall'inizio del video.
    pub time: f64,
    pub width: u32,
    pub height: u32,
    /// Larghezza / altezza come si vede (i pixel possono non essere quadrati).
    pub aspect: f64,
    /// 3 piani (Y, U, V) o 1 (in bianco e nero).
    pub planes: usize,
    /// Di quanto sono piu' piccoli U e V: 1 = meta', in larghezza e altezza.
    pub chroma_shift: (u8, u8),
    /// Byte per campione: 1, o 2 sopra gli 8 bit.
    pub bytes: u8,
    pub color: Color,
    data: Data,
    strides: [usize; 3],
}

impl Picture {
    /// Il fotogramma decodificato `frame`, al tempo `time`. Se i suoi piani
    /// non si possono mandare cosi' come sono, li converte `scaler`.
    pub fn new(ff: &'static Ffmpeg, frame: Frame, time: f64, scaler: &mut Scaler) -> Result<Picture, String> {
        let raw = frame.raw();
        let (width, height) = (raw.width.max(0) as u32, raw.height.max(0) as u32);
        if width == 0 || height == 0 {
            return Err("fotogramma vuoto".into());
        }
        let color = color(raw, height);
        let sar = raw.sample_aspect_ratio;
        let sar = if sar.num > 0 && sar.den > 0 { sar.num as f64 / sar.den as f64 } else { 1.0 };
        let aspect = width as f64 * sar / height as f64;
        if let Some((planes, chroma_shift, bits)) = planar(ff, raw.format) {
            let strides = [0, 1, 2].map(|i| if i < planes { raw.linesize[i].max(0) as usize } else { 0 });
            // linee al contrario (linesize negativo): rarissime, si convertono
            if (0..planes).all(|i| raw.linesize[i] > 0 && !raw.data[i].is_null()) {
                let color = Color { bits, ..color };
                let bytes = if bits > 8 { 2 } else { 1 };
                return Ok(Picture {
                    time,
                    width,
                    height,
                    aspect,
                    planes,
                    chroma_shift,
                    bytes,
                    color,
                    data: Data::Av(frame),
                    strides,
                });
            }
        }
        let planes = scaler.convert_yuv420(ff, raw, width, height)?;
        let strides = [width as usize, width.div_ceil(2) as usize, width.div_ceil(2) as usize];
        Ok(Picture {
            time,
            width,
            height,
            aspect,
            planes: 3,
            chroma_shift: (1, 1),
            bytes: 1,
            color: Color { bits: 8, ..color },
            data: Data::Owned(planes),
            strides,
        })
    }

    /// Il piano `i` (0: Y; 1 e 2: U e V).
    pub fn plane(&self, i: usize) -> Plane<'_> {
        assert!(i < self.planes, "piano {i} di {}", self.planes);
        let (sw, sh) = if i == 0 { (0, 0) } else { self.chroma_shift };
        let width = self.width.div_ceil(1 << sw);
        let height = self.height.div_ceil(1 << sh);
        let stride = self.strides[i];
        let len = stride * (height as usize - 1) + width as usize * self.bytes as usize;
        let data = match &self.data {
            // SAFETY: il piano del fotogramma e' lungo almeno cosi' (righe
            // di `stride` byte, l'ultima almeno larga quanto il piano), e
            // vive quanto il fotogramma, cioe' quanto self
            Data::Av(frame) => unsafe { std::slice::from_raw_parts(frame.raw().data[i], len) },
            Data::Owned(planes) => &planes[i][..len],
        };
        Plane { data, stride, width, height }
    }
}

/// Se i piani del formato vanno bene cosi' come sono: YUV (o grigio) a piani
/// separati, little endian, fino a 16 bit. Torna quanti piani, di quanto sono
/// piu' piccoli i colori e quanti bit.
fn planar(ff: &Ffmpeg, format: i32) -> Option<(usize, (u8, u8), u8)> {
    // SAFETY: descrittore statico di FFmpeg, o nullo per un formato che non c'e'
    let desc = unsafe { ff.util.av_pix_fmt_desc_get(format).as_ref()? };
    let flags = desc.flags;
    let bad = (ffmpeg::AV_PIX_FMT_FLAG_BE
        | ffmpeg::AV_PIX_FMT_FLAG_PAL
        | ffmpeg::AV_PIX_FMT_FLAG_BITSTREAM
        | ffmpeg::AV_PIX_FMT_FLAG_RGB
        | ffmpeg::AV_PIX_FMT_FLAG_HWACCEL) as u64;
    if flags & ffmpeg::AV_PIX_FMT_FLAG_PLANAR as u64 == 0 || flags & bad != 0 {
        return None;
    }
    // il colore senza trasparenza: Y, U, V (o solo Y)
    let components = if desc.nb_components >= 3 { 3 } else { 1 };
    let depth = desc.comp[0].depth;
    let step = if depth > 8 { 2 } else { 1 };
    // ogni componente nel suo piano, campioni interi, senza spostamenti
    let ok = (0..components).all(|i| {
        let c = &desc.comp[i];
        c.plane == i as i32 && c.step == step && c.offset == 0 && c.shift == 0 && c.depth == depth
    });
    (ok && (8..=16).contains(&depth)).then_some((components, (desc.log2_chroma_w, desc.log2_chroma_h), depth as u8))
}

/// I colori del fotogramma; senza indicazioni, come li intende chi gira
/// video: alta definizione da 720 righe in su, valori da TV.
fn color(raw: &ffmpeg::AVFrame, height: u32) -> Color {
    let matrix = match raw.colorspace {
        AVColorSpace::AVCOL_SPC_BT709 => Matrix::Bt709,
        AVColorSpace::AVCOL_SPC_BT470BG | AVColorSpace::AVCOL_SPC_SMPTE170M | AVColorSpace::AVCOL_SPC_FCC => {
            Matrix::Bt601
        }
        AVColorSpace::AVCOL_SPC_BT2020_NCL | AVColorSpace::AVCOL_SPC_BT2020_CL => Matrix::Bt2020,
        _ if height >= 720 => Matrix::Bt709,
        _ => Matrix::Bt601,
    };
    // i vecchi formati "J" (yuvj420p, del JPEG) sono sempre a valori pieni
    let jpeg = matches!(
        raw.format,
        AVPixelFormat::AV_PIX_FMT_YUVJ420P | AVPixelFormat::AV_PIX_FMT_YUVJ422P | AVPixelFormat::AV_PIX_FMT_YUVJ444P
    );
    Color { matrix, full: raw.color_range == AVColorRange::AVCOL_RANGE_JPEG || jpeg, bits: 8 }
}

/// La conversione dei formati rari in YUV 4:2:0 a 8 bit (swscale), tenuta
/// fra un fotogramma e l'altro.
pub struct Scaler {
    ff: &'static Ffmpeg,
    ctx: *mut ffmpeg::SwsContext,
}

// SAFETY: si usa da un thread alla volta (quello che decodifica il video)
unsafe impl Send for Scaler {}

impl Scaler {
    pub fn new(ff: &'static Ffmpeg) -> Scaler {
        Scaler { ff, ctx: ptr::null_mut() }
    }

    fn convert_yuv420(&mut self, ff: &Ffmpeg, raw: &ffmpeg::AVFrame, w: u32, h: u32) -> Result<[Vec<u8>; 3], String> {
        let (cw, ch) = (w.div_ceil(2) as usize, h.div_ceil(2) as usize);
        let mut planes = [vec![0u8; w as usize * h as usize], vec![128u8; cw * ch], vec![128u8; cw * ch]];
        // SAFETY: il contesto si rifa' solo se cambiano misure o formato; i
        // piani di destinazione sono grandi quanto dicono i loro passi
        unsafe {
            self.ctx = ff.scale.sws_getCachedContext(
                self.ctx,
                w as i32,
                h as i32,
                raw.format,
                w as i32,
                h as i32,
                AVPixelFormat::AV_PIX_FMT_YUV420P,
                SWS_BILINEAR,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            if self.ctx.is_null() {
                return Err("formato dei pixel che non si sa convertire".into());
            }
            let dst = [planes[0].as_mut_ptr(), planes[1].as_mut_ptr(), planes[2].as_mut_ptr(), ptr::null_mut()];
            let strides = [w as i32, cw as i32, cw as i32, 0];
            let src = [raw.data[0], raw.data[1], raw.data[2], raw.data[3]].map(|p| p.cast_const());
            let rows = ff.scale.sws_scale(
                self.ctx,
                src.as_ptr(),
                raw.linesize.as_ptr(),
                0,
                h as i32,
                dst.as_ptr(),
                strides.as_ptr(),
            );
            if rows <= 0 {
                return Err("conversione dei pixel non riuscita".into());
            }
        }
        Ok(planes)
    }
}

impl Drop for Scaler {
    fn drop(&mut self) {
        // SAFETY: contesto di swscale (o nullo, che va bene)
        unsafe { self.ff.scale.sws_freeContext(self.ctx) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffmpeg::AVMediaType;
    use crate::media::tests::sample;
    use crate::media::{Got, Input, Packet};

    /// Il primo fotogramma del video di prova `name`.
    fn first(ff: &'static Ffmpeg, name: &str) -> (Frame, f64) {
        let mut input = Input::open(ff, &sample(name)).unwrap();
        let stream = input.best(AVMediaType::AVMEDIA_TYPE_VIDEO).unwrap();
        let mut decoder = input.decoder(stream).unwrap();
        let (mut packet, mut frame) = (Packet::new(ff), Frame::new(ff));
        loop {
            let more = input.read(&mut packet).unwrap();
            if more && packet.stream() != stream.index {
                continue;
            }
            decoder.send(more.then_some(&packet)).unwrap();
            if decoder.receive(&mut frame).unwrap() == Got::Frame {
                let time = frame.time(stream.time_base).unwrap();
                return (frame, time);
            }
        }
    }

    #[test]
    fn i_piani_cosi_come_sono() {
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let mut scaler = Scaler::new(ff);
        let (frame, time) = first(ff, "prova.mp4");
        let p = Picture::new(ff, frame, time, &mut scaler).unwrap();
        assert_eq!((p.width, p.height, p.planes, p.chroma_shift, p.bytes), (320, 180, 3, (1, 1), 1));
        assert!((p.aspect - 16.0 / 9.0).abs() < 1e-9);
        assert_eq!(p.color, Color { matrix: Matrix::Bt601, full: false, bits: 8 });
        let (y, u) = (p.plane(0), p.plane(1));
        assert_eq!((y.width, y.height, u.width, u.height), (320, 180, 160, 90));
        assert!(y.stride >= 320 && y.data.len() >= 320 * 179);
        assert!(matches!(p.data, Data::Av(_)), "senza copie");

        let (frame, time) = first(ff, "prova-10bit.mkv");
        let p = Picture::new(ff, frame, time, &mut scaler).unwrap();
        assert_eq!((p.width, p.planes, p.bytes, p.color.bits), (160, 3, 2, 10), "10 bit in 2 byte");
        assert_eq!(p.plane(2).data.len(), p.plane(2).stride * 44 + 80 * 2);
    }

    #[test]
    fn i_formati_rari_si_convertono() {
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let (frame, _) = first(ff, "prova.mkv");
        let mut scaler = Scaler::new(ff);
        let planes = scaler.convert_yuv420(ff, frame.raw(), 160, 90).unwrap();
        assert_eq!(planes.each_ref().map(|p| p.len()), [160 * 90, 80 * 45, 80 * 45]);
        assert!(planes[0].iter().any(|&v| v > 100), "c'e' l'immagine");
    }

    #[test]
    fn senza_indicazioni_i_colori_dipendono_dalla_misura() {
        let mut raw: ffmpeg::AVFrame = unsafe { std::mem::zeroed() };
        assert_eq!(color(&raw, 1080).matrix, Matrix::Bt709);
        assert_eq!(color(&raw, 480).matrix, Matrix::Bt601);
        raw.colorspace = AVColorSpace::AVCOL_SPC_BT2020_NCL;
        raw.color_range = AVColorRange::AVCOL_RANGE_JPEG;
        assert_eq!(color(&raw, 480), Color { matrix: Matrix::Bt2020, full: true, bits: 8 });
        raw.color_range = AVColorRange::AVCOL_RANGE_UNSPECIFIED;
        raw.format = AVPixelFormat::AV_PIX_FMT_YUVJ420P;
        assert!(color(&raw, 480).full, "i formati J sono a valori pieni");
    }
}
