#!/usr/bin/env bash
# wine.sh PREFIXO EXECUTAVEL [args]: roda no Wine sem tela, sem rede, sem som e sem as câmeras de verdade.
P=$1; shift
# WINE_BASE=pasta: um prefixo já pronto, para copiar em vez de montar outro do começo.
if [ ! -d "$P" ] && [ -d "${WINE_BASE:-}" ]; then cp -a --reflink=auto "$WINE_BASE" "$P"; fi
mkdir -p "$P/casa"
some=(); for v in /dev/video* /dev/media[0-9]*; do [ ! -e "$v" ] || some+=(--dev-bind /dev/null "$v"); done
exec bwrap --dev-bind / / "${some[@]}" --tmpfs /dev/v4l --tmpfs /dev/snd --tmpfs /run/user/$(id -u) --unshare-net --unshare-pid --proc /proc --die-with-parent \
  env -u DISPLAY -u WAYLAND_DISPLAY -u DBUS_SESSION_BUS_ADDRESS -u PULSE_SERVER -u PIPEWIRE_REMOTE -u XDG_DATA_HOME -u XDG_CONFIG_HOME HOME="$P/casa" WINEDLLOVERRIDES="winemenubuilder.exe=d" WINEDEBUG="${WINEDEBUG:--all}" WINEPREFIX="$P" \
  bash -c 'wine "$@"; r=$?; wineserver -k; exit $r' _ "$@"
