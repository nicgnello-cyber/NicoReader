//! La decodifica sulla scheda video: D3D11VA su Windows, VideoToolbox su
//! macOS, Vulkan su Linux (le API che ffmpeg.sh compila per ogni sistema).
//!
//! FFmpeg decodifica con l'hardware della scheda, e il fotogramma torna in
//! memoria (NV12, o P010 sopra gli 8 bit) per la stessa strada di quelli
//! decodificati dal processore: il lavoro pesante lo fa la scheda, il
//! processore quasi riposa. Se la scheda non c'e', o non sa quel codec o
//! quel profilo, FFmpeg torna da solo al processore (get_format qui sotto).
//!
//! `NICOVIDEO_HW=no` la spegne: per confrontare, o per un driver che si
//! comporta male.

use std::ffi::{CStr, c_void};
use std::ptr;
use std::sync::OnceLock;

use crate::ffmpeg::{self, AVBufferRef, AVCodec, AVCodecContext, AVHWDeviceType, AVPixelFormat, Ffmpeg};

/// Il decodificatore puo' usare un dispositivo creato a parte
/// (AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX, un enum senza nome nei tipi).
const HW_DEVICE_CTX: i32 = 0x01;

/// L'API della scheda video di questo sistema.
const KIND: AVHWDeviceType::Type = if cfg!(windows) {
    AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA
} else if cfg!(target_os = "macos") {
    AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX
} else {
    AVHWDeviceType::AV_HWDEVICE_TYPE_VULKAN
};

/// Il dispositivo con cui decodificare: si crea una volta sola, e ogni
/// decodificatore ne prende un riferimento.
pub struct Device {
    ff: &'static Ffmpeg,
    buf: *mut AVBufferRef,
    kind: AVHWDeviceType::Type,
}

// SAFETY: il contesto del dispositivo e' fatto per essere condiviso fra i
// thread (FFmpeg ne conta i riferimenti in modo atomico); qui non si cambia
unsafe impl Send for Device {}
unsafe impl Sync for Device {}

impl Device {
    /// Il nome dell'API ("d3d11va", "videotoolbox", "vulkan").
    pub fn name(&self) -> String {
        kind_name(self.ff, self.kind)
    }
}

/// Il dispositivo di questo sistema, se c'e' (lo si cerca la prima volta).
pub fn device(ff: &'static Ffmpeg) -> Option<&'static Device> {
    static DEVICE: OnceLock<Option<Device>> = OnceLock::new();
    DEVICE.get_or_init(|| open(ff)).as_ref()
}

fn open(ff: &'static Ffmpeg) -> Option<Device> {
    if std::env::var_os("NICOVIDEO_HW").is_some_and(|v| v == "no" || v == "0") {
        return None;
    }
    let mut buf = ptr::null_mut();
    // SAFETY: buf nullo; il dispositivo predefinito, senza opzioni
    let err = unsafe { ff.util.av_hwdevice_ctx_create(&mut buf, KIND, ptr::null(), ptr::null_mut(), 0) };
    if err < 0 || buf.is_null() {
        eprintln!("NicoVideo: niente {} ({})", kind_name(ff, KIND), ffmpeg::error_text(ff, err));
        return None;
    }
    Some(Device { ff, buf, kind: KIND })
}

fn kind_name(ff: &Ffmpeg, kind: AVHWDeviceType::Type) -> String {
    // SAFETY: nome statico di FFmpeg, o nullo
    let name = unsafe { ff.util.av_hwdevice_get_type_name(kind) };
    if name.is_null() {
        return "?".into();
    }
    // SAFETY: stringa C statica
    unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned()
}

/// Il formato dei pixel che `codec` da' sulla scheda con l'API `kind`, se
/// ci sa lavorare.
fn format(ff: &Ffmpeg, codec: *const AVCodec, kind: AVHWDeviceType::Type) -> Option<AVPixelFormat::Type> {
    (0..)
        .map_while(|i| {
            // SAFETY: codec di FFmpeg; nullo dopo l'ultima configurazione
            unsafe { ff.codec.avcodec_get_hw_config(codec, i).as_ref() }
        })
        .find(|c| c.methods & HW_DEVICE_CTX != 0 && c.device_type == kind)
        .map(|c| c.pix_fmt)
}

/// Prepara il decodificatore `ctx` (non ancora aperto) a usare `device`, se
/// il codec ci sa lavorare; torna il formato dei suoi fotogrammi sulla
/// scheda.
///
/// # Safety
/// `ctx` e' un contesto di `codec` appena allocato, non ancora aperto.
pub unsafe fn attach(
    ff: &Ffmpeg, ctx: *mut AVCodecContext, codec: *const AVCodec, device: &Device,
) -> Option<AVPixelFormat::Type> {
    let wanted = format(ff, codec, device.kind)?;
    // SAFETY: per chi chiama; il riferimento lo libera avcodec_free_context
    unsafe {
        (*ctx).hw_device_ctx = ff.util.av_buffer_ref(device.buf);
        if (*ctx).hw_device_ctx.is_null() {
            return None;
        }
        (*ctx).opaque = wanted as isize as *mut c_void;
        (*ctx).get_format = Some(get_format);
    }
    Some(wanted)
}

/// Il formato dei pixel scelto fra quelli che propone FFmpeg: quello della
/// scheda, se c'e' (vuol dire che la scheda sa questo codec e questo
/// profilo); se no, o se la scheda poi si rifiuta, il primo che si decodifica
/// col processore, come farebbe FFmpeg da solo.
unsafe extern "C" fn get_format(ctx: *mut AVCodecContext, formats: *const AVPixelFormat::Type) -> AVPixelFormat::Type {
    // SAFETY: FFmpeg passa il contesto e l'elenco, chiuso da AV_PIX_FMT_NONE
    let wanted = unsafe { (*ctx).opaque as isize as AVPixelFormat::Type };
    let offered = (0..).map_while(|i| {
        // SAFETY: si legge fino a AV_PIX_FMT_NONE compreso
        let f = unsafe { *formats.add(i) };
        (f != AVPixelFormat::AV_PIX_FMT_NONE).then_some(f)
    });
    choose(offered, wanted, |f| ffmpeg::get().is_ok_and(|ff| on_card(ff, f)))
}

/// La scelta di get_format: `wanted` se c'e', se no il primo formato che
/// non sta sulla scheda.
fn choose(
    mut offered: impl Iterator<Item = AVPixelFormat::Type>, wanted: AVPixelFormat::Type,
    on_card: impl Fn(AVPixelFormat::Type) -> bool,
) -> AVPixelFormat::Type {
    let mut software = AVPixelFormat::AV_PIX_FMT_NONE;
    for f in offered.by_ref() {
        if f == wanted {
            return f;
        }
        if software == AVPixelFormat::AV_PIX_FMT_NONE && !on_card(f) {
            software = f;
        }
    }
    software
}

/// Il formato sta sulla scheda video (i pixel non si leggono dalla memoria).
fn on_card(ff: &Ffmpeg, format: AVPixelFormat::Type) -> bool {
    // SAFETY: descrittore statico di FFmpeg, o nullo
    unsafe { ff.util.av_pix_fmt_desc_get(format).as_ref() }
        .is_some_and(|d| d.flags & ffmpeg::AV_PIX_FMT_FLAG_HWACCEL as u64 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use AVPixelFormat::*;

    #[test]
    fn get_format_preferisce_la_scheda_e_se_no_il_processore() {
        let card = |f| f == AV_PIX_FMT_D3D11 || f == AV_PIX_FMT_VULKAN;
        let offered = [AV_PIX_FMT_D3D11, AV_PIX_FMT_VULKAN, AV_PIX_FMT_YUV420P];
        assert_eq!(choose(offered.into_iter(), AV_PIX_FMT_VULKAN, card), AV_PIX_FMT_VULKAN);
        // la scheda si e' rifiutata: FFmpeg la toglie e richiede
        assert_eq!(
            choose([AV_PIX_FMT_D3D11, AV_PIX_FMT_YUV420P].into_iter(), AV_PIX_FMT_VULKAN, card),
            AV_PIX_FMT_YUV420P
        );
        assert_eq!(choose(std::iter::empty(), AV_PIX_FMT_VULKAN, card), AV_PIX_FMT_NONE);
    }

    #[test]
    fn i_formati_della_scheda_si_riconoscono() {
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        assert!(
            on_card(ff, AV_PIX_FMT_VULKAN) && on_card(ff, AV_PIX_FMT_D3D11) && on_card(ff, AV_PIX_FMT_VIDEOTOOLBOX)
        );
        assert!(!on_card(ff, AV_PIX_FMT_NV12) && !on_card(ff, AV_PIX_FMT_YUV420P10LE));
    }

    #[test]
    fn ffmpeg_sa_decodificare_sulla_scheda_di_questo_sistema() {
        use crate::ffmpeg::AVCodecID::*;
        let Some(ff) = crate::ffmpeg::tests::ffmpeg() else { return };
        let expected = if cfg!(windows) {
            AV_PIX_FMT_D3D11
        } else if cfg!(target_os = "macos") {
            AV_PIX_FMT_VIDEOTOOLBOX
        } else {
            AV_PIX_FMT_VULKAN
        };
        for id in [AV_CODEC_ID_H264, AV_CODEC_ID_HEVC, AV_CODEC_ID_VP9, AV_CODEC_ID_AV1] {
            // SAFETY: decodificatore statico di FFmpeg
            let codec = unsafe { ff.codec.avcodec_find_decoder(id) };
            assert_eq!(format(ff, codec, KIND), Some(expected), "codec {id} sulla scheda (ffmpeg.sh)");
        }
        // il dispositivo nel contenitore delle prove puo' esserci o no:
        // chiederlo non deve rompere niente
        if let Some(d) = device(ff) {
            assert_eq!(d.name(), kind_name(ff, KIND));
        }
    }
}
