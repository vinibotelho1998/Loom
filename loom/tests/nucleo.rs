//! A janela e o núcleo de verdade, em processos separados.
use loom::{
    nucleo::{
        cliente::{Cliente, Noticia, Vista, olhar},
        protocolo::{Guardado, Ida},
        pty::Pedido,
    },
    terminal::{Aviso, CoresDoTema},
};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

/// Um núcleo por vez: todos dividem a mesma raiz de teste.
static UM_POR_VEZ: Mutex<()> = Mutex::new(());

fn preparar() -> PathBuf {
    let p = std::env::temp_dir().join(format!("loom-nucleo-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&p);
    // SAFETY: com a trava na mão, nenhum outro teste lê o ambiente ao mesmo tempo.
    unsafe {
        std::env::set_var("LOOM_HOME", &p);
        std::env::set_var("LOOM_PROGRAMA", env!("CARGO_BIN_EXE_loom"));
    }
    p
}

struct Janela {
    c: Cliente,
    n: Receiver<Noticia>,
}

fn ligar() -> (Janela, Vec<loom::nucleo::protocolo::Viva>) {
    let (manda, n) = channel();
    let (c, vivas) = Cliente::ligar(&CoresDoTema::default(), 1000, move |x| drop(manda.send(x))).unwrap();
    (Janela { c, n }, vivas)
}

impl Janela {
    fn esperar(&self, oque: &str, serve: impl Fn(&Noticia) -> bool) -> Noticia {
        let ate = Instant::now() + Duration::from_secs(15);
        while Instant::now() < ate {
            if let Ok(n) = self.n.recv_timeout(Duration::from_millis(100))
                && serve(&n)
            {
                return n;
            }
        }
        panic!("não veio: {oque}");
    }
}

fn texto(v: &Vista) -> String {
    let t = &mut olhar(v).terminal;
    (t.primeira()..t.fim()).map(|l| t.texto_da_linha(l).0.trim_end().to_owned()).collect::<Vec<_>>().join("\n").trim_end().to_owned()
}

fn ate(v: &Vista, oque: &str) -> String {
    let fim = Instant::now() + Duration::from_secs(15);
    while Instant::now() < fim {
        let t = texto(v);
        if t.contains(oque) {
            return t;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    panic!("não apareceu {oque:?} em {:?}", texto(v));
}

fn shell(comando: &str) -> Pedido {
    if cfg!(windows) {
        let raiz = std::env::var("SystemRoot").unwrap_or("C:\\windows".into());
        return Pedido {
            programa: format!("{raiz}\\system32\\cmd.exe").into(),
            args: vec!["/d".into()],
            cauda: (!comando.is_empty()).then(|| format!("/c {comando}")),
            ambiente: std::env::vars().filter(|(n, _)| !n.starts_with('=')).collect(),
            pasta: "C:\\".into(),
            cols: 60,
            rows: 12,
        };
    }
    Pedido {
        programa: "/bin/sh".into(),
        args: if comando.is_empty() { vec![] } else { vec!["-c".into(), comando.into()] },
        ambiente: vec![("PATH".into(), "/usr/bin:/bin".into()), ("PS1".into(), "ok> ".into())],
        pasta: "/".into(),
        cols: 60,
        rows: 12,
        ..Default::default()
    }
}

fn encerrar(j: Janela) {
    j.c.mandar(&Ida::Encerrar);
    j.esperar("o núcleo sair", |n| *n == Noticia::Caiu);
    std::thread::sleep(Duration::from_millis(200));
}

#[test]
fn a_janela_fecha_e_o_terminal_continua() {
    let _um = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    preparar();
    let (j, vivas) = ligar();
    assert!(vivas.is_empty());
    let v = j.c.abrir(0xab, shell(""), None, String::new(), None, serde_json::json!({"apelido": "um"}));
    ate(&v, ">");
    j.c.escrever(0xab, b"echo primeira\r");
    ate(&v, "\nprimeira");
    j.esperar("abriu", |n| matches!(n, Noticia::Abriu(0xab, _)));
    drop(j);
    // Outra janela encontra o terminal do jeito que ele estava.
    let (j, vivas) = ligar();
    assert_eq!((vivas.len(), vivas[0].aba, vivas[0].nota["apelido"].as_str()), (1, 0xab, Some("um")));
    let v = j.c.ver(0xab);
    ate(&v, "\nprimeira");
    j.c.escrever(0xab, b"echo segunda\r");
    ate(&v, "\nsegunda");
    // O tamanho muda nos dois lados.
    j.c.mandar(&Ida::Medida { aba: 0xab, cols: 40, rows: 9 });
    let fim = Instant::now() + Duration::from_secs(5);
    while olhar(&v).terminal.cols() != 40 {
        assert!(Instant::now() < fim, "o tamanho não chegou");
        std::thread::sleep(Duration::from_millis(10));
    }
    if cfg!(unix) {
        j.c.escrever(0xab, b"stty size\r");
        ate(&v, "\n9 40");
    }
    j.c.fechar(0xab);
    encerrar(j);
}

#[test]
fn diz_quando_acaba_e_quando_nao_abre() {
    let _um = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    preparar();
    let (j, _) = ligar();
    let v = j.c.abrir(1, shell(if cfg!(windows) { "echo tchau & exit 3" } else { "echo tchau; exit 3" }), None, String::new(), None, serde_json::Value::Null);
    assert_eq!(j.esperar("saiu", |n| matches!(n, Noticia::Saiu(1, _))), Noticia::Saiu(1, 3));
    ate(&v, "tchau");
    j.c.abrir(2, Pedido { programa: "/nao/existe".into(), ..shell("") }, None, String::new(), None, serde_json::Value::Null);
    let Noticia::Falhou(2, m) = j.esperar("falhou", |n| matches!(n, Noticia::Falhou(..))) else { panic!() };
    assert!(m.contains("/nao/existe"), "{m}");
    encerrar(j);
}

#[test]
fn volta_do_disco_com_o_texto() {
    let _um = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let arq = preparar().join("h.json");
    let _ = std::fs::remove_file(&arq);
    let (j, _) = ligar();
    let v = j.c.abrir(5, shell(""), None, String::new(), Some(arq.clone()), serde_json::Value::Null);
    ate(&v, ">");
    j.c.escrever(5, b"echo guardado\r");
    ate(&v, "\nguardado");
    encerrar(j);
    let g: Guardado = serde_json::from_slice(&std::fs::read(&arq).unwrap()).unwrap();
    assert!(g.texto.contains("guardado"));
    let (j, _) = ligar();
    let v = j.c.abrir(6, shell(""), Some(g), "── Restaurado ──".into(), Some(arq.clone()), serde_json::Value::Null);
    let t = ate(&v, "Restaurado ──\n");
    assert!(t.contains("\nguardado"), "{t}");
    j.c.fechar(6);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!arq.exists(), "fechar a aba apaga o que estava guardado");
    encerrar(j);
}

#[cfg(unix)]
#[test]
fn responde_as_perguntas_e_leva_os_avisos() {
    let _um = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    preparar();
    let (j, _) = ligar();
    // Só o núcleo responde: chegando duas respostas, o segundo `read` veria a sobra.
    let v = j.c.abrir(7, shell(r#"stty raw -echo; printf '\033]2;nome\007\033[6n'; dd bs=1 count=6 2>/dev/null | od -An -c; stty -icanon min 0 time 3; dd bs=1 count=1 2>/dev/null | wc -c"#), None, String::new(), None, serde_json::Value::Null);
    let n = j.esperar("título", |n| matches!(n, Noticia::Avisos(7, _)));
    assert_eq!(n, Noticia::Avisos(7, vec![Aviso::Titulo("nome".into())]));
    let t = ate(&v, "  0");
    assert!(t.contains("033   [   1   ;   1   R"), "{t}");
    encerrar(j);
}

/// Muita saída de uma vez: nada se perde e quem digita não espera.
#[cfg(unix)]
#[test]
fn aguenta_muita_saida() {
    let _um = UM_POR_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    preparar();
    let (j, _) = ligar();
    let v = j.c.abrir(8, shell("seq 1 400000; echo acabou"), None, String::new(), None, serde_json::Value::Null);
    let antes = Instant::now();
    let t = ate(&v, "acabou");
    eprintln!("quatrocentas mil linhas em {:?}", antes.elapsed());
    let l: Vec<&str> = t.lines().collect();
    assert_eq!(l[l.len() - 2], "400000");
    assert_eq!(l[0].parse::<usize>().unwrap() + l.len() - 2, 400000);
    encerrar(j);
}
