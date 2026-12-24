//! O gasto de cada resposta do Claude Code.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Lido {
    pub fim: u64,
    /// A última resposta do arquivo. O resto dela pode chegar na próxima leitura.
    #[serde(skip_serializing_if = "Option::is_none")]
    ultima: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contada: Option<Consumo>,
    /// Até quando já se contou, para um arquivo reescrito não contar duas vezes.
    #[serde(skip_serializing_if = "Option::is_none")]
    ate: Option<f64>,
}

#[derive(Deserialize)]
struct Linha {
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default, rename = "requestId")]
    pedido: Option<String>,
    #[serde(default)]
    effort: Option<Value>,
    #[serde(default, rename = "perTurnEffort")]
    do_turno: Option<Value>,
    #[serde(default)]
    message: Option<Mensagem>,
}

#[derive(Deserialize)]
struct Mensagem {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<Uso>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Uso {
    input_tokens: Option<f64>,
    output_tokens: Option<f64>,
    cache_creation_input_tokens: Option<f64>,
    cache_read_input_tokens: Option<f64>,
    cache_creation: Option<Escrita>,
    output_tokens_details: Option<Detalhe>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Escrita {
    ephemeral_1h_input_tokens: Option<f64>,
    ephemeral_5m_input_tokens: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Detalhe {
    thinking_tokens: Option<f64>,
}

fn n(v: Option<f64>) -> u64 {
    v.map_or(0, |v| v.max(0.) as u64)
}

fn consumo(l: Linha, p: &Path) -> Option<Consumo> {
    let m = l.message?;
    let u = m.usage.filter(|_| m.role.as_deref() == Some("assistant"))?;
    let quando = chrono::DateTime::parse_from_rfc3339(l.timestamp.as_deref()?).ok()?.timestamp_millis() as f64 / 1000.;
    let escrito = n(u.cache_creation_input_tokens);
    let (cinco, hora) = match u.cache_creation {
        Some(e) if e.ephemeral_1h_input_tokens.or(e.ephemeral_5m_input_tokens).is_some() => (n(e.ephemeral_5m_input_tokens), n(e.ephemeral_1h_input_tokens)),
        _ => (escrito, 0),
    };
    let modelo = m.model.unwrap_or_else(|| "desconhecido".into());
    let balde = Balde {
        entrada: n(u.input_tokens),
        saida: n(u.output_tokens),
        raciocinio: n(u.output_tokens_details.and_then(|d| d.thinking_tokens)),
        cache_escrito: escrito,
        cache_lido: n(u.cache_read_input_tokens),
        mensagens: 1,
        cinco,
        hora,
        ..Default::default()
    };
    let nivel = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty());
    Some(Consumo {
        quando,
        longo: balde.entrada + balde.cache_escrito + balde.cache_lido > precos::limiar(&modelo),
        modelo,
        projeto: l.cwd.map(|c| c.trim().trim_end_matches(['/', '\\']).to_owned()).filter(|c| !c.is_empty()).unwrap_or_else(|| p.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned()),
        esforco: nivel(&l.effort).or_else(|| nivel(&l.do_turno)).unwrap_or_else(|| SEM_ESFORCO.into()),
        balde,
    })
}

impl Lido {
    pub fn do_antigo(fim: u64, ultima: Option<&str>, contada: &Value) -> Self {
        let c = &contada["consumo"];
        let contada = Balde::deserialize(c).ok().filter(|_| c["ts"].is_number()).map(|balde| Consumo {
            quando: c["ts"].as_f64().unwrap_or(0.),
            modelo: c["modelo"].as_str().unwrap_or("").into(),
            projeto: contada["projeto"].as_str().unwrap_or("").into(),
            esforco: contada["esforco"].as_str().unwrap_or(SEM_ESFORCO).into(),
            balde,
            longo: c["longo"] == true,
        });
        Self { fim, ultima: ultima.map(Into::into), contada, ate: None }
    }

    /// Uma hora calado: a última resposta está inteira no disco e a conta dela fecha.
    pub fn assentar(&mut self, calado: f64) {
        if calado > 3600. {
            self.contada = None;
        }
    }

    pub fn ler(mut self, p: &Path, tamanho: u64, calado: f64, parar: &AtomicBool) -> (Self, Achado) {
        let mut a = Achado::default();
        let mut pular = f64::MIN;
        if tamanho < self.fim {
            // Foi reescrito. Só o que é mais novo que o já contado entra de novo.
            let Some(ate) = self.ate else { return (Self { fim: tamanho, ..Default::default() }, a) };
            (self.fim, self.contada, pular) = (0, None, ate);
        }
        // Cada bloco da resposta vira uma linha com o mesmo id, e só a última traz a saída inteira:
        // a resposta conta uma vez, e cada linha seguinte soma só o que cresceu.
        let mut contadas: HashMap<String, Option<Consumo>> = HashMap::new();
        if let Some(u) = self.ultima.clone() {
            contadas.insert(u, self.contada.take());
        }
        let tem_uso = memchr::memmem::Finder::new(b"\"usage\"");
        let mut fim_de_quando = self.ate;
        let mut ultima = self.ultima.take();
        self.fim = linhas(p, self.fim, parar, |b| {
            if tem_uso.find(b).is_none() {
                return;
            }
            let Ok(l) = serde_json::from_slice::<Linha>(b) else { return };
            let id = match (l.message.as_ref().and_then(|m| m.id.as_deref()).filter(|t| !t.is_empty()), l.pedido.as_deref().filter(|t| !t.is_empty())) {
                (Some(a), Some(b)) => Some(format!("{a}|{b}")),
                (a, b) => a.or(b).map(str::to_owned),
            };
            let c = consumo(l, p).filter(|c| c.quando > pular);
            if let Some(id) = &id {
                ultima = Some(id.clone());
                if let Some(ja) = contadas.get_mut(id) {
                    if let (Some(ja), Some(c)) = (ja, &c)
                        && let Some(d) = c.balde.cresceu(&ja.balde)
                    {
                        ja.balde.mais(&d);
                        a.consumos.push(Consumo { balde: d, ..ja.clone() });
                    }
                    return;
                }
            }
            if let Some(c) = &c {
                fim_de_quando = Some(fim_de_quando.map_or(c.quando, |q| q.max(c.quando)));
                a.consumos.push(c.clone());
            }
            if let Some(id) = id {
                contadas.insert(id, c);
            }
        });
        self.ate = fim_de_quando;
        self.contada = ultima.as_ref().and_then(|u| contadas.remove(u)).flatten();
        self.ultima = ultima;
        self.assentar(calado);
        (self, a)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Write;

    #[test]
    fn cada_resposta_conta_uma_vez() {
        let p = std::env::temp_dir().join(format!("loom-uso-{}.jsonl", std::process::id()));
        let l = |id: &str, seg: u32, saida: u32| format!("{{\"type\":\"assistant\",\"cwd\":\"/p/loja/\",\"effort\":\"High\",\"requestId\":\"r\",\"timestamp\":\"2026-12-01T10:00:{seg:02}Z\",\"message\":{{\"id\":\"{id}\",\"role\":\"assistant\",\"model\":\"claude-opus-5\",\"usage\":{{\"input_tokens\":10,\"cache_read_input_tokens\":null,\"output_tokens\":{saida}}}}}}}\n");
        let parar = AtomicBool::new(false);
        fs::write(&p, l("a", 1, 4) + &l("a", 2, 50) + &l("b", 3, 7) + "{\"message\":{\"usage\":").unwrap();
        let tam = || fs::metadata(&p).unwrap().len();
        let soma = |a: &Achado| a.consumos.iter().fold(Balde::default(), |mut s, c| {
            s.mais(&c.balde);
            s
        });
        let (e, a) = Lido::default().ler(&p, tam(), 0., &parar);
        let s = soma(&a);
        assert_eq!((s.entrada, s.saida, s.mensagens), (20, 57, 2));
        assert_eq!((a.consumos[0].projeto.as_str(), a.consumos[0].esforco.as_str()), ("/p/loja", "high"));
        // O resto da última resposta chega na passada seguinte.
        let inteiro = fs::read_to_string(&p).unwrap().replace("{\"message\":{\"usage\":", "") + &l("b", 4, 90) + &l("c", 5, 1);
        fs::write(&p, &inteiro).unwrap();
        let (e, a) = e.ler(&p, tam(), 0., &parar);
        let s = soma(&a);
        assert_eq!((s.entrada, s.saida, s.mensagens), (10, 84, 1));
        let (e, a) = e.ler(&p, tam(), 0., &parar);
        assert!(a.consumos.is_empty());
        // Arquivo reescrito menor não conta de novo o que já contou.
        fs::File::create(&p).unwrap().write_all((l("c", 5, 1) + &l("d", 9, 3)).as_bytes()).unwrap();
        let (_, a) = e.ler(&p, tam(), 0., &parar);
        assert_eq!(soma(&a).saida, 3);
        fs::remove_file(&p).unwrap();
    }
}
