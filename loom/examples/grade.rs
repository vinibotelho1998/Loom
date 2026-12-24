//! Lê casos na entrada, um JSON por linha, e escreve como a grade ficou. Serve para comparar com
//! outros terminais.
use loom::terminal::{Cor, Terminal, marca};
use std::io::BufRead;

fn cor(c: Cor) -> String {
    match c {
        Cor::Padrao => String::new(),
        Cor::Indice(i) => i.to_string(),
        Cor::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    }
}

fn main() {
    for l in std::io::stdin().lock().lines() {
        let v: serde_json::Value = serde_json::from_str(&l.unwrap()).unwrap();
        let n = |c: &str| v[c].as_u64().unwrap() as usize;
        let mut t = Terminal::novo(n("cols"), n("rows"), 5000);
        for p in v["passos"].as_array().unwrap() {
            match p {
                serde_json::Value::String(s) => t.alimentar(s.as_bytes()),
                p => t.medida(p[0].as_u64().unwrap() as usize, p[1].as_u64().unwrap() as usize),
            }
        }
        let mut casas = Vec::new();
        let mut linhas = Vec::new();
        for i in t.primeira()..t.fim() {
            t.linha(i, &mut casas);
            let mut texto = String::new();
            let mut estilos = Vec::new();
            for c in casas.iter().filter(|c| !c.estilo.tem(marca::CAUDA)) {
                t.grupos().juntar(c.letra, &mut texto);
                let e = &c.estilo;
                let bits: String = [marca::NEGRITO, marca::FRACO, marca::ITALICO, marca::PISCA, marca::INVERTIDO, marca::OCULTO, marca::RISCADO].iter().map(|m| if e.tem(*m) { '1' } else { '0' }).collect();
                estilos.push(format!("{},{},{bits}{}", cor(e.frente), cor(e.fundo), e.sublinhado()));
            }
            linhas.push(serde_json::json!([texto, estilos]));
        }
        let c = t.cursor();
        println!("{}", serde_json::json!({"linhas": linhas, "acima": t.acima(), "cursor": [c.col + c.no_fim as usize, c.lin]}));
    }
}
