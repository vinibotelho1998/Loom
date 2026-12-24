//! As conversas dos últimos dias, para achar, espiar e retomar.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Antiga {
    pub programa: Programa,
    pub conta: String,
    pub id: String,
    pub titulo: String,
    pub pasta: String,
    pub quando: f64,
    pub arquivo: PathBuf,
    pub tamanho: u64,
}

#[derive(Default)]
pub struct Historia {
    lidas: HashMap<PathBuf, (f64, u64, Option<Antiga>)>,
}

fn do_claude(a: &Arquivo) -> Option<Antiga> {
    const CABECA: u64 = 64 * 1024;
    let mut r = cabeca(&a.caminho, CABECA);
    let comeco = r.len();
    if a.tamanho > CABECA {
        r.extend(cauda(&a.caminho, a.tamanho, 32 * 1024));
    }
    if a.tamanho <= CABECA && !r.iter().any(|x| x["type"] == "assistant") {
        return None;
    }
    let resumo = r.iter().find_map(|x| x["summary"].as_str().filter(|t| x["type"] == "summary" && !t.is_empty())).unwrap_or("").to_owned();
    let titulo = [claude::titulo(&r), resumo, claude::primeira_fala(&r[..comeco])].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
    Some(Antiga { programa: Programa::Claude, id: a.caminho.file_stem()?.to_string_lossy().into_owned(), titulo, pasta: claude::onde(&r).0, ..Default::default() })
}

fn do_codex(a: &Arquivo, nomes: &HashMap<String, String>) -> Option<Antiga> {
    let mut primeira = Vec::new();
    std::io::BufRead::read_until(&mut std::io::BufReader::new(File::open(&a.caminho).ok()?).take(4 << 20), b'\n', &mut primeira).ok()?;
    let x = objetos(&primeira).into_iter().next().filter(|x| x["type"] == "session_meta")?;
    let m = &x["payload"];
    if m["source"].is_object() || !matches!(m["thread_source"].as_str(), None | Some("user")) {
        return None;
    }
    let id = m["id"].as_str().or(m["session_id"].as_str())?.to_owned();
    let r = cabeca(&a.caminho, primeira.len() as u64 + 128 * 1024);
    let dito = r.iter().find_map(codex::fala).map(|t| curto(&numa_linha(&t), TITULO))?;
    Some(Antiga { programa: Programa::Codex, titulo: nomes.get(&id).cloned().unwrap_or(dito), id, pasta: m["cwd"].as_str().unwrap_or("").trim_start_matches(r"\\?\").into(), ..Default::default() })
}

impl Historia {
    /// Da mais nova para a mais velha.
    pub fn listar(&mut self, contas: &Contas, dias: f64) -> Vec<Antiga> {
        const TETO: usize = 1000;
        let desde = agora() - dias * 86400.;
        let mut fila: Vec<(Programa, String, Arquivo)> = Vec::new();
        let mut todos_os_nomes = HashMap::new();
        for p in [Programa::Claude, Programa::Codex] {
            for (conta, casa) in pastas(contas, p) {
                let mut achados = Vec::new();
                match p {
                    Programa::Claude => arquivos(&casa.join("projects"), 1, desde, &mut achados),
                    Programa::Codex => {
                        arquivos(&casa.join("sessions"), 3, desde, &mut achados);
                        todos_os_nomes.extend(codex::nomes(&casa, &mut HashMap::new()));
                    }
                }
                fila.extend(achados.into_iter().map(|a| (p, conta.clone(), a)));
            }
        }
        let velhas = std::mem::take(&mut self.lidas);
        let vez = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
        // São centenas de arquivos: cada um é lido em paralelo, e só o que mudou.
        let partes: Vec<Vec<(PathBuf, f64, u64, Option<Antiga>)>> = std::thread::scope(|s| {
            let ler = || {
                let mut v = Vec::new();
                while let Some((p, conta, a)) = fila.get(vez.fetch_add(1, Ordering::Relaxed)) {
                    let x = match velhas.get(&a.caminho) {
                        Some((m, t, x)) if (*m, *t) == (a.mudou, a.tamanho) => x.clone(),
                        _ => match p {
                            Programa::Claude => do_claude(a),
                            Programa::Codex => do_codex(a, &todos_os_nomes),
                        }
                        .filter(|x| !x.pasta.is_empty())
                        .map(|x| Antiga { conta: conta.clone(), quando: a.mudou, arquivo: a.caminho.clone(), tamanho: a.tamanho, ..x }),
                    };
                    v.push((a.caminho.clone(), a.mudou, a.tamanho, x));
                }
                v
            };
            let t: Vec<_> = (0..threads).map(|_| s.spawn(ler)).collect();
            t.into_iter().map(|t| t.join().unwrap_or_default()).collect()
        });
        let mut v = Vec::new();
        for (c, m, t, x) in partes.into_iter().flatten() {
            v.extend(x.clone());
            self.lidas.insert(c, (m, t, x));
        }
        v.sort_by(|a, b| b.quando.total_cmp(&a.quando));
        let mut vistas = HashSet::new();
        v.retain(|c| vistas.insert((c.conta.clone(), c.id.clone())));
        v.truncate(TETO);
        v
    }
}

/// Uma fala, para a prévia.
#[derive(Clone, Debug, PartialEq)]
pub struct Fala {
    pub da_pessoa: bool,
    pub texto: String,
    /// O que ele usou logo antes ou depois, já resumido.
    pub ferramentas: usize,
}

/// O fim da conversa, em texto.
pub fn previa(programa: Programa, arquivo: &Path) -> Vec<Fala> {
    let tamanho = fs::metadata(arquivo).map_or(0, |m| m.len());
    let r = cauda_que_serve(arquivo, tamanho, |r| falas(programa, r).len() >= 6);
    let mut v = falas(programa, &r);
    let sobram = v.len().saturating_sub(60);
    v.drain(..sobram);
    v
}

fn falas(programa: Programa, r: &[Value]) -> Vec<Fala> {
    let mut v: Vec<Fala> = Vec::new();
    let mut por = |da_pessoa: bool, texto: String, ferramentas: usize| {
        let texto = texto.trim().to_owned();
        match v.last_mut() {
            Some(u) if u.da_pessoa == da_pessoa => {
                if !texto.is_empty() && !u.texto.ends_with(&texto) {
                    if !u.texto.is_empty() {
                        u.texto.push_str("\n\n");
                    }
                    u.texto.push_str(&texto);
                }
                u.ferramentas += ferramentas;
            }
            _ if texto.is_empty() && ferramentas == 0 => {}
            _ => v.push(Fala { da_pessoa, texto, ferramentas }),
        }
    };
    for x in r {
        match programa {
            Programa::Claude => {
                if let Some(t) = claude::fala(x) {
                    por(true, t, 0);
                } else if x["type"] == "assistant" {
                    let b = x["message"]["content"].as_array().map_or(&[][..], |v| v);
                    let t = b.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n\n");
                    por(false, t, b.iter().filter(|b| b["type"] == "tool_use").count());
                }
            }
            Programa::Codex => {
                let c = &x["payload"];
                if x["type"] != "response_item" {
                    continue;
                }
                if let Some(t) = codex::fala(x) {
                    por(true, t, 0);
                } else if c["type"] == "message" && c["role"] == "assistant" {
                    por(false, texto_dos_blocos(&c["content"]), 0);
                } else if matches!(c["type"].as_str(), Some("function_call" | "custom_tool_call" | "local_shell_call")) {
                    por(false, String::new(), 1);
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn previa_junta_a_mesma_voz() {
        let r = [
            json!({"type": "user", "message": {"content": "faz isso"}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "vou olhar"}, {"type": "tool_use"}]}}),
            json!({"type": "user", "message": {"content": [{"type": "tool_result"}]}}),
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "feito"}]}}),
        ];
        assert_eq!(falas(Programa::Claude, &r), [Fala { da_pessoa: true, texto: "faz isso".into(), ferramentas: 0 }, Fala { da_pessoa: false, texto: "vou olhar\n\nfeito".into(), ferramentas: 1 }]);
    }

    #[test]
    fn nome_do_projeto() {
        assert_eq!(projeto("/home/x/Projetos/Loom/"), "Loom");
        assert_eq!(projeto(r"C:\Users\x\Documents\Codex\2026-12-02\temo"), "Conversas avulsas");
        assert_eq!(projeto("/home/x/Documents/Codex/2026-12-02/temo/work/prisma-kde"), "prisma-kde");
        assert_eq!(projeto(r"C:\Users\x\Documents\Codex\2026-12-02\c-users-ana-documents-github-loja"), "loja");
        assert_eq!(projeto("/"), "Pasta pessoal");
    }
}
