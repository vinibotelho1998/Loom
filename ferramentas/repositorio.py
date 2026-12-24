#!/usr/bin/env python3
"""Monta o repositório de um app a partir desta pasta de trabalho.

  python3 -I ferramentas/repositorio.py APP CLONE

CLONE é um clone limpo do repositório do app. Na primeira vez, tudo o que já estava nele vai para `legado/`.
Depois entram na raiz o app, os crates de que ele precisa, a `base` e as ferramentas. O roteiro só mexe em
arquivos e no índice: commit e push ficam com quem chamou.
"""
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

AQUI = Path(__file__).resolve().parent.parent
SO_ANDROID = {"android.sh", "apk.sh", "emulador.sh", "icones-android.sh"}
# O que continua na raiz do repositório porque ainda está em uso.
FICA = {"ritmo": {"server", "ops", "docs", "Integracao-Farol.patch"}}
# O que sai junto com o que foi para `legado`, mesmo estando numa pasta que fica.
VAI = {"ritmo": ["ops/build-apk.sh"]}

SOBRE = {
    "spectra": """- Cenas em camadas, com efeitos, paletas e mapa do gabinete.
- Reage ao som, à tela e aos sensores do computador.
- Conversa com os aparelhos pelo servidor do OpenRGB.
- `--simular` desenha só na tela, sem falar com aparelho nenhum.""",
    "vantage": """- Peças do computador ao vivo, com sensores, gráficos e processos.
- Quadros por segundo e tempo de quadro dos jogos, com corridas gravadas para comparar.
- Overlays por cima do jogo e biblioteca de jogos.
- Telas, som e teste de controle.

No Linux os quadros vêm de uma camada Vulkan própria, em `vantage-camada`. No Windows, dos eventos do sistema.""",
    "arbor": """- Alterações, histórico, ramos, guardados e pedidos de todos os repositórios.
- Commit de arquivos ou só de alguns trechos, com o texto lado a lado.
- Busca, recebe e envia, com aviso quando algo muda no servidor.
- Usa o `git` do sistema e, se existir, o `gh` para o GitHub.""",
    "conduit": """- Pedidos HTTP em abas, com ambientes, histórico, comparação e execução em sequência.
- Importa coleções do Postman, Insomnia, Bruno, OpenAPI e HAR.
- Arquivos em servidores por SFTP, na mesma janela.
- Tudo fica no seu computador.""",
    "telegram-watcher": """- Acompanha os canais escolhidos e filtra as mensagens por palavras.
- Replica o que passou no filtro para onde você quiser, por rotas.
- Acompanha produtos para compra.
- Fala direto com o Telegram, sem programa por fora. A chave de API é a sua e fica só no seu computador.""",
    "ambar": """- Fotos, vídeos e documentos criptografados, que só abrem com a sua senha.
- As mesmas telas no Android, no Linux e no Windows.
- Lê documentos, planilhas e PDF sem tirar o arquivo do cofre.

No Android o pacote continua `br.com.elo.cofre`. Ele só atualiza por cima do anterior se for assinado com a mesma chave:
`ambar/assinar.sh` recusa qualquer outra. Desinstalar apaga o cofre do aparelho.""",
    "ember": """- Troca ou desfoca o fundo da webcam, acompanha o rosto e cuida da luz.
- Aparece como câmera nos programas de reunião.
- Grava a reunião.
- O motor continua rodando com a janela fechada.""",
    "este-computador": """- Discos, partições e o estado de saúde de cada um.
- O que ocupa espaço, pasta por pasta.
- `--lista` escreve os discos no terminal, sem abrir a janela.""",
    "redator": """- Editor de documentos: DOCX, DOC, ODT, RTF, Markdown, texto e outros.
- Planilhas: XLSX, XLSM, XLS, ODS e CSV, com fórmulas.
- Leitor de PDF.
- Corretor ortográfico em português.
- `--converter ENTRADA SAIDA` converte sem abrir janela.""",
    "papeis-animados": """- Cenas desenhadas na hora e vídeos na área de trabalho.
- Uma cena para todas as telas ou uma para cada monitor.
- No Linux, trabalha junto com o Plasma.""",
    "loom": """- Vários terminais lado a lado na mesma janela.
- Contas e conversas dos agentes de código, com o uso de cada um.
- Avisa quando um agente termina ou espera por você.""",
    "ritmo": """- Rotina de medicamentos da família, com alarme na hora de cada dose.
- Medidas de saúde, histórico e aparelhos.
- As mesmas telas no Android, no Linux e no Windows.

`server/` é o servidor da família, em Python, e `ops/` instala e cuida dele. Os dois continuam em uso e não mudaram.

No Android o pacote continua `br.com.emdia`. Ele só atualiza por cima do anterior se for assinado com a mesma chave:
`ritmo/assinar.sh` recusa qualquer outra. Desinstalar apaga a sessão e os alarmes do aparelho.""",
    "prisma": """- Barras, janelas, cores, ícones, ponteiro, letras e papel de parede de uma vez.
- Visuais no jeito do macOS e do Windows 11, no claro e no escuro.
- Guarda cada momento, e dá para voltar a qualquer um deles.
- `--original` devolve o visual de antes do Prisma.""",
    "nexo": """- A tela do computador no Android, com mouse e teclado.
- Pareamento por código QR.
- Na mesma rede, pela Tailscale ou pelo Farol, o caminho de fora.
- O serviço atende o celular com a janela fechada.

O aplicativo do Android fica em `nexo-celular`. O APK que o programa entrega ao celular é o `nexo/recursos/Nexo.apk`.

O servidor de passagem do Farol, em Python, está em `legado/farol`.""",
}
COM_RELEASES = {"spectra", "vantage", "conduit", "telegram-watcher", "loom", "redator"}


def rodar(*c, onde=AQUI):
    return subprocess.run(c, cwd=onde, check=True, capture_output=True, text=True).stdout


def precisa_de(app):
    """O app e todos os crates desta pasta de que ele precisa, na ordem do Cargo.toml de cima."""
    vistos, fila = {"base"}, [app]
    while fila:
        c = fila.pop()
        if c in vistos and c != "base":
            continue
        vistos.add(c)
        fila += [p for p in re.findall(r'path = "\.\./([a-z-]+)"', (AQUI / c / "Cargo.toml").read_text()) if p not in vistos]
    # Bibliotecas embutidas no app, que ele não cita como dependência.
    vistos |= {"vantage": {"vantage-camada"}, "ember": {"ember-camera"}, "nexo": {"nexo-celular", "casca"}}.get(app, set())
    membros = re.search(r"^members = \[(.*)\]$", (AQUI / "Cargo.toml").read_text(), re.M)[1]
    return [m for m in re.findall(r'"([a-z-]+)"', membros) if m in vistos]


def conf(app):
    texto = (AQUI / app / "app.conf").read_text()
    return dict(re.findall(r'^(\w+)="(.*)"$', texto, re.M))


def leia_me(app, crates, licenca):
    c = conf(app)
    versao = re.search(r'^version = "(.+)"$', (AQUI / app / "Cargo.toml").read_text(), re.M)[1]
    ajuda = subprocess.run([AQUI / "target/release" / app, "--help"], capture_output=True, text=True, timeout=10,
                           env={"HOME": "/nonexistent", "PATH": "/usr/bin"}).stdout
    uso = ajuda[ajuda.index("Uso:"):].strip()
    descricao = {k: re.search(r'^description = "(.+)"$', (AQUI / k / "Cargo.toml").read_text(), re.M) for k in crates}
    android = "casca" in crates
    t = [f"# {c['nome']}", "", f"{c['resumo']}. Versão {versao}, feita em Rust, para {'Linux, Windows e Android' if android else 'Linux e Windows'}.", "", SOBRE[app], ""]
    t += ["## Instalar no Linux", "", "Precisa do Rust estável, de um compilador C, do `pkg-config` e da biblioteca de desenvolvimento do D-Bus.", "",
          "```bash", "cargo fetch --locked", f"ferramentas/instalar.sh {app}", "```", "",
          f"Instala só para o seu usuário, com atalho no menu e na área de trabalho. Para tirar: `ferramentas/instalar.sh {app} --tirar`."]
    if c.get("sugere"):
        t.append("Opcionais, cada um liga uma parte do programa: " + ", ".join(f"`{x}`" for x in c["sugere"].split()) + ".")
    t += ["", "## Instalar no Windows", "", "O pacote é montado no Linux, com o MinGW e o alvo `x86_64-pc-windows-gnu` do Rust.", "",
          "```bash", "cargo fetch --locked", f"ferramentas/pacote-windows.sh {app}", "```", "",
          f"Copie a pasta `pacotes/{c['nome']} para Windows` para o computador e abra o `Instalar.cmd`. Essa versão foi provada no Wine."]
    if android:
        celular = "nexo-celular" if app == "nexo" else app
        t += ["", "## Montar para Android", "", "Precisa do SDK e do NDK do Android. Não usa Gradle.", "", "```bash", f"{'' if app == 'nexo' else 'SEM_ASSINAR=1 '}ferramentas/apk.sh {celular}", "```"]
    t += ["", "## Linha de comando", "", "```text", uso, "```", "", "## Testes", "", "```bash", f"ferramentas/testar.sh {app}", "```", "",
          "## Pastas", ""]
    for k in crates:
        t.append(f"- `{k}`: {descricao[k][1][0].lower() + descricao[k][1][1:].rstrip('.') if k != app else 'o programa'}.")
    t.append("- `ferramentas`: instalar, testar e montar os pacotes.")
    t.append("- `legado`: a versão anterior inteira, com o leia-me dela.")
    t += ["", "## Versão anterior", "", "O código de antes continua em `legado/`. No computador, esta versão guarda os dados em lugar próprio."]
    if app in COM_RELEASES:
        t.append("Os instaladores publicados em Releases ainda são da versão anterior.")
    if licenca:
        t += ["", "## Licença", "", f"{licenca}, no arquivo `LICENSE`. As letras Geist têm a licença OFL, ao lado delas em `base/recursos/fontes`."]
    return "\n".join(t) + "\n"


def main():
    app, clone = sys.argv[1], Path(sys.argv[2]).resolve()
    if not (clone / ".git").is_dir():
        sys.exit(f"{clone} não é um clone")
    if rodar("git", "status", "--porcelain", onde=clone).strip():
        sys.exit(f"{clone} tem mudanças sem commit")
    crates = precisa_de(app)
    ignorar_antigo = ""
    primeira = not (clone / "legado").exists()
    if primeira:
        fica = {"LICENSE"} | FICA.get(app, set())
        topo = [n for n in rodar("git", "ls-tree", "-z", "--name-only", "HEAD", onde=clone).split("\0") if n and n not in fica]
        if ".gitignore" in topo:
            ignorar_antigo = (clone / ".gitignore").read_text()
        (clone / "legado").mkdir()
        rodar("git", "mv", "-k", "--", *topo, "legado/", onde=clone)
        for n in VAI.get(app, []):
            (clone / "legado" / n).parent.mkdir(parents=True, exist_ok=True)
            rodar("git", "mv", "--", n, f"legado/{n}", onde=clone)
    else:
        velho = (clone / ".gitignore").read_text()
        ignorar_antigo = velho.split("# Da versão anterior\n", 1)[-1] if "# Da versão anterior\n" in velho else ""

    # Arquivos novos: cada pasta de crate é trocada por inteiro.
    novos = [*crates, "ferramentas", ".cargo"]
    for n in novos:
        shutil.rmtree(clone / n, ignore_errors=True)
        shutil.copytree(AQUI / n, clone / n, symlinks=True, ignore=shutil.ignore_patterns("__pycache__", "*.pyc", "target"))
    if "casca" not in crates:
        for n in SO_ANDROID:
            (clone / "ferramentas" / n).unlink()
    cargo = (AQUI / "Cargo.toml").read_text()
    lista = ", ".join(f'"{c}"' for c in crates)
    (clone / "Cargo.toml").write_text(re.sub(r"^members = \[.*\]$", f"members = [{lista}]", cargo, flags=re.M))
    shutil.copy(AQUI / "Cargo.lock", clone / "Cargo.lock")
    rodar("cargo", "metadata", "--offline", "--format-version", "1", "--filter-platform", "x86_64-unknown-linux-gnu", onde=clone)  # tira do Cargo.lock o que é só dos outros apps
    shutil.copy(AQUI / "GUIA.md", clone / "GUIA.md")
    licenca = None
    if (clone / "LICENSE").exists():
        licenca = "GPL versão 3" if "GNU GENERAL PUBLIC" in (clone / "LICENSE").read_text()[:200] else "MIT"
    (clone / "README.md").write_text(leia_me(app, crates, licenca))
    (clone / ".gitattributes").write_text("# Os arquivos de teste precisam chegar byte a byte.\n* -text\nlegado/** linguist-vendored\nprisma/pecas/** linguist-vendored\n" if app == "prisma"
                                          else "# Os arquivos de teste precisam chegar byte a byte.\n* -text\nlegado/** linguist-vendored\n")
    (clone / ".gitignore").write_text("/target/\n/pacotes/\n__pycache__/\n*.pyc\n" + (f"\n# Da versão anterior\n{ignorar_antigo}" if ignorar_antigo else ""))
    rodar("git", "add", "-f", "--", *novos, "Cargo.toml", "Cargo.lock", "GUIA.md", "README.md", ".gitattributes", ".gitignore", onde=clone)
    sobra = rodar("git", "status", "--porcelain", "--untracked-files=all", onde=clone)
    fora = [l for l in sobra.splitlines() if l[1] != " "]
    if fora:
        sys.exit("ficou de fora do índice:\n" + "\n".join(fora[:20]))
    # O que foi para `legado` tem de ser o mesmo, byte a byte.
    antes = dict(reversed(l.split("\t")) for l in rodar("git", "-c", "core.quotepath=off", "ls-tree", "-r", "HEAD", onde=clone).splitlines())
    depois = {n: s for s, n in (l.split("\t") for l in rodar("git", "-c", "core.quotepath=off", "ls-files", "-s", onde=clone).splitlines())}
    chave = lambda s: (s.split()[0], s.split()[2]) if s.split()[1] in ("blob", "commit", "tree") else (s.split()[0], s.split()[1])
    guardados = {chave(s) for s in depois.values()}
    perdidos = [n for n, s in antes.items() if chave(s) not in guardados]
    if primeira and perdidos:
        sys.exit("sumiu do repositório:\n" + "\n".join(perdidos[:20]))
    print(f"{app}: {len(crates)} crates, {len(depois)} arquivos, {sum(n.startswith('legado/') for n in depois)} no legado")


if __name__ == "__main__":
    main()
