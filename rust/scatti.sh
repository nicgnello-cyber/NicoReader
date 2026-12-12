#!/usr/bin/env bash
# Gli scatti dell'interfaccia vera, fuori schermo, su una libreria di prova:
# la lettura, le miniature, le impostazioni, la Home, la libreria con le sue
# viste e i moduli; NicoHub in ogni stato (hub-*.png); NicoVideo sui video di
# prova (video-*.png, con FFmpeg fatto da ffmpeg.sh). Li fa anche la CI
# (.github/workflows/scatti.yml), per guardare l'interfaccia senza aprire le
# app.
#
# Uso (nella cartella rust):
#   ./scatti.sh [larghezza altezza scala]      (di serie 1920 1080 1)
#
# I PNG finiscono in scatti/ (il tema Nero) e in scatti/<tema> per gli altri
# (grafite, carta, neon, ...). Serve una scheda video, anche finta: su Linux
# senza schermo basta lavapipe (mesa-vulkan-drivers) con WGPU_BACKEND=vulkan.
set -euo pipefail
cd "$(dirname "$0")"

# la cartella della libreria si vede nel percorso della vista per cartelle:
# un nome vero, non quello a caso della cartella temporanea
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
prova="$tmp/Fumetti"
rm -rf scatti
# FFmpeg per NicoVideo: la prima volta un paio di minuti, poi c'e' gia'
./ffmpeg.sh
cargo run -q -p fumetto-strumenti -- libreria-di-prova "$prova"
volume="$prova/Nebbia sul Porto/Nebbia sul Porto v02.cbz"
cargo run -q -p fumetto-probe -- scatto "$volume" scatti "$@"
cargo run -q -p fumetto-probe -- libreria "$prova" scatti "$@"
cargo run -q -p fumetto-probe -- hub scatti "$@"
cargo run -q -p fumetto-probe -- video scatti "$@"
for tema in grafite carta neon seppia sakura notte foresta ambra segnale; do
    cargo run -q -p fumetto-probe -- scatto "$volume" "scatti/$tema" "$@" --tema="$tema"
    cargo run -q -p fumetto-probe -- libreria "$prova" "scatti/$tema" "$@" --tema="$tema"
    cargo run -q -p fumetto-probe -- hub "scatti/$tema" "$@" --tema="$tema"
    cargo run -q -p fumetto-probe -- video "scatti/$tema" "$@" --tema="$tema"
done
rm -rf scatti/cache scatti/copertine scatti/*/cache scatti/*/copertine
echo "scatti in $(pwd)/scatti: $(find scatti -name '*.png' | wc -l)"
