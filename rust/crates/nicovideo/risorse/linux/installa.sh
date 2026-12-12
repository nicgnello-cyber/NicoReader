#!/bin/sh
# Mette NicoVideo nel menu delle applicazioni, solo per questo utente (niente
# sudo): nicovideo.desktop in ~/.local/share/applications, con il percorso di
# questa cartella, e l'icona. NicoVideo resta dov'e': se si sposta la cartella,
# si rilancia lo script.
#
#   ./installa.sh             nel menu, e tra i programmi per aprire i video e la musica
#   ./installa.sh --rimuovi   toglie menu e icona (la cartella resta)
set -eu

qui=$(cd "$(dirname "$0")" && pwd)
dati=${XDG_DATA_HOME:-$HOME/.local/share}
voce="$dati/applications/nicovideo.desktop"
icona="$dati/icons/hicolor/256x256/apps/nicovideo.png"

aggiorna() {
    update-desktop-database "$dati/applications" 2>/dev/null || true
    gtk-update-icon-cache --quiet "$dati/icons/hicolor" 2>/dev/null || true
}

if [ "${1:-}" = "--rimuovi" ]; then
    rm -f "$voce" "$icona"
    aggiorna
    echo "NicoVideo tolto dal menu."
    exit 0
fi

if [ ! -x "$qui/nicovideo" ]; then
    echo "nicovideo non c'e' in $qui" >&2
    exit 1
fi

# Exec vuole il percorso tra virgolette, con \ " ` $ preceduti da \; e poi,
# come ogni valore del file, ogni \ raddoppiato
percorso=$(printf '%s' "$qui/nicovideo" | sed -e 's/[\\"`$]/\\&/g' -e 's/\\/\\\\/g')

mkdir -p "$dati/applications" "$(dirname "$icona")"
cp "$qui/icona.png" "$icona"
EXEC="\"$percorso\" %f" awk '/^Exec=/ { print "Exec=" ENVIRON["EXEC"]; next } { print }' \
    "$qui/nicovideo.desktop" > "$voce"
aggiorna
echo "NicoVideo e' nel menu delle applicazioni."
