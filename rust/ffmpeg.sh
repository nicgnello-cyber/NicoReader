#!/usr/bin/env bash
# FFmpeg per NicoVideo: solo cio' che serve a un lettore, in librerie
# condivise da mettere accanto all'eseguibile (come pdfium per NicoReader).
#
# Uso (nella cartella rust):
#   ./ffmpeg.sh [linux-x64|linux-arm64|windows-x64|windows-arm64|macos]
#
# Senza nome, per questo sistema. Le versioni per Windows si fanno da Linux
# (con llvm-mingw, scaricato la prima volta in vendor/llvm-mingw e
# controllato con SHA-256); quella per macOS su un Mac, Intel e Apple
# Silicon insieme (lipo). Serve: git, make, nasm (per x86_64), e il
# compilatore C del sistema.
#
# Ne esce vendor/ffmpeg/<sistema>/: le librerie (lib/ su Linux e macOS, bin/
# su Windows), include/ (per rigenerare i tipi di NicoVideo, vedi
# crates/nicovideo/src/ffmpeg.rs), le licenze e VERSION con cosa c'e' dentro.
# Se c'e' gia', della stessa versione e con le stesse scelte, non rifa'
# niente.
#
# Le scelte: licenza LGPL (niente --enable-gpl, niente librerie esterne),
# nessun programma, nessuna rete; i contenitori, i decodificatori e i
# parser dei formati che si incontrano davvero, e niente altro: le librerie
# restano piccole. In piu', per sistema, la decodifica sulla scheda video
# (vedi crates/nicovideo/src/hardware.rs): D3D11VA su Windows, VideoToolbox
# su macOS, Vulkan su Linux. FFmpeg carica d3d11.dll e libvulkan.so.1
# mentre gira, e VideoToolbox c'e' su ogni Mac: nessuna dipendenza in piu'.
# Per Vulkan servono solo gli header (Vulkan-Headers, a un commit fissato:
# dalla 1.4.371 manca VK_KHR_portability_subset, che FFmpeg 9.1 usa).
set -euo pipefail
cd "$(dirname "$0")"

# FFmpeg 9.1, al commit del suo tag
versione=9.1
commit=74e4393595cf2b5857f0da925c4e0dd74ea306e5

demuxer=mov,matroska,avi,mpegts,mpegps,flv,ogg,wav,mp3,aac,ac3,eac3,flac,asf,ivf,m4v,h264,hevc,mpegvideo,truehd
# av1: quello di FFmpeg decodifica solo con la scheda video; col processore
# l'AV1 lo decodifica NicoVideo con rav1d
video=h264,hevc,vp8,vp9,av1,mpeg4,msmpeg4v3,mpeg2video,mpeg1video,mjpeg,theora,vc1,wmv3,wmv2,h263,flv,rawvideo
audio=aac,aac_latm,mp2,mp3,opus,vorbis,flac,ac3,eac3,dca,truehd,alac,pcm_s16le,pcm_s24le,pcm_f32le,pcm_u8,wmav2,wmapro
# i sottotitoli dentro i file: a testo (MKV, MP4, WebM) e a immagini (Blu-ray,
# DVD, TV); quelli in file a parte (.srt, .ass, .vtt) li legge NicoVideo
sottotitoli=subrip,srt,ass,ssa,mov_text,webvtt,text,pgssub,dvdsub,dvbsub
parser=h264,hevc,vp8,vp9,av1,mpeg4video,mpegvideo,mpegaudio,aac,aac_latm,ac3,opus,vorbis,flac,dca,mjpeg,vc1,h263,dvdsub,dvbsub
# per scheda video: i codec che sa fare, con le API di ogni sistema
# (su Windows le versioni "2", quelle con il dispositivo a parte, stanno negli
# stessi file delle altre: si compilano solo insieme)
hw_windows=$(printf '%s_d3d11va,%s_d3d11va2,' h264{,} hevc{,} vp9{,} av1{,} mpeg2{,} vc1{,} wmv3{,})
hw_macos=$(printf '%s_videotoolbox,' h264 hevc vp9 av1 mpeg1 mpeg2 mpeg4 h263)
hw_linux=$(printf '%s_vulkan,' h264 hevc vp9 av1)
vulkan_headers=v1.4.365
vulkan_commit=c46850864f4661461b0f6cb9922c058ffea4915e
scelte=(
    --disable-everything --disable-autodetect --disable-programs --disable-doc --disable-network
    --disable-avdevice --disable-avfilter --disable-debug
    --enable-shared --disable-static --enable-pic
    --enable-avcodec --enable-avformat --enable-swresample --enable-swscale
    --enable-protocol=file
    "--enable-demuxer=$demuxer" "--enable-decoder=$video,$audio,$sottotitoli" "--enable-parser=$parser"
)
# cambiano le scelte (o lo script): si rifa'
impronta=$( (echo "$versione $commit $vulkan_commit"; printf '%s\n' "${scelte[@]}"; cat "$(basename "$0")") | sha256sum | cut -c1-16)

sistema=${1:-}
if [[ -z "$sistema" ]]; then
    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64) sistema=linux-x64 ;;
        Linux-aarch64) sistema=linux-arm64 ;;
        Darwin-*) sistema=macos ;;
        *) echo "sistema non previsto: $(uname -s) $(uname -m)" >&2; exit 1 ;;
    esac
fi
uscita="$PWD/vendor/ffmpeg/$sistema"
if [[ -f "$uscita/VERSION" ]] && grep -qx "IMPRONTA=$impronta" "$uscita/VERSION"; then
    echo "FFmpeg $versione per $sistema: gia' fatto ($uscita)"
    exit 0
fi

lavoro=$(mktemp -d)
trap 'rm -rf "$lavoro"' EXIT
git clone --quiet --depth 1 --branch "n$versione" https://github.com/FFmpeg/FFmpeg.git "$lavoro/sorgente" 2> /dev/null
if [[ "$(git -C "$lavoro/sorgente" rev-parse HEAD)" != "$commit" ]]; then
    echo "il tag n$versione non e' il commit atteso $commit" >&2
    exit 1
fi
processori=$(getconf _NPROCESSORS_ONLN 2> /dev/null || sysctl -n hw.ncpu)

# gli header di Vulkan (solo header: la libreria la carica FFmpeg, se c'e')
vulkan() {
    git clone --quiet --depth 1 --branch "$vulkan_headers" https://github.com/KhronosGroup/Vulkan-Headers.git \
        "$lavoro/vulkan" 2> /dev/null
    if [[ "$(git -C "$lavoro/vulkan" rev-parse HEAD)" != "$vulkan_commit" ]]; then
        echo "il tag $vulkan_headers di Vulkan-Headers non e' il commit atteso $vulkan_commit" >&2
        exit 1
    fi
    echo "$lavoro/vulkan/include"
}

# Compila e installa in `$1` con le opzioni che seguono.
compila() {
    local dove=$1
    shift
    mkdir -p "$lavoro/build-$(basename "$dove")"
    (
        cd "$lavoro/build-$(basename "$dove")"
        "$lavoro/sorgente/configure" --prefix="$dove" "${scelte[@]}" "$@" > configure.log 2>&1 \
            || { tail -n 30 configure.log >&2; tail -n 60 ffbuild/config.log >&2; exit 1; }
        make -j"$processori" > make.log 2>&1 || { tail -n 40 make.log >&2; exit 1; }
        make install > /dev/null
    )
}

# llvm-mingw, per le versioni di Windows (da Linux x86_64)
llvm_mingw() {
    local nome=llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64
    local cartella="$PWD/vendor/llvm-mingw/$nome"
    if [[ ! -x "$cartella/bin/clang" ]]; then
        local tar
        tar=$(mktemp)
        curl --location --fail --silent --show-error --output "$tar" \
            "https://github.com/mstorsjo/llvm-mingw/releases/download/20261202/$nome.tar.xz"
        echo "a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b  $tar" | sha256sum --check --quiet
        mkdir -p "$PWD/vendor/llvm-mingw"
        tar -xJf "$tar" -C "$PWD/vendor/llvm-mingw"
        rm -f "$tar"
    fi
    echo "$cartella/bin"
}

rm -rf "$uscita"
case "$sistema" in
    linux-*)
        # a parte: se gli header non arrivano, ci si ferma qui
        vulkan_include=$(vulkan)
        compila "$uscita" --enable-vulkan "--enable-hwaccel=${hw_linux%,}" --extra-cflags="-I$vulkan_include"
        # ogni libreria con il nome che cercano le altre (libavutil.so.61),
        # senza collegamenti
        find "$uscita/lib" -name '*.so' -type l -delete
        for nome in "$uscita"/lib/*.so.*; do
            [[ -L "$nome" ]] && mv -f "$(readlink -f "$nome")" "$nome"
        done
        find "$uscita/lib" -type f ! -name '*.so.[0-9]*' -delete
        find "$uscita/lib" -type f -name '*.so.*.*' -delete
        rm -rf "$uscita/lib/pkgconfig"
        strip --strip-unneeded "$uscita"/lib/*.so.*
        ;;
    windows-x64 | windows-arm64)
        [[ "$sistema" == windows-x64 ]] && arch=x86_64 || arch=aarch64
        PATH="$(llvm_mingw):$PATH"
        compila "$uscita" --target-os=mingw32 --arch="$arch" --enable-cross-compile \
            --cross-prefix="$arch-w64-mingw32-" --cc="$arch-w64-mingw32-clang" \
            --ar=llvm-ar --ranlib=llvm-ranlib --nm=llvm-nm --strip=llvm-strip \
            --enable-d3d11va "--enable-hwaccel=${hw_windows%,}"
        # NicoVideo le carica mentre gira: le librerie per il collegamento
        # non servono
        rm -rf "$uscita/lib" "$uscita"/bin/*.lib
        llvm-strip --strip-unneeded "$uscita"/bin/*.dll
        ;;
    macos)
        # Intel e Apple Silicon, poi insieme; ogni libreria trova le altre
        # accanto a se' (@rpath = @loader_path)
        export MACOSX_DEPLOYMENT_TARGET=10.15
        for arch in arm64 x86_64; do
            compila "$lavoro/$arch" --arch="$arch" --enable-cross-compile --target-os=darwin \
                --cc="clang -arch $arch" --install-name-dir=@rpath \
                --enable-videotoolbox "--enable-hwaccel=${hw_macos%,}" \
                --extra-ldflags="-Wl,-rpath,@loader_path -mmacosx-version-min=10.15" \
                --extra-cflags="-mmacosx-version-min=10.15"
        done
        mkdir -p "$uscita/lib"
        cp -R "$lavoro/arm64/include" "$uscita/"
        for lib in "$lavoro"/arm64/lib/*.dylib; do
            [[ -L "$lib" ]] && continue
            # il nome che cercano le altre: quello dell'install name
            # (@rpath/libavutil.61.dylib), non quello lungo del file
            nome=$(basename "$(otool -D "$lib" | tail -n 1)")
            lipo -create -output "$uscita/lib/$nome" "$lib" "$lavoro/x86_64/lib/$(basename "$lib")"
            strip -x "$uscita/lib/$nome"
            codesign --force --sign - "$uscita/lib/$nome"
        done
        ;;
    *)
        echo "uso: ./ffmpeg.sh [linux-x64|linux-arm64|windows-x64|windows-arm64|macos]" >&2
        exit 2
        ;;
esac
rm -rf "$uscita/share"
cp "$lavoro/sorgente/COPYING.LGPLv2.1" "$uscita/LICENSE.txt"
cat > "$uscita/VERSION" << FINE
FFmpeg $versione ($commit), LGPL 2.1 o successiva
Il sorgente: https://github.com/FFmpeg/FFmpeg/tree/$commit
Compilato da rust/ffmpeg.sh di https://github.com/nicgnello-cyber/NicoReader, con queste scelte.
IMPRONTA=$impronta
demuxer: $demuxer
decoder: $video,$audio,$sottotitoli
parser: $parser
scheda video: ${hw_windows%,} (Windows), ${hw_macos%,} (macOS), ${hw_linux%,} (Linux; Vulkan-Headers $vulkan_headers)
FINE
echo "FFmpeg $versione per $sistema -> $uscita ($(du -sh "$uscita" | cut -f1))"
