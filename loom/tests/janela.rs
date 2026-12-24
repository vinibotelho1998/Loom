//! Usa o Loom como uma pessoa, com o núcleo de verdade em outro processo e um Claude de mentira.
#![cfg(unix)]
use base::{moldura::ComMoldura, prova::Prova};
use egui::{Key, Modifiers, PointerButton, pos2};
use loom::{
    nucleo::{cliente::olhar, conversas::Fase, mosaico::Rumo},
    tela::{Loom, MARCA, Pedido, Vista, visor::id_do},
};
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Command};

/// Faz o papel do Claude Code: chama o gancho que o Loom instalou, desenha o campo, grava a
/// conversa no lugar certo e devolve o que ouviu.
const CLAUDE: &str = r#"#!/usr/bin/env python3
import json, os, subprocess, sys, termios, time, tty, uuid
a = sys.argv[1:]
pasta = os.environ.get('CLAUDE_CONFIG_DIR') or os.path.expanduser('~/.claude')
login = os.path.join(pasta, '.credentials.json')
if a[:2] == ['auth', 'status']:
    print(json.dumps({'loggedIn': True, 'email': 'ana@exemplo.com', 'subscriptionType': 'max'})); sys.exit()
ident = a[a.index('--resume') + 1] if '--resume' in a else str(uuid.uuid4())
aqui = os.getcwd()
d = os.path.join(pasta, 'projects', aqui.replace('/', '-')); os.makedirs(d, exist_ok=True)
arq = os.path.join(d, ident + '.jsonl')
def avisar(evento, **mais):
    try: s = json.load(open(os.path.join(pasta, 'settings.json')))
    except Exception: return
    for g in s.get('hooks', {}).get(evento, []):
        for h in g['hooks']:
            subprocess.run(h['command'], shell=True, input=json.dumps({'session_id': ident, 'hook_event_name': evento, 'cwd': aqui, **mais}).encode())
def gravar(tipo, conteudo, **mais):
    agora = time.strftime('%Y-%m-%dT%H:%M:%S.000Z', time.gmtime())
    with open(arq, 'a') as f:
        f.write(json.dumps({'type': tipo, 'sessionId': ident, 'cwd': aqui, 'timestamp': agora, 'uuid': str(uuid.uuid4()), 'message': {'role': tipo, 'content': conteudo, **mais}}) + '\n')
antes = termios.tcgetattr(0); tty.setraw(0)
def sai(t): sys.stdout.write(t.replace('\n', '\r\n')); sys.stdout.flush()
sai('\x1b[?2004h' + ('Voltou à conversa\n' if '--resume' in a else 'Claude de mentira\n') + '❯ ')
avisar('SessionStart')
texto = ''
try:
    while True:
        b = os.read(0, 4096).decode()
        if not b: break
        texto += b.replace('\x1b[200~', '').replace('\x1b[201~', '')
        if '\x03' in texto: break
        while '\r' in texto:
            linha, texto = texto.split('\r', 1)
            if linha == '/login':
                open(login, 'w').write('{}'); sai('\nEntrou.\n❯ '); continue
            if linha.startswith('/'):
                sai(f'\nAjuste: {linha}\n❯ '); continue
            gravar('user', linha)
            if linha == 'demora': sai('\nPensando\n'); continue
            gravar('assistant', [{'type': 'text', 'text': 'Ouvi: ' + linha}], model='claude-opus-5-6', stop_reason='end_turn')
            sai(f'\n● Ouvi: {linha}\n❯ ')
finally:
    termios.tcsetattr(0, termios.TCSANOW, antes)
"#;

struct Uso {
    casa: PathBuf,
    a: Loom,
    p: Prova,
}

impl Drop for Uso {
    fn drop(&mut self) {
        // O núcleo desta casa, e só ele, sai junto com o teste.
        if let Some(c) = &self.a.cliente {
            c.mandar(&loom::nucleo::protocolo::Ida::Encerrar);
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.casa);
        }
    }
}

fn janela() -> (Loom, Prova) {
    let p = Prova::nova(MARCA, 1300., 820., true);
    (Loom::novo(&p.ctx), p)
}

impl Uso {
    fn novo() -> Self {
        let casa = std::env::temp_dir().join(format!("loom-janela-{}", std::process::id()));
        let _ = fs::remove_dir_all(&casa);
        let bin = casa.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(casa.join("projetos/loja")).unwrap();
        fs::create_dir_all(casa.join(".local/share/vigilia")).unwrap();
        let corre = casa.join("corre");
        fs::create_dir_all(&corre).unwrap();
        fs::set_permissions(&corre, fs::Permissions::from_mode(0o700)).unwrap();
        let claude = bin.join("claude");
        fs::write(&claude, CLAUDE).unwrap();
        fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(casa.join(".bashrc"), "PS1='$ '\n").unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        // SAFETY: cada teste roda em processo próprio, e isto vem antes de qualquer outra linha.
        unsafe {
            for (n, v) in [("HOME", &casa), ("LOOM_HOME", &casa.join(".loom")), ("XDG_RUNTIME_DIR", &corre), ("XDG_CONFIG_HOME", &casa.join(".config")), ("XDG_DATA_HOME", &casa.join(".local/share")), ("XDG_STATE_HOME", &casa.join(".local/state")), ("XDG_CACHE_HOME", &casa.join(".cache"))] {
                std::env::set_var(n, v);
            }
            std::env::set_var("PATH", path);
            std::env::set_var("SHELL", "/bin/bash");
            std::env::set_var("LOOM_PROGRAMA", env!("CARGO_BIN_EXE_loom"));
            std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nao/existe");
            for n in ["CLAUDE_CONFIG_DIR", "CODEX_HOME", "WAYLAND_DISPLAY", "DISPLAY"] {
                std::env::remove_var(n);
            }
        }
        let (a, p) = janela();
        let mut u = Self { casa, a, p };
        u.ate("o núcleo ligar", |a| a.cliente.is_some());
        u.a.ajustes.shell_padrao = "bash".into();
        u
    }

    fn ate(&mut self, oque: &str, serve: impl Fn(&Loom) -> bool) {
        self.p.esperar(&mut self.a, oque, |a, _| serve(a));
    }
    fn ver(&mut self, t: &str) {
        self.p.esperar(&mut self.a, &format!("ver \"{t}\""), |_, p| p.tem(t));
    }
    fn texto(&self, aba: u32) -> String {
        texto(&self.a, aba)
    }
    fn no_terminal(&mut self, aba: u32, t: &str) {
        self.ate(&format!("\"{t}\" no terminal"), |a| texto(a, aba).contains(t));
    }
    fn digitar(&mut self, t: &str) {
        self.p.digitar(&mut self.a, t);
    }
    fn tecla(&mut self, m: Modifiers, k: Key) {
        self.p.tecla(&mut self.a, m, k);
    }
    fn rodar(&mut self, t: &str) {
        self.digitar(t);
        self.tecla(Modifiers::NONE, Key::Enter);
    }
    fn clicar(&mut self, t: &str) {
        self.p.clicar(&mut self.a, t);
    }
    fn pedir(&mut self, p: Pedido) {
        self.a.pedir(p);
        self.p.assentar(&mut self.a);
    }
    fn abrir(&mut self) -> u32 {
        self.pedir(Pedido::NovoNaPasta(self.casa.join("projetos/loja").to_string_lossy().into_owned()));
        let a = self.a.aba_atual().unwrap();
        self.no_terminal(a, "$");
        self.ate("o prompt", |x| x.vivas[&a].frente.livre && !x.vivas[&a].abrindo);
        a
    }
    /// Uma conta nova pela tela, com o login feito no terminal que ela abre.
    fn conta(&mut self, nome: &str) -> String {
        loom::tela::ajustes::abrir(&mut self.a, loom::tela::ajustes::Secao::Contas);
        self.p.assentar(&mut self.a);
        self.clicar("Nova conta");
        self.p.preencher(&mut self.a, "Pessoal, Trabalho", nome);
        self.clicar("Criar");
        let id = self.a.contas.lista.last().unwrap().id.clone();
        let aba = self.a.aba_atual().unwrap();
        self.no_terminal(aba, "Entrou.");
        self.a.fechar_ja(aba);
        self.p.assentar(&mut self.a);
        id
    }
    fn com_claude(&mut self, conta: &str) -> u32 {
        self.a.abrir(loom::tela::aba::Novo { conta: Some(conta.into()), pasta: self.casa.join("projetos/loja"), ..Default::default() }, loom::tela::aba::Onde::Tela);
        let a = self.a.aba_atual().unwrap();
        self.no_terminal(a, "Claude de mentira");
        a
    }
}

fn texto(a: &Loom, aba: u32) -> String {
    let Some(v) = a.vivas.get(&aba).and_then(|v| v.vista.as_ref()) else { return String::new() };
    let t = &mut olhar(v).terminal;
    (t.primeira()..t.fim()).map(|l| t.texto_da_linha(l).0.trim_end().to_owned()).collect::<Vec<_>>().join("\n")
}

#[test]
fn digitar_dividir_e_fechar() {
    let mut u = Uso::novo();
    let a = u.abrir();
    u.rodar("echo olá $((6*7))");
    u.no_terminal(a, "olá 42");
    // Cada um do seu lado, e o teclado vai para o que tem o foco.
    u.tecla(Modifiers::CTRL | Modifiers::SHIFT | Modifiers::COMMAND, Key::D);
    let b = u.a.aba_atual().unwrap();
    assert_ne!(a, b);
    u.no_terminal(b, "$");
    assert_eq!(u.a.abas.tela().unwrap().abas().len(), 2);
    u.rodar("pwd");
    u.no_terminal(b, "/projetos/loja");
    assert!(!u.texto(a).contains("pwd"));
    u.tecla(Modifiers::CTRL | Modifiers::SHIFT | Modifiers::COMMAND, Key::ArrowLeft);
    assert_eq!(u.a.aba_atual(), Some(a));
    // Um programa rodando pergunta antes de fechar.
    u.rodar("sleep 300");
    u.ate("o sleep na frente", |x| x.vivas[&a].frente.programa == "sleep");
    assert_eq!(u.a.nome_da_aba(a), "sleep");
    u.pedir(Pedido::Fechar);
    assert!(u.a.vivas.contains_key(&a), "{}", u.p.lista());
    let botao = u.p.pecas.iter().rfind(|p| p.nome == "Fechar").unwrap().onde.center();
    u.p.clicar_em(&mut u.a, botao, PointerButton::Primary, Modifiers::NONE);
    u.ate("fechar", |x| !x.vivas.contains_key(&a));
    assert_eq!(u.a.aba_atual(), Some(b));
    u.pedir(Pedido::Reabrir);
    let c = u.a.aba_atual().unwrap();
    u.no_terminal(c, "$");
    assert_eq!(u.a.vivas.len(), 2);
}

#[test]
fn a_janela_fecha_e_o_terminal_continua() {
    let mut u = Uso::novo();
    let a = u.abrir();
    u.rodar("n=0; while true; do n=$((n+1)); echo volta $n; sleep 0.2; done");
    u.no_terminal(a, "volta 3");
    u.pedir(Pedido::Renomear);
    u.p.preencher(&mut u.a, "Nome do terminal", "Contador");
    u.clicar("Guardar");
    assert_eq!(u.a.nome_da_aba(a), "Contador");
    // Outra janela, como quem fechou e abriu o programa.
    base::janela::Programa::fim(&mut u.a);
    let (x, p) = janela();
    let velha = std::mem::replace(&mut u.a, x);
    u.p = p;
    drop(velha);
    u.ate("reencontrar", |x| x.vivas.contains_key(&a));
    u.no_terminal(a, "volta 9");
    assert!(u.texto(a).contains("volta 2\n"));
    assert_eq!(u.a.nome_da_aba(a), "Contador");
    u.tecla(Modifiers::CTRL | Modifiers::COMMAND, Key::C);
}

#[test]
fn copiar_colar_e_limpar() {
    let mut u = Uso::novo();
    let a = u.abrir();
    u.rodar("for i in $(seq 1 200); do echo linha $i; done; echo https://exemplo.com/pagina");
    u.no_terminal(a, "linha 200\n");
    u.no_terminal(a, "\nhttps://exemplo.com/pagina");
    let onde = u.p.pecas.iter().find(|p| p.nome.starts_with("Terminal ")).unwrap().onde;
    // Duas vezes na palavra: seleciona o endereço, e o menu copia.
    let alta = u.a.pintor.medidas.alta;
    let linhas = olhar(u.a.vivas[&a].vista.as_ref().unwrap()).terminal.cursor().lin as f32;
    let ponto = pos2(onde.left() + 60., onde.top() + 6. + alta * (linhas - 0.5));
    for _ in 0..2 {
        u.p.apontar(&mut u.a, ponto);
        u.p.apertar(PointerButton::Primary, true, Modifiers::NONE);
        u.p.quadro(&mut u.a);
        u.p.apertar(PointerButton::Primary, false, Modifiers::NONE);
        u.p.quadro(&mut u.a);
    }
    u.p.assentar(&mut u.a);
    u.p.clicar_em(&mut u.a, ponto, PointerButton::Secondary, Modifiers::NONE);
    assert!(u.p.tem("Copiar o endereço"), "{}", u.p.lista());
    u.clicar("Copiar");
    let c = u.p.copiado.take().unwrap_or_default();
    assert!(c.contains("exemplo.com"), "{c:?}");
    // Procurar leva até a linha.
    u.pedir(Pedido::Buscar);
    u.digitar("linha 17");
    u.ver(" de 11");
    u.tecla(Modifiers::NONE, Key::Escape);
    // Limpar apaga também o que já passou.
    u.pedir(Pedido::Limpar);
    u.ate("limpar", |x| !texto(x, a).contains("linha"));
    assert!(u.texto(a).contains('$'));
}

#[test]
fn grade_teclas_e_paleta() {
    let mut u = Uso::novo();
    let a = u.abrir();
    let b = u.abrir();
    let c = u.abrir();
    assert_eq!(u.a.abas.telas.len(), 3);
    u.pedir(Pedido::Grade);
    assert_eq!(u.p.pecas.iter().filter(|p| p.nome.starts_with("Terminal ")).count(), 3);
    u.tecla(Modifiers::ALT, Key::Num1);
    let ordem = u.a.ordem_da_lateral();
    assert_eq!(u.a.aba_atual(), Some(ordem[0]));
    u.pedir(Pedido::Grade);
    // Juntar por arrastar, pelo caminho que o soltar usa.
    u.a.mover(b, a, Some(Rumo::Baixo));
    u.p.assentar(&mut u.a);
    assert_eq!(u.a.abas.telas.len(), 2);
    u.tecla(Modifiers::CTRL | Modifiers::SHIFT | Modifiers::COMMAND, Key::P);
    u.digitar("uso e limites");
    u.tecla(Modifiers::NONE, Key::Enter);
    assert_eq!(u.a.vista, Vista::Uso);
    u.ver("Nenhum uso neste período");
    u.a.ir_para_a_aba(c);
    u.p.assentar(&mut u.a);
    assert_eq!(u.a.vista, Vista::Terminais);
    assert!(u.p.ctx.memory(|m| m.has_focus(id_do(c))));
}

#[test]
fn conta_nova_conversa_e_retomada() {
    let mut u = Uso::novo();
    let conta = u.conta("Trabalho");
    assert!(u.a.contas.logada(u.a.contas.conta(&conta).unwrap()));
    let a = u.com_claude(&conta);
    u.rodar("arruma o frete");
    u.no_terminal(a, "Ouvi: arruma o frete");
    u.ate("a conversa aparecer", |x| x.vivas[&a].conversa.as_ref().is_some_and(|c| matches!(c.fase, Fase::Espera(_))));
    let id = u.a.vivas[&a].conversa.as_ref().unwrap().id.clone();
    assert_eq!(u.a.nome_da_aba(a), "arruma o frete");
    u.rodar("demora");
    u.ate("ele trabalhar", |x| x.trabalha(a) && x.vivas[&a].conversa.as_ref().is_some_and(|c| c.fase.trabalha()));
    u.a.fechar_ja(a);
    u.p.assentar(&mut u.a);
    // Pela tela de conversas: acha, espia e continua.
    u.pedir(Pedido::Conversas);
    u.ver("arruma o frete");
    u.clicar("arruma o frete");
    u.ver("Continuar");
    u.p.esperar(&mut u.a, "a prévia", |_, p| p.tem("Ouvi: arruma o frete"));
    u.clicar("Continuar");
    if u.p.tem("Retomar assim mesmo") {
        u.clicar("Retomar assim mesmo");
    }
    let b = u.a.aba_atual().unwrap();
    u.no_terminal(b, "Voltou à conversa");
    assert_eq!(u.a.nota(b).unwrap().conversa, id);
    // Tirar a conta pergunta antes, e a pasta dela só sai se pedirem.
    let pasta = u.a.contas.conta(&conta).unwrap().casa();
    assert!(u.a.mudar_contas(|x| x.tirar(&conta, false)));
    assert!(pasta.join(".credentials.json").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn o_vigilia_fala_com_a_conversa() {
    use serde_json::{Value, json};
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
    };
    let mut u = Uso::novo();
    let conta = u.conta("Trabalho");
    let a = u.com_claude(&conta);
    let porta = u.casa.join("corre/loom-vigilia/controle.sock");
    u.ate("a porta abrir", |_| porta.exists());
    let falar = |u: &mut Uso, v: Value| -> Value {
        let porta = porta.clone();
        let t = std::thread::spawn(move || {
            let mut c = UnixStream::connect(porta).unwrap();
            c.write_all(format!("{v}\n").as_bytes()).unwrap();
            let mut l = String::new();
            BufReader::new(c).read_line(&mut l).unwrap();
            serde_json::from_str(&l).unwrap()
        });
        while !t.is_finished() {
            u.p.quadro(&mut u.a);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        t.join().unwrap()
    };
    let r = falar(&mut u, json!({"action": "list"}));
    let x = &r["tabs"][0];
    assert_eq!((r["ok"].clone(), x["sessao"].clone(), x["podeEnviar"].clone(), x["projeto"].clone(), x["perfil"].clone()), (json!(true), json!(format!("{a:08x}")), json!(true), json!("loja"), json!(conta)), "{r}");
    let (tab, sessao) = (x["sessao"].clone(), x["conversa"].clone());
    // Mensagem entra colada e confirmada; comando e tecla não passam.
    assert_eq!(falar(&mut u, json!({"action": "send", "tab": tab, "session": sessao, "text": "roda os testes"})), json!({"ok": true}));
    u.no_terminal(a, "Ouvi: roda os testes");
    assert_eq!(falar(&mut u, json!({"action": "send", "tab": tab, "session": sessao, "text": "/clear"}))["error"], "Mensagem inválida.");
    assert_eq!(falar(&mut u, json!({"action": "send", "tab": tab, "session": "0123abcd-0000-4000-8000-0123456789ab", "text": "oi"}))["error"], "A conversa mudou ou saiu da aba do Loom.");
    let r = falar(&mut u, json!({"action": "settings", "tab": tab, "session": sessao, "model": "opus", "effort": "high"}));
    assert_eq!(r["ok"], true, "{r}");
    u.no_terminal(a, "Ajuste: /model opus");
    u.no_terminal(a, "Ajuste: /effort high");
    // O mesmo pedido duas vezes abre uma conversa só.
    let novo = json!({"action": "new", "request_id": "0123abcd-0000-4000-8000-0123456789ab", "project_path": u.casa.join("projetos/loja"), "profile_id": conta});
    let r = falar(&mut u, novo.clone());
    assert_eq!(r["ok"], true, "{r}");
    let quantas = u.a.vivas.len();
    assert_eq!(falar(&mut u, novo.clone()), r);
    assert_eq!((u.a.vivas.len(), quantas), (2, 2));
    let mut outro = novo;
    outro["project_path"] = json!("/tmp");
    assert_eq!(falar(&mut u, outro)["error"], "Este pedido já pertence a outra conversa.");
    let b = u32::from_str_radix(r["tab"].as_str().unwrap(), 16).unwrap();
    u.no_terminal(b, "Claude de mentira");
    let r = falar(&mut u, json!({"action": "list", "pending_tab": format!("{b:08x}")}));
    assert_eq!(r["tabs"].as_array().unwrap().len(), 2, "{r}");
    // Retomar o que já está aberto só mostra a aba.
    let loja = u.casa.join("projetos/loja");
    let r = falar(&mut u, json!({"action": "new", "request_id": "1123abcd-0000-4000-8000-0123456789ab", "project_path": loja, "profile_id": conta, "resume_session": sessao, "existing_only": true}));
    assert_eq!(r["tab"], tab, "{r}");
    assert_eq!(u.a.aba_atual(), Some(a));
}

#[test]
fn o_filho_de_teste_responde() {
    // O Claude de mentira também precisa ser um programa válido.
    let p = std::env::temp_dir().join(format!("claude-mentira-{}", std::process::id()));
    fs::write(&p, CLAUDE).unwrap();
    let s = Command::new("python3").arg(&p).args(["auth", "status"]).output().unwrap();
    assert!(String::from_utf8_lossy(&s.stdout).contains("ana@exemplo.com"));
    fs::remove_file(&p).unwrap();
}
