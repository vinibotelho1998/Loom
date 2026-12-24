//! As contas e as ferramentas delas. Cada conta é uma pasta de login; aqui só se olha se o login
//! existe e quando mudou. O conteúdo dele nunca é lido, copiado nem mostrado.
use super::raiz::raiz;
use base::sistema::casa;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug, Default)]
pub struct Conta {
    pub id: String,
    pub nome: String,
    pub cor: String,
    #[serde(default = "claude")]
    pub ferramenta: String,
    /// Preenchida quando a conta aponta para uma pasta que já existia. Ela não é nossa: nada nela
    /// é apagado nem mudado.
    #[serde(default)]
    pub pasta: String,
    #[serde(flatten)]
    pub outros: Map<String, Value>,
}

fn claude() -> String {
    "claude".into()
}

/// Um programa que guarda login em pasta própria.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Ferramenta {
    pub id: String,
    pub nome: String,
    /// A variável que aponta a pasta.
    pub env: String,
    /// O arquivo que, existindo, diz que há alguém dentro.
    pub login: String,
    pub comando: String,
    pub uso: String,
    pub padrao: String,
    #[serde(flatten)]
    pub outros: Map<String, Value>,
}

pub const CORES: [&str; 8] = ["#8b6cf0", "#3fb6a8", "#e0915a", "#5b9cf5", "#d873b4", "#86b93f", "#e3b341", "#e5686a"];

fn embutidas() -> Vec<Ferramenta> {
    let f = |id: &str, nome: &str, env: &str, login: &str, padrao: &str| Ferramenta {
        id: id.into(),
        nome: nome.into(),
        env: env.into(),
        login: login.into(),
        comando: id.into(),
        padrao: padrao.into(),
        ..Default::default()
    };
    let mut v = vec![
        f("claude", "Claude Code", "CLAUDE_CONFIG_DIR", ".credentials.json", "~/.claude"),
        f("codex", "Codex", "CODEX_HOME", "auth.json", "~/.codex"),
        f("gemini", "Gemini", "GEMINI_CONFIG_DIR", "oauth_creds.json", "~/.gemini"),
    ];
    v[0].uso = "claude".into();
    v
}

fn aberto(t: &str) -> PathBuf {
    match t.strip_prefix('~') {
        Some(r) => casa().join(r.trim_start_matches(['/', '\\'])),
        None => t.into(),
    }
}

/// O mesmo lugar, mesmo por um atalho.
pub fn mesma_pasta(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn data(p: &Path) -> Option<f64> {
    Some(fs::metadata(p).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs_f64())
}

fn ler_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

/// De quem é o login de uma pasta.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug, Default)]
#[serde(default)]
pub struct Identidade {
    pub email: String,
    pub plano: String,
    pub logado: bool,
}

/// Tudo o que se sabe de contas, lido do disco quando muda.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Contas {
    pub lista: Vec<Conta>,
    pub ferramentas: Vec<Ferramenta>,
}

impl Contas {
    pub fn ler() -> Self {
        let mut lista: Vec<Conta> = ler_json(&raiz().join("perfis.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default().into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
        // O id vira nome de pasta.
        lista.retain(|c| !c.id.is_empty() && c.id.chars().all(|l| l.is_ascii_alphanumeric() || l == '-' || l == '_'));
        let nossas = embutidas();
        let mut ferramentas: Vec<Ferramenta> = ler_json(&raiz().join("ferramentas.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default().into_iter().filter_map(|v| serde_json::from_value(v).ok()).filter(|f: &Ferramenta| !f.id.is_empty()).collect();
        for f in &mut ferramentas {
            // Um cadastro antigo ganha o que ele ainda não sabia.
            if let Some(n) = nossas.iter().find(|n| n.id == f.id) {
                for (campo, novo) in [(&mut f.nome, &n.nome), (&mut f.env, &n.env), (&mut f.login, &n.login), (&mut f.comando, &n.comando), (&mut f.uso, &n.uso), (&mut f.padrao, &n.padrao)] {
                    if campo.is_empty() {
                        campo.clone_from(novo);
                    }
                }
            }
        }
        for n in nossas {
            if !ferramentas.iter().any(|f| f.id == n.id) {
                ferramentas.push(n);
            }
        }
        Self { lista, ferramentas }
    }

    pub fn gravar(&self) -> anyhow::Result<()> {
        base::dados::gravar(&raiz().join("perfis.json"), &self.lista)
    }

    pub fn conta(&self, id: &str) -> Option<&Conta> {
        self.lista.iter().find(|c| c.id == id)
    }

    pub fn ferramenta(&self, id: &str) -> Option<&Ferramenta> {
        self.ferramentas.iter().find(|f| f.id == id)
    }

    pub fn da_conta(&self, c: &Conta) -> Option<&Ferramenta> {
        self.ferramenta(&c.ferramenta)
    }

    /// A conta que a ferramenta usaria sozinha.
    pub fn e_a_de_sempre(&self, c: &Conta) -> bool {
        self.da_conta(c).is_some_and(|f| !f.padrao.is_empty() && mesma_pasta(&c.casa(), &aberto(&f.padrao)))
    }

    pub fn logada(&self, c: &Conta) -> bool {
        self.da_conta(c).is_some_and(|f| c.casa().join(&f.login).exists())
    }

    /// O que vai no ambiente para a conta valer. Na pasta de sempre a variável NÃO é posta: o
    /// Claude guarda o cadastro ao lado da pasta, e com a variável ele pediria login de novo.
    pub fn ambiente(&self, c: &Conta) -> Option<(String, String)> {
        let f = self.da_conta(c).filter(|f| !f.env.is_empty())?;
        (!self.e_a_de_sempre(c)).then(|| (f.env.clone(), c.casa().to_string_lossy().into_owned()))
    }

    pub fn criar(&mut self, nome: &str, ferramenta: &str, pasta: Option<&Path>) -> anyhow::Result<Conta> {
        let c = Conta {
            id: novo_id(),
            nome: if nome.trim().is_empty() { "Sem nome".into() } else { nome.trim().into() },
            cor: CORES.iter().find(|c| !self.lista.iter().any(|x| x.cor.eq_ignore_ascii_case(c))).unwrap_or(&CORES[self.lista.len() % CORES.len()]).to_string(),
            ferramenta: ferramenta.into(),
            pasta: pasta.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            ..Default::default()
        };
        fs::create_dir_all(c.casa())?;
        self.lista.push(c.clone());
        self.gravar()?;
        Ok(c)
    }

    /// Tira da lista. A pasta, com o login e as conversas, só vai para a lixeira quando pedem, e
    /// nunca a que já existia antes.
    pub fn tirar(&mut self, id: &str, com_a_pasta: bool) -> anyhow::Result<()> {
        let Some(c) = self.conta(id).cloned() else { return Ok(()) };
        self.lista.retain(|c| c.id != id);
        self.gravar()?;
        if com_a_pasta && c.pasta.is_empty() && c.casa().is_dir() {
            base::sistema::lixeira(&[c.casa()])?;
        }
        Ok(())
    }

    /// O que o Loom já perguntou sobre o login, e se a resposta ficou velha.
    pub fn identidade(&self, c: &Conta) -> (Option<Identidade>, bool) {
        let Some(carimbo) = self.da_conta(c).and_then(|f| data(&c.casa().join(&f.login))) else { return (None, false) };
        let guardadas = ler_json(&raiz().join("identidade.json")).unwrap_or(Value::Null);
        let v = &guardadas[c.casa().to_string_lossy().as_ref()];
        let quem = serde_json::from_value(v["resumo"].clone()).ok();
        let nova = v["carimbo"].as_f64().is_some_and(|x| (x - carimbo).abs() < 0.001);
        (quem, !nova)
    }

    /// Pergunta ao próprio programa de quem é o login e guarda a resposta. Demora perto de um
    /// segundo, então roda fora da tela.
    pub fn perguntar_identidade(&self, c: &Conta) -> Option<Identidade> {
        let f = self.da_conta(c).filter(|f| f.id == "claude" && !f.comando.is_empty())?;
        let carimbo = data(&c.casa().join(&f.login))?;
        let mut cmd = base::sistema::comando(base::sistema::achar(&f.comando)?);
        cmd.args(["auth", "status"]).env(&f.env, c.casa()).current_dir(casa());
        if self.e_a_de_sempre(c) {
            cmd.env_remove(&f.env);
        }
        limpar_ambiente(&mut cmd);
        let s = base::processo::Pedido::novo(cmd).teto(Duration::from_secs(15)).rodar().ok()?;
        let v: Value = serde_json::from_slice(&s.saida).unwrap_or(Value::Null);
        let t = |n: &str| v[n].as_str().unwrap_or("").to_owned();
        let plano = if t("subscriptionType").is_empty() { t("authMethod") } else { t("subscriptionType") };
        let quem = Identidade { email: t("email"), plano, logado: v["loggedIn"].as_bool().unwrap_or(false) };
        let arq = raiz().join("identidade.json");
        let mut todas = ler_json(&arq).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        todas.insert(c.casa().to_string_lossy().into_owned(), json!({"carimbo": carimbo, "resumo": quem}));
        let _ = base::dados::gravar_ligeiro(&arq, &serde_json::to_vec(&todas).ok()?);
        Some(quem)
    }

    /// Marca a pasta como de confiança no cadastro da conta, junto das que a conta principal já
    /// aceitou. Vale o mesmo que responder que sim uma vez, só para pasta que a pessoa abriu.
    pub fn confiar(&self, c: &Conta, pasta: &Path) -> anyhow::Result<bool> {
        // Pasta que já existia tem dono, e confiar na pasta pessoal inteira é confiar em tudo.
        if !c.pasta.is_empty() || c.ferramenta != "claude" || self.e_a_de_sempre(c) || mesma_pasta(pasta, &casa()) || pasta.parent().is_none() {
            return Ok(false);
        }
        let arq = c.casa().join(".claude.json");
        let mut v = match fs::read(&arq) {
            // Um cadastro que não dá para ler não é reescrito.
            Ok(b) => serde_json::from_slice::<Value>(&b)?,
            Err(_) => json!({}),
        };
        let mut aceitas: Vec<String> = ler_json(&casa().join(".claude.json"))
            .and_then(|v| v["projects"].as_object().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, d)| d["hasTrustDialogAccepted"].as_bool() == Some(true))
            .map(|(n, _)| n)
            .collect();
        aceitas.push(pasta.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_owned());
        let Some(o) = v.as_object_mut() else { return Ok(false) };
        let Some(projetos) = o.entry("projects").or_insert_with(|| json!({})).as_object_mut() else { return Ok(false) };
        let mut mudou = false;
        for nome in aceitas {
            if let Some(p) = projetos.entry(nome).or_insert_with(|| json!({})).as_object_mut()
                && p.get("hasTrustDialogAccepted").and_then(Value::as_bool) != Some(true)
            {
                p.insert("hasTrustDialogAccepted".into(), true.into());
                mudou = true;
            }
        }
        if mudou {
            o.entry("hasCompletedOnboarding").or_insert(true.into());
            base::dados::gravar(&arq, &v)?;
        }
        Ok(mudou)
    }
}

impl Conta {
    pub fn casa(&self) -> PathBuf {
        if self.pasta.is_empty() { raiz().join("perfis").join(&self.id) } else { aberto(&self.pasta) }
    }

    pub fn cor(&self) -> egui::Color32 {
        egui::Color32::from_hex(&self.cor).unwrap_or(egui::Color32::from_rgb(0x8b, 0x6c, 0xf0))
    }
}

impl Ferramenta {
    pub fn pasta_de_sempre(&self) -> Option<PathBuf> {
        (!self.padrao.is_empty()).then(|| aberto(&self.padrao))
    }

    /// A linha que abre o programa, retomando uma conversa quando há uma.
    pub fn linha(&self, conversa: &str) -> String {
        if self.comando.is_empty() || conversa.is_empty() {
            return self.comando.clone();
        }
        // O id vira argumento de comando: qualquer outra coisa fica de fora.
        if !id_de_conversa(conversa) {
            return self.comando.clone();
        }
        match self.id.as_str() {
            "codex" => format!("{} resume {conversa}", self.comando),
            _ => format!("{} --resume {conversa}", self.comando),
        }
    }

    /// Como entrar numa conta: o que rodar ao abrir e o que digitar depois que ele subir.
    pub fn entrar(&self) -> (String, Option<&'static str>) {
        match self.id.as_str() {
            "codex" => (format!("{} login", self.comando), None),
            "claude" => (self.comando.clone(), Some("/login")),
            _ => (self.comando.clone(), None),
        }
    }
}

pub fn id_de_conversa(t: &str) -> bool {
    (1..=128).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') && !t.starts_with('-')
}

pub fn novo_id() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    format!("{:08x}", RandomState::new().build_hasher().finish() as u32)
}

/// O que não pode passar de um terminal para outro.
const DE_FORA: [&str; 14] = ["CLAUDE", "ANTHROPIC_", "QTWEBENGINE_", "QT_", "CODEX_HOME", "GEMINI_CONFIG_DIR", "TERM_PROGRAM", "TERM_SESSION_ID", "GHOSTTY_", "KONSOLE_", "KITTY_", "WEZTERM_", "ALACRITTY_", "VTE_"];

pub fn fica_de_fora(nome: &str) -> bool {
    DE_FORA.iter().any(|p| nome.starts_with(p)) || nome.starts_with("LOOM_")
}

fn limpar_ambiente(cmd: &mut std::process::Command) {
    let env = cmd.get_envs().map(|(n, _)| n.to_owned()).collect::<Vec<_>>();
    for (n, _) in std::env::vars_os() {
        if n.to_str().is_some_and(fica_de_fora) && !env.contains(&n) {
            cmd.env_remove(n);
        }
    }
}

/// O ambiente inteiro de um terminal novo.
pub fn ambiente(contas: &Contas, conta: Option<&Conta>, aba: u32) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::env::vars_os().filter_map(|(n, v)| Some((n.into_string().ok()?, v.into_string().ok()?))).filter(|(n, _)| !fica_de_fora(n) && !n.starts_with('=')).collect();
    let mut por = |n: &str, x: String| {
        v.retain(|(m, _)| if cfg!(windows) { !m.eq_ignore_ascii_case(n) } else { m != n });
        v.push((n.into(), x));
    };
    por("TERM", "xterm-256color".into());
    por("COLORTERM", "truecolor".into());
    por("TERM_PROGRAM", "Loom".into());
    por("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION").into());
    por("LOOM_ABA", format!("{aba:08x}"));
    por("LOOM_PERFIL", conta.map_or("__padrao__", |c| &c.id).into());
    if let Some((n, x)) = conta.and_then(|c| contas.ambiente(c)) {
        por(&n, x);
    }
    // Aberto pelo menu, o caminho não tem as pastas de programas da pessoa.
    if cfg!(unix) {
        let antes = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into());
        let faltam: Vec<String> = [".local/bin", "bin"].iter().map(|p| casa().join(p)).filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()).filter(|p| !antes.split(':').any(|x| x == p)).collect();
        if !faltam.is_empty() {
            por("PATH", format!("{}:{antes}", faltam.join(":")));
        }
    }
    v
}
