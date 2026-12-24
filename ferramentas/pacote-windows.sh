#!/usr/bin/env bash
# Compila um app para Windows e monta a pasta pronta para copiar, com instalador e atalhos.
#   ferramentas/pacote-windows.sh arbor
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
app=$1; sugere_windows="" extensoes="" ao_tirar="" binario=$app; source "$app/app.conf"
# Um app que embute algo compilado à parte prepara isso aqui.
[[ ! -f $app/recursos/montar-windows.sh ]] || source "$app/recursos/montar-windows.sh"
CARGO_TARGET_DIR=target/janelas TETO="${TETO:-8G}" ferramentas/leve.sh cargo build --release --offline -q -p "$app" --target x86_64-pc-windows-gnu
saida="pacotes/$nome para Windows"; mkdir -p "$saida"
install -m644 "target/janelas/x86_64-pc-windows-gnu/release/$binario.exe" "$saida/"
if [[ -d $app/recursos/windows ]]; then cp -r "$app/recursos/windows/." "$saida/"; fi
# O PowerShell do Windows só entende acento com a marca de UTF-8 no começo.
{ printf '\xef\xbb\xbf'; sed -e "s|@NOME@|$nome|g" -e "s|@EXE@|$binario|g" -e "s|@RESUMO@|$resumo|g" -e "s|@SUGERE@|$sugere_windows|g" -e "s|@EXTENSOES@|$extensoes|g" -e "s|@AO_TIRAR@|$ao_tirar|g" ferramentas/instalar.ps1; } | sed 's/$/\r/' >"$saida/instalar.ps1"
sed 's/$/\r/' ferramentas/instalar.cmd >"$saida/Instalar.cmd"
du -sh "$saida"
