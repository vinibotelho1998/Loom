//! Um Loom cheio de coisas inventadas, sem núcleo e sem tocar no disco.
#![allow(dead_code)]
use base::prova::Prova;
use egui::Context;
use loom::{
    nucleo::{
        abas::Nota,
        ajustes::Ajustes,
        cliente::Tela as Copia,
        coletor::{Faixa, Leitura, agora},
        contas::{CORES, Conta, Contas},
        conversas::{Conversa, Fase, Motivo, Programa},
        mosaico::{Rumo, Tela},
        pty::Frente,
        recursos::{Gasto, Maquina},
    },
    terminal::Terminal,
    tela::{Loom, MARCA, aba::Aba, cores, olheiro::Gastos},
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

pub const CLAUDE: &str = "\x1b[38;2;215;119;87m╭─── Claude Code ─────────────────────────────────────────────╮\x1b[0m\r\n\x1b[38;2;215;119;87m│\x1b[0m  ✻  Bem-vindo de volta                                      \x1b[38;2;215;119;87m│\x1b[0m\r\n\x1b[38;2;215;119;87m╰─────────────────────────────────────────────────────────────╯\x1b[0m\r\n\r\n\x1b[2m>\x1b[0m arruma o cálculo do frete quando o CEP é de outro estado\r\n\r\n\x1b[38;2;255;255;255m●\x1b[0m Vou olhar onde o frete é calculado.\r\n\r\n\x1b[32m●\x1b[0m \x1b[1mRead\x1b[0m(src/frete.rs)\r\n  ⎿  Leu \x1b[1m142\x1b[0m linhas\r\n\r\n\x1b[32m●\x1b[0m \x1b[1mUpdate\x1b[0m(src/frete.rs)\r\n  ⎿  Trocou 4 linhas\r\n      \x1b[2m38\x1b[0m   let regiao = cep.regiao();\r\n      \x1b[48;2;74;34;39m39 - let valor = tabela[0];                          \x1b[0m\r\n      \x1b[48;2;28;62;41m39 + let valor = tabela[regiao.indice()];             \x1b[0m\r\n      \x1b[48;2;28;62;41m40 + let prazo = regiao.prazo_em_dias();             \x1b[0m\r\n\r\n\x1b[32m●\x1b[0m \x1b[1mBash\x1b[0m(cargo test frete)\r\n  ⎿  test result: \x1b[32mok\x1b[0m. 12 passed; 0 failed\r\n\r\n\x1b[38;2;255;255;255m●\x1b[0m Pronto. O frete agora usa a região do CEP, e os 12 testes passam.\r\n\r\n\x1b[2m────────────────────────────────────────────────────────────────────\x1b[0m\r\n> \r\n\x1b[2m────────────────────────────────────────────────────────────────────\x1b[0m\r\n  \x1b[2m⏵⏵ aceita edições · shift+tab para trocar\x1b[0m\x1b[2A\x1b[3G";
pub const SHELL: &str = "\x1b[36m~/projetos/loja\x1b[0m on \x1b[35m\u{E0A0} main\x1b[0m\r\n\x1b[32m❯\x1b[0m git status --short\r\n \x1b[31mM\x1b[0m src/frete.rs\r\n \x1b[31mM\x1b[0m tests/frete.rs\r\n\x1b[32m??\x1b[0m notas.md\r\n\r\n\x1b[36m~/projetos/loja\x1b[0m on \x1b[35m main\x1b[0m\r\n\x1b[32m❯\x1b[0m ls -la\r\ntotal 48\r\ndrwxr-xr-x 1 ana ana  220 dez 21 22:10 \x1b[34;1m.\x1b[0m\r\ndrwxr-xr-x 1 ana ana  180 dez 20 09:41 \x1b[34;1m..\x1b[0m\r\n-rw-r--r-- 1 ana ana  812 dez 21 21:58 Cargo.toml\r\ndrwxr-xr-x 1 ana ana   96 dez 21 22:10 \x1b[34;1msrc\x1b[0m\r\n-rwxr-xr-x 1 ana ana 1204 dez 19 18:02 \x1b[32;1mpublicar.sh\x1b[0m\r\n\r\n\x1b[36m~/projetos/loja\x1b[0m on \x1b[35m main\x1b[0m\r\n\x1b[32m❯\x1b[0m ";
pub const SERVIDOR: &str = "\x1b[1mvite\x1b[0m v8.1.0  \x1b[32mpronto em 214 ms\x1b[0m\r\n\r\n  \x1b[32m➜\x1b[0m  \x1b[1mLocal:\x1b[0m   http://localhost:5173/\r\n  \x1b[32m➜\x1b[0m  Rede:    use --host para abrir\r\n\r\n\x1b[2m22:14:03\x1b[0m \x1b[36m[vite]\x1b[0m atualizou /src/App.tsx\r\n\x1b[2m22:14:41\x1b[0m \x1b[36m[vite]\x1b[0m atualizou /src/carrinho.tsx\r\n\x1b[2m22:15:20\x1b[0m \x1b[33m[aviso]\x1b[0m imagem sem tamanho em Produto.tsx:48\r\n";

pub fn copia(texto: &str) -> Arc<Mutex<Copia>> {
    let mut t = Terminal::novo(100, 30, 2000);
    t.vestir(cores::paleta("loom", true));
    t.alimentar(texto.as_bytes());
    t.avisos();
    Arc::new(Mutex::new(Copia { terminal: t, saida: None, chegou: true }))
}

pub fn conta(i: usize, nome: &str, ferramenta: &str) -> Conta {
    Conta { id: format!("c0c0a00{i}"), nome: nome.into(), cor: CORES[i % CORES.len()].into(), ferramenta: ferramenta.into(), ..Default::default() }
}

pub fn contas() -> Contas {
    // As ferramentas de fábrica, com contas inventadas.
    let mut c = Contas::ler();
    c.lista = vec![conta(0, "Pessoal", "claude"), conta(1, "Trabalho", "claude"), conta(2, "Codex da loja", "codex")];
    c
}

pub fn vazio(ctx: &Context) -> Loom {
    let mut a = Loom::com(ctx, Ajustes::default(), contas());
    a.pastas = ["projetos/loja", "projetos/painel", "projetos/site"].map(|p| base::sistema::casa().join(p).to_string_lossy().into_owned()).into();
    a
}

pub struct Cartao {
    pub nome: &'static str,
    pub pasta: &'static str,
    pub conta: usize,
    pub texto: &'static str,
    pub fase: Option<Fase>,
    pub rodando: &'static str,
}

pub fn cheio(ctx: &Context) -> Loom {
    let mut a = vazio(ctx);
    let v = [
        Cartao { nome: "Corrigir o cálculo do frete", pasta: "loja", conta: 1, texto: CLAUDE, fase: Some(Fase::Espera(Motivo::Terminou)), rodando: "claude" },
        Cartao { nome: "", pasta: "loja", conta: 9, texto: SHELL, fase: None, rodando: "" },
        Cartao { nome: "", pasta: "loja", conta: 9, texto: SERVIDOR, fase: None, rodando: "vite" },
        Cartao { nome: "Migrar o banco para a versão nova", pasta: "painel", conta: 2, texto: CLAUDE, fase: Some(Fase::Rodando), rodando: "claude" },
        Cartao { nome: "Tela de relatórios", pasta: "painel", conta: 3, texto: SHELL, fase: Some(Fase::Pensando), rodando: "codex" },
        Cartao { nome: "Revisar os textos da página inicial", pasta: "site", conta: 1, texto: CLAUDE, fase: Some(Fase::Espera(Motivo::Permissao)), rodando: "claude" },
    ];
    for (i, x) in v.iter().enumerate() {
        por(&mut a, i as u32 + 1, x);
    }
    a.abas.telas[0].dividir(1, 2, Rumo::Direita);
    a.abas.telas[0].dividir(2, 3, Rumo::Baixo);
    a.abas.telas[0].foco = 1;
    a.abas.telas.retain(|t| t.abas().len() > 1 || ![2, 3].contains(&t.foco));
    let agora = agora();
    let l = |conta: usize, cinco: f64, sete: f64| Leitura { conta: contas().lista[conta - 1].id.clone(), cinco_horas: Some(Faixa { usado: cinco, zera: agora + 7800. }), sete_dias: Some(Faixa { usado: sete, zera: agora + 260000. }), lido: agora, lido_faixas: agora, ..Default::default() };
    for x in [l(1, 72., 41.), l(2, 18., 88.)] {
        a.retrato.limites.insert(x.conta.clone(), x);
    }
    a.uso.contas = loom::nucleo::uso::relatorio::contas(&a.contas).into_iter().filter(|m| !m.fonte.conta.is_empty()).map(|m| (m, Default::default())).collect();
    a.gastos = Gastos {
        maquina: Some(Maquina { cpu: Some(23.), cpu_graus: Some(54.), ram: Some((12_400_000_000, 32_000_000_000)), placa: Some(6.), placa_graus: Some(41.), placa_dorme: false, vram: Some((2_100_000_000, 17_100_000_000)) }),
        abas: [(3, Gasto { nucleos: 1.4, ram: 900_000_000, ..Default::default() })].into(),
    };
    for p in ["loja", "painel", "site"] {
        a.retrato.galhos.insert(casa(p), if p == "painel" { "feat/banco-novo" } else { "main" }.into());
    }
    a
}

/// Trinta dias de uso inventado, já somado como o medidor entrega.
pub fn uso(a: &mut Loom) {
    use chrono::{Days, Local};
    use loom::nucleo::uso::relatorio::{Agora, Bloco, Dia, Fatia, Janela, Resumo, Soma};
    let agora = agora();
    let hoje = Local::now().date_naive();
    let modelos = [("claude-opus-5-6", 1.), ("claude-sonnet-5-6", 0.35), ("gpt-5.6-codex", 0.28), ("claude-haiku-5-5", 0.05)];
    let s = |c: f64| Soma { custo: c, tokens: (c * 1_450_000.) as u64, respostas: (c * 9.) as u64, ..Default::default() };
    let mut r = Resumo::default();
    for i in 0..30u64 {
        let onda = ((i * 37 % 11) as f64 + 2.) * if i % 7 > 4 { 0.25 } else { 1. } * 2.4;
        let mut d = Dia { dia: hoje - Days::new(29 - i), ..Default::default() };
        for (k, (m, f)) in modelos.iter().enumerate() {
            let v = s(if (i as usize + k) % 5 == 3 && k > 0 { 0. } else { onda * f });
            d.soma.mais(v);
            d.modelos.push(((*m).into(), v));
        }
        r.total.mais(d.soma);
        r.dias.push(d);
    }
    r.antes = s(r.total.custo * 0.83);
    for (k, (m, _)) in modelos.iter().enumerate() {
        let mut f = Fatia { nome: (*m).into(), ..Default::default() };
        for d in &r.dias {
            f.soma.mais(d.modelos[k].1);
        }
        f.partes = vec![("high".into(), s(f.soma.custo * 0.7)), ("medium".into(), s(f.soma.custo * 0.3))];
        r.modelos.push(f);
    }
    for (n, f) in [("loja", 0.46), ("painel", 0.27), ("site", 0.14), ("Conversas avulsas", 0.09), ("anotações", 0.04)] {
        r.projetos.push(Fatia { nome: n.into(), soma: s(r.total.custo * f), caminhos: vec![casa(n).to_string_lossy().into_owned()], partes: vec![(modelos[0].0.into(), s(r.total.custo * f * 0.8)), (modelos[1].0.into(), s(r.total.custo * f * 0.2))], ..Default::default() });
    }
    let j = |m: u32, usado: f64, resta: f64| Janela { minutos: m, usado: Some(usado), zera: Some(agora + resta), lido: agora - 40., de_fora: (usado > 80.).then_some(12.), anteriores: vec![64., 71., 38., 90.] };
    let contas = [("max", 72., 41., 14.2), ("team", 18., 88., 6.1), ("plus", 55., 23., 3.4)];
    for ((_, x), (plano, cinco, sete, custo)) in a.uso.contas.iter_mut().zip(contas) {
        *x = Agora { plano: plano.into(), janelas: vec![j(300, cinco, 7800.), j(10080, sete, 260_000.)], bloco: Some(Bloco { inicio: agora - 10200., fim: agora + 7800., soma: s(custo), por_minuto: Some(91_000.), projecao: Some(custo * 1.76) }), hoje: s(custo * 1.3), visto: agora };
    }
    a.uso.resumo = Some((loom::tela::olheiro::Periodo { chaves: Vec::new(), de: hoje - Days::new(29), ate: hoje }, r));
    a.uso.primeiro = Some(hoje - Days::new(140));
    a.uso.pronto = true;
}

pub fn conversas(a: &mut Loom) {
    use loom::nucleo::conversas::historia::{Antiga, Fala};
    let v = [
        ("Corrigir o cálculo do frete", "loja", 0, 0.4),
        ("Migrar o banco para a versão nova", "painel", 1, 2.),
        ("Tela de relatórios", "painel", 2, 5.),
        ("Revisar os textos da página inicial", "site", 0, 26.),
        ("Trocar o provedor de e-mail e conferir os modelos que já existem", "loja", 1, 30.),
        ("Por que o build ficou lento", "site", 2, 55.),
        ("Cupom que não aplica no carrinho", "loja", 0, 80.),
        ("Ideias para a tela de entrada", "painel", 0, 130.),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (t, p, c, horas))| Antiga {
        programa: if c == 2 { Programa::Codex } else { Programa::Claude },
        conta: a.contas.lista[c].id.clone(),
        id: format!("conversa-{i}"),
        titulo: t.into(),
        pasta: casa(p).to_string_lossy().into_owned(),
        quando: agora() - horas * 3600.,
        arquivo: format!("/nao/existe/{i}.jsonl").into(),
        tamanho: 48_000 * (i as u64 + 1),
    })
    .collect();
    let f = |da_pessoa: bool, texto: &str, ferramentas: usize| Fala { da_pessoa, texto: texto.into(), ferramentas };
    let falas = vec![
        f(true, "arruma o cálculo do frete quando o CEP é de outro estado", 0),
        f(false, "O valor vinha sempre da **primeira linha** da tabela. Troquei para usar a região do CEP:\n\n```rust\nlet regiao = cep.regiao();\nlet valor = tabela[regiao.indice()];\n```\n\nO que mudou:\n\n- `src/frete.rs` escolhe a linha certa\n- o prazo também passou a seguir a região", 7),
        f(true, "e os testes?", 0),
        f(false, "Rodei os 12 testes de frete e todos passam. Acrescentei dois, um para a região Norte e um para CEP inválido.", 3),
    ];
    a.por_conversas(v, falas);
}

pub fn casa(p: &str) -> PathBuf {
    base::sistema::casa().join("projetos").join(p)
}

pub fn por(a: &mut Loom, n: u32, x: &Cartao) {
    let contas = a.contas.clone();
    let conta = contas.lista.get(x.conta.wrapping_sub(1));
    let programa = if conta.is_some_and(|c| c.ferramenta == "codex") { Programa::Codex } else { Programa::Claude };
    let pasta = casa(x.pasta).to_string_lossy().into_owned();
    let conversa = x.fase.map(|fase| Conversa {
        programa,
        conta: conta.map_or(String::new(), |c| c.id.clone()),
        id: format!("conversa-{n}"),
        titulo: x.nome.into(),
        pasta: pasta.clone(),
        fase,
        ferramenta: if fase == Fase::Rodando { "Bash" } else { "" }.into(),
        alvo: if fase == Fase::Rodando { "sqlx migrate run" } else { "" }.into(),
        modelo: if programa == Programa::Codex { "gpt-5.6-codex" } else { "claude-opus-5-6" }.into(),
        esforco: "high".into(),
        contexto: Some([22., 0., 0., 67., 91., 45.][(n as usize - 1) % 6]),
        quando: agora() - 60. * (n as f64 * 7.),
        aba: Some(n),
        ..Default::default()
    });
    a.abas.notas.insert(n, Nota { shell: "zsh".into(), conta: conta.map_or(String::new(), |c| c.id.clone()), pasta, ..Default::default() });
    a.vivas.insert(n, Aba { vista: Some(copia(x.texto)), pid: 0, frente: Frente { livre: x.rodando.is_empty(), programa: x.rodando.into() }, conversa, ..Default::default() });
    a.abas.telas.push(Tela::nova(n));
}

/// Nenhum teste de tela lê a pasta de verdade.
pub fn isolar() {
    static UMA: std::sync::Once = std::sync::Once::new();
    UMA.call_once(|| {
        let p = std::env::temp_dir().join(format!("loom-tela-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        // SAFETY: é a primeira coisa do teste, antes de existir outra linha de execução dele.
        unsafe {
            std::env::set_var("LOOM_HOME", p.join(".loom"));
            std::env::set_var("HOME", &p);
            std::env::set_var("XDG_CONFIG_HOME", p.join(".config"));
        }
    });
}

pub fn prova(l: f32, a: f32, escuro: bool) -> (Loom, Prova) {
    isolar();
    let p = Prova::nova(MARCA, l, a, escuro).com_letras_do_sistema();
    let mut app = cheio(&p.ctx);
    app.ajustes.tema = if escuro { base::tema::Escolha::Escuro } else { base::tema::Escolha::Claro };
    (app, p)
}
