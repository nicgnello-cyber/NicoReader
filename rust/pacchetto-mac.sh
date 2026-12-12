#!/usr/bin/env bash
# I pacchetti da distribuire di NicoHub, NicoReader e NicoVideo, per macOS.
#
# Uso (nella cartella rust, su un Mac):
#   ./pacchetto-mac.sh [nicohub|nicoreader|nicovideo] [--senza-prove]
#
# Senza nome, tutte. Ognuna ha la sua versione: NicoHub e NicoVideo quella
# del loro Cargo.toml (crates/nicohub, crates/nicovideo), NicoReader quella
# del workspace (Cargo.toml).
#
# Serve: Rust (rustup) con i due sistemi,
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
# gli strumenti da riga di comando di Xcode (xcode-select --install), nasm
# (brew install nasm: per la parte Intel) e curl.
#
# Fa, in ordine:
#   1. pdfium per macOS (Intel e Apple Silicon insieme) in
#      vendor/pdfium/mac-univ, se manca (per le prove dei PDF e per
#      NicoReader: dal pacchetto di pdfium-binaries della stessa versione
#      della DLL di Windows, controllato con SHA-256)
#   2. le prove (cargo test --workspace) su questo Mac, se non si dice
#      --senza-prove
#   3. per ogni app, l'eseguibile per Apple Silicon e quello per Intel, uniti
#      in uno (lipo): un solo pacchetto per ogni Mac da macOS 10.15 in poi
#   4. NicoHub: dist/NicoHub.app (firmato "ad hoc", senza un account
#      sviluppatore Apple: vedi il README) e dist/NicoHub-<versione>-macos.dmg
#   5. NicoReader: dist/NicoReader.app (l'eseguibile, pdfium in
#      Contents/Frameworks, l'icona e le licenze in Contents/Resources/licenze,
#      firmato "ad hoc") e dist/NicoReader-<versione>-macos.dmg, che installa
#      NicoHub
#   6. NicoVideo: FFmpeg in vendor/ffmpeg/macos se manca (ffmpeg.sh, Intel e
#      Apple Silicon insieme); dist/NicoVideo.app (le librerie di FFmpeg in
#      Contents/Frameworks, firmato "ad hoc") e
#      dist/NicoVideo-<versione>-macos.dmg, che installa NicoHub
#
# L'ingranditore AI sta gia' dentro l'eseguibile (i pesi, circa 1,2 MB): non serve
# scaricare niente.
set -euo pipefail
cd "$(dirname "$0")"

prove=1
app=""
for arg in "$@"; do
    case "$arg" in
        --senza-prove) prove=0 ;;
        nicohub | nicoreader | nicovideo) app=$arg ;;
        *) echo "uso: ./pacchetto-mac.sh [nicohub|nicoreader|nicovideo] [--senza-prove]" >&2; exit 2 ;;
    esac
done

# Si fa l'app `$1`: quella chiesta, o tutte.
vuole() {
    [[ -z "$app" || "$app" == "$1" ]]
}

# il Mac piu' vecchio che si accetta (Apple Silicon parte comunque da 11)
export MACOSX_DEPLOYMENT_TARGET=10.15
sistemi=(aarch64-apple-darwin x86_64-apple-darwin)

# La versione nel Cargo.toml dato: la prima riga "version = ...".
versione_di() {
    sed -n 's/^version = "\(.*\)"/\1/p' "$1" | head -n 1
}

# Il pacchetto `$1` per i due sistemi, poi l'eseguibile universale `$2`.
universale() {
    for s in "${sistemi[@]}"; do
        cargo build --release -p "$1" --target "$s"
    done
    lipo -create -output "$2" "target/aarch64-apple-darwin/release/$1" "target/x86_64-apple-darwin/release/$1"
}

# Il dmg `$2` con l'app `$1` e il collegamento ad Applicazioni, da trascinare.
dmg() {
    local volume nome
    nome=$(basename "$1" .app)
    volume=$(mktemp -d)
    cp -R "$1" "$volume/"
    ln -s /Applications "$volume/Applications"
    rm -f "$2"
    hdiutil create -quiet -volname "$nome" -srcfolder "$volume" -fs HFS+ -format UDZO "$2"
    rm -rf "$volume"
    echo "Pacchetto -> $2  ($(du -h "$2" | cut -f1) da scaricare)"
}

# pdfium (per i PDF: le prove e NicoReader), se manca: la stessa versione di
# vendor/pdfium/win-x64 (VERSION), dal pacchetto di pdfium-binaries,
# controllato con SHA-256.
prepara_pdfium() {
    pdfium=vendor/pdfium/mac-univ
    if [[ ! -f "$pdfium/bin/libpdfium.dylib" ]]; then
        local build
        build=$(sed -n 's/^BUILD=//p' vendor/pdfium/win-x64/VERSION)
        tgz=$(mktemp)
        trap 'rm -f "$tgz"' EXIT
        curl --location --fail --silent --show-error --output "$tgz" \
            "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$build/pdfium-mac-univ.tgz"
        echo "a09650f24f0ed792fffa42324865ff25974cf16a287b0a2a17dd973d03a9eb77  $tgz" | shasum -a 256 --check --quiet
        rm -rf "$pdfium"
        mkdir -p "$pdfium/bin"
        tar -xzf "$tgz" -C "$pdfium" LICENSE VERSION licenses lib/libpdfium.dylib
        # come per Windows: la libreria in bin/, dove la cerca pdf.rs
        mv "$pdfium/lib/libpdfium.dylib" "$pdfium/bin/"
        rmdir "$pdfium/lib"
        rm -f "$tgz"
        trap - EXIT
    fi
}

# NicoHub: senza app (le installa lui), l'app universale e il suo dmg.
pacchetto_hub() {
    local versione app=dist/NicoHub.app
    versione=$(versione_di crates/nicohub/Cargo.toml)
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenze"
    universale nicohub "$app/Contents/MacOS/nicohub"
    sed "s/@VERSIONE@/$versione/g" crates/nicohub/risorse/macos/Info.plist > "$app/Contents/Info.plist"
    cp crates/nicohub/risorse/macos/nicohub.icns "$app/Contents/Resources/"
    cp crates/fumetto-render/caratteri/OFL-*.txt "$app/Contents/Resources/licenze/"
    cp ../LICENSE-MIT "$app/Contents/Resources/licenze/NicoHub-LICENSE-MIT.txt"
    cp ../LICENSE-APACHE "$app/Contents/Resources/licenze/NicoHub-LICENSE-APACHE.txt"
    local librerie
    librerie=$(cargo run -q -p fumetto-strumenti -- licenze-hub "$versione" "$app/Contents/Resources/licenze/terze-parti.txt" "${sistemi[@]}")
    plutil -lint "$app/Contents/Info.plist" > /dev/null
    # Firma "ad hoc": senza, su Apple Silicon il programma non parte proprio.
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    echo "Fatto -> $app  (~$(du -sm "$app" | cut -f1) MB, $librerie librerie nelle licenze)"
    dmg "$app" "dist/NicoHub-$versione-macos.dmg"
}

# NicoReader: l'app universale con pdfium, e il suo dmg (lo installa NicoHub).
pacchetto_reader() {
    local versione app=dist/NicoReader.app
    versione=$(versione_di Cargo.toml)
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources/licenze/pdfium"
    universale fumetto "$app/Contents/MacOS/nicoreader"
    cp "$pdfium/bin/libpdfium.dylib" "$app/Contents/Frameworks/"
    sed "s/@VERSIONE@/$versione/g" crates/fumetto/risorse/macos/Info.plist > "$app/Contents/Info.plist"
    cp crates/fumetto/risorse/macos/nicoreader.icns "$app/Contents/Resources/"
    cp "$pdfium/LICENSE" "$app/Contents/Resources/licenze/pdfium/LICENSE.txt"
    cp "$pdfium"/licenses/* "$app/Contents/Resources/licenze/pdfium/"
    cp crates/fumetto-render/caratteri/OFL-*.txt "$app/Contents/Resources/licenze/"
    # i pesi di Real-ESRGAN, dentro l'eseguibile
    cp crates/fumetto-render/modelli/LICENSE-Real-ESRGAN.txt "$app/Contents/Resources/licenze/"
    # la licenza di NicoReader stesso
    cp ../LICENSE-MIT "$app/Contents/Resources/licenze/NicoReader-LICENSE-MIT.txt"
    cp ../LICENSE-APACHE "$app/Contents/Resources/licenze/NicoReader-LICENSE-APACHE.txt"
    local librerie
    librerie=$(cargo run -q -p fumetto-strumenti -- licenze "$versione" "$app/Contents/Resources/licenze/terze-parti.txt" "${sistemi[@]}")
    plutil -lint "$app/Contents/Info.plist" > /dev/null
    # Firma "ad hoc": prima la libreria, poi il pacchetto che la contiene.
    codesign --force --sign - "$app/Contents/Frameworks/libpdfium.dylib"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    echo
    echo "Fatto -> $app  (~$(du -sm "$app" | cut -f1) MB, $librerie librerie nelle licenze)"
    dmg "$app" "dist/NicoReader-$versione-macos.dmg"
}

# NicoVideo: l'app universale con le librerie di FFmpeg, e il suo dmg (lo
# installa NicoHub).
pacchetto_video() {
    local versione app=dist/NicoVideo.app ffmpeg=vendor/ffmpeg/macos
    versione=$(versione_di crates/nicovideo/Cargo.toml)
    rm -rf "$app"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources/licenze/ffmpeg"
    universale nicovideo "$app/Contents/MacOS/nicovideo"
    cp "$ffmpeg"/lib/*.dylib "$app/Contents/Frameworks/"
    sed "s/@VERSIONE@/$versione/g" crates/nicovideo/risorse/macos/Info.plist > "$app/Contents/Info.plist"
    cp crates/nicovideo/risorse/macos/nicovideo.icns "$app/Contents/Resources/"
    cp "$ffmpeg/LICENSE.txt" "$app/Contents/Resources/licenze/ffmpeg/LICENSE.txt"
    cp "$ffmpeg/VERSION" "$app/Contents/Resources/licenze/ffmpeg/VERSION.txt"
    cp crates/fumetto-render/caratteri/OFL-*.txt "$app/Contents/Resources/licenze/"
    cp ../LICENSE-MIT "$app/Contents/Resources/licenze/NicoVideo-LICENSE-MIT.txt"
    cp ../LICENSE-APACHE "$app/Contents/Resources/licenze/NicoVideo-LICENSE-APACHE.txt"
    local librerie
    librerie=$(cargo run -q -p fumetto-strumenti -- licenze-video "$versione" "$app/Contents/Resources/licenze/terze-parti.txt" "${sistemi[@]}")
    plutil -lint "$app/Contents/Info.plist" > /dev/null
    # Firma "ad hoc": prima le librerie, poi il pacchetto che le contiene.
    for lib in "$app"/Contents/Frameworks/*.dylib; do
        codesign --force --sign - "$lib"
    done
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    echo
    echo "Fatto -> $app  (~$(du -sm "$app" | cut -f1) MB, $librerie librerie nelle licenze)"
    dmg "$app" "dist/NicoVideo-$versione-macos.dmg"
}

if (( prove )) || vuole nicoreader; then
    prepara_pdfium
fi
# FFmpeg per NicoVideo (e per le sue prove): la prima volta qualche minuto
if (( prove )) || vuole nicovideo; then
    ./ffmpeg.sh macos
fi
if (( prove )); then
    cargo test --workspace --quiet
fi
if vuole nicohub; then
    pacchetto_hub
fi
if vuole nicoreader; then
    pacchetto_reader
fi
if vuole nicovideo; then
    pacchetto_video
fi
