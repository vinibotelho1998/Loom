#!/bin/bash
# Roda um comando com teto de memória e prioridade baixa. Se ele passar do teto, só ele cai, e não o PC.
# TETO=2G muda o limite. PICO=1 mostra no fim o máximo que ele usou.
if [ -z "$LEVE" ] && systemctl --user is-active -q default.target 2>/dev/null; then
    export LEVE=1
    if [ -n "$PICO" ]; then
        set -- bash -c '"$@"; r=$?; echo "pico de $(($(cat "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/memory.peak") >> 20)) MB" >&2; exit $r' - "$@"
    fi
    exec systemd-run --user --scope -q --collect -p MemoryMax="${TETO:-3G}" -p MemorySwapMax=0 -- nice -n 10 "$@"
fi
exec "$@"
