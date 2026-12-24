#!/usr/bin/env bash
# Quanto um app gasta parado, medido de dentro do laboratório e sem roteiro, que também gasta.
#   PERFIL=release JUNTO="ferramentas/medir.sh vantage" ferramentas/laboratorio.sh PASTA vantage; cat PASTA/junto.log
set -eu
nome=$1 espera=${2:-10} tempo=${3:-10}
sleep "$espera"
P=$(pgrep -x "${nome:0:15}" | head -1); T=$(getconf CLK_TCK)
conta() { cat "/proc/$P/stat" | sed 's/.*) //' | awk '{print $12+$13}'; }
a=$(conta); sleep "$tempo"; b=$(conta)
echo "$nome: $(( (b-a)*1000/T/tempo )) milésimos de um núcleo, $(awk '/VmRSS/{printf "%d", $2/1024}' "/proc/$P/status") MB, só dele $(awk '/^Private/{s+=$2}END{printf "%d", s/1024}' "/proc/$P/smaps_rollup") MB"
kill "$P"
