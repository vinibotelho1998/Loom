//! O que o Claude Code conta de cada conversa. Ele só entrega o quanto do plano já foi gasto para
//! a linha de estado, então o Loom se põe no lugar dela, anota o que veio e chama a que já havia.
//! De quebra se sabe qual conversa nasceu em qual aba: o programa herda as marcas do terminal.
//!
//! O formato dos arquivos é o mesmo do Loom antigo e do Nexo.
use super::{
    contas::{Conta, Contas, id_de_conversa},
    limite,
    raiz::raiz,
};
use base::sistema::casa;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};

pub const FAIXAS: [&str; 2] = ["five_hour", "seven_day"];
/// O nome lembra o do antigo de propósito: assim um reconhece o outro e nenhum se empilha.
pub const BANDEIRA: &str = "--loom-coletor";

pub fn agora() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

fn pasta() -> PathBuf {
    raiz().join("sessoes")
}

/// O reinício em segundos desde 1970. Já veio em texto e em milissegundos de versão para versão.
pub fn instante(v: &Value) -> Option<f64> {
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(t) => match t.trim().parse::<f64>() {
            Ok(n) => n,
            Err(_) => chrono::DateTime::parse_from_rfc3339(t.trim()).ok()?.timestamp_millis() as f64 / 1000.,
        },
        _ => return None,
    };
    Some(if n > 1e12 { n / 1000. } else { n })
}

/// Atende quando o próprio executável é chamado como coletor. Nunca falha para fora: um erro aqui
/// tiraria a linha de estado da pessoa.
pub fn atender(args: &[String]) {
    let modo = args.iter().find(|a| *a == "--hook" || *a == "--aviso").cloned();
    let soltos: Vec<&String> = args.iter().filter(|a| *a != "--hook" && *a != "--aviso").collect();
    // O ajuste da pasta pode trazer uma conta fixa enquanto a aba roda em outra: vale a da aba.
    let conta = std::env::var("LOOM_PERFIL").ok().filter(|c| !c.is_empty()).or_else(|| soltos.first().map(|c| c.to_string())).unwrap_or_else(|| "__padrao__".into());
    let mut bruto = Vec::new();
    let _ = std::io::stdin().lock().take(4 << 20).read_to_end(&mut bruto);
    let dados: Value = serde_json::from_slice(&bruto).unwrap_or(Value::Null);
    let aba = std::env::var("LOOM_ABA").unwrap_or_default();
    match modo.as_deref() {
        Some(m) => drop(marcar(&conta, &aba, &dados, m == "--aviso")),
        None => {
            let _ = anotar(&conta, &aba, &dados, agora());
            if let Some(anterior) = soltos.get(1).filter(|a| !a.is_empty())
                && !(aba.len() == 8 && super::ajustes::Ajustes::ler().esconder_status_line)
            {
                let _ = std::io::stdout().write_all(&rodar_anterior(anterior, &bruto));
            }
        }
    }
}

fn rodar_anterior(comando: &str, bruto: &[u8]) -> Vec<u8> {
    let mut cmd;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd = base::sistema::comando("cmd");
        cmd.raw_arg(format!("/d /s /c \"{comando}\""));
    }
    #[cfg(not(windows))]
    {
        cmd = base::sistema::comando("/bin/sh");
        cmd.args(["-c", comando]);
    }
    base::processo::Pedido::novo(std::mem::replace(&mut cmd, std::process::Command::new(""))).entrada(bruto).teto(std::time::Duration::from_secs(8)).rodar().map(|s| s.saida).unwrap_or_default()
}

fn arquivo(conversa: &str) -> Option<PathBuf> {
    id_de_conversa(conversa).then(|| pasta().join(format!("{conversa}.json")))
}

fn ler_objeto(p: &Path) -> Map<String, Value> {
    match fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

fn hora_das_faixas(o: &Map<String, Value>) -> f64 {
    ["lidoFaixas", "lido"].iter().find_map(|c| o.get(*c)?.as_f64()).unwrap_or(0.)
}

fn anotar(conta: &str, aba: &str, d: &Value, agora: f64) -> Option<()> {
    let conversa = d["session_id"].as_str()?;
    let arq = arquivo(conversa)?;
    let mut o = Map::new();
    o.insert("sessao".into(), conversa.into());
    o.insert("perfil".into(), conta.into());
    o.insert("aba".into(), aba.into());
    o.insert("terminal".into(), if aba.is_empty() { "" } else { "loom" }.into());
    o.insert("lido".into(), agora.into());
    let mut antes = ler_objeto(&arq);
    if antes.get("perfil").and_then(Value::as_str) != Some(conta) {
        antes.clear();
    }
    let mut faixas = Map::new();
    let mut novas = Map::new();
    for f in FAIXAS {
        if let Some(v) = d["rate_limits"][f].as_object() {
            let zera = v.get("resets_at").and_then(instante).map_or(Value::Null, Value::from);
            novas.insert(f.into(), json!({"usado": v.get("used_percentage").cloned().unwrap_or(Value::Null), "zera": zera}));
        } else if let Some(v) = antes.get("faixas").and_then(|x| x.get(f)).filter(|v| v.is_object()) {
            // A chamada sem limites não apaga a leitura boa que já havia.
            faixas.insert(f.into(), v.clone());
        }
    }
    if !novas.is_empty() {
        o.insert("lidoFaixas".into(), agora.into());
    } else if !faixas.is_empty() {
        o.insert("lidoFaixas".into(), hora_das_faixas(&antes).into());
    }
    faixas.extend(novas.clone());
    o.insert("faixas".into(), faixas.into());
    if let Some(a) = antes.get("aviso").filter(|a| a.is_object()) {
        o.insert("aviso".into(), a.clone());
    }
    let j = &d["context_window"];
    if !j["used_percentage"].is_null() {
        o.insert("contexto".into(), j["used_percentage"].clone());
    } else if let Some(teto) = j["context_window_size"].as_f64().filter(|t| *t > 0.) {
        let usado = j["total_input_tokens"].as_f64().unwrap_or(0.);
        o.insert("contexto".into(), ((usado * 1000. / teto).round() / 10.).into());
    }
    for (de, para) in [("total_input_tokens", "contextoTokens"), ("context_window_size", "contextoTeto"), ("remaining_percentage", "contextoSobra")] {
        if !j[de].is_null() {
            o.insert(para.into(), j[de].clone());
        }
    }
    if let Some(c) = d["cost"]["total_cost_usd"].as_f64() {
        o.insert("custo".into(), ((c * 100.).round() / 100.).into());
    }
    if let Some(n) = d["effort"]["level"].as_str().filter(|n| ["low", "medium", "high", "xhigh", "max"].contains(n)) {
        o.insert("effort".into(), n.into());
    }
    if let Some(m) = d["model"]["display_name"].as_str().filter(|m| !m.is_empty()) {
        o.insert("modelo".into(), m.into());
    }
    if let Some(t) = d["session_name"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        o.insert("titulo".into(), t.into());
    }
    base::dados::gravar_ligeiro(&arq, &serde_json::to_vec(&o).ok()?).ok()?;
    limite::guardar_leituras(conta, &novas, agora);
    Some(())
}

/// A conversa acabou de nascer, ou o Claude parou para pedir algo. Nenhum dos dois aparece no
/// arquivo da conversa, então fica anotado aqui.
fn marcar(conta: &str, aba: &str, d: &Value, aviso: bool) -> Option<()> {
    let conversa = d["session_id"].as_str()?;
    let arq = arquivo(conversa)?;
    let mut o = ler_objeto(&arq);
    if o.get("faixas").and_then(Value::as_object).is_some_and(|f| !f.is_empty()) && !o.contains_key("lidoFaixas") {
        o.insert("lidoFaixas".into(), hora_das_faixas(&o).into());
    }
    o.insert("sessao".into(), conversa.into());
    o.insert("perfil".into(), conta.into());
    if !aba.is_empty() {
        o.insert("aba".into(), aba.into());
        o.insert("terminal".into(), "loom".into());
    }
    o.entry("aba").or_insert("".into());
    o.entry("terminal").or_insert("".into());
    o.insert("lido".into(), agora().into());
    o.entry("faixas").or_insert(json!({}));
    if aviso {
        let t: String = d["message"].as_str().unwrap_or("").chars().take(160).collect();
        o.insert("aviso".into(), json!({"quando": agora(), "texto": t}));
    }
    base::dados::gravar_ligeiro(&arq, &serde_json::to_vec(&o).ok()?).ok()
}

/// Uma faixa do limite de um plano.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Faixa {
    pub usado: f64,
    /// Segundos desde 1970. Zero é quando não se sabe.
    pub zera: f64,
}

/// O que se sabe de uma conversa pelo coletor.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Leitura {
    pub conversa: String,
    pub conta: String,
    pub aba: Option<u32>,
    pub lido: f64,
    pub lido_faixas: f64,
    pub cinco_horas: Option<Faixa>,
    pub sete_dias: Option<Faixa>,
    pub contexto: Option<f64>,
    pub contexto_tokens: Option<u64>,
    pub contexto_teto: Option<u64>,
    pub custo: Option<f64>,
    pub esforco: String,
    pub modelo: String,
    pub titulo: String,
    pub aviso: Option<(f64, String)>,
}

fn leitura(o: &Map<String, Value>) -> Leitura {
    let t = |n: &str| o.get(n).and_then(Value::as_str).unwrap_or("").to_owned();
    let n = |n: &str| o.get(n).and_then(Value::as_f64);
    let faixa = |f: &str| {
        let v = o.get("faixas")?.get(f)?;
        Some(Faixa { usado: v["usado"].as_f64()?, zera: instante(&v["zera"]).unwrap_or(0.) })
    };
    let aba = t("aba");
    Leitura {
        conversa: t("sessao"),
        conta: t("perfil"),
        aba: (aba.len() == 8).then(|| u32::from_str_radix(&aba, 16).ok()).flatten(),
        lido: n("lido").unwrap_or(0.),
        lido_faixas: hora_das_faixas(o),
        cinco_horas: faixa(FAIXAS[0]),
        sete_dias: faixa(FAIXAS[1]),
        contexto: n("contexto"),
        contexto_tokens: n("contextoTokens").map(|x| x as u64),
        contexto_teto: n("contextoTeto").map(|x| x as u64),
        custo: n("custo"),
        esforco: t("effort"),
        modelo: t("modelo"),
        titulo: t("titulo"),
        aviso: o.get("aviso").and_then(|a| Some((a["quando"].as_f64()?, a["texto"].as_str().unwrap_or("").to_owned()))),
    }
}

/// Lê as anotações das últimas horas. Arquivo que não mudou não é lido de novo.
#[derive(Default)]
pub struct Leitor {
    lidas: HashMap<PathBuf, (SystemTime, u64, Leitura)>,
}

impl Leitor {
    pub fn ler(&mut self) -> Vec<Leitura> {
        const VALIDADE: f64 = 12. * 3600.;
        let agora = agora();
        let mut vivas = HashMap::new();
        for e in fs::read_dir(pasta()).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let Some((quando, n)) = e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len()))) else { continue };
            let l = match self.lidas.remove(&p) {
                Some((q, t, l)) if (q, t) == (quando, n) => l,
                _ => match ler_objeto(&p) {
                    o if o.is_empty() => continue,
                    o => leitura(&o),
                },
            };
            if agora - l.lido > VALIDADE {
                let _ = fs::remove_file(&p);
                continue;
            }
            vivas.insert(p, (quando, n, l));
        }
        self.lidas = vivas;
        self.lidas.values().map(|(_, _, l)| l.clone()).collect()
    }
}

/// A leitura de limite mais nova de cada conta.
pub fn limites(leituras: &[Leitura]) -> HashMap<String, Leitura> {
    let mut m: HashMap<String, Leitura> = HashMap::new();
    for l in leituras.iter().filter(|l| l.cinco_horas.is_some() || l.sete_dias.is_some()) {
        let conta = if l.conta.is_empty() { "__padrao__" } else { &l.conta };
        if m.get(conta).is_none_or(|a| a.lido_faixas < l.lido_faixas) {
            m.insert(conta.into(), l.clone());
        }
    }
    m
}

// ---- pôr o coletor nas contas ----

const GANCHOS: [(&str, &str); 2] = [("SessionStart", "--hook"), ("Notification", "--aviso")];
static ATALHO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^\s*"([^"]+status-line\.(?:cmd|sh))""#).unwrap());

fn nosso(comando: &str) -> bool {
    ["coletar.py", "loom.coletor", "loom-coletor"].iter().any(|m| comando.contains(m))
}

fn gancho_nosso(comando: &str) -> bool {
    nosso(comando) || ATALHO.is_match(comando) && GANCHOS.iter().any(|(_, b)| format!("{comando} ").contains(&format!(" {b} ")))
}

/// O programa que uma linha de comando chama ainda existe?
fn funciona(comando: &str) -> bool {
    let c = comando.trim_start();
    let programa = match c.strip_prefix('"') {
        Some(r) => r.split('"').next(),
        None => c.split_whitespace().next(),
    };
    let existe = |p: &str| if Path::new(p).components().count() > 1 { Path::new(p).exists() } else { base::sistema::achar(p).is_some() };
    // O antigo pode chamar o Python com o arquivo do coletor: os dois precisam existir.
    let arquivo = Regex::new(r#""([^"]*coletar\.py)"|(\S*coletar\.py)"#).ok().and_then(|r| r.captures(c).and_then(|m| m.get(1).or(m.get(2)).map(|x| x.as_str().to_owned())));
    programa.is_some_and(existe) && arquivo.is_none_or(|a| Path::new(&a).exists())
}

/// A linha de estado que a pessoa tinha antes do coletor, que ele leva no fim, entre aspas.
fn levada(comando: &str) -> String {
    static LEVA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:coletar\.py|loom-coletor(?:\.exe)?|loom\.coletor)"?\s+\S+\s+"(.*)"\s*$"#).unwrap());
    LEVA.captures(comando).map_or(String::new(), |c| c[1].replace("\\\"", "\""))
}

fn chamada() -> Option<String> {
    let p = super::canal::este_programa().ok()?;
    // O Claude roda isto por um shell que entende barras do Unix, também no Windows.
    let p = p.to_string_lossy().replace('\\', "/");
    Some(format!("\"{p}\" {BANDEIRA}"))
}

fn comando_da_linha(settings: &Map<String, Value>) -> String {
    settings.get("statusLine").and_then(|l| l["command"].as_str()).unwrap_or("").to_owned()
}

fn sem_os_nossos(grupos: &[Value]) -> Vec<Value> {
    let mut v = Vec::new();
    for g in grupos {
        let Some(h) = g["hooks"].as_array() else {
            v.push(g.clone());
            continue;
        };
        let ficam: Vec<Value> = h.iter().filter(|h| !gancho_nosso(h["command"].as_str().unwrap_or(""))).cloned().collect();
        if ficam.len() == h.len() {
            v.push(g.clone());
        } else if !ficam.is_empty() {
            let mut g = g.clone();
            g["hooks"] = ficam.into();
            v.push(g);
        }
    }
    v
}

fn pendurar(settings: &mut Map<String, Value>, chamada: &str, conta: &str) {
    let ganchos = settings.entry("hooks").or_insert(json!({}));
    for (evento, bandeira) in GANCHOS {
        let mut g = sem_os_nossos(ganchos[evento].as_array().map_or(&[], |v| v));
        g.push(json!({"hooks": [{"type": "command", "command": format!("{chamada} {bandeira} {conta}")}]}));
        ganchos[evento] = g.into();
    }
}

fn soltar(settings: &mut Map<String, Value>) {
    let Some(ganchos) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    for (evento, _) in GANCHOS {
        if let Some(g) = ganchos.get(evento).and_then(Value::as_array) {
            let ficam = sem_os_nossos(g);
            if ficam.is_empty() {
                ganchos.shift_remove(evento);
            } else {
                ganchos.insert(evento.into(), ficam.into());
            }
        }
    }
    if ganchos.is_empty() {
        settings.shift_remove("hooks");
    }
}

/// O arquivo de ajustes do Claude. Nada quando existe e não dá para entender: aí não se mexe.
fn settings(p: &Path) -> Option<Map<String, Value>> {
    match fs::read(p) {
        Ok(b) => match serde_json::from_slice(&b).ok()? {
            Value::Object(o) if o.get("hooks").is_none_or(Value::is_object) => Some(o),
            _ => None,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Map::new()),
        Err(_) => None,
    }
}

/// Põe o coletor numa conta do Loom. A que já tem um funcionando, mesmo do Loom antigo, fica como
/// está. Pasta que já existia antes não é nossa e não é tocada.
pub fn instalar(contas: &Contas, c: &Conta) -> anyhow::Result<bool> {
    if !c.pasta.is_empty() || contas.da_conta(c).is_none_or(|f| f.id != "claude") {
        return Ok(false);
    }
    instalar_em(&c.casa(), &c.id)
}

fn instalar_em(pasta: &Path, conta: &str) -> anyhow::Result<bool> {
    let arq = pasta.join("settings.json");
    let (Some(mut s), Some(chamada)) = (settings(&arq), chamada()) else { return Ok(false) };
    let agora = comando_da_linha(&s);
    let ganchos_certos = GANCHOS.iter().all(|(e, _)| s.get("hooks").and_then(|h| h[*e].as_array()).is_some_and(|g| g.iter().flat_map(|g| g["hooks"].as_array().into_iter().flatten()).any(|h| h["command"].as_str().is_some_and(|c| gancho_nosso(c) && funciona(c)))));
    if nosso(&agora) && funciona(&agora) && ganchos_certos {
        return Ok(false);
    }
    let anterior = if nosso(&agora) { levada(&agora) } else { agora };
    let mut comando = format!("{chamada} {conta}");
    if !anterior.is_empty() {
        comando.push_str(&format!(" \"{}\"", anterior.replace('"', "\\\"")));
    }
    s.insert("statusLine".into(), json!({"type": "command", "command": comando, "padding": 0}));
    pendurar(&mut s, &chamada, conta);
    base::dados::gravar(&arq, &s)?;
    Ok(true)
}

/// Em que pé está a leitura da conta de sempre, que não é do Loom.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Principal {
    /// Não há pasta do Claude neste computador.
    SemClaude,
    Desligada,
    Ligada,
    /// O arquivo existe e não dá para entender.
    Ilegivel,
}

fn da_principal() -> PathBuf {
    casa().join(".claude").join("settings.json")
}

pub fn principal() -> Principal {
    if !casa().join(".claude").is_dir() {
        return Principal::SemClaude;
    }
    match settings(&da_principal()) {
        None => Principal::Ilegivel,
        Some(s) => {
            let c = comando_da_linha(&s);
            let liga = nosso(&c) && funciona(&c) || ATALHO.captures(&c).is_some_and(|m| fs::read_to_string(&m[1]).is_ok_and(|t| atalho_serve(&t)));
            if liga { Principal::Ligada } else { Principal::Desligada }
        }
    }
}

/// O atalho gerado por um Loom, e o coletor que ele chama ainda existe.
fn atalho_serve(texto: &str) -> bool {
    gerado(texto) && Regex::new(r#"(?:exist|-e)\s+(?:"([^"]+)"|'([^']+)'|(\S+))"#).ok().and_then(|r| r.captures(texto).and_then(|m| m.get(1).or(m.get(2)).or(m.get(3)).map(|x| Path::new(x.as_str()).exists()))).unwrap_or(false)
}

fn gerado(t: &str) -> bool {
    let mut l = t.lines();
    let (a, b) = (l.next().unwrap_or(""), l.next().unwrap_or(""));
    a == "@echo off" && b.starts_with("rem Gerado pelo ") || a == "#!/bin/sh" && b.starts_with("# Gerado pelo ")
}

fn anterior_do_atalho(t: &str) -> String {
    let l: Vec<&str> = t.lines().collect();
    let depois = l.iter().position(|l| *l == ") else (" || *l == "else").and_then(|i| l.get(i + 1)).map_or("", |l| l.trim());
    if depois == ":" { String::new() } else { depois.into() }
}

/// Um arquivo no meio do caminho: se o Loom sumir, a linha de estado de antes volta sozinha.
fn texto_do_atalho(programa: &str, anterior: &str) -> String {
    if cfg!(windows) {
        let v = [
            "@echo off".into(),
            "rem Gerado pelo Loom. Se ele sumir, a linha de estado de antes continua.".into(),
            format!("if not exist \"{programa}\" if \"%~1\"==\"--hook\" exit /b 0"),
            format!("if not exist \"{programa}\" if \"%~1\"==\"--aviso\" exit /b 0"),
            format!("if exist \"{programa}\" ("),
            format!("  \"{programa}\" {BANDEIRA} %*"),
            ") else (".into(),
            format!("  {anterior}"),
            ")".into(),
        ];
        return v.join("\r\n") + "\r\n";
    }
    let p = format!("'{}'", programa.replace('\'', r"'\''"));
    let anterior = if anterior.is_empty() { ":" } else { anterior };
    format!(
        "#!/bin/sh\n# Gerado pelo Loom. Se ele sumir, a linha de estado de antes continua.\nif [ -e {p} ]; then\n  exec {p} {BANDEIRA} \"$@\"\nelif [ \"$1\" = \"--hook\" ] || [ \"$1\" = \"--aviso\" ]; then\n  exit 0\nelse\n  {anterior}\nfi\n"
    )
}

/// Liga a leitura da conta de sempre. Só acontece com o clique da pessoa.
pub fn ligar_principal() -> anyhow::Result<()> {
    let arq = da_principal();
    let mut s = settings(&arq).ok_or_else(|| anyhow::anyhow!("O settings.json do Claude está fora do formato, então não mexi nele."))?;
    let agora = comando_da_linha(&s);
    let do_atalho = ATALHO.captures(&agora).and_then(|m| fs::read_to_string(&m[1]).ok()).filter(|t| gerado(t));
    let anterior = match &do_atalho {
        Some(t) => anterior_do_atalho(t),
        None if nosso(&agora) => levada(&agora),
        None => agora,
    };
    let atalho = raiz().join("2").join(if cfg!(windows) { "status-line.cmd" } else { "status-line.sh" });
    let programa = super::canal::este_programa()?;
    base::dados::gravar_bytes(&atalho, texto_do_atalho(&programa.to_string_lossy(), &anterior).as_bytes())?;
    #[cfg(unix)]
    fs::set_permissions(&atalho, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    let chamada = format!("\"{}\"", atalho.to_string_lossy().replace('\\', "/"));
    let mut comando = format!("{chamada} __padrao__");
    if !anterior.is_empty() {
        comando.push_str(&format!(" \"{}\"", anterior.replace('"', "\\\"")));
    }
    let mut linha = s.get("statusLine").and_then(Value::as_object).cloned().unwrap_or_default();
    linha.insert("type".into(), "command".into());
    linha.insert("command".into(), comando.into());
    s.insert("statusLine".into(), linha.into());
    pendurar(&mut s, &chamada, "__padrao__");
    base::dados::gravar(&arq, &s)
}

/// Devolve a linha de estado que havia e tira os nossos ganchos.
pub fn desligar_principal() -> anyhow::Result<()> {
    let arq = da_principal();
    let mut s = settings(&arq).ok_or_else(|| anyhow::anyhow!("O settings.json do Claude está fora do formato, então não mexi nele."))?;
    let agora = comando_da_linha(&s);
    let do_atalho = ATALHO.captures(&agora).and_then(|m| fs::read_to_string(&m[1]).ok()).filter(|t| gerado(t));
    let anterior = match &do_atalho {
        Some(t) => Some(anterior_do_atalho(t)),
        None => nosso(&agora).then(|| levada(&agora)),
    };
    match anterior {
        Some(a) if a.is_empty() => drop(s.shift_remove("statusLine")),
        Some(a) => {
            if let Some(l) = s.get_mut("statusLine").and_then(Value::as_object_mut) {
                l.insert("command".into(), a.into());
            }
        }
        None => {}
    }
    soltar(&mut s);
    base::dados::gravar(&arq, &s)
}

/// O atalho da conta de sempre que aponta para um coletor que não existe mais volta a funcionar.
/// Só o arquivo que o próprio Loom gerou é reescrito; os ajustes do Claude não são tocados.
pub fn reparar_principal() -> anyhow::Result<bool> {
    let Some(s) = settings(&da_principal()) else { return Ok(false) };
    let Some(atalho) = ATALHO.captures(&comando_da_linha(&s)).map(|m| PathBuf::from(&m[1])) else { return Ok(false) };
    let Ok(texto) = fs::read_to_string(&atalho) else { return Ok(false) };
    if !gerado(&texto) || atalho_serve(&texto) {
        return Ok(false);
    }
    let programa = super::canal::este_programa()?;
    base::dados::gravar_bytes(&atalho, texto_do_atalho(&programa.to_string_lossy(), &anterior_do_atalho(&texto)).as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instala_sem_perder_o_que_era_da_pessoa() {
        let p = std::env::temp_dir().join(format!("loom-coletor-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        let arq = p.join("settings.json");
        fs::write(&arq, r#"{"model":"x","statusLine":{"type":"command","command":"minha \"barra\" a"},"hooks":{"Notification":[{"hooks":[{"type":"command","command":"toca.sh"}]}]}}"#).unwrap();
        assert!(instalar_em(&p, "ab12").unwrap());
        assert!(!instalar_em(&p, "ab12").unwrap(), "da segunda vez não há o que mudar");
        let s = settings(&arq).unwrap();
        assert_eq!(s["model"], "x");
        let c = comando_da_linha(&s);
        assert!(c.contains("--loom-coletor ab12 \"minha"), "{c}");
        assert_eq!(levada(&c), "minha \"barra\" a");
        assert_eq!(s["hooks"]["Notification"][0]["hooks"][0]["command"], "toca.sh");
        assert_eq!(s["hooks"]["Notification"].as_array().unwrap().len(), 2);
        // Um coletor que sumiu é trocado, e a barra de antes vai junto.
        let velho = c.replace(&chamada().unwrap(), "\"/nao/existe/loom-coletor\"");
        let mut s2 = s.clone();
        s2["statusLine"]["command"] = velho.into();
        base::dados::gravar(&arq, &s2).unwrap();
        assert!(instalar_em(&p, "ab12").unwrap());
        assert_eq!(comando_da_linha(&settings(&arq).unwrap()), c);
        // Tirar devolve os ganchos da pessoa.
        let mut s3 = s.clone();
        soltar(&mut s3);
        assert_eq!(s3["hooks"], json!({"Notification":[{"hooks":[{"type":"command","command":"toca.sh"}]}]}));
        // Arquivo fora do formato não é tocado.
        fs::write(&arq, "{ quebrado").unwrap();
        assert!(!instalar_em(&p, "ab12").unwrap());
        assert_eq!(fs::read_to_string(&arq).unwrap(), "{ quebrado");
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn o_atalho_volta_sozinho_a_barra_de_antes() {
        let t = texto_do_atalho("/nao/existe/lo'om", "echo antes");
        assert!(gerado(&t) && !atalho_serve(&t));
        assert_eq!(anterior_do_atalho(&t), "echo antes");
        assert_eq!(anterior_do_atalho(&texto_do_atalho("/x", "")), "");
        #[cfg(unix)]
        {
            let p = std::env::temp_dir().join(format!("loom-atalho-{}.sh", std::process::id()));
            fs::write(&p, &t).unwrap();
            let roda = |a: &[&str]| String::from_utf8(std::process::Command::new("/bin/sh").arg(&p).args(a).output().unwrap().stdout).unwrap();
            assert_eq!((roda(&["__padrao__"]), roda(&["--hook", "__padrao__"])), ("antes\n".into(), String::new()));
            fs::remove_file(&p).unwrap();
        }
    }

    #[test]
    fn entende_a_hora_em_qualquer_formato() {
        assert_eq!(instante(&json!(1_700_000_000)), Some(1_700_000_000.));
        assert_eq!(instante(&json!(1_700_000_000_000_u64)), Some(1_700_000_000.));
        assert_eq!(instante(&json!("2023-11-14T22:13:20Z")), Some(1_700_000_000.));
        assert_eq!(instante(&json!(true)), None);
    }
}
