//! As conversas do Claude Code, uma por arquivo em `projects/PASTA/ID.jsonl`.
use super::*;

#[derive(Clone, Default, Debug)]
pub(super) struct Lida {
    pub ponta: Ponta,
    pub ferramenta: String,
    pub alvo: String,
    pub modelo: String,
    pub quando: Option<f64>,
    pub pasta: String,
    pub ramo: String,
    pub titulo: String,
    pub primeira: String,
    pub conversou: bool,
}

#[derive(Default)]
pub(super) struct Memoria(HashMap<PathBuf, (f64, u64, Lida)>);

/// Ferramentas que param tudo para perguntar.
const PERGUNTAS: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
/// O Esc no meio da resposta e a saída de um comando local devolvem a vez para a pessoa.
const DEVOLVEM: [&str; 3] = ["[Request interrupted by user", "<local-command-stdout>", "<local-command-stderr>"];

fn alvo(nome: &str, e: &Value) -> String {
    let (campo, teto) = match nome {
        "Bash" | "PowerShell" => ("command", 90),
        "Read" | "Edit" | "Write" | "NotebookEdit" => return e["file_path"].as_str().or(e["notebook_path"].as_str()).map(ultimo_nome).unwrap_or_default(),
        "Glob" | "Grep" => ("pattern", 60),
        "Task" | "Agent" => ("description", 70),
        "WebFetch" => ("url", 70),
        "WebSearch" => ("query", 70),
        "Skill" => ("skill", 60),
        _ => return String::new(),
    };
    primeira_linha(e[campo].as_str().unwrap_or(""), teto)
}

fn blocos(m: &Value) -> &[Value] {
    m["content"].as_array().map_or(&[], |v| v)
}

/// A linha da ponta é só um pedaço de uma resposta que ainda está saindo: o Claude grava cada
/// bloco assim que ele fecha.
fn continua(m: &Value) -> bool {
    match m.get("stop_reason") {
        None => false,
        Some(Value::Null) => true,
        Some(f) => f == "tool_use" || f == "end_turn" && !blocos(m).is_empty() && blocos(m).iter().all(|b| b["type"] == "thinking" || b["type"] == "redacted_thinking"),
    }
}

pub(super) fn ponta(r: &[Value]) -> Lida {
    let mut l = Lida::default();
    for x in r.iter().rev().filter(|x| x["type"] == "assistant" || x["type"] == "user") {
        let m = &x["message"];
        l.quando = hora(&x["timestamp"]);
        if !m.is_object() {
            continue;
        }
        if x["type"] == "assistant" {
            l.modelo = m["model"].as_str().unwrap_or("").into();
            if let Some(u) = blocos(m).iter().rev().find(|b| b["type"] == "tool_use") {
                l.ferramenta = u["name"].as_str().unwrap_or("").into();
                l.alvo = alvo(&l.ferramenta, &u["input"]);
                l.ponta = if PERGUNTAS.contains(&l.ferramenta.as_str()) { Ponta::Pergunta } else { Ponta::Rodando };
            } else {
                l.ponta = if continua(m) { Ponta::Pensando } else { Ponta::Respondeu };
            }
        } else {
            let t = texto_dos_blocos(&m["content"]);
            l.ponta = if DEVOLVEM.iter().any(|d| t.trim_start().starts_with(d)) { Ponta::Respondeu } else { Ponta::Pensando };
        }
        break;
    }
    if l.modelo.is_empty() {
        l.modelo = r.iter().rev().filter(|x| x["type"] == "assistant").find_map(|x| x["message"]["model"].as_str()).filter(|m| !m.starts_with('<')).unwrap_or("").into();
    }
    l
}

fn de_servico(p: &str) -> bool {
    p.split(['/', '\\']).any(|p| [".claude", ".loom", ".codex", ".gemini"].iter().any(|s| p.eq_ignore_ascii_case(s)))
}

/// A pasta em que a conversa mais trabalhou. A última pode ser só uma passada por outro lugar.
pub(super) fn onde(r: &[Value]) -> (String, String) {
    let mut contagem: Vec<(&str, usize, &str)> = Vec::new();
    for x in r {
        let Some(c) = x["cwd"].as_str().filter(|c| !c.is_empty() && !de_servico(c)) else { continue };
        let ramo = x["gitBranch"].as_str().unwrap_or("");
        match contagem.iter_mut().find(|v| v.0 == c) {
            Some(v) => {
                v.1 += 1;
                if !ramo.is_empty() {
                    v.2 = ramo;
                }
            }
            None => contagem.push((c, 1, ramo)),
        }
    }
    // No empate vale a que apareceu primeiro.
    let mut melhor: Option<&(&str, usize, &str)> = None;
    for v in &contagem {
        if melhor.is_none_or(|m| v.1 > m.1) {
            melhor = Some(v);
        }
    }
    if let Some(m) = melhor {
        return (m.0.into(), m.2.into());
    }
    r.iter().rev().find(|x| x["cwd"].is_string()).map(|x| (x["cwd"].as_str().unwrap_or("").into(), x["gitBranch"].as_str().unwrap_or("").into())).unwrap_or_default()
}

pub(super) fn titulo(r: &[Value]) -> String {
    r.iter().rev().find_map(|x| x["aiTitle"].as_str().filter(|t| x["type"] == "ai-title" && !t.trim().is_empty())).unwrap_or("").trim().into()
}

/// O que a pessoa disse, ou nada quando a linha é do sistema ou de um comando.
pub(super) fn fala(x: &Value) -> Option<String> {
    if x["type"] != "user" || x["isMeta"] == true || blocos(&x["message"]).iter().any(|b| b["type"] == "tool_result") {
        return None;
    }
    Some(texto_dos_blocos(&x["message"]["content"])).filter(|t| !t.trim_start().is_empty() && !t.trim_start().starts_with(['<', '/']))
}

pub(super) fn primeira_fala(r: &[Value]) -> String {
    r.iter().find_map(fala).map(|t| curto(&numa_linha(&t), TITULO)).unwrap_or_default()
}

fn ler(a: &Arquivo) -> Lida {
    let r = cauda_que_serve(&a.caminho, a.tamanho, |r| !r.is_empty());
    let mut l = ponta(&r);
    (l.pasta, l.ramo) = onde(&r);
    l.titulo = titulo(&r);
    l.primeira = if a.tamanho > CAUDA { primeira_fala(&cabeca(&a.caminho, 64 * 1024)) } else { primeira_fala(&r) };
    l.conversou = a.tamanho > CAUDA || r.iter().any(|x| x["type"] == "assistant");
    l
}

/// Com um subagente trabalhando, a conversa de cima fica calada e só o arquivo dele cresce.
fn subagentes(p: &Path) -> Option<f64> {
    fs::read_dir(p.with_extension("").join("subagents")).ok()?.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")).filter_map(|e| Some(segundos(e.metadata().ok()?.modified().ok()?))).max_by(f64::total_cmp)
}

impl Memoria {
    pub fn listar(&mut self, pastas: &[(String, PathBuf)], leituras: &[Leitura], agora: f64) -> Vec<Conversa> {
        let mut v: Vec<Conversa> = Vec::new();
        let mut vivas = HashMap::new();
        for (conta, casa) in pastas {
            let mut achados = Vec::new();
            for e in fs::read_dir(casa.join("projects")).into_iter().flatten().flatten() {
                arquivos(&e.path(), 0, agora - VIVA, &mut achados);
            }
            for a in achados {
                let l = match self.0.remove(&a.caminho) {
                    Some((q, t, l)) if (q, t) == (a.mudou, a.tamanho) => l,
                    _ => ler(&a),
                };
                let id = a.caminho.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if l.conversou && !l.pasta.is_empty() {
                    let marca = leituras.iter().find(|x| x.conversa == id);
                    // O título e o modo também são gravados no arquivo: só a última fala diz a idade.
                    let mut quando = l.quando.unwrap_or(a.mudou);
                    if l.ponta == Ponta::Rodando && matches!(l.ferramenta.as_str(), "Agent" | "Task")
                        && let Some(s) = subagentes(&a.caminho)
                    {
                        quando = quando.max(s);
                    }
                    let mut p = l.ponta;
                    if p == Ponta::Rodando && marca.and_then(|m| m.aviso.as_ref()).is_some_and(|(q, _)| *q >= a.mudou) {
                        p = Ponta::Permissao;
                    }
                    let da_marca = |f: fn(&Leitura) -> &str| marca.map(f).filter(|t| !t.is_empty()).map(str::to_owned);
                    let nova = Conversa {
                        programa: Programa::Claude,
                        conta: conta.clone(),
                        titulo: da_marca(|m| &m.titulo).or_else(|| Some(l.titulo.clone()).filter(|t| !t.is_empty())).unwrap_or_else(|| l.primeira.clone()),
                        pasta: l.pasta.clone(),
                        ramo: l.ramo.clone(),
                        fase: decidir(p, (agora - quando).max(0.)),
                        no_meio: matches!(l.ponta, Ponta::Rodando | Ponta::Pensando),
                        ferramenta: l.ferramenta.clone(),
                        alvo: l.alvo.clone(),
                        modelo: da_marca(|m| &m.modelo).unwrap_or_else(|| nome_do_modelo(&l.modelo)),
                        esforco: da_marca(|m| &m.esforco).unwrap_or_default(),
                        contexto: marca.and_then(|m| m.contexto),
                        quando,
                        de_terminal: true,
                        arquivo: a.caminho.clone(),
                        id,
                        ..Default::default()
                    };
                    // A mesma conversa retomada em outra pasta aparece uma vez, com a parte mais nova.
                    match v.iter_mut().find(|c| c.id == nova.id && c.conta == nova.conta) {
                        Some(c) if c.quando < nova.quando => *c = nova,
                        Some(_) => {}
                        None => v.push(nova),
                    }
                }
                vivas.insert(a.caminho, (a.mudou, a.tamanho, l));
            }
        }
        self.0 = vivas;
        v
    }
}

/// `claude-opus-4-5-20251101` vira `Opus 4.5`.
pub fn nome_do_modelo(id: &str) -> String {
    let Some(r) = id.strip_prefix("claude-") else { return id.into() };
    let r = r.split('[').next().unwrap_or(r);
    let partes: Vec<&str> = r.split('-').filter(|p| p.len() < 8).collect();
    let numeros: Vec<&str> = partes.iter().filter(|p| p.bytes().all(|b| b.is_ascii_digit())).copied().collect();
    let nome: Vec<String> = partes
        .iter()
        .filter(|p| !p.bytes().all(|b| b.is_ascii_digit()))
        .map(|p| {
            let mut c = p.chars();
            c.next().map(|l| l.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect();
    [nome.join(" "), numeros.join(".")].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    fn resposta(blocos: Value, fim: Value) -> Value {
        json!({"type": "assistant", "timestamp": "2026-12-01T10:00:00Z", "cwd": "/p/a", "message": {"model": "claude-opus-5-6", "content": blocos, "stop_reason": fim}})
    }

    #[test]
    fn a_ponta_diz_o_que_acontece() {
        let texto = json!([{"type": "text", "text": "pronto"}]);
        let usa = |n: &str, e: Value| json!([{"type": "tool_use", "name": n, "input": e}]);
        let volta = json!({"type": "user", "message": {"content": [{"type": "tool_result"}]}});
        let diz = |t: &str| json!({"type": "user", "message": {"content": t}});
        for (r, p) in [
            (vec![resposta(texto.clone(), "end_turn".into())], Ponta::Respondeu),
            (vec![resposta(texto.clone(), Value::Null)], Ponta::Pensando),
            (vec![resposta(texto.clone(), "tool_use".into())], Ponta::Pensando),
            (vec![resposta(json!([{"type": "thinking"}]), "end_turn".into())], Ponta::Pensando),
            (vec![resposta(usa("Bash", json!({"command": "ls -la\nx"})), "tool_use".into())], Ponta::Rodando),
            (vec![resposta(usa("AskUserQuestion", json!({})), "tool_use".into())], Ponta::Pergunta),
            (vec![resposta(usa("Bash", json!({})), "tool_use".into()), volta.clone()], Ponta::Pensando),
            (vec![resposta(texto.clone(), "end_turn".into()), diz("faz mais")], Ponta::Pensando),
            (vec![diz("faz"), diz("[Request interrupted by user for tool use]")], Ponta::Respondeu),
            (vec![diz("/model"), diz("<local-command-stdout>ok")], Ponta::Respondeu),
            (vec![json!({"type": "ai-title", "aiTitle": "x"})], Ponta::Nada),
        ] {
            assert_eq!(ponta(&r).ponta, p, "{r:?}");
        }
        let l = ponta(&[resposta(usa("Bash", json!({"command": "ls -la\nx"})), "tool_use".into())]);
        assert_eq!((l.ferramenta.as_str(), l.alvo.as_str()), ("Bash", "ls -la"));
        let l = ponta(&[resposta(usa("Edit", json!({"file_path": "C:\\a\\b.rs"})), "tool_use".into())]);
        assert_eq!(l.alvo, "b.rs");
    }

    #[test]
    fn nomes_e_pastas() {
        assert_eq!(nome_do_modelo("claude-opus-4-5-20251101"), "Opus 4.5");
        assert_eq!(nome_do_modelo("claude-3-5-haiku-20241022"), "Haiku 3.5");
        assert_eq!(nome_do_modelo("claude-sonnet-5-6[1m]"), "Sonnet 5.6");
        assert_eq!(nome_do_modelo("gpt-5.4"), "gpt-5.4");
        let r = |c: &str| json!({"type": "user", "cwd": c, "gitBranch": "main", "message": {"content": "oi\n tudo"}});
        assert_eq!(onde(&[r("/a"), r("/a"), r("/home/x/.claude/m"), r("/home/x/.claude/m"), r("/home/x/.claude/m")]), ("/a".into(), "main".into()));
        assert_eq!(primeira_fala(&[json!({"type": "user", "message": {"content": "<system>"}}), r("/a")]), "oi tudo");
    }
}
