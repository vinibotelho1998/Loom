//! A porta por onde o Vigília, no celular, vê as conversas do Claude abertas aqui e fala com elas.
//! Só atende quem é a própria pessoa neste computador, e só enquanto a janela está aberta.
use crate::terminal::Terminal;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::PathBuf,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, Sender, SyncSender, channel, sync_channel},
    },
    time::{Duration, Instant},
};

/// Um pedido à espera de resposta.
pub struct Chamada {
    pub acao: String,
    pub pedido: Value,
    pub ate: Instant,
    responder: SyncSender<Value>,
}

impl Chamada {
    pub fn responder(self, v: Value) {
        let _ = self.responder.try_send(v);
    }
    pub fn recusar(self, erro: &str) {
        self.responder(json!({"ok": false, "error": erro}));
    }
    pub fn venceu(&self) -> bool {
        Instant::now() > self.ate
    }
}

pub const VENCIDO: &str = "O pedido expirou antes de chegar à janela.";

pub struct Porta {
    fila: Receiver<Chamada>,
    caminho: PathBuf,
    _trava: std::fs::File,
}

impl Drop for Porta {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.caminho);
    }
}

impl Porta {
    /// Vale a pena abrir: o Vigília está instalado.
    pub fn serve() -> bool {
        base::sistema::casa().join(".local/share/vigilia").is_dir()
    }

    /// Nada quando outra janela, ou o Loom antigo, já atende.
    pub fn abrir(acordar: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        // SAFETY: não há como falhar.
        let eu = unsafe { libc::getuid() };
        let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| format!("/run/user/{eu}").into()));
        let so_meu = |p: &PathBuf| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && m.uid() == eu && m.mode() & 0o077 == 0);
        if !base.is_absolute() || !so_meu(&base) {
            return None;
        }
        let pasta = base.join("loom-vigilia");
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&pasta);
        if !so_meu(&pasta) {
            return None;
        }
        let trava = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(pasta.join("trava")).ok()?;
        // SAFETY: o descritor é do arquivo que acabou de abrir.
        if unsafe { libc::flock(trava.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return None;
        }
        let caminho = pasta.join("controle.sock");
        if std::fs::symlink_metadata(&caminho).is_ok_and(|m| m.file_type().is_socket() && m.uid() == eu) {
            let _ = std::fs::remove_file(&caminho);
        }
        let porta = UnixListener::bind(&caminho).ok()?;
        std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o600)).ok()?;
        let (manda, fila) = channel();
        let acordar = Arc::new(acordar);
        std::thread::spawn(move || {
            let dentro = Arc::new(AtomicUsize::new(0));
            for c in porta.incoming().flatten() {
                if dono(&c) != Some(eu) || dentro.load(Ordering::Relaxed) >= 12 {
                    continue;
                }
                dentro.fetch_add(1, Ordering::Relaxed);
                let (manda, acordar, dentro) = (manda.clone(), acordar.clone(), dentro.clone());
                std::thread::spawn(move || {
                    let _ = atender(c, &manda, &*acordar);
                    dentro.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Some(Self { fila, caminho, _trava: trava })
    }

    pub fn chamadas(&self) -> Vec<Chamada> {
        self.fila.try_iter().collect()
    }
}

fn dono(c: &UnixStream) -> Option<u32> {
    let mut u = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut n = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: a estrutura e o tamanho dela vivem durante a chamada.
    let r = unsafe { libc::getsockopt(c.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut u).cast(), &mut n) };
    (r == 0).then_some(u.uid)
}

fn entender(l: &[u8]) -> Option<(String, Value)> {
    let v: Value = serde_json::from_slice(l).ok()?;
    let acao = v["action"].as_str()?.to_owned();
    ["list", "send", "settings", "open", "new"].contains(&acao.as_str()).then_some((acao, v))
}

fn atender(mut c: UnixStream, manda: &Sender<Chamada>, acordar: &(dyn Fn() + Send + Sync)) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_millis(3500)))?;
    c.set_write_timeout(Some(Duration::from_millis(3500)))?;
    let mut linha = Vec::new();
    BufReader::new(c.try_clone()?).take(65536).read_until(b'\n', &mut linha)?;
    let mut resposta = json!({"ok": false});
    if linha.last() == Some(&b'\n')
        && let Some((acao, pedido)) = entender(&linha)
    {
        let (responder, espera) = sync_channel(1);
        if manda.send(Chamada { acao, pedido, ate: Instant::now() + Duration::from_millis(2800), responder }).is_ok() {
            acordar();
            resposta = espera.recv_timeout(Duration::from_millis(3500)).unwrap_or(resposta);
        }
    }
    let mut b = resposta.to_string().into_bytes();
    if b.len() > 62_000 {
        b = br#"{"ok":false}"#.to_vec();
    }
    b.push(b'\n');
    c.write_all(&b)
}

/// O texto que chega de fora entra como mensagem, nunca como comando nem como tecla.
pub fn mensagem_vale(t: &str) -> bool {
    !t.trim().is_empty() && t.len() <= 12_000 && !t.trim_start().starts_with(['!', '/']) && !t.chars().any(|l| l != '\n' && l.is_control())
}

pub fn ajuste_vale(modelo: &str, esforco: &str) -> bool {
    !(modelo.is_empty() && esforco.is_empty()) && matches!(modelo, "" | "sonnet" | "opus" | "haiku") && matches!(esforco, "" | "low" | "medium" | "high" | "xhigh" | "max" | "auto")
}

/// Um endereço de pasta que pode virar o começo de um terminal.
pub fn pasta_vale(p: &str) -> bool {
    p.starts_with('/') && p.len() <= 4096 && !p.chars().any(char::is_control) && std::path::Path::new(p).is_dir()
}

/// As linhas da tela, com as que só quebraram na largura já emendadas. Diz também o número da
/// primeira linha de cada uma.
fn emendadas(t: &mut Terminal, de: u64) -> Vec<(u64, String)> {
    let mut v: Vec<(u64, String)> = vec![];
    let mut emenda = false;
    for n in de.max(t.primeira())..t.fim() {
        let (l, _, segue) = t.texto_da_linha(n);
        match v.last_mut() {
            Some(u) if emenda => u.1 += &l,
            _ => v.push((n, l)),
        }
        emenda = segue;
    }
    v
}

/// O campo do Claude está vazio e à espera, com o cursor nele. Rascunho, aprovação, lista de
/// modelos e o shell ficam com a pessoa.
pub fn campo_livre(t: &mut Terminal) -> bool {
    if !t.modos().cola_marcada {
        return false;
    }
    let (n, col) = (t.topo_da_tela() + t.cursor().lin as u64, t.cursor().col);
    let (texto, onde, _) = t.texto_da_linha(n);
    let corte = onde.iter().position(|o| *o as usize >= col).unwrap_or(texto.len());
    texto[..corte].trim() == "❯" && texto[corte..].trim().is_empty()
}

/// O que a tela de uma conversa que ainda não começou está pedindo. Vale o sinal mais recente.
pub fn espera(t: &mut Terminal) -> &'static str {
    static SINAIS: LazyLock<[(&str, Regex); 3]> = LazyLock::new(|| {
        [
            ("trust", r"(?i)do you trust (?:the files|this (?:folder|workspace))|yes, i trust this folder|trust (?:this |the )?workspace|confia (?:nesta|nessa) pasta"),
            ("login", r"(?i)select login method|choose a login method|sign in to claude|escolha (?:o |um )?método de login"),
            ("declined", r"(?i)claude code (?:didn['’]t|did not) start because this folder (?:isn['’]t|is not) trusted"),
        ]
        .map(|(n, r)| (n, Regex::new(r).expect("expressão fixa")))
    });
    let de = t.topo_da_tela() + t.rows().saturating_sub(80) as u64;
    let tela = emendadas(t, de).into_iter().map(|l| l.1).collect::<Vec<_>>().join(" ");
    SINAIS.iter().filter_map(|(n, r)| Some((r.find_iter(&tela).last()?.start(), *n))).max().map_or("unconfirmed", |x| x.1)
}

/// A pergunta do Claude se a pasta é de confiança, conferida palavra por palavra.
#[derive(Debug, PartialEq)]
pub struct Formulario {
    pub pasta: String,
    pub conta: String,
    pub aviso: String,
    pub escolhido: &'static str,
    pub ancora: String,
    pub sim_primeiro: bool,
}

impl Formulario {
    pub fn json(&self) -> Value {
        json!({"project_path": self.pasta, "profile_id": self.conta, "notice": self.aviso, "selected": self.escolhido, "anchor": self.ancora, "yes_first": self.sim_primeiro})
    }
}

pub fn formulario(t: &mut Terminal, aba: &str, pasta: &str, conta: &str) -> Result<Formulario, &'static str> {
    if !t.modos().cola_marcada {
        return Err("modo");
    }
    if !pasta.starts_with('/') {
        return Err("origem");
    }
    let de = t.topo_da_tela().saturating_sub(80);
    let linhas: Vec<String> = emendadas(t, de).into_iter().map(|l| l.1.trim().to_owned()).filter(|l| !l.is_empty()).collect();
    let inicio = linhas.iter().rposition(|l| l == "Accessing workspace:").ok_or("cabecalho")?;
    let aviso = linhas.iter().enumerate().position(|(i, l)| i > inicio && l.starts_with("Quick safety check:")).filter(|a| *a >= inicio + 2).ok_or("cabecalho")?;
    // O caminho comprido vem quebrado em pedaços: juntos eles têm de dar a pasta da aba.
    let mut resta = pasta;
    for l in &linhas[inicio + 1..aviso] {
        resta = resta.strip_prefix(l.as_str()).ok_or("pasta")?;
        resta = resta.strip_prefix(' ').unwrap_or(resta);
    }
    if !resta.is_empty() {
        return Err("pasta");
    }
    let [partes @ .., um, dois, rodape] = &linhas[aviso..] else { return Err("rodape") };
    if rodape != "Enter to confirm · Esc to cancel" {
        return Err("rodape");
    }
    let solta = |l: &str| l.strip_prefix('❯').map(|r| r.trim_start().to_owned());
    let (a, b) = (solta(um), solta(dois));
    let opcoes = [a.clone().unwrap_or_else(|| um.clone()), b.clone().unwrap_or_else(|| dois.clone())];
    let indice = match (&a, &b) {
        (Some(_), None) => 0,
        (None, Some(_)) => 1,
        _ => return Err("opcoes"),
    };
    if !opcoes.iter().any(|o| o == "No, exit") || !opcoes.iter().any(|o| o == "Yes, I trust this folder") {
        return Err("opcoes");
    }
    let cursor = t.topo_da_tela() + t.cursor().lin as u64;
    if t.texto_da_linha(cursor).0.trim() != [um, dois][indice] {
        return Err("cursor");
    }
    let mensagem: String = partes.concat().split_whitespace().collect::<String>().replace('’', "'");
    let acesso = ["ClaudeCode'llbeabletoread,edit,andexecutefileshere.", "ClaudeCodewillbeabletoread,edit,andexecutefileshere."];
    if !mensagem.starts_with("Quicksafetycheck:Isthisaprojectyoucreatedoroneyoutrust?") || !acesso.iter().any(|a| mensagem.contains(a)) || !mensagem.contains("Securityguide") {
        return Err("aviso");
    }
    let texto = partes.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    if texto.len() > 4096 || texto.chars().any(|l| l.is_control() || matches!(l, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')) {
        return Err("texto");
    }
    Ok(Formulario {
        pasta: pasta.into(),
        conta: conta.into(),
        aviso: texto,
        escolhido: if opcoes[indice] == "No, exit" { "decline" } else { "trust" },
        ancora: json!([aba, pasta, conta, mensagem, opcoes]).to_string(),
        sim_primeiro: opcoes[0] != "No, exit",
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_mensagem_de_verdade() {
        assert!(mensagem_vale("oi\ntudo bem?"));
        for ruim in ["", "  ", "/clear", " !ls", "a\x1b[A", "a\rb", "a\u{85}b"] {
            assert!(!mensagem_vale(ruim), "{ruim:?}");
        }
        assert!(!mensagem_vale(&"a".repeat(12_001)));
        assert!(ajuste_vale("opus", "") && ajuste_vale("", "max") && !ajuste_vale("", "") && !ajuste_vale("opus; rm", ""));
        assert!(entender(br#"{"action":"open"}"#).is_some() && entender(br#"{"action":"rodar"}"#).is_none() && entender(b"[]").is_none());
        assert!(pasta_vale("/tmp") && !pasta_vale("tmp") && !pasta_vale("/tmp/\n") && !pasta_vale("/isso/nao/existe"));
    }

    fn tela(cols: usize, texto: &str) -> Terminal {
        let mut t = Terminal::novo(cols, 24, 500);
        t.alimentar(format!("\x1b[?2004h{}", texto.replace('\n', "\r\n")).as_bytes());
        t
    }

    #[test]
    fn campo_vazio_e_so_ele() {
        assert!(campo_livre(&mut tela(40, "──────\n❯ \n──────\x1b[A\x1b[3G")));
        assert!(!campo_livre(&mut tela(40, "❯ rascunho")));
        assert!(!campo_livre(&mut tela(40, "❯ rascunho\x1b[3G")));
        assert!(!campo_livre(&mut tela(40, "$ ")));
        let mut t = Terminal::novo(40, 5, 10);
        t.alimentar("❯ ".as_bytes());
        assert!(!campo_livre(&mut t));
    }

    #[test]
    fn pasta_de_confianca() {
        let pergunta = |escolha: &str| {
            format!(
                "Accessing workspace:\n\n/home/ana/meu projeto\n\nQuick safety check: Is this a project you created or one you trust? (Like your own code.)\n\nClaude Code'll be able to read, edit, and execute files here.\n\nSecurity guide\n\n{escolha}\n\nEnter to confirm · Esc to cancel"
            )
        };
        for (cols, sobe) in [(100, 3), (34, 3)] {
            let mut t = tela(cols, &format!("{}\x1b[{sobe}A\r", pergunta("❯ Yes, I trust this folder\n  No, exit")));
            assert_eq!(espera(&mut t), "trust");
            let f = formulario(&mut t, "0000002a", "/home/ana/meu projeto", "").unwrap();
            assert_eq!((f.escolhido, f.sim_primeiro), ("trust", true));
            assert_eq!(formulario(&mut t, "0000002a", "/home/ana/outro", ""), Err("pasta"));
        }
        let mut t = tela(100, &format!("{}\x1b[2A\r", pergunta("  Yes, I trust this folder\n❯ No, exit")));
        assert_eq!(formulario(&mut t, "a", "/home/ana/meu projeto", "").unwrap().escolhido, "decline");
        // Um texto parecido, sem o aviso inteiro, não vale.
        let mut t = tela(100, "Accessing workspace:\n/x\nQuick safety check: confia\n❯ Yes, I trust this folder\n  No, exit\nEnter to confirm · Esc to cancel\x1b[2A\r");
        assert_eq!(formulario(&mut t, "a", "/x", ""), Err("aviso"));
        assert_eq!(espera(&mut tela(80, "Do you trust this folder?\nSelect login method:")), "login");
        assert_eq!(espera(&mut tela(80, "$ ls")), "unconfirmed");
    }
}
