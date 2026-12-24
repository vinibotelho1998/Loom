# Loom

Terminais, contas e agentes de código no mesmo lugar. Versão 2.0.0, feita em Rust, para Linux e Windows.

- Vários terminais lado a lado na mesma janela.
- Contas e conversas dos agentes de código, com o uso de cada um.
- Avisa quando um agente termina ou espera por você.

## Instalar no Linux

Precisa do Rust estável, de um compilador C, do `pkg-config` e da biblioteca de desenvolvimento do D-Bus.

```bash
cargo fetch --locked
ferramentas/instalar.sh loom
```

Instala só para o seu usuário, com atalho no menu e na área de trabalho. Para tirar: `ferramentas/instalar.sh loom --tirar`.
Opcionais, cada um liga uma parte do programa: `git`.

## Instalar no Windows

O pacote é montado no Linux, com o MinGW e o alvo `x86_64-pc-windows-gnu` do Rust.

```bash
cargo fetch --locked
ferramentas/pacote-windows.sh loom
```

Copie a pasta `pacotes/Loom para Windows` para o computador e abra o `Instalar.cmd`. Essa versão foi provada no Wine.

## Linha de comando

```text
Uso: loom [PASTA]

  PASTA        abre um terminal nela
  --version    mostra a versão
  --help       mostra esta ajuda
```

## Testes

```bash
ferramentas/testar.sh loom
```

## Pastas

- `base`: cores, letras, ícones, peças e parte de sistema comuns aos apps.
- `loom`: o programa.
- `ferramentas`: instalar, testar e montar os pacotes.
- `legado`: a versão anterior inteira, com o leia-me dela.

## Versão anterior

O código de antes continua em `legado/`. No computador, esta versão guarda os dados em lugar próprio.
Os instaladores publicados em Releases ainda são da versão anterior.

## Licença

MIT, no arquivo `LICENSE`. As letras Geist têm a licença OFL, ao lado delas em `base/recursos/fontes`.
