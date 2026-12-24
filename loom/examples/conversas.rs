//! Mede a leitura das conversas deste computador. Mostra só contagens e tempos.
use loom::nucleo::{contas::Contas, conversas::{Fase, Vigia, historia::{Historia, previa}}};
use std::time::Instant;

fn main() {
    let contas = Contas::ler();
    let mut v = Vigia::default();
    for vez in 1..=3 {
        let t = Instant::now();
        let c = v.olhar(&contas, &[], &[]);
        let n = |f: fn(&Fase) -> bool| c.iter().filter(|c| f(&c.fase)).count();
        println!("agora {vez}: {} conversas, {} trabalhando, {} esperando, {} paradas, sem título {}, sem modelo {}, {:?}", c.len(), n(|f| f.trabalha()), n(|f| matches!(f, Fase::Espera(_))), n(|f| *f == Fase::Parada), c.iter().filter(|c| c.titulo.is_empty()).count(), c.iter().filter(|c| c.modelo.is_empty()).count(), t.elapsed());
    }
    let mut h = Historia::default();
    for vez in 1..=2 {
        let t = Instant::now();
        let c = h.listar(&contas, 365.);
        println!("história {vez}: {} conversas, sem título {}, {:?}", c.len(), c.iter().filter(|c| c.titulo.is_empty()).count(), t.elapsed());
        if vez == 2 {
            let t = Instant::now();
            let p: Vec<usize> = c.iter().take(40).map(|c| previa(c.programa, &c.arquivo).len()).collect();
            println!("prévia de 40: {:?}, {} vazias", t.elapsed(), p.iter().filter(|n| **n == 0).count());
        }
    }
}
