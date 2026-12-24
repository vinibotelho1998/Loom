//! Os limites do plano de cada conta ao longo do tempo: as leituras guardadas, o aviso antes de
//! acabar, e o que a conta gastou que este computador não explica.
//!
//! O percentual é da conta toda: soma outros aparelhos e a versão web. O que se afirma aqui sobre
//! o que veio de fora é sempre um piso, e sem base para medir não se afirma nada.
use super::raiz::raiz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
};

/// O tamanho de cada balde do uso daqui, em segundos.
pub const PASSO: f64 = 300.;
const DIAS: f64 = 60. * 86400.;
/// A mesma janela chega com o reinício variando alguns segundos de uma leitura para outra.
const TOLERANCIA: f64 = 120.;

/// Uma janela de limite, com a primeira e a última vez em que cada percentual foi visto.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Janela {
    pub min: u32,
    pub zera: f64,
    #[serde(default)]
    pub leituras: BTreeMap<String, (f64, f64)>,
}

pub type Janelas = BTreeMap<String, Janela>;

impl Janela {
    fn abertura(&self) -> f64 {
        self.zera - self.min as f64 * 60.
    }

    fn pontos(&self) -> Vec<(f64, f64, f64)> {
        let mut v: Vec<_> = self.leituras.iter().filter_map(|(p, (a, b))| Some((p.parse::<f64>().ok()?, *a, *b))).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }
}

fn achar(j: &mut Janelas, min: u32, zera: f64) -> &mut Janela {
    let chave = j.iter().find(|(_, x)| x.min == min && (x.zera - zera).abs() <= TOLERANCIA).map_or_else(|| format!("{min}|{}", (zera / 60.).round() as i64), |(c, _)| c.clone());
    j.entry(chave).or_insert_with(|| Janela { min, zera: (zera * 10.).round() / 10., leituras: BTreeMap::new() })
}

/// Anota um percentual visto. Diz se algo mudou. Quem grava a cada leitura só acompanha a primeira
/// vez, para não reescrever o arquivo à toa.
pub fn registrar(j: &mut Janelas, min: u32, zera: f64, usado: f64, quando: f64, acompanha: bool) -> bool {
    if min == 0 || !zera.is_finite() || !(0. ..=200.).contains(&usado) {
        return false;
    }
    let l = &mut achar(j, min, zera).leituras;
    let chave = format!("{}", (usado * 10.).round() / 10.);
    let quando = (quando * 10.).round() / 10.;
    match l.get_mut(&chave) {
        None => {
            l.insert(chave, (quando, quando));
            true
        }
        Some(p) => {
            let novo = (p.0.min(quando), if acompanha { p.1.max(quando) } else { p.1 });
            let mudou = novo != *p;
            *p = novo;
            mudou
        }
    }
}

pub fn podar(j: &mut Janelas, agora: f64) {
    j.retain(|_, x| x.zera > agora - DIAS);
}

pub fn juntar(de: impl IntoIterator<Item = Janelas>) -> Janelas {
    let mut todas = Janelas::new();
    for x in de.into_iter().flat_map(Janelas::into_values) {
        let alvo = achar(&mut todas, x.min, x.zera);
        for (p, (a, b)) in x.leituras {
            alvo.leituras.entry(p).and_modify(|v| *v = (v.0.min(a), v.1.max(b))).or_insert((a, b));
        }
    }
    todas
}

fn arquivo(conta: &str) -> Option<PathBuf> {
    super::contas::id_de_conversa(conta).then(|| raiz().join("leituras-limite").join(format!("{conta}.json")))
}

fn ler(conta: &str) -> Janelas {
    let Some(v) = arquivo(conta).and_then(|p| fs::read(p).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return Janelas::new() };
    v["janelas"].as_object().into_iter().flatten().filter_map(|(c, j)| Some((c.clone(), serde_json::from_value(j.clone()).ok()?))).collect()
}

/// Chamada pelo coletor. Só grava quando um percentual aparece pela primeira vez.
pub fn guardar_leituras(conta: &str, faixas: &Map<String, Value>, agora: f64) {
    let Some(arq) = arquivo(conta) else { return };
    let mut j = ler(conta);
    let mut mudou = false;
    for (nome, min) in [("five_hour", 300), ("seven_day", 10080)] {
        if let Some(f) = faixas.get(nome)
            && let (Some(usado), Some(zera)) = (f["usado"].as_f64(), f["zera"].as_f64())
        {
            mudou |= registrar(&mut j, min, zera, usado, agora, false);
        }
    }
    if mudou {
        podar(&mut j, agora);
        let _ = base::dados::gravar_ligeiro(&arq, json!({"versao": 1, "janelas": j}).to_string().as_bytes());
    }
}

pub fn leituras(contas: &[&str]) -> Janelas {
    juntar(contas.iter().map(|c| ler(c)))
}

// ---- o que veio de fora ----

/// O uso deste computador por balde de cinco minutos, somado para responder qualquer trecho.
#[derive(Debug)]
pub struct LinhaDoTempo {
    baldes: Vec<i64>,
    somas: Vec<u64>,
}

impl LinhaDoTempo {
    pub fn nova(baldes: &BTreeMap<i64, u64>) -> Self {
        let mut soma = 0;
        let mut somas = vec![0];
        somas.extend(baldes.values().map(|t| {
            soma += t;
            soma
        }));
        Self { baldes: baldes.keys().copied().collect(), somas }
    }

    /// O balde da ponta entra inteiro: isso só aumenta o que o uso daqui explica.
    fn entre(&self, de: f64, ate: f64) -> u64 {
        let a = self.baldes.partition_point(|b| *b < (de / PASSO).floor() as i64);
        let b = self.baldes.partition_point(|b| *b <= (ate / PASSO).floor() as i64);
        self.somas[b.max(a)] - self.somas[a]
    }
}

/// Cada subida do percentual, com o trecho em que ela aconteceu. `apertado` é o Codex, que anota a
/// última vez em que viu cada valor, e por isso o trecho é mais curto.
fn subidas(j: &Janela, apertado: bool) -> Vec<(f64, f64, f64)> {
    let mut p = j.pontos();
    // Só a sessão de cinco horas do Claude começa do zero numa hora conhecida; no Codex, todas.
    if (apertado || j.min == 300) && p.first().is_none_or(|p| p.0 > 0.) {
        p.insert(0, (0., j.abertura(), j.abertura()));
    }
    p.windows(2)
        .map(|w| {
            let de = if apertado { w[0].2 } else { w[0].1 };
            (de.min(w[1].1), w[1].1, w[1].0 - w[0].0)
        })
        .collect()
}

/// A menor quantidade de tokens por ponto já vista em trabalho contínuo. A menor de todas faz o
/// uso daqui explicar mais, e portanto afirmar menos sobre o que veio de fora.
fn proporcao(todas: &Janelas, linha: &LinhaDoTempo, min: u32, apertado: bool) -> Option<f64> {
    const CONTINUO: f64 = 900.;
    const PONTOS: f64 = 5.;
    todas
        .values()
        .filter(|j| j.min == min)
        .filter_map(|j| {
            let (mut pontos, mut tokens) = (0., 0.);
            for (de, ate, delta) in subidas(j, apertado) {
                let aqui = linha.entre(de, ate);
                if ate - de <= CONTINUO && aqui > 0 {
                    pontos += delta;
                    tokens += aqui as f64;
                }
            }
            (pontos >= PONTOS).then(|| tokens / pontos)
        })
        .min_by(f64::total_cmp)
}

/// Quantos pontos desta janela, pelo menos, foram gastos em outro lugar.
pub fn de_fora(j: &Janela, todas: &Janelas, linha: &LinhaDoTempo, apertado: bool) -> Option<f64> {
    const FOLGA: f64 = 0.5;
    const ARREDONDAMENTO: f64 = 1.;
    let cabe = proporcao(todas, linha, j.min, apertado)? * FOLGA;
    let total: f64 = subidas(j, apertado).into_iter().map(|(de, ate, delta)| (delta - ARREDONDAMENTO - linha.entre(de, ate) as f64 / cabe).max(0.)).sum();
    let final_ = j.pontos().last().map_or(0., |p| p.0);
    Some((total.min(final_) * 10.).round() / 10.)
}

// ---- o aviso ----

/// O uso de uma janela agora, para decidir se avisa.
#[derive(Clone, Debug, PartialEq)]
pub struct Medida {
    /// `claude:CONTA:five_hour`, como o Loom antigo guarda.
    pub chave: String,
    pub ferramenta: String,
    pub conta: String,
    pub janela: &'static str,
    pub usado: f64,
    pub zera: f64,
}

pub fn contagem(segundos: f64) -> String {
    let t = ((segundos / 60.).ceil() as i64).max(1);
    let (d, h, m) = (t / 1440, t / 60 % 24, t % 60);
    match (d, h, m) {
        (0, 0, _) => format!("{t} min"),
        (0, h, 0) => format!("{h} h"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, 0, _) => format!("{d} d"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Visto {
    zera: Option<f64>,
    degrau: u32,
}

/// O que merece aviso agora: uma vez por degrau e por janela.
pub fn avisar(medidas: &[Medida], agora: f64) -> Vec<(String, String)> {
    let arq = raiz().join("avisos-limite.json");
    let antes: Map<String, Value> = fs::read(&arq).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let vistos: HashMap<String, Visto> = antes.into_iter().filter_map(|(c, v)| Some((c, serde_json::from_value(v).ok()?))).collect();
    let (avisos, novos) = novos_avisos(medidas, &vistos, agora);
    if novos != vistos {
        let ordenados: BTreeMap<_, _> = novos.iter().collect();
        let _ = serde_json::to_vec(&ordenados).map(|b| base::dados::gravar_ligeiro(&arq, &b));
    }
    avisos
}

fn novos_avisos(medidas: &[Medida], vistos: &HashMap<String, Visto>, agora: f64) -> (Vec<(String, String)>, HashMap<String, Visto>) {
    let mut v: HashMap<String, Visto> = vistos.iter().filter(|(_, x)| x.zera.is_none_or(|z| z == 0. || z > agora)).map(|(c, x)| (c.clone(), x.clone())).collect();
    let mut avisos = Vec::new();
    for m in medidas {
        // O número de uma janela que já renovou não vale mais.
        if m.zera > 0. && m.zera <= agora {
            continue;
        }
        let Some(degrau) = [95, 85].into_iter().find(|d| m.usado >= *d as f64) else { continue };
        let zera = (m.zera > 0.).then_some(m.zera);
        let mesma = |a: Option<f64>| match (a, zera) {
            (Some(a), Some(b)) => (a - b).abs() <= TOLERANCIA,
            (a, b) => a.is_none() && b.is_none(),
        };
        if v.get(&m.chave).is_some_and(|x| mesma(x.zera) && x.degrau >= degrau) {
            continue;
        }
        v.insert(m.chave.clone(), Visto { zera, degrau });
        let usado = m.usado.round();
        let mut texto = format!("{}, {} em {usado}%.", m.conta, m.janela);
        if m.zera > agora {
            texto.push_str(&format!(" Renova em {}.", contagem(m.zera - agora)));
        }
        avisos.push((format!("{}: limite em {usado}%", m.ferramenta), texto));
    }
    (avisos, v)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn avisa_uma_vez_por_degrau() {
        let m = |usado, zera| Medida { chave: "claude:a:five_hour".into(), ferramenta: "Claude".into(), conta: "Pessoal".into(), janela: "sessão de 5 horas", usado, zera };
        let (a, v) = novos_avisos(&[m(86., 4600.)], &HashMap::new(), 1000.);
        assert_eq!(a, [("Claude: limite em 86%".into(), "Pessoal, sessão de 5 horas em 86%. Renova em 1 h.".into())]);
        assert!(novos_avisos(&[m(90., 4610.)], &v, 1100.).0.is_empty(), "o reinício variou uns segundos");
        let (a, v) = novos_avisos(&[m(96., 4600.)], &v, 1200.);
        assert_eq!(a.len(), 1);
        assert!(novos_avisos(&[m(99., 4600.)], &v, 1300.).0.is_empty());
        assert!(novos_avisos(&[m(99., 4600.)], &v, 5000.).0.is_empty(), "janela que já renovou");
        assert_eq!(novos_avisos(&[m(85., 22600.)], &v, 5000.).0.len(), 1);
        assert_eq!((contagem(1.), contagem(3660.), contagem(90000.)), ("1 min".into(), "1 h 1 min".into(), "1 d 1 h".into()));
    }

    #[test]
    fn o_que_veio_de_fora_e_um_piso() {
        let (abre, zera) = (0., 18000.);
        let mut j = Janelas::new();
        let mut baldes = BTreeMap::new();
        // Trabalho contínuo aqui: 1000 tokens por ponto.
        for p in 1..=10u32 {
            let t = abre + p as f64 * 300.;
            assert!(registrar(&mut j, 300, zera, p as f64, t, true));
            baldes.insert((t / PASSO) as i64 - 1, 1000);
        }
        // E de repente mais vinte pontos sem nada rodando aqui.
        registrar(&mut j, 300, zera + 40., 30., 9000., true);
        assert_eq!(j.len(), 1, "o reinício que varia é a mesma janela");
        let l = LinhaDoTempo::nova(&baldes);
        let fora = de_fora(j.values().next().unwrap(), &j, &l, true).unwrap();
        assert!((15. ..=20.).contains(&fora), "{fora}");
        // Sem base para medir, nada se afirma.
        let mut outra = Janelas::new();
        registrar(&mut outra, 300, zera, 50., 100., true);
        assert_eq!(de_fora(outra.values().next().unwrap(), &outra, &LinhaDoTempo::nova(&BTreeMap::new()), true), None);
    }
}
