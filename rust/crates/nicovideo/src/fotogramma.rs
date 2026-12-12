//! Il fotogramma da mostrare: i suoi piani (la luminosita' Y e i due colori
//! U e V, di solito piu' piccoli) cosi' come li da' il decodificatore, e come
//! leggerne i colori. La conversione in RGB la fa la scheda video
//! (schermo.rs): qui non si copia niente, se non per i pochi formati che
//! non sono "YUV a piani" (quelli li converte swscale).
//!
//! I piani sono tre (Y, U, V), uno solo (in bianco e nero) o due: Y, e U e V
//! alternati in un piano solo, come li da' la decodifica sulla scheda video
//! (NV12; P010 sopra gli 8 bit, con i 10 bit in cima ai 16).

use std::ptr;

use rav1d::include::dav1d::headers::{DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422};

use crate::av1::Av1Picture;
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
    /// In punti (un punto: un campione, o U e V insieme nel piano dei colori
    /// alternati).
    pub width: u32,
    pub height: u32,
    /// Campioni per punto: 1, o 2 (U e V alternati).
    pub components: u8,
}

/// Come stanno i campioni nei piani di un formato.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// 3 (Y, U, V), 1 (in bianco e nero) o 2 (Y; U e V alternati).
    pub planes: usize,
    /// Di quanto sono piu' piccoli U e V: 1 = meta', in larghezza e altezza.
    pub chroma_shift: (u8, u8),
    /// Bit per campione.
    pub bits: u8,
    /// Di quanti bit sta spostato in su ogni campione nei suoi byte (P010: 6).
    pub shift: u8,
}

/// Da dove vengono i dati dei piani.
enum Data {
    /// Quelli del decodificatore di FFmpeg, senza copie.
    Av(Frame),
    /// Quelli di rav1d (AV1), senza copie.
    Av1(Av1Picture),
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
    /// 3 piani (Y, U, V), 1 (in bianco e nero) o 2 (Y; U e V alternati).
    pub planes: usize,
    /// Di quanto sono piu' piccoli U e V: 1 = meta', in larghezza e altezza.
    pub chroma_shift: (u8, u8),
    /// Byte per campione: 1, o 2 sopra gli 8 bit.
    pub bytes: u8,
    /// Di quanti bit sta spostato in su ogni campione (P010: 6).
    pub shift: u8,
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
        let color =
            color(raw.colorspace, raw.color_range == AVColorRange::AVCOL_RANGE_JPEG || jpeg(raw.format), height);
        let sar = raw.sample_aspect_ratio;
        let sar = if sar.num > 0 && sar.den > 0 { sar.num as f64 / sar.den as f64 } else { 1.0 };
        let aspect = width as f64 * sar / height as f64;
        if let Some(layout) = layout(ff, raw.format) {
            let planes = layout.planes;
            let strides = [0, 1, 2].map(|i| if i < planes { raw.linesize[i].max(0) as usize } else { 0 });
            // linee al contrario (linesize negativo): rarissime, si convertono
            if (0..planes).all(|i| raw.linesize[i] > 0 && !raw.data[i].is_null()) {
                return Ok(Picture {
                    time,
                    width,
                    height,
                    aspect,
                    planes,
                    chroma_shift: layout.chroma_shift,
                    bytes: if layout.bits + layout.shift > 8 { 2 } else { 1 },
                    shift: layout.shift,
                    color: Color { bits: layout.bits, ..color },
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
            shift: 0,
            color: Color { bits: 8, ..color },
            data: Data::Owned(planes),
            strides,
        })
    }

    /// Un fotogramma di rav1d, al tempo `time`; `pixel_aspect`: larghezza /
    /// altezza di un pixel.
    pub fn from_av1(pic: Av1Picture, time: f64, pixel_aspect: f64) -> Result<Picture, String> {
        let p = &pic.0;
        let (width, height) = (p.p.w.max(0) as u32, p.p.h.max(0) as u32);
        if width == 0 || height == 0 {
            return Err("fotogramma vuoto".into());
        }
        // SAFETY: l'intestazione della sequenza vive quanto l'immagine
        let seq = unsafe { p.seq_hdr.ok_or("fotogramma senza sequenza")?.as_ref() };
        let (planes, chroma_shift) = match p.p.layout {
            DAV1D_PIXEL_LAYOUT_I400 => (1, (0, 0)),
            DAV1D_PIXEL_LAYOUT_I420 => (3, (1, 1)),
            DAV1D_PIXEL_LAYOUT_I422 => (3, (1, 0)),
            _ => (3, (0, 0)),
        };
        let (luma, chroma) = (p.stride[0], p.stride[1]);
        if luma <= 0 || (planes == 3 && chroma <= 0) || (0..planes).any(|i| p.data[i].is_none()) {
            return Err("piani di AV1 al contrario".into());
        }
        let bits = p.p.bpc as u8;
        // i codici delle matrici di AV1 sono quelli di FFmpeg (H.273)
        let color = color(seq.mtrx as AVColorSpace::Type, seq.color_range != 0, height);
        Ok(Picture {
            time,
            width,
            height,
            aspect: width as f64 * pixel_aspect / height as f64,
            planes,
            chroma_shift,
            bytes: if bits > 8 { 2 } else { 1 },
            shift: 0,
            color: Color { bits, ..color },
            strides: [luma as usize, chroma.max(0) as usize, chroma.max(0) as usize],
            data: Data::Av1(pic),
        })
    }

    /// U e V alternati in un piano solo (NV12, P010).
    pub fn interleaved(&self) -> bool {
        self.planes == 2
    }

    /// Il piano `i` (0: Y; 1 e 2: U e V, o 1: U e V alternati).
    pub fn plane(&self, i: usize) -> Plane<'_> {
        assert!(i < self.planes, "piano {i} di {}", self.planes);
        let (sw, sh) = if i == 0 { (0, 0) } else { self.chroma_shift };
        let width = self.width.div_ceil(1 << sw);
        let height = self.height.div_ceil(1 << sh);
        let components = if i == 1 && self.interleaved() { 2 } else { 1 };
        let stride = self.strides[i];
        let len = stride * (height as usize - 1) + width as usize * components as usize * self.bytes as usize;
        let data = match &self.data {
            // SAFETY: il piano del fotogramma e' lungo almeno cosi' (righe
            // di `stride` byte, l'ultima almeno larga quanto il piano), e
            // vive quanto il fotogramma, cioe' quanto self
            Data::Av(frame) => unsafe { std::slice::from_raw_parts(frame.raw().data[i], len) },
            // SAFETY: come sopra, per i piani di rav1d (controllati in from_av1)
            Data::Av1(pic) => unsafe {
                let base = pic.0.data[i].expect("piano controllato in from_av1").as_ptr() as *const u8;
                std::slice::from_raw_parts(base, len)
            },
            Data::Owned(planes) => &planes[i][..len],
        };
        Plane { data, stride, width, height, components }
    }
}

/// Se i piani del formato vanno bene cosi' come sono: YUV (o grigio) little
/// endian fino a 16 bit, a piani separati o con U e V alternati (in
/// quest'ordine). I campioni possono stare spostati in su nei loro byte.
fn layout(ff: &Ffmpeg, format: i32) -> Option<Layout> {
    // SAFETY: descrittore statico di FFmpeg, o nullo per un formato che non c'e'
    let desc = unsafe { ff.util.av_pix_fmt_desc_get(format).as_ref()? };
    let flags = desc.flags;
    let bad = (ffmpeg::AV_PIX_FMT_FLAG_BE
        | ffmpeg::AV_PIX_FMT_FLAG_PAL
        | ffmpeg::AV_PIX_FMT_FLAG_BITSTREAM
        | ffmpeg::AV_PIX_FMT_FLAG_RGB
        | ffmpeg::AV_PIX_FMT_FLAG_HWACCEL) as u64;
    // a piani (in bianco e nero il piano e' uno solo: non lo dice)
    if (desc.nb_components >= 3 && flags & ffmpeg::AV_PIX_FMT_FLAG_PLANAR as u64 == 0) || flags & bad != 0 {
        return None;
    }
    let y = desc.comp[0];
    let step = if y.depth + y.shift > 8 { 2 } else { 1 };
    // campioni interi, tutti con la stessa profondita' e lo stesso spostamento
    let same = |c: &ffmpeg::AVComponentDescriptor| c.depth == y.depth && c.shift == y.shift;
    let at = |c: &ffmpeg::AVComponentDescriptor, plane, step, offset| {
        same(c) && c.plane == plane && c.step == step && c.offset == offset
    };
    if !at(&y, 0, step, 0) || !(8..=16).contains(&y.depth) || y.depth + y.shift > 8 * step {
        return None;
    }
    // il colore senza trasparenza: Y, U, V (o solo Y)
    let planes = if desc.nb_components < 3 {
        1
    } else {
        let (u, v) = (&desc.comp[1], &desc.comp[2]);
        if at(u, 1, step, 0) && at(v, 2, step, 0) {
            3
        } else if at(u, 1, 2 * step, 0) && at(v, 1, 2 * step, step) {
            2
        } else {
            return None;
        }
    };
    Some(Layout {
        planes,
        chroma_shift: (desc.log2_chroma_w, desc.log2_chroma_h),
        bits: y.depth as u8,
        shift: y.shift as u8,
    })
}

/// I vecchi formati "J" (yuvj420p, del JPEG) sono sempre a valori pieni.
fn jpeg(format: i32) -> bool {
    matches!(
        format,
        AVPixelFormat::AV_PIX_FMT_YUVJ420P | AVPixelFormat::AV_PIX_FMT_YUVJ422P | AVPixelFormat::AV_PIX_FMT_YUVJ444P
    )
}

/// I colori del fotogramma (8 bit: i bit veri li mette chi chiama); senza
/// indicazioni, come li intende chi gira video: alta definizione da 720
/// righe in su, valori da TV.
fn color(space: AVColorSpace::Type, full: bool, height: u32) -> Color {
    let matrix = match space {
        AVColorSpace::AVCOL_SPC_BT709 => Matrix::Bt709,
        AVColorSpace::AVCOL_SPC_BT470BG | AVColorSpace::AVCOL_SPC_SMPTE170M | AVColorSpace::AVCOL_SPC_FCC => {
            Matrix::Bt601
        }
        AVColorSpace::AVCOL_SPC_BT2020_NCL | AVColorSpace::AVCOL_SPC_BT2020_CL => Matrix::Bt2020,
        _ if height >= 720 => Matrix::Bt709,
        _ => Matrix::Bt601,
    };
    Color { matrix, full, bits: 8 }
}

/// Il fotogramma `frame` in un altro formato dei pixel, delle stesse misure
/// e con gli stessi tempi e colori (swscale). Per le prove e il probe: lo
/// stesso fotogramma come lo darebbe la scheda video (NV12, P010), da
/// confrontare con quello a piani.
pub fn convert(ff: &'static Ffmpeg, frame: &Frame, to: AVPixelFormat::Type) -> Result<Frame, String> {
    let raw = frame.raw();
    let (w, h) = (raw.width, raw.height);
    let out = Frame::new(ff);
    // SAFETY: fotogramma nuovo con misure e formato, poi i suoi buffer;
    // swscale da un fotogramma decodificato a quello, delle stesse misure
    unsafe {
        (*out.ptr).format = to;
        (*out.ptr).width = w;
        (*out.ptr).height = h;
        if ff.util.av_frame_get_buffer(out.ptr, 0) < 0 || ff.util.av_frame_copy_props(out.ptr, frame.ptr) < 0 {
            return Err("fotogramma senza memoria".into());
        }
        let null = ptr::null_mut();
        let ctx = ff.scale.sws_getCachedContext(
            ptr::null_mut(),
            w,
            h,
            raw.format,
            w,
            h,
            to,
            SWS_BILINEAR,
            null,
            null,
            ptr::null(),
        );
        if ctx.is_null() {
            return Err("formato dei pixel che non si sa convertire".into());
        }
        let src = raw.data.map(|p| p.cast_const());
        let dst = (*out.ptr).data;
        let rows = ff.scale.sws_scale(
            ctx,
            src.as_ptr(),
            raw.linesize.as_ptr(),
            0,
            h,
            dst.as_ptr(),
            (*out.ptr).linesize.as_ptr(),
        );
        ff.scale.sws_freeContext(ctx);
        if rows <= 0 {
            return Err("conversione dei pixel non riuscita".into());
        }
    }
    Ok(out)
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
    use crate::media::tests::sample;

    /// Il primo fotogramma del video di prova `name`.
    fn first(ff: &'static Ffmpeg, name: &str) -> (Frame, f64) {
        crate::media::first_frame(ff, &sample(name)).unwrap()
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
    fn come_stanno_i_piani_dei_formati() {
        use AVPixelFormat::*;
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let l = |f| layout(ff, f).map(|l| (l.planes, l.chroma_shift, l.bits, l.shift));
        assert_eq!(l(AV_PIX_FMT_YUV420P), Some((3, (1, 1), 8, 0)));
        assert_eq!(l(AV_PIX_FMT_YUV444P10LE), Some((3, (0, 0), 10, 0)));
        assert_eq!(l(AV_PIX_FMT_GRAY8), Some((1, (0, 0), 8, 0)));
        assert_eq!(l(AV_PIX_FMT_NV12), Some((2, (1, 1), 8, 0)));
        assert_eq!(l(AV_PIX_FMT_P010LE), Some((2, (1, 1), 10, 6)), "10 bit in cima ai 16");
        assert_eq!(l(AV_PIX_FMT_P016LE), Some((2, (1, 1), 16, 0)));
        // V prima di U, big endian, RGB, sulla scheda: si convertono
        for other in [AV_PIX_FMT_NV21, AV_PIX_FMT_P010BE, AV_PIX_FMT_RGB24, AV_PIX_FMT_VULKAN] {
            assert_eq!(l(other), None, "formato {other}");
        }
    }

    #[test]
    fn u_e_v_alternati_come_dalla_scheda() {
        use AVPixelFormat::*;
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let mut scaler = Scaler::new(ff);
        let (frame, time) = first(ff, "prova.mp4");
        let p = Picture::new(ff, convert(ff, &frame, AV_PIX_FMT_NV12).unwrap(), time, &mut scaler).unwrap();
        assert_eq!((p.planes, p.interleaved(), p.bytes, p.shift, p.color.bits), (2, true, 1, 0, 8));
        let uv = p.plane(1);
        assert_eq!((uv.width, uv.height, uv.components), (160, 90, 2));
        assert_eq!(uv.data.len(), uv.stride * 89 + 320);
        assert!(matches!(p.data, Data::Av(_)), "senza copie");

        // P010: gli stessi valori dei 10 bit a piani, spostati di 6
        let (frame, time) = first(ff, "prova-10bit.mkv");
        let planar = Picture::new(ff, convert(ff, &frame, AV_PIX_FMT_YUV420P10LE).unwrap(), time, &mut scaler).unwrap();
        let p = Picture::new(ff, convert(ff, &frame, AV_PIX_FMT_P010LE).unwrap(), time, &mut scaler).unwrap();
        assert_eq!((p.planes, p.bytes, p.shift, p.color.bits), (2, 2, 6, 10));
        let sample = |pl: &Plane, i: usize| u16::from_le_bytes([pl.data[2 * i], pl.data[2 * i + 1]]);
        let (a, b) = (planar.plane(0), p.plane(0));
        for i in [0, 37, 159] {
            assert_eq!(sample(&b, i) >> 6, sample(&a, i), "luminosita' al campione {i}");
        }
        assert_eq!(sample(&p.plane(1), 1) >> 6, sample(&planar.plane(2), 0), "V dopo U");

        // V prima di U: lo converte swscale
        let (frame, time) = first(ff, "prova.mp4");
        let p = Picture::new(ff, convert(ff, &frame, AV_PIX_FMT_NV21).unwrap(), time, &mut scaler).unwrap();
        assert_eq!(p.planes, 3);
        assert!(matches!(p.data, Data::Owned(_)));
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
        use AVColorSpace::*;
        assert_eq!(color(AVCOL_SPC_UNSPECIFIED, false, 1080).matrix, Matrix::Bt709);
        assert_eq!(color(AVCOL_SPC_UNSPECIFIED, false, 480).matrix, Matrix::Bt601);
        assert_eq!(color(AVCOL_SPC_BT2020_NCL, true, 480), Color { matrix: Matrix::Bt2020, full: true, bits: 8 });
        assert!(jpeg(AVPixelFormat::AV_PIX_FMT_YUVJ420P), "i formati J sono a valori pieni");
        assert!(!jpeg(AVPixelFormat::AV_PIX_FMT_YUV420P));
    }
}
