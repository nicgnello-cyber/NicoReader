#!/usr/bin/env bash
# I pacchetti da distribuire di NicoHub e di NicoReader, per Linux.
#
# Uso (nella cartella rust):
#   ./pacchetto.sh [nicohub|nicoreader] [--senza-prove]
#
# Senza nome, tutte e due. Ognuna ha la sua versione: NicoHub quella di
# crates/nicohub/Cargo.toml, NicoReader quella del workspace (Cargo.toml).
#
# Serve: Rust (rustup), nasm (su x86_64), curl e tar.
#
# Fa, in ordine:
#   1. pdfium per questo sistema in vendor/pdfium/linux-<arch>, se manca
#      (per le prove dei PDF e per NicoReader: dal pacchetto di
#      pdfium-binaries della stessa versione della DLL di Windows,
#      controllato con SHA-256)
#   2. le prove (cargo test --workspace), se non si dice --senza-prove
#   3. NicoHub: dist/NicoHub/ (nicohub, icona.png, nicohub.desktop,
#      installa.sh e licenze/), dist/NicoHub-<versione>-linux-<arch>.tar.gz e
#      dist/NicoHub-<versione>-linux-<arch>.AppImage, un file solo che gira
#      su qualunque distribuzione (con appimagetool, scaricato la prima volta
#      in vendor/appimagetool e controllato con SHA-256)
#   4. NicoReader: dist/NicoReader/ (nicoreader, libpdfium.so per i PDF,
#      icona.png, nicoreader.desktop e installa.sh per il menu delle
#      applicazioni, e licenze/) e
#      dist/NicoReader-<versione>-linux-<arch>.tar.gz, che installa NicoHub
#
# L'ingranditore AI sta gia' dentro l'eseguibile (i pesi, circa 1,2 MB): non serve
# scaricare niente.
set -euo pipefail
cd "$(dirname "$0")"

prove=1
hub=1
reader=1
for arg in "$@"; do
    case "$arg" in
        --senza-prove) prove=0 ;;
        nicohub) reader=0 ;;
        nicoreader) hub=0 ;;
        *) echo "uso: ./pacchetto.sh [nicohub|nicoreader] [--senza-prove]" >&2; exit 2 ;;
    esac
done

case "$(uname -m)" in
    x86_64) arch=x64; triple=x86_64-unknown-linux-gnu
            sha=0b43f405477cf2cfc4dbff06905093c3309756c6bca1fb9da99234a2ca97fed2
            appimage_arch=x86_64; appimage_sha=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 ;;
    aarch64|arm64) arch=arm64; triple=aarch64-unknown-linux-gnu
            sha=0e6f90dccbc6b81fd5d7106abaf164c4222178f024c204d00d526b60fd2ad535
            appimage_arch=aarch64; appimage_sha=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158 ;;
    *) echo "sistema non previsto: $(uname -m)" >&2; exit 1 ;;
esac

# La versione nel Cargo.toml dato: la prima riga "version = ...".
versione_di() {
    sed -n 's/^version = "\(.*\)"/\1/p' "$1" | head -n 1
}

# pdfium (per i PDF: le prove e NicoReader), se manca: la stessa versione di
# vendor/pdfium/win-x64 (VERSION), dal pacchetto di pdfium-binaries,
# controllato con SHA-256.
prepara_pdfium() {
    pdfium="vendor/pdfium/linux-$arch"
    if [[ ! -f "$pdfium/bin/libpdfium.so" ]]; then
        local build
        build=$(sed -n 's/^BUILD=//p' vendor/pdfium/win-x64/VERSION)
        tgz=$(mktemp)
        trap 'rm -f "$tgz"' EXIT
        curl --location --fail --silent --show-error --output "$tgz" \
            "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$build/pdfium-linux-$arch.tgz"
        echo "$sha  $tgz" | sha256sum --check --quiet
        rm -rf "$pdfium"
        mkdir -p "$pdfium/bin"
        tar -xzf "$tgz" -C "$pdfium" LICENSE VERSION licenses lib/libpdfium.so
        # come per Windows: la libreria in bin/, dove la cerca pdf.rs
        mv "$pdfium/lib/libpdfium.so" "$pdfium/bin/"
        rmdir "$pdfium/lib"
        rm -f "$tgz"
        trap - EXIT
    fi
}

# NicoHub: senza app (le installa lui), il tar.gz e l'AppImage.
pacchetto_hub() {
    cargo build --release -p nicohub
    local versione dist=dist/NicoHub
    versione=$(versione_di crates/nicohub/Cargo.toml)
    rm -rf "$dist"
    mkdir -p "$dist/licenze"
    cp target/release/nicohub "$dist/nicohub"
    cp crates/nicohub/risorse/icona.png "$dist/"
    # il menu delle applicazioni: ./installa.sh nella cartella scompattata
    cp crates/nicohub/risorse/linux/nicohub.desktop "$dist/"
    install -m 755 crates/nicohub/risorse/linux/installa.sh "$dist/"
    cp crates/fumetto-render/caratteri/OFL-*.txt "$dist/licenze/"
    cp ../LICENSE-MIT "$dist/licenze/NicoHub-LICENSE-MIT.txt"
    cp ../LICENSE-APACHE "$dist/licenze/NicoHub-LICENSE-APACHE.txt"
    local librerie
    librerie=$(cargo run -q -p fumetto-strumenti -- licenze-hub "$versione" "$dist/licenze/terze-parti.txt" "$triple")
    local pacchetto="dist/NicoHub-$versione-linux-$arch.tar.gz"
    rm -f "$pacchetto"
    tar -czf "$pacchetto" -C dist NicoHub
    echo "NicoHub -> $pacchetto  ($(du -h "$pacchetto" | cut -f1) da scaricare, $librerie librerie nelle licenze)"

    # appimagetool di una versione fissata; il runtime che apre l'AppImage
    # e' quello dentro appimagetool stesso (anche lui e' un AppImage): niente
    # altro da scaricare. Senza FUSE (container, CI) gli AppImage si
    # estraggono da se'.
    local appimagetool="vendor/appimagetool/1.9.1/appimagetool-$appimage_arch.AppImage"
    if [[ ! -x "$appimagetool" ]]; then
        mkdir -p "$(dirname "$appimagetool")"
        curl --location --fail --silent --show-error --output "$appimagetool.parziale" \
            "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$appimage_arch.AppImage"
        echo "$appimage_sha  $appimagetool.parziale" | sha256sum --check --quiet
        chmod +x "$appimagetool.parziale"
        mv "$appimagetool.parziale" "$appimagetool"
    fi
    export APPIMAGE_EXTRACT_AND_RUN=1
    appdir=$(mktemp -d)
    trap 'rm -rf "$appdir" "$appdir.runtime"' EXIT
    mkdir -p "$appdir/usr/bin"
    cp "$dist/nicohub" "$appdir/usr/bin/"
    cp -r "$dist/licenze" "$appdir/"
    ln -s usr/bin/nicohub "$appdir/AppRun"
    cp crates/nicohub/risorse/linux/nicohub.desktop "$appdir/"
    cp crates/nicohub/risorse/icona.png "$appdir/nicohub.png"
    ln -s nicohub.png "$appdir/.DirIcon"
    local runtime="$appdir.runtime"
    head -c "$("$appimagetool" --appimage-offset)" "$appimagetool" > "$runtime"
    local appimage="dist/NicoHub-$versione-linux-$arch.AppImage"
    rm -f "$appimage"
    ARCH=$appimage_arch "$appimagetool" --no-appstream --runtime-file "$runtime" "$appdir" "$appimage" > /dev/null
    rm -rf "$appdir" "$runtime"
    trap - EXIT
    echo "AppImage -> $appimage  ($(du -h "$appimage" | cut -f1) da scaricare)"
}

# NicoReader: la cartella con pdfium e il tar.gz, che installa NicoHub.
pacchetto_reader() {
    cargo build --release -p fumetto
    local versione dist=dist/NicoReader
    versione=$(versione_di Cargo.toml)
    rm -rf "$dist"
    mkdir -p "$dist/licenze/pdfium"
    cp target/release/fumetto "$dist/nicoreader"
    cp "$pdfium/bin/libpdfium.so" "$dist/"
    cp crates/fumetto/risorse/icona.png "$dist/"
    # il menu delle applicazioni e i volumi da aprire con NicoReader:
    # ./installa.sh nella cartella dove l'ha messo NicoHub
    cp crates/fumetto/risorse/linux/nicoreader.desktop "$dist/"
    install -m 755 crates/fumetto/risorse/linux/installa.sh "$dist/"
    cp "$pdfium/LICENSE" "$dist/licenze/pdfium/LICENSE.txt"
    cp "$pdfium"/licenses/* "$dist/licenze/pdfium/"
    cp crates/fumetto-render/caratteri/OFL-*.txt "$dist/licenze/"
    # i pesi di Real-ESRGAN, dentro l'eseguibile
    cp crates/fumetto-render/modelli/LICENSE-Real-ESRGAN.txt "$dist/licenze/"
    # la licenza di NicoReader stesso
    cp ../LICENSE-MIT "$dist/licenze/NicoReader-LICENSE-MIT.txt"
    cp ../LICENSE-APACHE "$dist/licenze/NicoReader-LICENSE-APACHE.txt"
    # le licenze delle librerie Rust (e di quelle in C e C++ che contengono)
    local librerie
    librerie=$(cargo run -q -p fumetto-strumenti -- licenze "$versione" "$dist/licenze/terze-parti.txt" "$triple")
    echo
    echo "Fatto -> $dist/nicoreader  (~$(du -sm "$dist" | cut -f1) MB, $librerie librerie nelle licenze)"

    local pacchetto="dist/NicoReader-$versione-linux-$arch.tar.gz"
    rm -f "$pacchetto"
    tar -czf "$pacchetto" -C dist NicoReader
    echo "Pacchetto -> $pacchetto  ($(du -h "$pacchetto" | cut -f1) da scaricare)"
}

if (( prove || reader )); then
    prepara_pdfium
fi
if (( prove )); then
    cargo test --workspace --quiet
fi
if (( hub )); then
    pacchetto_hub
fi
if (( reader )); then
    pacchetto_reader
fi
