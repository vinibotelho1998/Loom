"""Coletor de estado da sessao.

O Claude Code nao grava em disco quanto do plano ja foi gasto, mas entrega esse numero
para a status line junto com o id da sessao. Entao o Loom se registra como status line
daquele perfil, guarda o que chegou e repassa a bola para a status line que ja existia,
sem tirar nada de ninguem.

De quebra isso resolve a identidade da sessao: o processo do Claude herda do shell as marcas
LOOM_ABA e LOOM_PERFIL, entao sabemos qual sessao nasceu aqui dentro e em qual conta.
Sessao sem marca e de outro terminal.

Uso: python -m loom.coletor <perfil> [comando da status line anterior]
Le o JSON da sessao no stdin e escreve a saida da status line original no stdout.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

from . import uso_fora as mod_fora
from .caminhos import RAIZ

PASTA = RAIZ / "sessoes"
FAIXAS = ("five_hour", "seven_day")
VALIDADE = 12 * 3600
# o id vira nome de arquivo: barra, dois pontos ou ".." levariam a gravacao pra fora da pasta
ID_VALIDO = re.compile(r"^[\w-]{1,128}$")


def _arquivo_da_sessao(sessao) -> Path | None:
    if not isinstance(sessao, str) or not ID_VALIDO.match(sessao):
        return None
    return PASTA / f"{sessao}.json"


def _gravar(alvo: Path, dados: dict) -> None:
    PASTA.mkdir(parents=True, exist_ok=True)
    provisorio = alvo.with_name(f"{alvo.name}.{os.getpid()}.tmp")
    try:
        provisorio.write_text(json.dumps(dados), encoding="utf-8")
        provisorio.replace(alvo)
    except OSError:
        # o replace falha no Windows quando a janela esta lendo o arquivo naquele instante.
        # Cada chamada e um processo novo, com pid novo, entao o que sobrava nunca era limpo.
        provisorio.unlink(missing_ok=True)
        raise


def _ler_anterior(alvo: Path, perfil: str) -> dict:
    """O que ja estava gravado da sessao, se for da mesma conta; senao vazio."""
    try:
        atual = json.loads(alvo.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(atual, dict) or atual.get("perfil") != perfil:
        return {}
    return atual


def _lido_das_faixas(dados: dict) -> float:
    """Quando os percentuais de limite desta leitura chegaram da status line."""
    for campo in ("lidoFaixas", "lido"):
        valor = dados.get(campo)
        if isinstance(valor, (int, float)) and not isinstance(valor, bool):
            return valor
    return 0


def _instante_do_reinicio(valor):
    """O reinicio da janela em segundos desde 1970, que e o que a barra, o aviso e o painel comparam.

    O Claude Code manda em segundos, mas o campo ja apareceu em outros formatos de versao pra
    versao. Texto ISO ou milissegundos passavam direto, o aviso descartava a leitura e a janela
    nao entrava no historico.
    """
    if isinstance(valor, bool):
        return None
    if isinstance(valor, str):
        texto = valor.strip()
        try:
            valor = float(texto)
        except ValueError:
            try:
                quando = datetime.fromisoformat(texto.replace("Z", "+00:00"))
            except ValueError:
                return None
            if quando.tzinfo is None:
                quando = quando.astimezone()
            return quando.timestamp()
    if isinstance(valor, (int, float)):
        # passa de 1e12 so em milissegundos: em segundos isso e o ano 33658
        return valor / 1000 if valor > 1e12 else valor
    return None


def guardar(perfil: str, dados: dict) -> None:
    sessao = dados.get("session_id")
    alvo = _arquivo_da_sessao(sessao)
    if alvo is None:
        return

    resumo = {
        "sessao": sessao,
        "perfil": perfil,
        "aba": os.environ.get("LOOM_ABA", ""),
        "terminal": "loom" if os.environ.get("LOOM_ABA") else "",
        "lido": time.time(),
        "faixas": {},
    }

    limites = dados.get("rate_limits") or {}
    frescas = {}
    for chave in FAIXAS:
        faixa = limites.get(chave)
        if isinstance(faixa, dict):
            frescas[chave] = {
                "usado": faixa.get("used_percentage"),
                "zera": _instante_do_reinicio(faixa.get("resets_at")),
            }

    anterior = _ler_anterior(alvo, perfil)
    # A status line tambem roda sem rate_limits, e cada chamada regravava o arquivo do zero: a
    # leitura vazia apagava a boa, e conta com uma sessao so ficava sem limite na barra. A faixa
    # que nao veio continua a de antes, da mesma conta, com a hora em que ela foi lida de fato,
    # pra nao passar na frente da leitura nova de outra sessao.
    faixas_antes = anterior.get("faixas")
    if frescas:
        resumo["lidoFaixas"] = resumo["lido"]
    if isinstance(faixas_antes, dict) and len(frescas) < len(FAIXAS):
        guardadas = {c: f for c, f in faixas_antes.items() if c in FAIXAS and c not in frescas and isinstance(f, dict)}
        if guardadas:
            resumo["faixas"].update(guardadas)
            if not frescas:
                resumo["lidoFaixas"] = _lido_das_faixas(anterior)
    resumo["faixas"].update(frescas)
    # O aviso de permissao vem do gancho e nao da status line. Ela roda de novo enquanto o pedido
    # esta na tela, e sem isto a sessao saia de "permissao" no meio da espera. Aviso velho nao
    # atrapalha: a lista so conta o que e mais novo que o transcript.
    if isinstance(anterior.get("aviso"), dict):
        resumo["aviso"] = anterior["aviso"]

    janela = dados.get("context_window") or {}
    if janela.get("used_percentage") is not None:
        resumo["contexto"] = janela["used_percentage"]
    elif janela.get("context_window_size"):
        # conversa recem comecada nao traz percentual, so os tokens. Sem isto o ctx some da tela.
        usados = janela.get("total_input_tokens") or 0
        resumo["contexto"] = round(usados * 100 / janela["context_window_size"], 1)
    for origem, destino in (
        ("total_input_tokens", "contextoTokens"),
        ("context_window_size", "contextoTeto"),
        ("remaining_percentage", "contextoSobra"),
    ):
        if janela.get(origem) is not None:
            resumo[destino] = janela[origem]

    custo = (dados.get("cost") or {}).get("total_cost_usd")
    if custo is not None:
        resumo["custo"] = round(custo, 2)
    # A status line oficial informa o nivel efetivo da conversa, quando suportado.
    nivel = (dados.get("effort") or {}).get("level")
    if nivel in ("low", "medium", "high", "xhigh", "max"):
        resumo["effort"] = nivel
    modelo = (dados.get("model") or {}).get("display_name")
    if modelo:
        resumo["modelo"] = modelo
    nome = dados.get("session_name")
    if nome:
        resumo["titulo"] = str(nome).strip()

    _gravar(alvo, resumo)
    try:
        mod_fora.guardar_leituras_do_claude(perfil, frescas, resumo["lido"])
    except (OSError, TypeError, ValueError, AttributeError):
        # o historico das janelas e extra: nada dele pode tirar a barra de baixo do ar
        pass


def esconder_aqui() -> bool:
    """Dentro do Loom a barra de baixo mostra limite, contexto e modelo.

    Fora dele nada muda: a status line de sempre continua sendo chamada. E com a barra de
    baixo desligada ela tambem continua, senao a pessoa ficava sem nenhuma das duas.
    """
    if not os.environ.get("LOOM_ABA"):
        return False
    try:
        from . import config as mod_config
    except ImportError:
        return False
    ajustes = mod_config.carregar()
    return bool(ajustes.get("esconderStatusLine")) and bool(ajustes.get("mostrarUsoNaBarra"))


def encadear(bruto: str, anterior: str) -> str:
    """Roda a status line que ja estava configurada e devolve o que ela imprimiu."""
    if not anterior or esconder_aqui():
        return ""
    try:
        saida = subprocess.run(
            anterior,
            shell=True,
            input=bruto,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=8,
        )
    except (OSError, subprocess.SubprocessError, UnicodeError):
        return ""
    return saida.stdout or ""


def marcar(perfil: str, dados: dict, aviso: bool = False) -> None:
    """Grava a identidade da sessao assim que ela nasce.

    A status line so e chamada quando o modelo responde, e ate la a sessao apareceria
    como se fosse de outro terminal. O hook de inicio fecha essa janela.

    Com `aviso`, e o gancho de notificacao do Claude: ele parou pra pedir permissao ou
    esta esperando voce. Isso nao vai pro transcript, entao fica anotado aqui com a hora,
    e a lista trata a sessao como esperando enquanto o transcript nao andar depois dele.
    """
    sessao = dados.get("session_id")
    alvo = _arquivo_da_sessao(sessao)
    if alvo is None:
        return
    atual = {}
    if alvo.exists():
        try:
            atual = json.loads(alvo.read_text(encoding="utf-8"))
        except (ValueError, OSError):
            atual = {}
        if not isinstance(atual, dict):
            atual = {}
    if atual.get("faixas") and "lidoFaixas" not in atual:
        # o lido vai ser renovado aqui sem percentual novo; a hora da faixa fica guardada a parte
        atual["lidoFaixas"] = _lido_das_faixas(atual)
    atual.update(
        {
            "sessao": sessao,
            "perfil": perfil,
            "aba": os.environ.get("LOOM_ABA", atual.get("aba", "")),
            "terminal": "loom" if os.environ.get("LOOM_ABA") else atual.get("terminal", ""),
            "lido": time.time(),
        }
    )
    atual.setdefault("faixas", {})
    if aviso:
        atual["aviso"] = {"quando": time.time(), "texto": str(dados.get("message") or "")[:160]}
    _gravar(alvo, atual)


def main() -> int:
    # a status line imprime icone e barra, e o console do Windows nasce em cp1252.
    # a entrada tambem: sem isto o nome da sessao com acento chega quebrado.
    for fluxo in (sys.stdin, sys.stdout, sys.stderr):
        try:
            fluxo.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError):
            pass

    argumentos = sys.argv[1:]
    aviso = "--aviso" in argumentos
    if aviso:
        argumentos.remove("--aviso")
    so_marcar = aviso or "--hook" in argumentos
    if "--hook" in argumentos:
        argumentos.remove("--hook")
    # o settings da pasta pode chamar o coletor com um perfil fixo enquanto a aba roda
    # em outra conta. Quem sabe a verdade e o ambiente da aba, entao ele decide.
    perfil = os.environ.get("LOOM_PERFIL") or (argumentos[0] if argumentos else "__padrao__")
    anterior = argumentos[1] if len(argumentos) > 1 else ""
    bruto = sys.stdin.read()

    if so_marcar:
        # O gancho de inicio so marca a sessao. Ele tambem confiava na pasta, e isso relia e
        # regravava o .claude.json da conta justo quando o Claude que acabou de subir grava o dele:
        # um dos dois perdia o que escreveu. Quem confia e a abertura da aba, antes do Claude subir.
        try:
            marcar(perfil, json.loads(bruto), aviso)
        except (ValueError, OSError, TypeError, AttributeError):
            pass
        return 0

    try:
        dados = json.loads(bruto)
    except ValueError:
        dados = {}
    if isinstance(dados, dict) and dados:
        try:
            guardar(perfil, dados)
        except (OSError, TypeError, ValueError, AttributeError):
            # campo em formato inesperado derrubava o processo antes do encadear, e a
            # status line de sempre sumia junto. Guardar e extra; a barra dela vem primeiro.
            pass
    sys.stdout.write(encadear(bruto, anterior))
    return 0


# arquivo que nao mudou ja foi lido; reparsear tudo a cada ciclo era o custo de graca
_LIDAS: dict[str, tuple[int, int, dict]] = {}


def ler_todas() -> dict[str, dict]:
    """Tudo que o coletor viu nas ultimas horas, por id de sessao."""
    if not PASTA.is_dir():
        return {}
    agora = time.time()
    achadas = {}
    vivos: set[str] = set()
    try:
        entradas = list(os.scandir(PASTA))
    except OSError:
        return {}

    for entrada in entradas:
        if not entrada.name.endswith(".json"):
            continue
        try:
            marca = entrada.stat()
        except OSError:
            continue
        vivos.add(entrada.path)
        lembrado = _LIDAS.get(entrada.path)
        if lembrado and lembrado[0] == marca.st_mtime_ns and lembrado[1] == marca.st_size:
            dados = lembrado[2]
        else:
            try:
                dados = json.loads(Path(entrada.path).read_text(encoding="utf-8"))
            except (ValueError, OSError):
                continue
            # um arquivo so fora do formato derrubava a leitura inteira, e com ela a barra
            # e a lista de sessoes, ate alguem apagar o arquivo na mao
            if not isinstance(dados, dict) or not isinstance(dados.get("lido", 0), (int, float)):
                continue
            _LIDAS[entrada.path] = (marca.st_mtime_ns, marca.st_size, dados)

        if agora - dados.get("lido", 0) > VALIDADE:
            _LIDAS.pop(entrada.path, None)
            vivos.discard(entrada.path)
            try:
                Path(entrada.path).unlink()
            except OSError:
                pass
            continue
        achadas[dados.get("sessao", Path(entrada.path).stem)] = dados

    for caminho in [c for c in _LIDAS if c not in vivos]:
        _LIDAS.pop(caminho, None)
    return achadas


def por_aba(vistas: dict[str, dict] | None = None) -> dict[str, dict]:
    """A leitura mais recente de cada aba do app, pra tela reagir sem esperar a varredura."""
    melhor: dict[str, dict] = {}
    for dados in (vistas if vistas is not None else ler_todas()).values():
        aba = dados.get("aba")
        if not aba:
            continue
        atual = melhor.get(aba)
        if atual is None or dados["lido"] > atual["lido"]:
            melhor[aba] = dados
    return melhor


def limites_por_perfil(vistas: dict[str, dict] | None = None) -> dict[str, dict]:
    """A leitura mais recente de cada conta, que e o que a barra de cima mostra.

    Sessao marcada so pelo hook ainda nao tem percentual, entao ela nao pode passar
    na frente de uma leitura de verdade e apagar o numero da barra.
    """
    melhor: dict[str, dict] = {}
    for dados in (vistas if vistas is not None else ler_todas()).values():
        chave = dados.get("perfil") or "__padrao__"
        atual = melhor.get(chave)
        tem = bool(dados.get("faixas"))
        if atual is None:
            melhor[chave] = dados
            continue
        tinha = bool(atual.get("faixas"))
        if tem and not tinha:
            melhor[chave] = dados
        elif tem and tinha:
            # a faixa guardada de uma sessao calada nao passa na frente da leitura nova de outra
            if _lido_das_faixas(dados) > _lido_das_faixas(atual):
                melhor[chave] = dados
        elif tem == tinha and dados["lido"] > atual["lido"]:
            melhor[chave] = dados
    return melhor


if __name__ == "__main__":
    raise SystemExit(main())
