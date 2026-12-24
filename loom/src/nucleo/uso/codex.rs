//! O gasto de cada resposta do Codex, e o limite do plano que ele mesmo anota.
//!
//! O arquivo novo traz um registro por resposta. O antigo só traz o total da conversa, e o gasto
//! de cada resposta é a diferença entre dois totais seguidos.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Totais {
    #[serde(rename = "input_tokens", deserialize_with = "numero")]
    entrada: u64,
    #[serde(rename = "cached_input_tokens", deserialize_with = "numero")]
    lido: u64,
    #[serde(rename = "cache_write_input_tokens", deserialize_with = "numero")]
    escrito: u64,
    #[serde(rename = "output_tokens", deserialize_with = "numero")]
    saida: u64,
    #[serde(rename = "reasoning_output_tokens", deserialize_with = "numero")]
    raciocinio: u64,
}

fn numero<'d, D: serde::Deserializer<'d>>(d: D) -> Result<u64, D::Error> {
    Ok(Value::deserialize(d)?.as_f64().map_or(0, |v| v.max(0.) as u64))
}

impl Totais {
    fn campos(self) -> [u64; 5] {
        [self.entrada, self.lido, self.escrito, self.saida, self.raciocinio]
    }
    fn com(self, o: Self, f: fn(u64, u64) -> u64) -> Self {
        let [entrada, lido, escrito, saida, raciocinio] = std::array::from_fn(|i| f(self.campos()[i], o.campos()[i]));
        Self { entrada, lido, escrito, saida, raciocinio }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Pendente {
    ts: f64,
    modelo: String,
    #[serde(default)]
    esforco: Option<String>,
    #[serde(flatten)]
    totais: Totais,
}

/// Os nomes são os do Loom antigo, para continuar de onde ele parou.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Lido {
    pub fim: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    cwd: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    modelo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    esforco: Option<String>,
    /// O modelo e o esforço de cada turno: a resposta pode chegar numa passada depois do turno.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    turnos: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    esforcos_dos_turnos: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    modo: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pendente: Vec<Pendente>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<Totais>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ultimo: Option<String>,
}

/// Depois disso o arquivo não ganha mais registro, e o que veio dos totais passa a valer. Antes,
/// o total às vezes chega um instante antes do registro da mesma resposta, e contaria duas vezes.
const QUIETO: f64 = 600.;
const TURNOS: usize = 64;

fn consumo(t: Totais, quando: f64, modelo: &str, projeto: &str, esforco: Option<&str>) -> Option<Consumo> {
    if t.entrada + t.saida == 0 {
        return None;
    }
    // Na OpenAI a entrada já inclui o que veio do cache, e a saída já inclui o raciocínio.
    let lido = t.lido.min(t.entrada);
    let escrito = t.escrito.min(t.entrada - lido);
    let modelo = if modelo.is_empty() { "desconhecido" } else { modelo };
    Some(Consumo {
        quando,
        modelo: modelo.into(),
        projeto: if projeto.is_empty() { "desconhecido".into() } else { projeto.into() },
        esforco: esforco.unwrap_or(SEM_ESFORCO).into(),
        balde: Balde { entrada: t.entrada - lido - escrito, saida: t.saida, raciocinio: t.raciocinio, cache_escrito: escrito, cache_lido: lido, mensagens: 1, cinco: escrito, ..Default::default() },
        longo: t.entrada > precos::limiar(modelo),
    })
}

fn limites(v: &Value, quando: f64) -> Option<Limites> {
    if !v.is_object() || !matches!(v["limit_id"].as_str(), None | Some("codex")) {
        return None;
    }
    let janelas = ["primary", "secondary"]
        .into_iter()
        .map(|l| &v[l])
        .filter(|j| j.is_object())
        .map(|j| Limite {
            minutos: j["window_minutes"].as_u64().map(|m| m as u32).filter(|m| *m > 0),
            usado: j["used_percent"].as_f64(),
            // Versão antiga dizia quanto faltava, e não quando.
            zera: j["resets_at"].as_f64().or_else(|| Some(quando + j["resets_in_seconds"].as_f64()?)),
        })
        .filter(|j| j.usado.is_some() || j.zera.is_some())
        .collect();
    Some(Limites { lido: quando, plano: v["plan_type"].as_str().unwrap_or("").into(), janelas })
}

impl Lido {
    pub fn falta_assentar(&self, calado: f64) -> bool {
        calado > QUIETO && !self.pendente.is_empty()
    }

    fn assentar(&mut self, a: &mut Achado) {
        for p in self.pendente.drain(..) {
            a.consumos.extend(consumo(p.totais, p.ts, &p.modelo, &self.cwd, p.esforco.as_deref()));
        }
        self.modo = Some("contagem".into());
    }

    pub fn ler(mut self, p: &Path, tamanho: u64, calado: f64, parar: &AtomicBool) -> (Self, Achado) {
        let mut a = Achado::default();
        if tamanho < self.fim {
            // Reescrito: o que já foi contado não volta a contar, e dali em diante segue.
            self.fim = tamanho;
            return (self, a);
        }
        let mut vistos: HashSet<String> = self.ultimo.iter().cloned().collect();
        let marcas = regex::bytes::Regex::new("token_usage_record|token_count|turn_context|session_meta").unwrap();
        let fim = linhas(p, self.fim, parar, |b| {
            // O tipo vem no começo da linha; o resto é conversa, e não precisa ser entendido.
            if marcas.is_match(&b[..b.len().min(256)])
                && let Ok(v) = serde_json::from_slice::<Value>(b)
            {
                self.linha(&v, &mut vistos, &mut a);
            }
        });
        self.fim = fim;
        if fim == tamanho && self.falta_assentar(calado) {
            self.assentar(&mut a);
        }
        if calado > 86400. {
            // Turno de ontem não recebe mais resposta.
            self.turnos.clear();
            self.esforcos_dos_turnos.clear();
        }
        (self, a)
    }

    fn linha(&mut self, v: &Value, vistos: &mut HashSet<String>, a: &mut Achado) {
        let c = &v["payload"];
        let tipo = v["type"].as_str().unwrap_or("");
        let quando = super::super::conversas::hora(&v["timestamp"]);
        if matches!(tipo, "session_meta" | "turn_context")
            && let Some(p) = c["cwd"].as_str().map(|p| p.trim().trim_end_matches(['/', '\\'])).filter(|p| !p.is_empty())
        {
            self.cwd = p.trim_start_matches(r"\\?\").into();
        }
        let turno = c["turn_id"].as_str().unwrap_or("");
        match tipo {
            "turn_context" => {
                let guardar = |m: &mut BTreeMap<String, String>, valor: &str| {
                    if !turno.is_empty() {
                        m.insert(turno.into(), valor.into());
                        // Os ids de turno crescem com o tempo: o primeiro é o mais velho.
                        while m.len() > TURNOS {
                            m.pop_first();
                        }
                    }
                };
                if let Some(e) = c["effort"].as_str().map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()) {
                    guardar(&mut self.esforcos_dos_turnos, &e);
                    self.esforco = Some(e);
                }
                if let Some(m) = c["model"].as_str().filter(|m| !m.is_empty()) {
                    guardar(&mut self.turnos, m);
                    self.modelo = m.into();
                }
            }
            "token_usage_record" => {
                let uso = Totais::deserialize(&c["usage"]).unwrap_or_default();
                if self.modo.as_deref() != Some("registro") {
                    // O total que anunciou esta mesma resposta um instante antes não conta.
                    if self.pendente.last().is_some_and(|p| uso.entrada + uso.saida > 0 && p.totais.entrada + p.totais.saida == uso.entrada + uso.saida) {
                        self.pendente.pop();
                    }
                    self.assentar(a);
                }
                self.modo = Some("registro".into());
                if let Some(id) = c["response_id"].as_str().filter(|i| !i.is_empty()) {
                    if !vistos.insert(id.into()) {
                        return;
                    }
                    self.ultimo = Some(id.into());
                }
                let modelo = self.turnos.get(turno).unwrap_or(&self.modelo);
                let esforco = self.esforcos_dos_turnos.get(turno).or(self.esforco.as_ref());
                a.consumos.extend(quando.and_then(|q| consumo(uso, q, modelo, &self.cwd, esforco.map(String::as_str))));
            }
            "event_msg" if c["type"] == "token_count" => {
                let Some(quando) = quando else { return };
                a.limites.extend(limites(&c["rate_limits"], quando));
                let info = &c["info"];
                if self.modo.as_deref() == Some("registro") || !info["total_token_usage"].is_object() {
                    return;
                }
                let atual = Totais::deserialize(&info["total_token_usage"]).unwrap_or_default();
                // Conversa que nasce de outra abre com o total herdado, que já contou na de origem:
                // o primeiro total só vale pelo que a última resposta gastou.
                let antes = self.total.or_else(|| {
                    let u = Totais::deserialize(&info["last_token_usage"]).ok().filter(|_| info["last_token_usage"].is_object())?;
                    Some(atual.com(u, |a, u| a - u.min(a)))
                });
                let diminuiu = antes.is_some_and(|t| atual.campos().iter().zip(t.campos()).any(|(a, t)| *a < t));
                let delta = match antes {
                    Some(t) if !diminuiu => atual.com(t, |a, t| a - t),
                    _ => atual,
                };
                self.total = Some(atual);
                if delta != Totais::default() && self.pendente.len() < 5000 {
                    self.pendente.push(Pendente { ts: quando, modelo: self.modelo.clone(), esforco: self.esforco.clone(), totais: delta });
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn rodar(linhas: &[Value], calado: f64) -> (Lido, Achado) {
        let p = std::env::temp_dir().join(format!("loom-uso-codex-{}-{calado}-{}.jsonl", std::process::id(), linhas.len()));
        let t: String = linhas.iter().map(|l| format!("{l}\n")).collect();
        fs::write(&p, &t).unwrap();
        let r = Lido::default().ler(&p, t.len() as u64, calado, &AtomicBool::new(false));
        fs::remove_file(&p).unwrap();
        r
    }
    fn total(n: u64, ultimo: u64) -> Value {
        json!({"timestamp": "2026-12-01T10:00:00Z", "type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage": {"input_tokens": n, "cached_input_tokens": n / 2, "output_tokens": 10}, "last_token_usage": {"input_tokens": ultimo, "cached_input_tokens": ultimo / 2, "output_tokens": 10}}, "rate_limits": {"primary": {"used_percent": 12.0, "window_minutes": 300, "resets_at": 1796130000}, "plan_type": "pro"}}})
    }
    fn registro(id: &str, n: u64) -> Value {
        json!({"timestamp": "2026-12-01T10:00:01Z", "type": "token_usage_record", "payload": {"response_id": id, "turn_id": "t", "usage": {"input_tokens": n, "output_tokens": 10}}})
    }

    #[test]
    fn totais_e_registros() {
        let meta = json!({"type": "session_meta", "payload": {"cwd": "/p/loja"}});
        let turno = json!({"type": "turn_context", "payload": {"turn_id": "t", "model": "gpt-5.5", "effort": "High"}});
        let somar = |a: &Achado| a.consumos.iter().map(|c| c.balde.tokens()).collect::<Vec<_>>();
        // Herdou 900 de outra conversa: só os 100 da última resposta contam, e depois a diferença.
        let v = [meta.clone(), turno.clone(), total(1000, 100), total(1000, 100), total(1200, 200)];
        let (e, a) = rodar(&v, 0.);
        assert!(a.consumos.is_empty() && e.pendente.len() == 2, "ainda pode vir registro");
        assert_eq!((a.limites.len(), a.limites[0].plano.as_str(), a.limites[0].janelas[0].usado), (3, "pro", Some(12.)));
        let (e, a) = rodar(&v, 700.);
        assert!(e.pendente.is_empty());
        assert_eq!(somar(&a), [110, 200]);
        assert_eq!((a.consumos[0].modelo.as_str(), a.consumos[0].esforco.as_str(), a.consumos[0].projeto.as_str()), ("gpt-5.5", "high", "/p/loja"));
        // Com registro, o total que o anunciou não conta, nem o registro repetido.
        let (_, a) = rodar(&[meta, turno, total(1000, 100), registro("a", 100), total(1100, 100), registro("a", 100), registro("b", 50)], 700.);
        assert_eq!(somar(&a), [110, 60]);
    }
}
