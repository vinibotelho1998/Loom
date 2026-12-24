#![cfg_attr(windows, windows_subsystem = "windows")]
use base::{
    janela::{self, Abertura, Programa},
    sistema::{self, App},
};
use egui::vec2;
use loom::{
    nucleo::{coletor, servidor},
    tela::{Loom, MARCA},
};
use std::path::Path;

static APP: App = App { id: "br.com.loom.Loom", nome: "Loom", pasta: "loom", versao: env!("CARGO_PKG_VERSION"), icone: loom::ICONE };

const AJUDA: &str = "Loom, terminais, contas e agentes de código no mesmo lugar.

Uso: loom [PASTA]

  PASTA        abre um terminal nela
  --version    mostra a versão
  --help       mostra esta ajuda";

fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let primeiro = args.first().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    // Os dois serviços que o próprio programa presta, sem janela. Vêm antes de tudo.
    if primeiro == "--nucleo" {
        if let Err(e) = servidor::rodar() {
            eprintln!("núcleo: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if primeiro == coletor::BANDEIRA {
        coletor::atender(&args[1..].iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>());
        return Ok(());
    }
    sistema::iniciar(&APP);
    let comando = match primeiro.as_str() {
        "--version" | "-V" => return dizer(&format!("Loom {}", APP.versao)),
        "--help" | "-h" => return dizer(AJUDA),
        "" => String::new(),
        "novo" | "uso" => primeiro,
        _ => format!("abrir {}", std::path::absolute(Path::new(&args[0]))?.display()),
    };
    if janela::passar_adiante(&comando) {
        return Ok(());
    }
    janela::ouvir();
    janela::abrir(Abertura { app: &APP, marca: MARCA, tamanho: vec2(1380., 860.), minimo: vec2(760., 480.) }, move |ctx| {
        let mut a = Loom::novo(ctx);
        a.recado(ctx, &comando);
        a
    })
}

fn dizer(t: &str) -> anyhow::Result<()> {
    use std::io::Write;
    // Sem terminal, como num atalho do Windows, não há onde escrever.
    let _ = writeln!(std::io::stdout(), "{t}");
    Ok(())
}
