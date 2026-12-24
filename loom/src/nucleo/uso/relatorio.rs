//! O que a tela mostra do uso: limites, bloco de cinco horas, custo por dia, projeto e modelo.
//!
//! As regras do bloco e do custo são as do ccusage, MIT, Copyright (c) ryoppippi.
use super::{
    super::{
        coletor::{self, Leitura},
        contas::{Conta, Contas},
        conversas::{pastas, projeto},
    },
    precos::{Precos, normalizar},
    *,
};
use chrono::{Days, NaiveDate};
use std::collections::BTreeSet;

pub const BLOCO: f64 = 5. * 3600.;
/// Quantas janelas passadas entram na conta do que veio de fora.
const ANTERIORES: usize = 4;

/// Uma conta que a tela mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct Medivel {
    pub fonte: Fonte,
    pub nome: String,
    /// Todas as chaves em que o gasto dela pode estar guardado.
    pub chaves: Vec<String>,
}

/// As contas a medir: as do Loom e a de sempre de cada programa, se nenhuma a cobre.
pub fn contas(contas: &Contas) -> Vec<Medivel> {
    [Programa::Claude, Programa::Codex]
        .into_iter()
        .flat_map(|p| {
            pastas(contas, p).into_iter().map(move |(id, pasta)| {
                let c: Option<&Conta> = contas.lista.iter().find(|c| c.id == id);
                let fonte = Fonte { programa: p, conta: id, pasta };
                let mut chaves = vec![fonte.chave()];
                // O que se gastou antes de a conta de sempre ganhar cadastro está na chave vazia.
                if c.is_some_and(|c| contas.e_a_de_sempre(c)) {
                    chaves.push(format!("{}:", p.id()));
                }
                Medivel { nome: c.map_or_else(|| "Principal".into(), |c| c.nome.clone()), fonte, chaves }
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Soma {
    pub custo: f64,
    pub tokens: u64,
    pub respostas: u64,
    /// Parte disto não tem preço conhecido, então o custo é só um piso.
    pub sem_preco: bool,
    /// Parte disto usou o preço da versão anterior do modelo.
    pub estimado: bool,
}

impl Soma {
    pub fn mais(&mut self, o: Soma) {
        self.custo += o.custo;
        self.tokens += o.tokens;
        self.respostas += o.respostas;
        self.sem_preco |= o.sem_preco;
        self.estimado |= o.estimado;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Janela {
    pub minutos: u32,
    /// Sem percentual quando só se sabe pela regra do bloco.
    pub usado: Option<f64>,
    pub zera: Option<f64>,
    pub lido: f64,
    /// Pelo menos quantos pontos foram gastos em outro lugar.
    pub de_fora: Option<f64>,
    /// Como terminaram as anteriores, da mais nova para a mais velha.
    pub anteriores: Vec<f64>,
}

impl Janela {
    pub fn nome(&self) -> String {
        match self.minutos {
            300 => "5 horas".into(),
            10080 => "7 dias".into(),
            m if m % 1440 == 0 => format!("{} dias", m / 1440),
            m if m % 60 == 0 => format!("{} horas", m / 60),
            m => format!("{m} min"),
        }
    }

    /// Quanto do tempo da janela já passou, de 0 a 1. Uso acima disso acaba antes da hora.
    pub fn passou(&self, agora: f64) -> Option<f64> {
        let total = self.minutos as f64 * 60.;
        Some((1. - (self.zera? - agora) / total).clamp(0., 1.))
    }

    /// Mantido o ritmo até aqui, quando chega a 100%.
    pub fn acaba(&self, agora: f64) -> Option<f64> {
        let (usado, passou, zera) = (self.usado?, self.passou(agora)?, self.zera?);
        // No começo da janela o ritmo ainda não diz nada.
        if passou < 0.05 || usado < 5. || usado >= 100. {
            return None;
        }
        let inicio = zera - self.minutos as f64 * 60.;
        let quando = inicio + (agora - inicio) * 100. / usado;
        (quando < zera).then_some(quando)
    }
}

/// O bloco de cinco horas aberto agora.
#[derive(Clone, Debug, PartialEq)]
pub struct Bloco {
    pub inicio: f64,
    pub fim: f64,
    pub soma: Soma,
    pub por_minuto: Option<f64>,
    pub projecao: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agora {
    pub plano: String,
    pub janelas: Vec<Janela>,
    pub bloco: Option<Bloco>,
    pub hoje: Soma,
    pub visto: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fatia {
    pub nome: String,
    pub soma: Soma,
    /// No projeto, as pastas. No modelo, vazio.
    pub caminhos: Vec<String>,
    /// No modelo, o que cada esforço gastou. No projeto, o que cada modelo gastou.
    pub partes: Vec<(String, Soma)>,
    /// O dia mais recente com uso.
    pub ultimo: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dia {
    pub dia: NaiveDate,
    pub soma: Soma,
    /// Por modelo, na ordem de `Resumo::modelos`.
    pub modelos: Vec<(String, Soma)>,
}

/// O uso num período, de uma ou mais contas.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resumo {
    pub total: Soma,
    /// O mesmo tanto de dias logo antes, para comparar.
    pub antes: Soma,
    pub dias: Vec<Dia>,
    pub projetos: Vec<Fatia>,
    pub modelos: Vec<Fatia>,
    pub detalhe: Balde,
}

/// Lembra o preço de cada modelo para não procurar a cada balde.
struct Caixa<'a> {
    precos: &'a Precos,
    vistos: HashMap<String, (String, Option<precos::Preco<'a>>)>,
}

impl<'a> Caixa<'a> {
    fn nova(precos: &'a Precos) -> Self {
        Self { precos, vistos: HashMap::new() }
    }
    fn soma(&mut self, modelo: &str, b: &Balde) -> (String, Soma) {
        let precos = self.precos;
        let (nome, p) = self.vistos.entry(modelo.into()).or_insert_with(|| (Some(normalizar(modelo)).filter(|n| !n.is_empty()).unwrap_or_else(|| modelo.into()), precos.do_modelo(modelo)));
        let tokens = b.tokens();
        let s = Soma { custo: p.as_ref().map_or(0., |p| p.custo(b)), tokens, respostas: b.mensagens, sem_preco: tokens > 0 && p.is_none(), estimado: tokens > 0 && p.as_ref().is_some_and(|p| p.emprestado.is_some()) };
        (nome.clone(), s)
    }
}

fn ordem_do_esforco(n: &str) -> (usize, &str) {
    let i = ["minimal", "low", "medium", "high", "xhigh", "max", "ultra"].iter().position(|x| *x == n);
    (i.unwrap_or(if n == SEM_ESFORCO { 99 } else { 50 }), n)
}

impl Medida {
    /// Só a parte das chaves dadas. `c` recebe os pedaços da chave guardada depois da conta.
    fn da_conta<'a>(m: &'a BTreeMap<String, Balde>, chaves: &'a [String]) -> impl Iterator<Item = (Vec<&'a str>, &'a Balde)> {
        chaves.iter().flat_map(move |c| {
            let ini = format!("{c}|");
            m.range(ini.clone()..).take_while(move |(k, _)| k.starts_with(&ini)).map(|(k, b)| (k.split('|').skip(1).collect(), b))
        })
    }

    /// O dia mais antigo com uso medido.
    pub fn primeiro_dia(&self) -> Option<NaiveDate> {
        self.dias.keys().filter_map(|k| k.split('|').nth(1)?.parse().ok()).min()
    }

    pub fn resumo(&self, precos: &Precos, chaves: &[String], de: NaiveDate, ate: NaiveDate) -> Resumo {
        let mut caixa = Caixa::nova(precos);
        let quantos = (ate - de).num_days().max(0) as u64 + 1;
        let (d, a, antes) = (de.to_string(), ate.to_string(), (de - Days::new(quantos)).to_string());
        let mut r = Resumo::default();
        let mut dias: BTreeMap<&str, BTreeMap<String, Soma>> = BTreeMap::new();
        for (p, b) in Self::da_conta(&self.dias, chaves) {
            let [dia, modelo] = p[..] else { continue };
            if dia < antes.as_str() || dia > a.as_str() {
                continue;
            }
            let (nome, s) = caixa.soma(modelo, b);
            if dia < d.as_str() {
                r.antes.mais(s);
                continue;
            }
            r.total.mais(s);
            r.detalhe.mais(b);
            if s.tokens > 0 {
                dias.entry(dia).or_default().entry(nome).or_default().mais(s);
            }
        }
        let no_periodo = |dia: &str| dia >= d.as_str() && dia <= a.as_str();
        let mut modelos: BTreeMap<String, Fatia> = BTreeMap::new();
        for (p, b) in Self::da_conta(&self.esforcos, chaves) {
            let [dia, modelo, esforco] = p[..] else { continue };
            let (nome, s) = caixa.soma(modelo, b);
            if no_periodo(dia) && s.tokens > 0 {
                somar_fatia(modelos.entry(nome.clone()).or_insert_with(|| Fatia { nome, ..Default::default() }), esforco, s, dia);
            }
        }
        // O nome do projeto junta a pasta que mudou de lugar.
        let mut projetos: BTreeMap<String, Fatia> = BTreeMap::new();
        for (p, b) in Self::da_conta(&self.projetos, chaves) {
            let [dia, pasta, modelo] = p[..] else { continue };
            let (nome_do_modelo, s) = caixa.soma(modelo, b);
            if no_periodo(dia) && s.tokens > 0 {
                let nome = projeto(pasta);
                let f = projetos.entry(nome.to_lowercase()).or_insert_with(|| Fatia { nome, ..Default::default() });
                somar_fatia(f, &nome_do_modelo, s, dia);
                if !f.caminhos.iter().any(|c| c == pasta) {
                    f.caminhos.push(pasta.into());
                }
            }
        }
        let ordenar = |v: BTreeMap<String, Fatia>| {
            let mut v: Vec<Fatia> = v.into_values().collect();
            v.sort_by(|a, b| b.soma.custo.total_cmp(&a.soma.custo).then(b.soma.tokens.cmp(&a.soma.tokens)));
            v
        };
        (r.projetos, r.modelos) = (ordenar(projetos), ordenar(modelos));
        for f in &mut r.modelos {
            f.partes.sort_by(|a, b| ordem_do_esforco(&a.0).cmp(&ordem_do_esforco(&b.0)));
        }
        for f in &mut r.projetos {
            f.partes.sort_by(|a, b| b.1.custo.total_cmp(&a.1.custo).then(b.1.tokens.cmp(&a.1.tokens)));
        }
        // O modelo que só aparece no total por dia, de antes do detalhe, entra no fim.
        let ordem: Vec<String> = {
            let ditos: BTreeSet<&str> = r.modelos.iter().map(|m| m.nome.as_str()).collect();
            let soltos: BTreeSet<&String> = dias.values().flat_map(|m| m.keys()).filter(|n| !ditos.contains(n.as_str())).collect();
            r.modelos.iter().map(|m| m.nome.clone()).chain(soltos.into_iter().cloned()).collect()
        };
        r.dias = de
            .iter_days()
            .take(quantos as usize)
            .map(|dia| {
                let m = dias.get(dia.to_string().as_str());
                let modelos: Vec<(String, Soma)> = ordem.iter().filter_map(|n| Some((n.clone(), *m?.get(n)?))).collect();
                let mut soma = Soma::default();
                modelos.iter().for_each(|x| soma.mais(x.1));
                Dia { dia, soma, modelos }
            })
            .collect();
        r
    }

    /// Guarda os limites que o coletor leu do Claude: a leitura some em doze horas, e a janela da
    /// semana continua valendo. Diz se algo mudou.
    pub fn lembrar(&mut self, leituras: &[Leitura]) -> bool {
        let mut mudou = false;
        for (conta, l) in coletor::limites(leituras) {
            let chave = format!("claude:{}", if conta == "__padrao__" { "" } else { &conta });
            let atual = self.limites.entry(chave).or_default();
            if l.lido_faixas > atual.lido {
                let j = |f: Option<coletor::Faixa>, min| f.map(|f| Limite { minutos: Some(min), usado: Some(f.usado), zera: Some(f.zera).filter(|z| *z > 0.) });
                *atual = Limites { lido: l.lido_faixas, plano: String::new(), janelas: j(l.cinco_horas, 300).into_iter().chain(j(l.sete_dias, 10080)).collect() };
                mudou = true;
            }
        }
        mudou
    }

    /// O que está valendo agora numa conta.
    pub fn agora(&self, precos: &Precos, conta: &Medivel) -> Agora {
        let agora = coletor::agora();
        let hoje = dia(agora);
        let mut caixa = Caixa::nova(precos);
        let mut r = Agora::default();
        for (p, b) in Self::da_conta(&self.dias, &conta.chaves) {
            if let [dia, modelo] = p[..]
                && dia == hoje
            {
                r.hoje.mais(caixa.soma(modelo, b).1);
            }
        }
        r.visto = conta.chaves.iter().filter_map(|c| self.visto.get(c)).fold(0., |a, b| a.max(*b));
        let l = conta.chaves.iter().filter_map(|c| self.limites.get(c)).max_by(|a, b| a.lido.total_cmp(&b.lido));
        r.plano = l.map_or(String::new(), |l| l.plano.clone());
        r.visto = r.visto.max(l.map_or(0., |l| l.lido));
        let janelas: Vec<Janela> = l.iter().flat_map(|l| l.janelas.iter().filter_map(|j| Some(Janela { minutos: j.minutos?, usado: j.usado, zera: j.zera, lido: l.lido, de_fora: None, anteriores: Vec::new() }))).collect();
        let (guardadas, apertado) = match conta.fonte.programa {
            Programa::Claude => {
                let ids: Vec<&str> = conta.chaves.iter().map(|c| conta_no_disco(c)).collect();
                (limite::leituras(&ids), false)
            }
            Programa::Codex => (limite::juntar(conta.chaves.iter().filter_map(|c| self.janelas.get(c)).cloned()), true),
        };
        // O número de uma janela que já renovou não diz nada da de agora.
        r.janelas = janelas.into_iter().filter(|j| j.zera.is_none_or(|z| z > agora)).collect();
        r.janelas.sort_by_key(|j| j.minutos);
        let mut baldes: BTreeMap<i64, u64> = BTreeMap::new();
        for (b, n) in conta.chaves.iter().filter_map(|c| self.tempo.get(c)).flatten() {
            *baldes.entry(*b).or_default() += n;
        }
        let linha = limite::LinhaDoTempo::nova(&baldes);
        for j in &mut r.janelas {
            let Some(zera) = j.zera else { continue };
            if let Some(g) = guardadas.values().find(|g| g.min == j.minutos && (g.zera - zera).abs() <= 120.) {
                j.de_fora = limite::de_fora(g, &guardadas, &linha, apertado);
            }
            let mut antes: Vec<&limite::Janela> = guardadas.values().filter(|g| g.min == j.minutos && g.zera < zera - 120.).collect();
            antes.sort_by(|a, b| b.zera.total_cmp(&a.zera));
            j.anteriores = antes.iter().take(ANTERIORES).filter_map(|g| g.leituras.keys().filter_map(|p| p.parse::<f64>().ok()).max_by(f64::total_cmp)).collect();
        }
        let mut horas: BTreeMap<i64, (Balde, Soma)> = BTreeMap::new();
        for (p, b) in Self::da_conta(&self.horas, &conta.chaves) {
            if let [hora, modelo] = p[..]
                && let Ok(hora) = hora.parse()
            {
                let x = horas.entry(hora).or_default();
                x.0.mais(b);
                x.1.mais(caixa.soma(modelo, b).1);
            }
        }
        let zera = r.janelas.iter().find(|j| j.minutos == 300).and_then(|j| j.zera);
        r.bloco = bloco(&horas, zera, agora);
        if zera.is_none()
            && conta.fonte.programa == Programa::Claude
            && let Some(b) = &r.bloco
        {
            r.janelas.insert(0, Janela { minutos: 300, usado: None, zera: Some(b.fim), lido: r.visto, de_fora: None, anteriores: Vec::new() });
        }
        r
    }
}

/// O nome da conta nos arquivos do coletor.
fn conta_no_disco(chave: &str) -> &str {
    chave.split_once(':').map(|c| c.1).filter(|c| !c.is_empty()).unwrap_or("__padrao__")
}

fn somar_fatia(f: &mut Fatia, parte: &str, s: Soma, dia: &str) {
    f.soma.mais(s);
    match f.partes.iter_mut().find(|p| p.0 == parte) {
        Some(p) => p.1.mais(s),
        None => f.partes.push((parte.into(), s)),
    }
    if dia > f.ultimo.as_str() {
        f.ultimo = dia.into();
    }
}

/// Com a janela de verdade, o bloco é ela. Sem ela, vale a regra do ccusage: começa na hora cheia
/// da primeira resposta, dura cinco horas, e outra abre depois do fim ou de cinco horas sem nada.
fn bloco(horas: &BTreeMap<i64, (Balde, Soma)>, zera: Option<f64>, agora: f64) -> Option<Bloco> {
    let (mut inicio, mut primeiro, mut ultimo, mut soma) = (0., f64::MAX, 0., Soma::default());
    if let Some(z) = zera {
        inicio = z - BLOCO;
        for (b, s) in horas.values() {
            let (ini, fim) = (b.ini as f64, b.fim as f64);
            // A hora que começou antes da janela entra pela parte que cai dentro dela.
            let fracao = if ini >= inicio { 1. } else if fim > ini { (fim - inicio) / (fim - ini) } else { 0. };
            if fracao <= 0. {
                continue;
            }
            soma.mais(Soma { custo: s.custo * fracao, tokens: (s.tokens as f64 * fracao) as u64, ..*s });
            (primeiro, ultimo) = (f64::min(primeiro, ini.max(inicio)), f64::max(ultimo, fim));
        }
    } else {
        for (hora, (b, s)) in horas {
            let (ini, fim) = (b.ini as f64, b.fim as f64);
            if primeiro == f64::MAX || ini - inicio > BLOCO || ini - ultimo > BLOCO {
                (inicio, primeiro, ultimo, soma) = (*hora as f64, ini, fim, Soma::default());
            }
            ultimo = f64::max(ultimo, fim);
            soma.mais(*s);
        }
    }
    let fim = inicio + BLOCO;
    if soma.tokens == 0 || agora >= fim || zera.is_none() && agora - ultimo >= BLOCO {
        return None;
    }
    let minutos = (ultimo - primeiro) / 60.;
    let ritmo = (minutos > 0.).then_some(minutos);
    Some(Bloco { inicio, fim, soma, por_minuto: ritmo.map(|m| soma.tokens as f64 / m), projecao: ritmo.map(|m| soma.custo + soma.custo / m * (fim - agora) / 60.) })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn resumo_do_periodo() {
        let precos = Precos::ler();
        let mut m = Medida::default();
        let c = |d: &str, projeto: &str, modelo: &str, saida| Consumo {
            quando: chrono::NaiveDateTime::parse_from_str(&format!("{d} 12:00"), "%Y-%m-%d %H:%M").unwrap().and_local_timezone(chrono::Local).unwrap().timestamp() as f64,
            modelo: modelo.into(),
            projeto: projeto.into(),
            esforco: "high".into(),
            balde: Balde { saida, mensagens: 1, ..Default::default() },
            longo: false,
        };
        let v = vec![c("2026-12-01", "/a/Loja", "claude-opus-5", 100), c("2026-12-03", "/b/loja", "claude-opus-5", 300), c("2026-12-03", "/b/x", "modelo-novo", 50), c("2026-11-28", "/b/x", "claude-opus-5", 7)];
        m.juntar("claude:ab", Achado { consumos: v, limites: vec![] }, 0.);
        m.juntar("claude:abc", Achado { consumos: vec![c("2026-12-03", "/b/x", "claude-opus-5", 9999)], limites: vec![] }, 0.);
        let d = |t: &str| t.parse::<NaiveDate>().unwrap();
        let r = m.resumo(&precos, &["claude:ab".into()], d("2026-12-01"), d("2026-12-04"));
        assert_eq!((r.total.tokens, r.total.respostas, r.total.sem_preco, r.antes.tokens), (450, 3, true, 7));
        assert_eq!(r.dias.iter().map(|d| d.soma.tokens).collect::<Vec<_>>(), [100, 0, 350, 0]);
        assert_eq!(r.projetos.iter().map(|p| (p.nome.as_str(), p.soma.tokens, p.caminhos.len())).collect::<Vec<_>>(), [("Loja", 400, 2), ("x", 50, 1)]);
        assert_eq!(r.modelos[0].partes, [("high".to_owned(), r.modelos[0].soma)]);
        assert!(r.total.custo > 0.);
        assert_eq!(m.primeiro_dia(), Some(d("2026-11-28")));
    }

    #[test]
    fn ritmo_da_janela() {
        let j = |usado, zera| Janela { minutos: 300, usado: Some(usado), zera: Some(zera), lido: 0., de_fora: None, anteriores: vec![] };
        // Metade do tempo e 80% do limite: acaba antes de renovar.
        let a = j(80., 18000.).acaba(9000.).unwrap();
        assert!((a - 11250.).abs() < 1.);
        assert_eq!(j(40., 18000.).acaba(9000.), None);
        assert_eq!(j(40., 18000.).passou(9000.), Some(0.5));
    }

    #[test]
    fn bloco_com_e_sem_janela() {
        let h = |ini: u64, fim, n| (Balde { ini, fim, ..Default::default() }, Soma { tokens: n, custo: n as f64, ..Default::default() });
        let horas: BTreeMap<i64, _> = [(0, h(600, 1200, 100)), (36000, h(36600, 37800, 200)), (39600, h(40000, 40200, 50))].into();
        let b = bloco(&horas, None, 41000.).unwrap();
        assert_eq!((b.inicio, b.fim, b.soma.tokens), (36000., 54000., 250));
        assert!(b.projecao.unwrap() > 250.);
        assert_eq!(bloco(&horas, None, 60000.), None);
        // A janela real corta a primeira hora ao meio.
        let b = bloco(&horas, Some(37200. + BLOCO), 41000.).unwrap();
        assert_eq!(b.soma.tokens, 150);
    }
}
