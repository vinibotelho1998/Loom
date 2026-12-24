#!/usr/bin/env bash
# Abre um app de verdade numa sessão isolada e invisível, sem tocar na sessão real.
#   LAB_ROTEIRO="2 foto a.png;3 fechar" ferramentas/laboratorio.sh PASTA arbor [argumentos]
#   WINE=1 faz o mesmo com a versão Windows. ANTES é um comando que roda dentro da sessão, já isolado.
#   Roda sem internet, só com o próprio computador, e sem o som dele. REDE=1 libera a internet.
#   JUNTO roda ao lado do app, e pode usar "$APP". TAMANHO vale para o Wine.
set -eu
aqui="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
[ -n "${LEVE:-}" ] || TETO="${TETO:-4G}" exec "$aqui/ferramentas/leve.sh" "$aqui/ferramentas/laboratorio.sh" "$@"
if [ -z "${LAB_DENTRO:-}" ]; then
    export LAB_DIR="$(realpath -m "$1")" REAL_HOME="$HOME"; app=$2; shift 2
    mkdir -p "$LAB_DIR/casa/Desktop" "$LAB_DIR/run"; chmod 700 "$LAB_DIR/run"
    if [ -n "${WINE:-}" ]; then APP="$aqui/target/janelas/x86_64-pc-windows-gnu/${PERFIL:-debug}/$app.exe"; else APP="$aqui/target/${PERFIL:-debug}/$app"; fi
    [ -f "$APP" ] || { echo "Não existe $APP" >&2; exit 1; }
    export APP LAB_DENTRO=1 HOME="$LAB_DIR/casa" XDG_RUNTIME_DIR="$LAB_DIR/run" XDG_CURRENT_DESKTOP="${XDG_CURRENT_DESKTOP:-KDE}"
    export XDG_CONFIG_HOME="$HOME/.config" XDG_CACHE_HOME="$HOME/.cache" XDG_DATA_HOME="$HOME/.local/share" XDG_STATE_HOME="$HOME/.local/state"
    export GIT_CONFIG_GLOBAL="$HOME/.gitconfig"
    unset WAYLAND_DISPLAY DISPLAY XDG_CONFIG_DIRS PULSE_SERVER PIPEWIRE_REMOTE PIPEWIRE_RUNTIME_DIR
    # Sem internet: um clique errado num roteiro não pode falar com ninguém de fora.
    rede=(bwrap --dev-bind / / --perms 1777 --tmpfs /tmp/.X11-unix --tmpfs /dev/snd --unshare-net --unshare-pid --proc /proc --die-with-parent)
    # As câmeras de verdade não existem aqui dentro.
    for v in /dev/video*; do [ ! -e "$v" ] || rede+=(--dev-bind /dev/null "$v"); done
    [ -z "${REDE:-}" ] || rede=()
    exec "${rede[@]}" dbus-run-session -- bash "$0" "$@"
fi
trap 'jobs -p | xargs -r kill 2>/dev/null || true; [ -z "${WINE:-}" ] || wineserver -k 2>/dev/null || true' EXIT
[ -z "${ANTES:-}" ] || bash -c "$ANTES"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 LAB_DIR
[ -z "${JUNTO:-}" ] || bash -c "$JUNTO" >"$LAB_DIR/junto.log" 2>&1 &
if [ -n "${WINE:-}" ]; then
    export WINEPREFIX="${WINEPREFIX:-$LAB_DIR/wine}" WINEDEBUG="${WINEDEBUG:--all}" WINEDLLOVERRIDES="mscoree,mshtml=;winemenubuilder.exe=d"
    timeout "${LIMITE:-50}" cage -- wine explorer "/desktop=lab,${TAMANHO:-1280x800}" "$(winepath -w "$APP" 2>/dev/null)" "$@" >"$LAB_DIR/app.log" 2>&1
else
    timeout "${LIMITE:-40}" cage -- "$APP" "$@" >"$LAB_DIR/app.log" 2>&1
fi
