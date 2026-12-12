#!/usr/bin/env bash
# Rigenera src/ffmpeg/sys.rs, i tipi e le dichiarazioni di FFmpeg che usa
# NicoVideo, dagli header di vendor/ffmpeg/<sistema>/include (li fa
# ../../ffmpeg.sh). Va rifatto solo cambiando versione di FFmpeg, o per
# usarne una funzione o un tipo in piu': il file generato sta nel
# repository, e le sue prove delle misure delle strutture girano a ogni
# compilazione, su ogni sistema.
#
# Serve bindgen (cargo install bindgen-cli) e libclang.
set -euo pipefail
cd "$(dirname "$0")"

include=$(ls -d ../../vendor/ffmpeg/*/include | head -n 1)
# le funzioni, per libreria: ognuna diventa una struttura che le carica
# tutte (o non si carica), con libloading
declare -A funzioni=(
    [Avutil]="avutil_version av_log_set_level av_strerror av_frame_alloc av_frame_free av_frame_unref
              av_frame_copy_props av_frame_get_buffer av_frame_get_side_data
              av_channel_layout_default av_channel_layout_uninit av_dict_get av_pix_fmt_desc_get
              av_buffer_ref av_buffer_unref av_hwdevice_ctx_create av_hwdevice_get_type_name
              av_hwframe_transfer_data"
    [Avcodec]="avcodec_version avcodec_find_decoder avcodec_find_decoder_by_name avcodec_get_hw_config
               avcodec_alloc_context3 avcodec_free_context avcodec_parameters_to_context avcodec_open2
               avcodec_parameters_alloc avcodec_parameters_copy avcodec_parameters_free
               avcodec_send_packet avcodec_receive_frame avcodec_flush_buffers avcodec_decode_subtitle2
               avsubtitle_free av_packet_alloc av_packet_free av_packet_unref"
    [Avformat]="avformat_version avformat_open_input avformat_find_stream_info av_find_best_stream
                av_read_frame avformat_seek_file avformat_close_input avformat_index_get_entries_count"
    [Swresample]="swresample_version swr_alloc_set_opts2 swr_init swr_convert swr_free"
    [Swscale]="swscale_version sws_getCachedContext sws_scale sws_freeContext"
)
# i tipi che si leggono e si scrivono (gli opachi solo per puntatore)
tipi='AV(FormatContext|Stream|CodecParameters|CodecContext|Codec|Frame|Packet|Rational|ChannelLayout|MediaType|PixelFormat|SampleFormat|ColorSpace|ColorRange|ColorPrimaries|ColorTransferCharacteristic|CodecID|PixFmtDescriptor|ComponentDescriptor|DictionaryEntry|Chapter|Discard|HWDeviceType|CodecHWConfig|FrameSideData|FrameSideDataType|Subtitle|SubtitleRect|SubtitleType|MasteringDisplayMetadata|ContentLightMetadata)'
opachi='AV(IOContext|Class|CodecInternal|HWAccel|Program|StreamGroup|InputFormat|OutputFormat|BufferRef|Dictionary|PacketSideData|CodecHWConfigInternal|Profile|IOInterruptCB|CodecDescriptor)|SwrContext|SwsContext|SwsFilter'

printf '#include <%s>\n' libavformat/avformat.h libavcodec/avcodec.h libavutil/avutil.h \
    libavutil/channel_layout.h libavutil/pixdesc.h libavutil/hwcontext.h libavutil/mastering_display_metadata.h \
    libswresample/swresample.h libswscale/swscale.h > /tmp/nicovideo-ffmpeg.h
comuni=(--rust-edition 2024 --rust-target 1.85 --no-doc-comments --no-prepend-enum-name --constified-enum-module '.*')
{
    echo "//! Generato da genera-tipi.sh con bindgen, dagli header di FFmpeg 9.1: non"
    echo "//! si modifica a mano."
    echo
    bindgen /tmp/nicovideo-ffmpeg.h "${comuni[@]}" --ignore-functions \
        --allowlist-type "$tipi|$opachi" \
        --allowlist-var 'AVSEEK_FLAG_.*|AV_TIME_BASE|AV_PIX_FMT_FLAG_.*|AV_LOG_.*|FF_THREAD_.*|SWS_BILINEAR|AV_NUM_DATA_POINTERS|AV_FRAME_FLAG_.*|AV_PKT_FLAG_.*|AV_DISPOSITION_.*' \
        --opaque-type "$opachi" --default-macro-constant-type signed \
        -- -I"$include"
    for lib in Avutil Avcodec Avformat Swresample Swscale; do
        echo
        bindgen /tmp/nicovideo-ffmpeg.h "${comuni[@]}" \
            --allowlist-function "$(echo ${funzioni[$lib]} | tr ' ' '|')" --blocklist-type '.*' \
            --dynamic-loading "$lib" --dynamic-link-require-all \
            -- -I"$include" | grep -v '^extern crate libloading;'
    done
} > src/ffmpeg/sys.rs
rm -f /tmp/nicovideo-ffmpeg.h
wc -l src/ffmpeg/sys.rs
