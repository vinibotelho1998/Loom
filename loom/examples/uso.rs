//! Mede o uso deste computador sem gravar nada. Mostra só totais, para comparar com outro medidor.
use loom::nucleo::{contas::Contas, uso::{Medida, precos::Precos, relatorio::contas}};
use std::{sync::atomic::AtomicBool, time::Instant};

fn main() {
    let do_zero = std::env::args().any(|a| a == "zero");
    let medidas = contas(&Contas::ler());
    let fontes: Vec<_> = medidas.iter().map(|m| m.fonte.clone()).collect();
    let t = Instant::now();
    let mut m = if do_zero { Medida::default() } else { Medida::ler() };
    println!("abrir {:?}", t.elapsed());
    let t = Instant::now();
    let mudou = m.passada(&fontes, &AtomicBool::new(false), |_, _, _| {});
    println!("passada {mudou} {:?}, {} bytes guardados", t.elapsed(), serde_json::to_vec(&m).unwrap().len());
    let t = Instant::now();
    m.passada(&fontes, &AtomicBool::new(false), |_, _, _| {});
    println!("segunda {:?}", t.elapsed());
    let precos = Precos::ler();
    let hoje = chrono::Local::now().date_naive();
    for (i, c) in medidas.iter().enumerate() {
        let t = Instant::now();
        let a = m.agora(&precos, c);
        let r = m.resumo(&precos, &c.chaves, hoje - chrono::Days::new(29), hoje);
        println!("conta {i} {:?}: hoje {} tokens {:.2}, 30 dias {} tokens {:.2} {} respostas, sem preço {}, estimado {}, {} projetos, {} modelos, bloco {:?}, em {:?}", c.fonte.programa, a.hoje.tokens, a.hoje.custo, r.total.tokens, r.total.custo, r.total.respostas, r.total.sem_preco, r.total.estimado, r.projetos.len(), r.modelos.len(), a.bloco.map(|b| (b.soma.tokens, (b.soma.custo * 100.).round())), t.elapsed());
        for j in a.janelas {
            println!("    {}: {:?}, de fora {:?}, anteriores {:?}", j.nome(), j.usado, j.de_fora, j.anteriores);
        }
    }
}
