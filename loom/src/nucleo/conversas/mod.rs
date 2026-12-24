//! Em que pé está cada conversa, lido do que os próprios programas gravam no disco. Nada aqui usa
//! a rede, e arquivo que não mudou não é lido de novo.
mod claude;
mod codex;
pub mod historia;

use super::{
    coletor::{Leitura, agora},
    contas::{Conta, Contas, mesma_pasta},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Programa {
    #[default]
    Claude,
    Codex,
}

impl Programa {
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
    pub fn nome(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Motivo {
    /// Terminou de responder e a vez é da pessoa.
    Terminou,
    Pergunta,
    Permissao,
}

/// O que a conversa está fazendo agora.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Fase {
    Espera(Motivo),
    Pensando,
    Rodando,
    #[default]
    Parada,
}

impl Fase {
    pub fn trabalha(self) -> bool {
        matches!(self, Self::Pensando | Self::Rodando)
    }
    fn peso(self) -> u8 {
        match self {
            Self::Espera(_) => 0,
            Self::Pensando => 1,
            Self::Rodando => 2,
            Self::Parada => 3,
        }
    }
}

/// O que a ponta do arquivo diz, antes de olhar o relógio.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Ponta {
    Rodando,
    Pensando,
    Respondeu,
    Pergunta,
    Permissao,
    #[default]
    Nada,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conversa {
    pub programa: Programa,
    /// O id da conta, ou vazio na pasta de sempre.
    pub conta: String,
    pub id: String,
    pub titulo: String,
    pub pasta: String,
    pub ramo: String,
    pub fase: Fase,
    /// O arquivo diz que o trabalho continua, mesmo calado há um tempo.
    pub no_meio: bool,
    pub ferramenta: String,
    pub alvo: String,
    pub modelo: String,
    pub esforco: String,
    pub contexto: Option<f64>,
    /// Segundos desde 1970 da última fala.
    pub quando: f64,
    pub inicio: f64,
    pub aba: Option<u32>,
    /// Nasceu num terminal, e não no aplicativo do Codex.
    pub de_terminal: bool,
    pub arquivo: PathBuf,
}

/// A partir de quanto tempo calado quem trabalhava passa a esperar, e quem esperava é dado por parado.
const CALADO: f64 = 90.;
const PARADO: f64 = 20. * 60.;
const VIVA: f64 = 24. * 3600.;
const CAUDA: u64 = 96 * 1024;
const CAUDA_MAXIMA: u64 = 32 << 20;
pub(super) const TITULO: usize = 60;

fn decidir(p: Ponta, idade: f64) -> Fase {
    if idade >= PARADO {
        return Fase::Parada;
    }
    match p {
        Ponta::Rodando if idade < CALADO => Fase::Rodando,
        Ponta::Pensando if idade < CALADO => Fase::Pensando,
        Ponta::Rodando | Ponta::Pensando | Ponta::Respondeu => Fase::Espera(Motivo::Terminou),
        Ponta::Pergunta => Fase::Espera(Motivo::Pergunta),
        Ponta::Permissao => Fase::Espera(Motivo::Permissao),
        Ponta::Nada => Fase::Parada,
    }
}

pub(super) fn segundos(t: SystemTime) -> f64 {
    t.duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

pub(super) fn hora(v: &Value) -> Option<f64> {
    Some(chrono::DateTime::parse_from_rfc3339(v.as_str()?).ok()?.timestamp_millis() as f64 / 1000.)
}

fn objetos(b: &[u8]) -> Vec<Value> {
    b.split(|x| *x == b'\n').filter(|l| l.first() == Some(&b'{')).filter_map(|l| serde_json::from_slice(l).ok()).collect()
}

/// As últimas linhas inteiras.
fn cauda(p: &Path, tamanho: u64, janela: u64) -> Vec<Value> {
    let ler = || -> std::io::Result<Vec<u8>> {
        let mut f = File::open(p)?;
        let mut b = Vec::new();
        if tamanho > janela {
            f.seek(SeekFrom::Start(tamanho - janela))?;
        }
        f.take(janela + (1 << 20)).read_to_end(&mut b)?;
        if tamanho > janela {
            let corte = b.iter().position(|x| *x == b'\n').map_or(b.len(), |i| i + 1);
            b.drain(..corte);
        }
        Ok(b)
    };
    ler().map(|b| objetos(&b)).unwrap_or_default()
}

/// Uma linha sozinha pode passar da janela: cresce até `serve` achar o que procura.
fn cauda_que_serve(p: &Path, tamanho: u64, serve: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut janela = CAUDA;
    loop {
        let r = cauda(p, tamanho, janela);
        if serve(&r) || janela >= tamanho || janela >= CAUDA_MAXIMA {
            return r;
        }
        janela = (janela * 4).min(CAUDA_MAXIMA);
    }
}

/// As primeiras linhas inteiras.
fn cabeca(p: &Path, janela: u64) -> Vec<Value> {
    let mut b = Vec::new();
    let Ok(mut f) = File::open(p) else { return Vec::new() };
    if f.by_ref().take(janela).read_to_end(&mut b).is_err() {
        return Vec::new();
    }
    if b.len() as u64 == janela {
        let corte = b.iter().rposition(|x| *x == b'\n').unwrap_or(0);
        b.truncate(corte);
    }
    objetos(&b)
}

pub(super) fn curto(t: &str, teto: usize) -> String {
    let mut c = t.chars();
    let s: String = c.by_ref().take(teto).collect();
    if c.next().is_some() { s + "…" } else { s }
}

fn primeira_linha(t: &str, teto: usize) -> String {
    t.trim().lines().next().unwrap_or("").chars().take(teto).collect()
}

pub(super) fn ultimo_nome(t: &str) -> String {
    let t = t.trim().trim_matches('"');
    t.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(t).to_owned()
}

fn texto_dos_blocos(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Array(b) => b.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

fn numa_linha(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// As pastas de login a olhar: a de cada conta e a de sempre, quando nenhuma conta a cobre.
pub fn pastas(contas: &Contas, p: Programa) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = contas.lista.iter().filter(|c| c.ferramenta == p.id()).map(|c: &Conta| (c.id.clone(), c.casa())).collect();
    if let Some(s) = contas.ferramenta(p.id()).and_then(|f| f.pasta_de_sempre())
        && s.is_dir()
        && !v.iter().any(|(_, x)| mesma_pasta(x, &s))
    {
        v.push((String::new(), s));
    }
    v
}

struct Arquivo {
    caminho: PathBuf,
    mudou: f64,
    tamanho: u64,
}

/// Os arquivos `.jsonl` mexidos depois de `desde`, descendo só o que for preciso.
fn arquivos(pasta: &Path, fundo: usize, desde: f64, em: &mut Vec<Arquivo>) {
    for e in fs::read_dir(pasta).into_iter().flatten().flatten() {
        let Ok(t) = e.file_type() else { continue };
        let caminho = e.path();
        if t.is_dir() {
            if fundo > 0 {
                arquivos(&caminho, fundo - 1, desde, em);
            }
        } else if caminho.extension().is_some_and(|x| x == "jsonl")
            && let Ok(m) = e.metadata()
            && let Ok(q) = m.modified()
            && segundos(q) >= desde
        {
            em.push(Arquivo { caminho, mudou: segundos(q), tamanho: m.len() });
        }
    }
}

/// Uma aba aberta, para casar com a conversa que roda nela.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AbaViva {
    pub aba: u32,
    pub conta: String,
    pub pastas: Vec<PathBuf>,
    /// A conversa que ela retomou ou em que já estava.
    pub conversa: String,
    pub aberta: f64,
    /// Há um programa rodando nela.
    pub ocupada: bool,
    /// Há quantos segundos saiu algo no terminal.
    pub calada: Option<f64>,
}

/// Acompanha as conversas das últimas horas.
#[derive(Default)]
pub struct Vigia {
    claude: claude::Memoria,
    codex: codex::Memoria,
}

impl Vigia {
    pub fn olhar(&mut self, contas: &Contas, leituras: &[Leitura], abas: &[AbaViva]) -> Vec<Conversa> {
        let agora = agora();
        let mut v = self.claude.listar(&pastas(contas, Programa::Claude), leituras, agora);
        let do_codex = pastas(contas, Programa::Codex);
        v.extend(self.codex.listar(&do_codex, agora));
        casar(&mut v, leituras, abas);
        for c in &mut v {
            // O arquivo cala, mas o programa continua desenhando: ele ainda está no meio.
            let desenha = c.aba.and_then(|n| abas.iter().find(|a| a.aba == n)).and_then(|a| a.calada).is_some_and(|s| s < 6.);
            if c.no_meio && desenha && c.fase == Fase::Espera(Motivo::Terminou) {
                c.fase = if c.ferramenta.is_empty() { Fase::Pensando } else { Fase::Rodando };
            }
        }
        v.sort_by(|a, b| a.fase.peso().cmp(&b.fase.peso()).then(b.quando.total_cmp(&a.quando)));
        let mut paradas = 0;
        v.retain(|c| {
            paradas += (c.fase == Fase::Parada && c.aba.is_none()) as usize;
            c.fase != Fase::Parada || c.aba.is_some() || paradas <= 12
        });
        v
    }
}

fn casar(v: &mut [Conversa], leituras: &[Leitura], abas: &[AbaViva]) {
    // O Claude leva a marca da aba no ambiente, e o coletor a anota. A mais nova vence.
    let mut donas: HashMap<u32, (f64, &str)> = HashMap::new();
    for l in leituras {
        if let Some(a) = l.aba.filter(|a| abas.iter().any(|x| x.aba == *a && x.ocupada))
            && donas.get(&a).is_none_or(|d| d.0 < l.lido)
        {
            donas.insert(a, (l.lido, &l.conversa));
        }
    }
    let mut usadas: HashSet<u32> = HashSet::new();
    for c in v.iter_mut().filter(|c| c.programa == Programa::Claude) {
        c.aba = donas.iter().find(|(a, d)| d.1 == c.id && !usadas.contains(a)).map(|(a, _)| *a);
        usadas.extend(c.aba);
    }
    // Conta sem coletor, ou logo depois de abrir: vale a conversa que a aba retomou.
    let livre = |a: &&AbaViva, usadas: &HashSet<u32>| a.ocupada && !usadas.contains(&a.aba);
    for c in v.iter_mut().filter(|c| c.aba.is_none() && (c.de_terminal || c.programa == Programa::Claude)) {
        c.aba = abas.iter().filter(|a| livre(a, &usadas)).find(|a| a.conversa == c.id).map(|a| a.aba);
        usadas.extend(c.aba);
    }
    // O Codex não anota a aba: casa pela mesma conta e pasta, com a conversa nascida depois dela.
    let mut soltas: Vec<&mut Conversa> = v.iter_mut().filter(|c| c.programa == Programa::Codex && c.de_terminal && c.aba.is_none()).collect();
    soltas.sort_by(|a, b| b.inicio.total_cmp(&a.inicio));
    for c in soltas {
        c.aba = abas
            .iter()
            .filter(|a| livre(a, &usadas) && a.conta == c.conta && c.inicio >= a.aberta - 2. && a.pastas.iter().any(|p| p == Path::new(&c.pasta) || mesma_pasta(p, Path::new(&c.pasta))))
            .max_by(|a, b| a.aberta.total_cmp(&b.aberta))
            .map(|a| a.aba);
        usadas.extend(c.aba);
    }
}

/// `c-users-ana-documents-github-loja` vira `loja`.
fn de_tracos(nome: &str) -> Option<String> {
    static CAMINHO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)^[a-z]-users-[^-]+-(?:documents|desktop)-(?:github-)?(.+)$").unwrap());
    CAMINHO.captures(nome).map(|m| m[1].to_owned())
}

/// Nome de projeto de uma pasta. As pastas de rascunho do Codex, uma por conversa, não são projeto.
pub fn projeto(pasta: &str) -> String {
    let partes: Vec<&str> = pasta.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if let Some(i) = partes.windows(2).position(|w| w[0].eq_ignore_ascii_case("codex") && w[1].len() == 10 && w[1].as_bytes().iter().enumerate().all(|(i, b)| if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() })) {
        // Abaixo do nome da conversa há, às vezes, o projeto de verdade dentro de uma pasta de trabalho.
        return match partes.get(i + 3..) {
            Some([w, p, ..]) if *w == "work" || *w == "outputs" => (*p).to_owned(),
            // O nome da conversa às vezes é o caminho do projeto com traços no lugar das barras.
            _ => partes.get(i + 2).and_then(|n| de_tracos(n)).unwrap_or_else(|| "Conversas avulsas".into()),
        };
    }
    if pasta.replace('\\', "/").to_lowercase().contains("/appdata/local/temp/") {
        return "Temporário".into();
    }
    match partes.last() {
        Some(p) if Path::new(pasta) != base::sistema::casa() => (*p).to_owned(),
        _ => "Pasta pessoal".into(),
    }
}
