//! Fotografa as telas com dados inventados. Só com FOTOS=pasta.
mod comum;
use base::moldura::ComMoldura;
use comum::prova;
use loom::tela::{Vista, ajustes::{self, Secao}};
use std::path::PathBuf;

fn pasta() -> Option<PathBuf> {
    let p = std::env::var_os("FOTOS").map(PathBuf::from)?;
    std::fs::create_dir_all(&p).unwrap();
    Some(p)
}

fn terminais(escuro: bool) {
    let Some(d) = pasta() else { return };
    let (mut a, mut p) = prova(1440., 900., escuro);
    p.assentar(&mut a);
    let n = if escuro { "escuro" } else { "claro" };
    p.foto(&mut a, d.join(format!("1-terminais-{n}.png")));
    a.ajustes.lateral_fechada = true;
    a.grade = true;
    p.assentar(&mut a);
    p.foto(&mut a, d.join(format!("2-grade-{n}.png")));
    a.ajustes.lateral_fechada = false;
    a.grade = false;
    comum::uso(&mut a);
    comum::conversas(&mut a);
    for (v, nome) in [(Vista::Conversas, "5-conversas"), (Vista::Uso, "6-uso")] {
        a.vista = v;
        p.assentar(&mut a);
        p.foto(&mut a, d.join(format!("{nome}-{n}.png")));
    }
    a.vista = Vista::Terminais;
    for (s, nome) in [(Secao::Aparencia, "7-aparencia"), (Secao::Terminal, "8-terminal"), (Secao::Contas, "9-contas"), (Secao::Avisos, "10-avisos"), (Secao::Sistema, "11-sistema")] {
        ajustes::abrir(&mut a, s);
        p.assentar(&mut a);
        p.foto(&mut a, d.join(format!("{nome}-{n}.png")));
        a.moldura().dialogos.clear();
    }
}

#[test]
fn terminais_escuro() {
    terminais(true);
}

#[test]
fn terminais_claro() {
    terminais(false);
}

#[test]
fn boas_vindas() {
    let Some(d) = pasta() else { return };
    comum::isolar();
    for escuro in [true] {
        let p = base::prova::Prova::nova(loom::tela::MARCA, 1200., 800., escuro).com_letras_do_sistema();
        let (mut a, mut p) = (comum::vazio(&p.ctx), p);
        p.assentar(&mut a);
        p.foto(&mut a, d.join("3-vazio.png"));
        a.pedir(loom::tela::Pedido::NovoEm);
        p.assentar(&mut a);
        p.foto(&mut a, d.join("4-novo.png"));
    }
}
