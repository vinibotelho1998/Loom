//! Quanto cada conta gastou neste computador, lido do que o Claude e o Codex gravam no disco.
//!
//! Cada arquivo é lido uma vez só, dali em diante só o que cresceu. O que já foi contado fica
//! guardado, porque o Claude apaga conversa velha.
mod claude;
mod codex;
pub mod precos;
pub mod relatorio;

use super::{
    conversas::Programa,
    limite::{self, Janelas},
    raiz::{nossa, raiz},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::sync_channel,
    },
    time::{Duration, Instant},
};

const VERSAO: u32 = 1;
/// Por quantos dias se guarda o detalhe por projeto e por esforço.
const DIAS: i64 = 400;
/// As horas só servem ao bloco de cinco horas e à semana.
const HORAS: f64 = 8. * 86400.;
const SEM_ESFORCO: &str = "sem registro";

fn zero(n: &u64) -> bool {
    *n == 0
}

/// Uma soma de tokens. `longo` é a parte que veio de pedidos de contexto longo, com outro preço.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Balde {
    #[serde(skip_serializing_if = "zero")]
    pub entrada: u64,
    #[serde(skip_serializing_if = "zero")]
    pub saida: u64,
    #[serde(skip_serializing_if = "zero")]
    pub raciocinio: u64,
    #[serde(skip_serializing_if = "zero")]
    pub cache_escrito: u64,
    #[serde(skip_serializing_if = "zero")]
    pub cache_lido: u64,
    #[serde(skip_serializing_if = "zero")]
    pub mensagens: u64,
    #[serde(rename = "cache5m", skip_serializing_if = "zero")]
    pub cinco: u64,
    #[serde(rename = "cache1h", skip_serializing_if = "zero")]
    pub hora: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longo: Option<Box<Balde>>,
    /// A primeira e a última resposta dentro da hora.
    #[serde(skip_serializing_if = "zero")]
    pub ini: u64,
    #[serde(skip_serializing_if = "zero")]
    pub fim: u64,
}

impl Balde {
    fn campos(&mut self) -> [&mut u64; 8] {
        [&mut self.entrada, &mut self.saida, &mut self.raciocinio, &mut self.cache_escrito, &mut self.cache_lido, &mut self.mensagens, &mut self.cinco, &mut self.hora]
    }

    fn mais(&mut self, o: &Balde) {
        let mut o = o.clone();
        for (a, b) in self.campos().into_iter().zip(o.campos()) {
            *a += *b;
        }
        if let Some(l) = o.longo {
            self.longo.get_or_insert_default().mais(&l);
        }
        if o.fim > 0 {
            self.ini = if self.ini == 0 { o.ini } else { self.ini.min(o.ini) };
            self.fim = self.fim.max(o.fim);
        }
    }

    /// O que cresceu desde `antes`, sem contar outra resposta.
    fn cresceu(&self, antes: &Balde) -> Option<Balde> {
        let (mut d, mut a) = (self.clone(), antes.clone());
        for (x, y) in d.campos().into_iter().zip(a.campos()) {
            *x = x.saturating_sub(*y);
        }
        (d.mensagens, d.longo) = (0, None);
        (d != Balde::default()).then_some(d)
    }

    /// Tudo o que passou pelo modelo.
    pub fn tokens(&self) -> u64 {
        self.entrada + self.saida + self.cache_escrito + self.cache_lido
    }
}

/// Uma resposta do modelo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Consumo {
    quando: f64,
    modelo: String,
    projeto: String,
    esforco: String,
    balde: Balde,
    longo: bool,
}

/// O último limite que o Codex disse ter.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limites {
    #[serde(rename = "ts")]
    pub lido: f64,
    pub plano: String,
    pub janelas: Vec<Limite>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limite {
    pub minutos: Option<u32>,
    pub usado: Option<f64>,
    pub zera: Option<f64>,
}

/// Uma pasta de login a medir. A chave é `claude:CONTA` ou `codex:CONTA`, com a conta vazia na
/// pasta de sempre.
#[derive(Clone, Debug, PartialEq)]
pub struct Fonte {
    pub programa: Programa,
    pub conta: String,
    pub pasta: PathBuf,
}

impl Fonte {
    pub fn chave(&self) -> String {
        format!("{}:{}", self.programa.id(), self.conta)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Medida {
    versao: u32,
    do_claude: BTreeMap<String, claude::Lido>,
    do_codex: BTreeMap<String, codex::Lido>,
    /// `chave|dia|modelo`, para sempre.
    dias: BTreeMap<String, Balde>,
    /// `chave|dia|projeto|modelo`.
    projetos: BTreeMap<String, Balde>,
    /// `chave|dia|modelo|esforço`.
    esforcos: BTreeMap<String, Balde>,
    /// `chave|hora|modelo`.
    horas: BTreeMap<String, Balde>,
    /// Tokens a cada cinco minutos, por chave.
    tempo: BTreeMap<String, BTreeMap<i64, u64>>,
    /// As leituras de limite do Codex. As do Claude quem guarda é o coletor.
    janelas: BTreeMap<String, Janelas>,
    pub limites: BTreeMap<String, Limites>,
    pub visto: BTreeMap<String, f64>,
}

/// O que se soube de um arquivo numa passada.
#[derive(Default)]
struct Achado {
    consumos: Vec<Consumo>,
    /// Limite lido e quando, na ordem do arquivo.
    limites: Vec<Limites>,
}

enum Estado {
    Claude(claude::Lido),
    Codex(codex::Lido),
}

struct Tarefa {
    chave: String,
    nome: String,
    caminho: PathBuf,
    mudou: f64,
    tamanho: u64,
    estado: Estado,
}

/// Lê as linhas inteiras a partir de `desde` e devolve até onde chegou. A que ainda está sendo
/// escrita fica para a próxima vez.
fn linhas(p: &Path, desde: u64, parar: &AtomicBool, mut cada: impl FnMut(&[u8])) -> u64 {
    let Ok(mut f) = File::open(p) else { return desde };
    if f.seek(SeekFrom::Start(desde)).is_err() {
        return desde;
    }
    let mut r = BufReader::with_capacity(1 << 20, f);
    let (mut b, mut fim) = (Vec::new(), desde);
    while !parar.load(Ordering::Relaxed) {
        b.clear();
        match r.read_until(b'\n', &mut b) {
            Ok(n) if b.last() == Some(&b'\n') => fim += n as u64,
            _ => break,
        }
        cada(&b);
        // Uma imagem numa linha só passa de dezenas de megas: a memória volta depois dela.
        b.shrink_to(8 << 20);
    }
    fim
}

fn dia(quando: f64) -> String {
    chrono::DateTime::from_timestamp(quando as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()).unwrap_or_default()
}

fn achar(pasta: &Path, em: &mut Vec<(PathBuf, f64, u64)>) {
    for e in fs::read_dir(pasta).into_iter().flatten().flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            achar(&e.path(), em);
        } else if e.path().extension().is_some_and(|x| x == "jsonl")
            && let Ok(m) = e.metadata()
        {
            em.push((e.path(), m.modified().map_or(0., super::conversas::segundos), m.len()));
        }
    }
}

impl Medida {
    fn arquivo() -> PathBuf {
        nossa().join("uso.json")
    }

    /// O que já foi medido. Na primeira vez continua de onde o Loom antigo parou.
    pub fn ler() -> Self {
        match fs::read(Self::arquivo()).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok()) {
            Some(m) if m.versao == VERSAO => m,
            _ => Self::do_antigo(),
        }
    }

    pub fn gravar(&self) -> anyhow::Result<()> {
        base::dados::gravar_ligeiro(&Self::arquivo(), &serde_json::to_vec(self)?)
    }

    fn do_antigo() -> Self {
        let abrir = |n: &str, versao: u64| fs::read(raiz().join(n)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(|v| v["versao"] == versao).unwrap_or(Value::Null);
        fn mapa<T: DeserializeOwned>(v: &Value) -> impl Iterator<Item = (&String, T)> {
            v.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k, T::deserialize(v).ok()?)))
        }
        let mut m = Self { versao: VERSAO, ..Default::default() };
        let v = abrir("uso-cache-v3.json", 6);
        let conta = |k: &str| if k == "__padrao__" { "claude:".to_owned() } else { format!("claude:{k}") };
        let trocar = |k: &str| k.split_once('|').map(|(c, r)| format!("{}|{r}", conta(c))).unwrap_or_default();
        for (de, para) in [(&["legado", "dias"][..], &mut m.dias), (&["projetos"], &mut m.projetos), (&["esforcos"], &mut m.esforcos), (&["horas"], &mut m.horas)] {
            for (k, b) in de.iter().flat_map(|de| mapa::<Balde>(&v[*de])) {
                para.entry(trocar(k)).or_default().mais(&b);
            }
        }
        for (k, n) in mapa::<u64>(&v["tempo"]) {
            if let Some((c, b)) = k.split_once('|').and_then(|(c, b)| Some((c, b.parse().ok()?))) {
                *m.tempo.entry(conta(c)).or_default().entry(b).or_default() += n;
            }
        }
        for (k, fim) in mapa::<u64>(&v["arquivos"]) {
            m.do_claude.insert(k.clone(), claude::Lido::do_antigo(fim, v["ultimos"][k].as_str(), &v["contadosUltimos"][k]));
        }
        m.visto.extend(mapa::<f64>(&v["vistoEm"]).map(|(k, q)| (conta(k), q)));
        for (k, l) in abrir("painel-uso.json", 1)["limites"].as_object().into_iter().flatten() {
            let j = |f: &str, min| Some(Limite { minutos: Some(min), usado: Some(l["faixas"][f]["usado"].as_f64()?), zera: super::coletor::instante(&l["faixas"][f]["zera"]) });
            let janelas = j("five_hour", 300).into_iter().chain(j("seven_day", 10080)).collect();
            m.limites.insert(k.replace(":padrao", ":"), Limites { lido: l["lido"].as_f64().unwrap_or(0.), plano: String::new(), janelas });
        }
        let v = abrir("uso-codex.json", 4);
        let tem = |c: &Value, n: &str| !c["arquivos"][n].is_null();
        for (id, c) in v["contas"].as_object().into_iter().flatten() {
            // A pasta de sempre que depois ganhou cadastro foi lida de novo na conta nova.
            if id == "padrao" && v["contas"].as_object().into_iter().flatten().any(|(o, x)| o != id && c["arquivos"].as_object().into_iter().flatten().any(|(n, _)| tem(x, n))) {
                continue;
            }
            let chave = if id == "padrao" { "codex:".to_owned() } else { format!("codex:{id}") };
            let trocar = |k: &str| k.split_once('|').map(|(_, r)| format!("{chave}|{r}")).unwrap_or_default();
            for (de, para) in [("dias", &mut m.dias), ("projetos", &mut m.projetos), ("esforcos", &mut m.esforcos), ("horas", &mut m.horas)] {
                for (k, b) in mapa::<Balde>(&c[de]) {
                    para.entry(trocar(k)).or_default().mais(&b);
                }
            }
            m.tempo.insert(chave.clone(), mapa::<u64>(&c["tempo"]).filter_map(|(k, n)| Some((k.parse().ok()?, n))).collect());
            m.janelas.insert(chave.clone(), mapa::<limite::Janela>(&c["janelas"]).map(|(k, j)| (k.clone(), j)).collect());
            m.do_codex.extend(mapa::<codex::Lido>(&c["arquivos"]).map(|(k, l)| (k.clone(), l)));
            if let Ok(l) = Limites::deserialize(&c["limites"]) {
                m.limites.insert(chave.clone(), l);
            }
            m.visto.insert(chave, c["vistoEm"].as_f64().unwrap_or(0.));
        }
        m
    }

    fn tarefas(&mut self, fontes: &[Fonte], agora: f64) -> Vec<Tarefa> {
        let mut v = Vec::new();
        for f in fontes {
            let chave = f.chave();
            let mut achados = Vec::new();
            match f.programa {
                Programa::Claude => achar(&f.pasta.join("projects"), &mut achados),
                Programa::Codex => {
                    achar(&f.pasta.join("sessions"), &mut achados);
                    achar(&f.pasta.join("archived_sessions"), &mut achados);
                    // A conversa arquivada muda de pasta com o mesmo nome, e não conta duas vezes.
                    let mut maiores: HashMap<_, (PathBuf, f64, u64)> = HashMap::new();
                    for a in achados.drain(..) {
                        let nome = a.0.file_name().unwrap_or_default().to_owned();
                        match maiores.get(&nome) {
                            Some(x) if x.2 >= a.2 => {}
                            _ => {
                                maiores.insert(nome, a);
                            }
                        }
                    }
                    achados.extend(maiores.into_values());
                }
            }
            for (caminho, mudou, tamanho) in achados {
                let (nome, estado) = match f.programa {
                    Programa::Claude => {
                        let nome = caminho.to_string_lossy().into_owned();
                        let l = self.do_claude.entry(nome.clone()).or_default();
                        if l.fim == tamanho {
                            l.assentar(agora - mudou);
                            continue;
                        }
                        (nome, Estado::Claude(l.clone()))
                    }
                    Programa::Codex => {
                        // Só o nome: a pasta de sempre pode ganhar cadastro e mudar de chave.
                        let nome = caminho.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        let l = self.do_codex.entry(nome.clone()).or_default();
                        if l.fim == tamanho && !l.falta_assentar(agora - mudou) {
                            continue;
                        }
                        (nome, Estado::Codex(l.clone()))
                    }
                };
                v.push(Tarefa { chave: chave.clone(), nome, caminho, mudou, tamanho, estado });
            }
        }
        // O mais novo primeiro: numa leitura longa, o dia de hoje sai certo logo.
        v.sort_by(|a, b| b.mudou.total_cmp(&a.mudou));
        v
    }

    /// Lê o que há de novo. Diz se algo mudou. `ao_andar` recebe quantos arquivos já foram e o total.
    pub fn passada(&mut self, fontes: &[Fonte], parar: &AtomicBool, mut ao_andar: impl FnMut(&Self, usize, usize)) -> bool {
        let agora = super::coletor::agora();
        let tarefas = self.tarefas(fontes, agora);
        if tarefas.is_empty() {
            return false;
        }
        let vez = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 6).min(tarefas.len());
        let mut gravado = Instant::now();
        std::thread::scope(|s| {
            let (manda, recebe) = sync_channel::<(usize, Estado, Achado)>(threads * 2);
            for _ in 0..threads {
                let (manda, vez, tarefas) = (manda.clone(), &vez, &tarefas);
                s.spawn(move || {
                    while !parar.load(Ordering::Relaxed)
                        && let i = vez.fetch_add(1, Ordering::Relaxed)
                        && let Some(t) = tarefas.get(i)
                    {
                        let calado = agora - t.mudou;
                        let (e, a) = match &t.estado {
                            Estado::Claude(l) => {
                                let (l, a) = l.clone().ler(&t.caminho, t.tamanho, calado, parar);
                                (Estado::Claude(l), a)
                            }
                            Estado::Codex(l) => {
                                let (l, a) = l.clone().ler(&t.caminho, t.tamanho, calado, parar);
                                (Estado::Codex(l), a)
                            }
                        };
                        if manda.send((i, e, a)).is_err() {
                            return;
                        }
                    }
                });
            }
            drop(manda);
            for (feitas, (i, e, a)) in recebe.into_iter().enumerate() {
                let t = &tarefas[i];
                self.juntar(&t.chave, a, agora);
                match e {
                    Estado::Claude(l) => drop(self.do_claude.insert(t.nome.clone(), l)),
                    Estado::Codex(l) => drop(self.do_codex.insert(t.nome.clone(), l)),
                }
                if gravado.elapsed() > Duration::from_secs(20) {
                    let _ = self.gravar();
                    gravado = Instant::now();
                }
                ao_andar(self, feitas + 1, tarefas.len());
            }
        });
        self.podar(agora);
        true
    }

    fn juntar(&mut self, chave: &str, a: Achado, agora: f64) {
        for c in a.consumos {
            let mut b = c.balde;
            if c.longo {
                b.longo = Some(Box::new(Balde { raciocinio: 0, cache_escrito: 0, mensagens: 0, longo: None, ..b.clone() }));
            }
            let dia = dia(c.quando);
            self.dias.entry(format!("{chave}|{dia}|{}", c.modelo)).or_default().mais(&b);
            self.projetos.entry(format!("{chave}|{dia}|{}|{}", c.projeto, c.modelo)).or_default().mais(&b);
            self.esforcos.entry(format!("{chave}|{dia}|{}|{}", c.modelo, c.esforco)).or_default().mais(&b);
            if b.tokens() > 0 {
                *self.tempo.entry(chave.into()).or_default().entry((c.quando / limite::PASSO) as i64).or_default() += b.tokens();
            }
            if c.quando > agora - HORAS {
                (b.ini, b.fim) = (c.quando as u64, c.quando as u64);
                self.horas.entry(format!("{chave}|{}|{}", c.quando as i64 / 3600 * 3600, c.modelo)).or_default().mais(&b);
            }
            let v = self.visto.entry(chave.into()).or_default();
            *v = v.max(c.quando);
        }
        for l in a.limites {
            let j = self.janelas.entry(chave.into()).or_default();
            for x in &l.janelas {
                if let (Some(min), Some(zera), Some(usado)) = (x.minutos, x.zera, x.usado) {
                    limite::registrar(j, min, zera, usado, l.lido, true);
                }
            }
            let atual = self.limites.entry(chave.into()).or_default();
            if l.lido > atual.lido {
                let plano = if l.plano.is_empty() { std::mem::take(&mut atual.plano) } else { l.plano };
                *atual = Limites { plano, ..l };
            }
        }
    }

    fn podar(&mut self, agora: f64) {
        let corte = dia(agora - DIAS as f64 * 86400.);
        for m in [&mut self.projetos, &mut self.esforcos] {
            m.retain(|k, _| k.split('|').nth(1).is_some_and(|d| d >= corte.as_str()));
        }
        self.horas.retain(|k, _| k.split('|').nth(1).and_then(|h| h.parse::<f64>().ok()).is_some_and(|h| h + 3600. > agora - HORAS));
        for t in self.tempo.values_mut() {
            *t = t.split_off(&(((agora - 60. * 86400.) / limite::PASSO) as i64));
        }
        for j in self.janelas.values_mut() {
            limite::podar(j, agora);
        }
    }

    /// Os modelos já vistos, para quem mostra poder dizer o que está sem preço.
    pub fn vazia(&self) -> bool {
        self.dias.is_empty()
    }
}
