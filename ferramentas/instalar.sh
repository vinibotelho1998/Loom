#!/usr/bin/env bash
# Instala um app só para o usuário atual, com atalho no menu e na área de trabalho.
#   ferramentas/instalar.sh arbor
#   ferramentas/instalar.sh arbor --tirar
# Fica numa pasta com o id do app, sem encostar em versões antigas de mesmo nome.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
app=$1; precisa="" sugere="" argumento="" generico="" tipos="" interfaces="" ao_tirar="" binario=$app; source "$app/app.conf"
dados="${XDG_DATA_HOME:-$HOME/.local/share}"; destino="$HOME/.local/opt/$id"
mesa="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")"
if [[ ${2:-} == --tirar ]]; then
    # O que o programa deixou rodando ou guardado no sistema, só ele sabe tirar. O que é só do Windows ele recusa.
    if [[ -n $ao_tirar && -x $destino/$binario ]]; then timeout 10 "$destino/$binario" "$ao_tirar" >/dev/null 2>&1 || true; fi
    rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/$id.desktop"
    rm -f "$dados/applications/$id.desktop" "$mesa/$id.desktop" "$dados"/icons/hicolor/*/apps/"$id".{png,svg} "$destino/$binario"
    rmdir "$destino" 2>/dev/null || true
    echo "$nome saiu deste usuário. Os ajustes ficaram."; exit 0
fi
for c in $precisa; do command -v "$c" >/dev/null || { echo "Falta instalar: $c" >&2; exit 1; }; done
for c in $sugere; do command -v "$c" >/dev/null || echo "Sem o $c, parte do $nome fica desligada."; done
# Um app que embute algo compilado à parte prepara isso aqui.
[[ ! -f $app/recursos/montar.sh ]] || source "$app/recursos/montar.sh"
TETO="${TETO:-8G}" ferramentas/leve.sh cargo build --release --offline -q -p "$app"
install -Dm755 "target/release/$binario" "$destino/$binario.novo"
mv -f "$destino/$binario.novo" "$destino/$binario"
for t in 16 24 32 48 64 128 256; do install -Dm644 "$app/recursos/icones/$t.png" "$dados/icons/hicolor/${t}x$t/apps/$id.png"; done
install -Dm644 "$app/recursos/$app.svg" "$dados/icons/hicolor/scalable/apps/$id.svg"
# O xdg-mime ignora um atalho com o caminho entre aspas, então elas só entram quando fazem falta.
chamada="$destino/$binario"; [[ $chamada =~ ^[A-Za-z0-9_./-]+$ ]] || chamada="\"$chamada\""
atalho="$(mktemp --suffix=.desktop)"; trap 'rm -f "$atalho"' EXIT
{
    echo "[Desktop Entry]"; echo "Type=Application"; echo "Name=$nome"
    [[ -z $generico ]] || echo "GenericName=$generico"
    echo "Comment=$resumo"; echo "Exec=$chamada${argumento:+ $argumento}"; echo "Icon=$id"
    echo "Terminal=false"; echo "Categories=$categorias"; echo "Keywords=$palavras"; echo "StartupNotify=true"; echo "StartupWMClass=$id"
    [[ -z $tipos ]] || echo "MimeType=$tipos"
    # O que o app usa do KDE além de janelas. Versões mais antigas do Plasma só liberam por aqui.
    [[ -z $interfaces ]] || echo "X-KDE-Wayland-Interfaces=$interfaces"
    if [[ -f $app/recursos/acoes.desktop ]]; then sed "s#\"@EXE@\"#@EXE@#g; s#@EXE@#$chamada#g" "$app/recursos/acoes.desktop"; fi
} >"$atalho"
! command -v desktop-file-validate >/dev/null || desktop-file-validate "$atalho"
install -Dm644 "$atalho" "$dados/applications/$id.desktop"
if [[ -d $mesa && $mesa != "$HOME" ]]; then install -m755 "$atalho" "$mesa/$id.desktop"; fi
! command -v update-desktop-database >/dev/null || update-desktop-database -q "$dados/applications" || true
# O hicolor avisa a sessão que há desenho novo quando a data da pasta muda.
touch "$dados/icons/hicolor"
echo "$nome $("$destino/$binario" --version | awk '{print $NF}') instalado em $destino"
