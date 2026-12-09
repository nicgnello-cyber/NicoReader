#!/usr/bin/env bash
# Gli scatti dell'interfaccia vera, fuori schermo, su una libreria di prova:
# la lettura, le miniature, le impostazioni, la Home, la libreria con le sue
# viste e i moduli. Li fa anche la CI (.github/workflows/scatti.yml), per
# guardare l'interfaccia senza aprire l'app.
#
# Uso (nella cartella rust):
#   ./scatti.sh [larghezza altezza scala]      (di serie 1920 1080 1)
#
# I PNG finiscono in scatti/. Serve una scheda video, anche finta: su Linux
# senza schermo basta lavapipe (mesa-vulkan-drivers) con WGPU_BACKEND=vulkan.
set -euo pipefail
cd "$(dirname "$0")"

prova=$(mktemp -d)
trap 'rm -rf "$prova"' EXIT
rm -rf scatti
cargo run -q -p fumetto-strumenti -- libreria-di-prova "$prova"
cargo run -q -p fumetto-probe -- scatto "$prova/Nebbia sul Porto/Nebbia sul Porto v02.cbz" scatti "$@"
cargo run -q -p fumetto-probe -- libreria "$prova" scatti "$@"
rm -rf scatti/cache scatti/copertine
echo "scatti in $(pwd)/scatti: $(ls scatti/*.png | wc -l)"
