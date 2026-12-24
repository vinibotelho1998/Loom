#!/usr/bin/env bash
# Compila e roda os testes de um app, cada um em processo próprio e em paralelo.
#   ferramentas/testar.sh arbor            todos
#   ferramentas/testar.sh arbor tela       só os arquivos com esse nome
#   FILTRO=merge ferramentas/testar.sh arbor tela
set -uo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
[ -n "${LEVE:-}" ] || TETO="${TETO:-6G}" exec ferramentas/leve.sh ferramentas/testar.sh "$@"
app=$1; so=${2:-}; saida=$(mktemp -d); trap 'rm -rf "$saida"' EXIT
inicio=$SECONDS
cargo test --offline -q -p "$app" --no-run --message-format=json 2>"$saida/erros" >"$saida/json" || {
    python3 -I -c 'import json,sys
for l in sys.stdin:
    m=json.loads(l).get("message")
    if m and m["level"]=="error": print(m["rendered"])' <"$saida/json"; tail -5 "$saida/erros"; exit 1; }
python3 -I -c 'import json,sys
for l in sys.stdin:
    j=json.loads(l)
    if j.get("executable") and j.get("profile",{}).get("test"): print(j["target"]["name"],j["executable"])' <"$saida/json" |
while read -r nome exe; do
    [[ -z $so || $nome == *"$so"* ]] || continue
    # Os testes de unidade são rápidos e vão juntos.
    if [[ $nome == "$app" || $nome == base ]]; then echo "$nome $exe *"; else
        "$exe" --list 2>/dev/null | sed -n 's/: test$//p' | grep -- "${FILTRO:-}" | sed "s|^|$nome $exe |"; fi
done >"$saida/lista"
[[ -s $saida/lista ]] || { echo "nenhum teste para rodar neste sistema"; exit 0; }
um() {
    local nome=$1 exe=$2 teste=$3 arq; arq="$4/$1-${3//[^a-z0-9_]/_}"; shift 4
    local antes; antes=$(date +%s%N)
    if [[ $teste == '*' ]]; then timeout 100 "$exe" -q >"$arq" 2>&1; else timeout 100 "$exe" -q --exact "$teste" --nocapture >"$arq" 2>&1; fi
    local r=$? ms=$((($(date +%s%N) - antes) / 1000000))
    if [[ $r == 0 ]]; then printf 'certo %6d ms  %s %s\n' $ms "$nome" "$teste"; else
        printf 'FALHOU %5d ms  %s %s\n' $ms "$nome" "$teste"; grep -A"${LINHAS:-12}" -m1 panicked "$arq" | cut -c1-260 | sed 's/^/    /'; fi
}
export -f um; echo "compilou em $((SECONDS - inicio)) s"
cd "$app" && set -f && xargs -a "$saida/lista" -P "${JUNTOS:-4}" -L1 bash -c 'um "$1" "$2" "$3" "$0"' "$saida" | tee "$saida/fim"
echo "$(grep -c ^certo "$saida/fim") certos, $(grep -c ^FALHOU "$saida/fim") com falha"
! grep -q ^FALHOU "$saida/fim"
