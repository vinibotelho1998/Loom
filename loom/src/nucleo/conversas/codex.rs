//! As conversas do Codex, em `sessions/ANO/MÊS/DIA/rollout-*.jsonl`. A primeira linha diz quem é,
//! o resto é a conversa.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

const CABECA: u64 = 256 * 1024;
const PERGUNTAS: [&str; 4] = ["request_user_input", "request_user_input_async", "ask_user", "request_permissions"];

#[derive(Clone, Default, Debug)]
struct Quem {
    id: String,
    pasta: String,
    ramo: String,
    inicio: f64,
    /// Subagente e revisor têm arquivo próprio e não são conversa de ninguém.
    sub: bool,
    de_terminal: bool,
    primeira: String,
    modelo: String,
    /// Já se leu tudo o que o começo tem a dizer.
    completa: bool,
}

#[derive(Clone, Default, Debug)]
struct Lida {
    ponta: Ponta,
    ferramenta: String,
    alvo: String,
    modelo: String,
    esforco: String,
    contexto: Option<f64>,
    quando: Option<f64>,
    conversou: bool,
}

#[derive(Default)]
pub(super) struct Memoria {
    quem: HashMap<PathBuf, (u64, Quem)>,
    lidas: HashMap<PathBuf, (f64, u64, Lida)>,
    nomes: HashMap<PathBuf, (u64, HashMap<String, String>)>,
}

fn evento(x: &Value) -> &str {
    if x["type"] == "event_msg" { x["payload"]["type"].as_str().unwrap_or("") } else { "" }
}

fn item(x: &Value) -> &str {
    if x["type"] == "response_item" { x["payload"]["type"].as_str().unwrap_or("") } else { "" }
}

fn e_sub(m: &Value) -> bool {
    m["source"].is_object() || !matches!(m["thread_source"].as_str(), None | Some("user"))
}

/// O que a pessoa escreveu. O contexto do ambiente e o AGENTS.md chegam como fala dela e não são.
pub(super) fn fala(x: &Value) -> Option<String> {
    let c = &x["payload"];
    let t = match (evento(x), item(x)) {
        ("user_message", _) => c["message"].as_str().unwrap_or("").to_owned(),
        ("item_completed", _) if c["item"]["type"] == "UserMessage" => texto_dos_blocos(&c["item"]["content"]),
        (_, "message") if c["role"] == "user" => texto_dos_blocos(&c["content"]),
        _ => return None,
    };
    let t = t.trim();
    (!t.is_empty() && !t.starts_with('<') && !t.starts_with("# AGENTS.md")).then(|| t.to_owned())
}

fn comando(v: &Value) -> String {
    match v {
        Value::Array(p) => {
            let p: Vec<&str> = p.iter().filter_map(Value::as_str).collect();
            match p[..] {
                [_, .., c, linha] if ["-lc", "-c", "-command", "/c"].iter().any(|x| c.eq_ignore_ascii_case(x)) => linha.into(),
                _ => p.join(" "),
            }
        }
        Value::String(t) => t.clone(),
        _ => String::new(),
    }
}

fn chamada(c: &Value) -> (String, String) {
    static NO_PATCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\*\*\* (?:Add|Update|Delete) File: (.+)$").unwrap());
    static NO_EXEC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bcmd\s*:\s*("(?:[^"\\]|\\.)*")"#).unwrap());
    let tipo = c["type"].as_str().unwrap_or("");
    if tipo == "local_shell_call" {
        return ("shell".into(), primeira_linha(&comando(&c["action"]["command"]), 90));
    }
    let nome = c["name"].as_str().unwrap_or("").to_owned();
    let bruto = if tipo == "custom_tool_call" { &c["input"] } else { &c["arguments"] };
    let texto = bruto.as_str().unwrap_or("");
    let a: Value = if bruto.is_object() { bruto.clone() } else { serde_json::from_str(texto).unwrap_or(Value::Null) };
    let alvo = if nome == "apply_patch" {
        NO_PATCH.captures(a["input"].as_str().unwrap_or(texto)).map_or(String::new(), |m| ultimo_nome(&m[1]))
    } else if nome == "exec" && tipo == "custom_tool_call" {
        NO_EXEC.captures(texto).and_then(|m| serde_json::from_str::<String>(&m[1]).ok()).map_or(String::new(), |t| primeira_linha(&t, 90))
    } else if !a["command"].is_null() || !a["cmd"].is_null() {
        primeira_linha(&comando(if a["command"].is_null() { &a["cmd"] } else { &a["command"] }), 90)
    } else if PERGUNTAS.contains(&nome.as_str()) {
        let q = &a["questions"][0];
        primeira_linha(q["title"].as_str().or(q["question"].as_str()).unwrap_or(""), 90)
    } else if let Some(p) = a["path"].as_str().or(a["file_path"].as_str()) {
        ultimo_nome(p)
    } else {
        primeira_linha(a["task_name"].as_str().unwrap_or(""), 60)
    };
    (nome, alvo)
}

fn ponta(r: &[Value]) -> (Ponta, String, String) {
    // O último turno começou e não terminou? O arquivo antigo não diz.
    let aberto = r.iter().rev().find_map(|x| match evento(x) {
        "task_started" | "turn_started" => Some(true),
        "task_complete" | "turn_complete" | "turn_aborted" => Some(false),
        _ => None,
    });
    let so = |p| (p, String::new(), String::new());
    let mut respondidas: HashSet<&str> = HashSet::new();
    let mut viu_saida = false;
    for x in r.iter().rev() {
        let c = &x["payload"];
        let chave = c["call_id"].as_str().unwrap_or("");
        match item(x) {
            "function_call_output" | "custom_tool_call_output" => {
                respondidas.insert(chave);
                viu_saida = true;
                continue;
            }
            "function_call" | "custom_tool_call" | "local_shell_call" => {
                if respondidas.contains(chave) {
                    continue;
                }
                let (nome, alvo) = chamada(c);
                return (if PERGUNTAS.contains(&nome.as_str()) { Ponta::Pergunta } else { Ponta::Rodando }, nome, alvo);
            }
            _ => {}
        }
        if viu_saida {
            return so(Ponta::Pensando);
        }
        let e = evento(x);
        if e.ends_with("_approval_request") {
            let nome = if e.starts_with("exec") { "exec" } else if e.contains("patch") { "apply_patch" } else { e };
            return (Ponta::Permissao, nome.into(), primeira_linha(&comando(&c["command"]), 90));
        }
        match e {
            "request_user_input" | "request_permissions" => return so(Ponta::Pergunta),
            "task_complete" | "turn_complete" | "turn_aborted" => return so(Ponta::Respondeu),
            "task_started" | "turn_started" | "agent_reasoning" | "agent_reasoning_raw_content" => return so(Ponta::Pensando),
            _ => {}
        }
        if e == "agent_message" || item(x) == "message" && c["role"] == "assistant" {
            return so(match c["phase"].as_str() {
                Some("commentary") => Ponta::Pensando,
                Some("final_answer") => Ponta::Respondeu,
                _ if aberto == Some(true) => Ponta::Pensando,
                _ => Ponta::Respondeu,
            });
        }
        if item(x) == "reasoning" || e != "item_completed" && fala(x).is_some() {
            return so(Ponta::Pensando);
        }
    }
    so(if viu_saida { Ponta::Pensando } else { Ponta::Nada })
}

fn modelo(x: &Value) -> Option<(&str, &str)> {
    let c = &x["payload"];
    let de = if x["type"] == "turn_context" { c } else if evento(x) == "thread_settings_applied" { &c["thread_settings"] } else { return None };
    let esforco = de["effort"].as_str().or(de["reasoning_effort"].as_str()).unwrap_or("");
    Some((de["model"].as_str()?, esforco))
}

fn contexto(x: &Value) -> Option<f64> {
    if evento(x) != "token_count" {
        return None;
    }
    let i = &x["payload"]["info"];
    let (total, teto) = (i["last_token_usage"]["total_tokens"].as_f64()?, i["model_context_window"].as_f64().filter(|t| *t > 0.)?);
    Some((total.min(teto) * 1000. / teto).round() / 10.)
}

/// Troca de ajuste e contagem de tokens são gravadas fora do turno: não dizem a idade da conversa.
fn conta_para_a_idade(x: &Value) -> bool {
    !matches!(x["type"].as_str().unwrap_or(""), "session_meta" | "turn_context" | "world_state" | "token_usage_record" | "inter_agent_communication_metadata") && !matches!(evento(x), "token_count" | "thread_settings_applied")
}

fn quem(p: &Path, tamanho: u64) -> Quem {
    // Quase todos os arquivos são de subagente: a primeira linha já diz, sem ler o resto.
    let mut primeira = Vec::new();
    let Ok(f) = File::open(p) else { return Quem::default() };
    let _ = std::io::BufRead::read_until(&mut std::io::BufReader::new(f).take(4 << 20), b'\n', &mut primeira);
    let Some(x) = objetos(&primeira).into_iter().next().filter(|x| x["type"] == "session_meta") else { return Quem { completa: tamanho > CABECA, ..Default::default() } };
    let m = &x["payload"];
    let t = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let mut q = Quem {
        id: if m["id"].is_string() { t(&m["id"]) } else { t(&m["session_id"]) },
        pasta: t(&m["cwd"]).trim_start_matches(r"\\?\").to_owned(),
        ramo: t(&m["git"]["branch"]),
        inicio: hora(&m["timestamp"]).or_else(|| hora(&x["timestamp"])).unwrap_or(0.),
        sub: e_sub(m),
        de_terminal: matches!(m["source"].as_str(), Some("cli" | "exec")),
        ..Default::default()
    };
    if !q.sub {
        for x in cabeca(p, CABECA.max(primeira.len() as u64 + CABECA / 4)) {
            if q.primeira.is_empty() {
                q.primeira = fala(&x).map(|t| curto(&numa_linha(&t), TITULO)).unwrap_or_default();
            }
            if q.modelo.is_empty() {
                q.modelo = modelo(&x).map_or(String::new(), |m| m.0.into());
            }
        }
    }
    q.completa = q.sub || !q.primeira.is_empty() || tamanho > CABECA;
    q
}

/// Numa conversa longa o último modelo está longe do fim. Procura pelos bytes, e só a linha achada
/// é entendida.
fn modelo_de_longe(p: &Path, tamanho: u64) -> Option<(String, String)> {
    static MARCA: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r#""type": ?"(?:turn_context|thread_settings_applied)""#).unwrap());
    let mut janela = CAUDA * 4;
    loop {
        let de = tamanho.saturating_sub(janela);
        let mut f = File::open(p).ok()?;
        f.seek(SeekFrom::Start(de)).ok()?;
        let mut b = Vec::new();
        f.take(tamanho - de).read_to_end(&mut b).ok()?;
        if let Some(m) = MARCA.find_iter(&b).last() {
            let ini = b[..m.start()].iter().rposition(|x| *x == b'\n').map(|i| i + 1);
            if ini.is_some() || de == 0 {
                let ini = ini.unwrap_or(0);
                let fim = b[ini..].iter().position(|x| *x == b'\n').map_or(b.len(), |i| ini + i);
                let x = objetos(&b[ini..fim]).into_iter().next()?;
                return modelo(&x).map(|(m, e)| (m.into(), e.into()));
            }
        }
        if de == 0 || janela >= CAUDA_MAXIMA {
            return None;
        }
        janela *= 4;
    }
}

fn ler(a: &Arquivo, antes: Option<Lida>) -> Lida {
    let r = cauda_que_serve(&a.caminho, a.tamanho, |r| ponta(r).0 != Ponta::Nada);
    let antes = antes.unwrap_or_default();
    let (p, ferramenta, alvo) = ponta(&r);
    let m = r.iter().rev().find_map(modelo).map(|(m, e)| (m.to_owned(), e.to_owned()));
    let m = m.or_else(|| (!antes.modelo.is_empty()).then(|| (antes.modelo.clone(), antes.esforco.clone()))).or_else(|| if a.tamanho > CAUDA { modelo_de_longe(&a.caminho, a.tamanho) } else { None });
    let (modelo, esforco) = m.unwrap_or_default();
    Lida {
        conversou: antes.conversou || p != Ponta::Nada || r.iter().any(|x| fala(x).is_some()),
        ponta: p,
        ferramenta,
        alvo,
        modelo,
        esforco,
        contexto: r.iter().rev().find_map(contexto).or(antes.contexto),
        quando: r.iter().rev().filter(|x| conta_para_a_idade(x)).find_map(|x| hora(&x["timestamp"])).or(antes.quando),
    }
}

pub(super) fn nomes(casa: &Path, memoria: &mut HashMap<PathBuf, (u64, HashMap<String, String>)>) -> HashMap<String, String> {
    let p = casa.join("session_index.jsonl");
    let Ok(n) = fs::metadata(&p).map(|m| m.len()) else { return HashMap::new() };
    if let Some((t, v)) = memoria.get(&p)
        && *t == n
    {
        return v.clone();
    }
    let v: HashMap<String, String> = fs::read(&p).map(|b| objetos(&b)).unwrap_or_default().iter().filter_map(|x| Some((x["id"].as_str()?.to_owned(), x["thread_name"].as_str().map(str::trim).filter(|t| !t.is_empty())?.to_owned()))).collect();
    memoria.insert(p, (n, v.clone()));
    v
}

impl Memoria {
    pub fn listar(&mut self, pastas: &[(String, PathBuf)], agora: f64) -> Vec<Conversa> {
        let mut v = Vec::new();
        let (mut quem_vivos, mut lidas_vivas) = (HashMap::new(), HashMap::new());
        for (conta, casa) in pastas {
            let mut achados = Vec::new();
            arquivos(&casa.join("sessions"), 3, agora - VIVA, &mut achados);
            if achados.is_empty() {
                continue;
            }
            let nomes = nomes(casa, &mut self.nomes);
            for a in achados {
                let q = match self.quem.remove(&a.caminho) {
                    // Arquivo que diminuiu foi reescrito.
                    Some((t, q)) if t == a.tamanho || t < a.tamanho && q.completa => q,
                    _ => quem(&a.caminho, a.tamanho),
                };
                if !q.sub && !q.id.is_empty() && !q.pasta.is_empty() {
                    let l = match self.lidas.remove(&a.caminho) {
                        Some((m, t, l)) if (m, t) == (a.mudou, a.tamanho) => l,
                        outra => ler(&a, outra.map(|o| o.2)),
                    };
                    if l.conversou || !q.primeira.is_empty() {
                        let quando = l.quando.unwrap_or(a.mudou);
                        let idade = (agora - quando).max(0.);
                        v.push(Conversa {
                            programa: Programa::Codex,
                            conta: conta.clone(),
                            titulo: nomes.get(&q.id).cloned().unwrap_or_else(|| q.primeira.clone()),
                            id: q.id.clone(),
                            pasta: q.pasta.clone(),
                            ramo: q.ramo.clone(),
                            fase: decidir(l.ponta, idade),
                            no_meio: matches!(l.ponta, Ponta::Rodando | Ponta::Pensando),
                            ferramenta: l.ferramenta.clone(),
                            alvo: l.alvo.clone(),
                            modelo: if l.modelo.is_empty() { q.modelo.clone() } else { l.modelo.clone() },
                            esforco: l.esforco.clone(),
                            contexto: l.contexto,
                            quando,
                            inicio: q.inicio,
                            de_terminal: q.de_terminal,
                            arquivo: a.caminho.clone(),
                            aba: None,
                        });
                    }
                    lidas_vivas.insert(a.caminho.clone(), (a.mudou, a.tamanho, l));
                }
                quem_vivos.insert(a.caminho, (a.tamanho, q));
            }
        }
        self.quem = quem_vivos;
        self.lidas = lidas_vivas;
        v
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn ev(t: &str) -> Value {
        json!({"type": "event_msg", "payload": {"type": t}})
    }
    fn it(p: Value) -> Value {
        json!({"type": "response_item", "payload": p})
    }

    #[test]
    fn a_ponta_diz_o_que_acontece() {
        let chama = |id: &str, nome: &str, a: &str| it(json!({"type": "function_call", "call_id": id, "name": nome, "arguments": a}));
        let volta = |id: &str| it(json!({"type": "function_call_output", "call_id": id}));
        let diz = |fase: Value| it(json!({"type": "message", "role": "assistant", "phase": fase, "content": [{"type": "output_text", "text": "x"}]}));
        for (r, p) in [
            (vec![ev("task_started")], Ponta::Pensando),
            (vec![ev("task_started"), chama("1", "shell", "{}")], Ponta::Rodando),
            (vec![chama("1", "shell", "{}"), volta("1")], Ponta::Pensando),
            (vec![chama("1", "a", "{}"), chama("2", "b", "{}"), volta("2")], Ponta::Rodando),
            (vec![chama("1", "request_user_input", "{}")], Ponta::Pergunta),
            (vec![ev("exec_approval_request")], Ponta::Permissao),
            (vec![diz("commentary".into())], Ponta::Pensando),
            (vec![diz("final_answer".into()), ev("token_count")], Ponta::Respondeu),
            (vec![ev("task_started"), diz(Value::Null)], Ponta::Pensando),
            (vec![diz(Value::Null)], Ponta::Respondeu),
            (vec![ev("task_complete")], Ponta::Respondeu),
            (vec![ev("turn_aborted")], Ponta::Respondeu),
            (vec![ev("token_count")], Ponta::Nada),
        ] {
            assert_eq!(ponta(&r).0, p, "{r:?}");
        }
        assert_eq!(chamada(&json!({"type": "function_call", "name": "shell", "arguments": "{\"command\":[\"bash\",\"-lc\",\"cargo test\"]}"})).1, "cargo test");
        assert_eq!(chamada(&json!({"type": "custom_tool_call", "name": "apply_patch", "input": "*** Begin Patch\n*** Update File: a/b.rs\n"})).1, "b.rs");
        assert_eq!(chamada(&json!({"type": "custom_tool_call", "name": "exec", "input": "await tools.exec({cmd: \"ls \\\"a\\\"\"})"})).1, "ls \"a\"");
    }

    #[test]
    fn casa_com_a_aba_certa() {
        let c = |id: &str, inicio: f64| Conversa { programa: Programa::Codex, id: id.into(), pasta: "/p".into(), inicio, de_terminal: true, ..Default::default() };
        let a = |aba, aberta, conversa: &str| AbaViva { aba, pastas: vec!["/p".into()], aberta, conversa: conversa.into(), ocupada: true, ..Default::default() };
        let mut v = vec![c("velha", 50.), c("nova", 200.), c("retomada", 10.), Conversa { de_terminal: false, ..c("do-aplicativo", 300.) }];
        casar(&mut v, &[], &[a(1, 100., ""), a(2, 190., ""), a(3, 195., "retomada")]);
        assert_eq!(v.iter().map(|c| c.aba).collect::<Vec<_>>(), [None, Some(2), Some(3), None]);
        // Shell parado no prompt não tem conversa.
        let mut v = vec![c("nova", 200.)];
        casar(&mut v, &[], &[AbaViva { ocupada: false, ..a(1, 100., "") }]);
        assert_eq!(v[0].aba, None);
    }
}
