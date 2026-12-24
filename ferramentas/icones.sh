#!/usr/bin/env bash
# Gera o PNG da janela, o ICO do Windows e os tamanhos do menu a partir do SVG de um app.
# Uso: ferramentas/icones.sh arbor
set -euo pipefail
cd "$(dirname "$0")/.."
app=$1; r="$app/recursos"; grande="$r/$app.svg"; pequeno="$r/$app-pequeno.svg"
[[ -f $pequeno ]] || pequeno=$grande
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
for l in 16 20 24 32 40; do rsvg-convert -w $l -h $l "$pequeno" -o "$tmp/$l.png"; done
for l in 48 64 128 256; do rsvg-convert -w $l -h $l "$grande" -o "$tmp/$l.png"; done
python3 -I - "$tmp" "$r/$app.ico" <<'P'
import sys
from PIL import Image
v=[Image.open(f"{sys.argv[1]}/{l}.png").convert("RGBA") for l in (256,128,64,48,40,32,24,20,16)]
v[0].save(sys.argv[2],format="ICO",sizes=[i.size for i in v],append_images=v[1:])
P
cp "$tmp/256.png" "$r/$app.png"
mkdir -p "$r/icones"
for l in 16 24 32 48 64 128 256; do cp "$tmp/$l.png" "$r/icones/$l.png"; done
