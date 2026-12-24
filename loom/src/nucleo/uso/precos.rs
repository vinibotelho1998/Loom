//! O preço por token de cada modelo, para dar ideia do que o uso daqui custaria pela API.
//!
//! A tabela é um recorte da do LiteLLM, licença MIT, Copyright (c) 2023 Berri AI. Um
//! `~/.loom/precos.json` da pessoa vale por cima, campo a campo.
use super::Balde;
use crate::nucleo::raiz::raiz;
use regex::Regex;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    sync::LazyLock,
};

type Campos = HashMap<String, f64>;

const ENTRADA: &str = "input_cost_per_token";
const SAIDA: &str = "output_cost_per_token";
const ESCRITA: &str = "cache_creation_input_token_cost";
const ESCRITA_1H: &str = "cache_creation_input_token_cost_above_1hr";
const LEITURA: &str = "cache_read_input_token_cost";
const FAIXAS: [&str; 2] = ["_above_200k_tokens", "_above_272k_tokens"];

pub struct Precos(HashMap<String, Campos>);

/// O preço de um modelo, e de qual versão ele veio quando a dele não está na tabela.
pub struct Preco<'a> {
    campos: &'a Campos,
    pub emprestado: Option<&'a str>,
}

fn modelos(b: &[u8]) -> HashMap<String, Campos> {
    let Ok(v) = serde_json::from_slice::<Value>(b) else { return HashMap::new() };
    let m = if v["modelos"].is_object() { &v["modelos"] } else { &v };
    m.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(n, c)| {
            let c: Campos = c.as_object()?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_f64().filter(|v| *v >= 0.)?))).collect();
            (!c.is_empty()).then(|| (n.trim().to_lowercase(), c))
        })
        .collect()
}

fn sem_enfeite(modelo: &str) -> String {
    static NUVEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:us|eu|apac|au|jp|global)\.)?(?:anthropic|openai)\.").unwrap());
    static VERSAO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-v\d+(?::\d+)?$").unwrap());
    let n = modelo.trim().to_lowercase();
    let n = n.split('[').next().unwrap_or("");
    let n = n.rsplit('/').next().unwrap_or(n);
    let n = NUVEM.replace(n, "");
    let n = n.split('@').next().unwrap_or("");
    VERSAO.replace(n, "").trim().to_owned()
}

/// O nome sem data, sem `[1m]` e sem o provedor na frente.
pub fn normalizar(modelo: &str) -> String {
    static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-(?:\d{8}|\d{4}-\d{2}-\d{2})$").unwrap());
    DATA.replace(&sem_enfeite(modelo), "").into_owned()
}

/// A partir de quantos tokens de entrada o pedido é de contexto longo.
pub fn limiar(modelo: &str) -> u64 {
    if normalizar(modelo).starts_with("claude") { 200_000 } else { 272_000 }
}

/// `gpt-6.1-sol` é da família `gpt sol`, versão 6.1.
fn familia(nome: &str) -> (Vec<&str>, Vec<u32>) {
    let (mut f, mut v) = (Vec::new(), Vec::new());
    for p in nome.split('-') {
        let n: Option<Vec<u32>> = p.split('.').map(|x| x.parse().ok()).collect();
        match n {
            Some(n) => v.extend(n),
            None => f.push(p),
        }
    }
    (f, v)
}

impl Precos {
    pub fn ler() -> Self {
        let mut t = modelos(include_bytes!("../../../recursos/dados/precos.json"));
        for (n, c) in fs::read(raiz().join("precos.json")).map(|b| modelos(&b)).unwrap_or_default() {
            t.entry(n).or_default().extend(c);
        }
        t.retain(|_, c| c.contains_key(ENTRADA) && c.contains_key(SAIDA));
        Self(t)
    }

    pub fn do_modelo(&self, modelo: &str) -> Option<Preco<'_>> {
        let n = normalizar(modelo);
        if let Some(c) = self.0.get(&n).or_else(|| self.0.get(&sem_enfeite(modelo))) {
            return Some(Preco { campos: c, emprestado: None });
        }
        // Modelo mais novo que a tabela: vale o da versão anterior mais próxima, e quem mostra avisa.
        let (f, v) = familia(&n);
        if f.len() < 2 || v.is_empty() {
            return None;
        }
        let mut irmaos: Vec<(Vec<u32>, &String)> = self.0.keys().filter(|k| normalizar(k) == **k).filter_map(|k| Some(familia(k)).filter(|x| x.0 == f && !x.1.is_empty()).map(|x| (x.1, k))).collect();
        irmaos.sort();
        let k = irmaos.iter().rev().find(|x| x.0 <= v).or(irmaos.first())?.1;
        Some(Preco { campos: &self.0[k], emprestado: Some(k) })
    }
}

impl Preco<'_> {
    pub fn custo(&self, b: &Balde) -> f64 {
        let faixa = FAIXAS.into_iter().find(|f| self.campos.keys().any(|c| c.ends_with(f)));
        let por = |ordem: &[&str], longo: bool| {
            ordem.iter().find_map(|c| faixa.filter(|_| longo).and_then(|f| self.campos.get(&format!("{c}{f}"))).or_else(|| self.campos.get(*c))).copied().unwrap_or(0.)
        };
        // Registro antigo não separa a escrita de cinco minutos da de uma hora.
        let cinco = if b.cinco + b.hora == 0 { b.cache_escrito } else { b.cinco };
        let zero = Balde::default();
        let l = b.longo.as_deref().unwrap_or(&zero);
        [(b.entrada, l.entrada, &[ENTRADA][..]), (b.saida, l.saida, &[SAIDA]), (cinco, l.cinco, &[ESCRITA, ENTRADA]), (b.hora, l.hora, &[ESCRITA_1H, ESCRITA, ENTRADA]), (b.cache_lido, l.cache_lido, &[LEITURA, ENTRADA])]
            .into_iter()
            .map(|(tudo, longo, ordem)| {
                let longo = longo.min(tudo);
                (tudo - longo) as f64 * por(ordem, false) + longo as f64 * por(ordem, true)
            })
            .sum()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_o_preco() {
        let p = Precos(modelos(include_bytes!("../../../recursos/dados/precos.json")));
        let de = |m: &str| p.do_modelo(m).map(|x| x.emprestado.map(str::to_owned));
        assert_eq!(de("claude-opus-4-5-20251101"), Some(None));
        assert_eq!(de("us.anthropic.claude-opus-5-v1:0"), Some(None));
        assert_eq!(de("claude-sonnet-5-5[1m]"), Some(None));
        assert_eq!(de("claude-fable-5-9"), Some(Some("claude-fable-5-1".into())));
        assert_eq!(de("gpt-6.3-astra"), Some(Some("gpt-6-astra".into())));
        assert_eq!(de("codex-auto-review"), None);
        assert_eq!(de("<synthetic>"), None);
        let b = Balde { entrada: 1_000_000, saida: 100_000, longo: Some(Box::new(Balde { entrada: 500_000, ..Default::default() })), ..Default::default() };
        let c = |t: &str| Precos(modelos(t.as_bytes())).do_modelo("x-y-1").unwrap().custo(&b);
        assert!((c(r#"{"x-y-1":{"input_cost_per_token":0.000001,"output_cost_per_token":0.00001,"input_cost_per_token_above_200k_tokens":0.000002}}"#) - 2.5).abs() < 1e-9);
        assert!((c(r#"{"x-y-1":{"input_cost_per_token":0.000001,"output_cost_per_token":0.00001}}"#) - 2.).abs() < 1e-9);
    }
}
