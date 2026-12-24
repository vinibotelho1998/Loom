//! O núcleo: dono dos terminais. A janela pode fechar, cair ou ser atualizada, e o que está
//! rodando continua.
use super::{
    canal::{Fluxo, Porta},
    protocolo::{self, Guardado, Ida, Quadro, VERSAO, Viva, Volta},
    pty::{Frente, Pedido, Pty},
};
use crate::terminal::{CoresDoTema, Terminal};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{self, Read, Write},
    net::Shutdown,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn pegar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Aba {
    numero: u32,
    pty: Pty,
    espelho: Mutex<Terminal>,
    nota: Mutex<serde_json::Value>,
    saiu: Mutex<Option<i32>>,
    frente: Mutex<Frente>,
    /// Vira nada quando a pessoa fecha a aba: depois disso ninguém escreve mais o arquivo.
    guardar_em: Mutex<Option<PathBuf>>,
    /// Mudou desde a última vez que foi para o disco.
    suja: AtomicBool,
}

/// Uma janela ligada. O que vai para ela espera numa fila com teto.
struct Janela {
    fila: Mutex<(VecDeque<Arc<[u8]>>, usize)>,
    mudou: Condvar,
    viva: AtomicBool,
    vendo: Mutex<HashSet<u32>>,
    canal: Fluxo,
}

/// Quanto pode esperar na fila de uma janela antes de o programa que escreve esperar também.
const FILA: usize = 8 << 20;
/// Uma janela que não lê por este tempo é desligada: ela não pode parar os agentes.
const PACIENCIA: Duration = Duration::from_secs(5);

impl Janela {
    fn mandar(&self, b: Arc<[u8]>) {
        if self.viva.load(Ordering::Relaxed) {
            let mut f = pegar(&self.fila);
            f.1 += b.len();
            f.0.push_back(b);
            self.mudou.notify_all();
        }
    }

    fn papel(&self, p: &Volta) {
        self.mandar(protocolo::papel(p).into());
    }

    fn esperar_vazao(&self) {
        let ate = Instant::now() + PACIENCIA;
        let mut f = pegar(&self.fila);
        while f.1 > FILA && self.viva.load(Ordering::Relaxed) {
            let Some(resta) = ate.checked_duration_since(Instant::now()) else {
                drop(f);
                return self.derrubar();
            };
            f = self.mudou.wait_timeout(f, resta).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    fn derrubar(&self) {
        self.viva.store(false, Ordering::Relaxed);
        let _ = self.canal.shutdown(Shutdown::Both);
        self.mudou.notify_all();
    }

    fn escrever(&self, mut em: impl Write) {
        loop {
            let b = {
                let mut f = pegar(&self.fila);
                loop {
                    if !self.viva.load(Ordering::Relaxed) {
                        return;
                    }
                    if let Some(b) = f.0.pop_front() {
                        break b;
                    }
                    f = self.mudou.wait(f).unwrap_or_else(PoisonError::into_inner);
                }
            };
            if em.write_all(&b).is_err() {
                return self.derrubar();
            }
            pegar(&self.fila).1 -= b.len();
            self.mudou.notify_all();
        }
    }
}

#[derive(Default)]
struct Nucleo {
    abas: Mutex<HashMap<u32, Arc<Aba>>>,
    janelas: Mutex<Vec<Arc<Janela>>>,
    cores: Mutex<(CoresDoTema, usize)>,
    /// Quando a última janela ou aba mexeu em algo.
    ultima_vez: Mutex<Option<Instant>>,
    encerrar: AtomicBool,
}

/// Atende até não haver mais terminal nem janela.
pub fn rodar() -> io::Result<()> {
    #[cfg(unix)]
    // SAFETY: fechar a sessão que abriu a janela não pode encerrar o núcleo.
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    let Some(porta) = Porta::abrir()? else { return Ok(()) };
    let n = Arc::new(Nucleo { cores: Mutex::new((CoresDoTema::default(), 20_000)), ultima_vez: Mutex::new(Some(Instant::now())), ..Default::default() });
    let porta = Arc::new(porta);
    let (atende, nucleo) = (porta.clone(), n.clone());
    thread::spawn(move || {
        while let Ok(f) = atende.atender() {
            let n = nucleo.clone();
            let senha = atende.senha.clone();
            thread::spawn(move || n.janela(f, &senha));
        }
    });
    n.vigiar();
    n.guardar_todas();
    let abas: Vec<Arc<Aba>> = pegar(&n.abas).drain().map(|(_, a)| a).collect();
    if !abas.is_empty() {
        abas.iter().for_each(|a| a.pty.encerrar());
        // O tempo de quem ignora o aviso ser encerrado à força.
        let ate = Instant::now() + Duration::from_millis(3500);
        while Instant::now() < ate && abas.iter().any(|a| pegar(&a.saiu).is_none()) {
            thread::sleep(Duration::from_millis(30));
        }
    }
    porta.apagar();
    Ok(())
}

impl Nucleo {
    /// Olha de tempos em tempos quem está na frente, guarda o que mudou e vê se ainda é preciso.
    fn vigiar(&self) {
        let mut guardou = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(400));
            if self.encerrar.load(Ordering::Relaxed) {
                return;
            }
            let abas: Vec<Arc<Aba>> = pegar(&self.abas).values().cloned().collect();
            let vivas = abas.iter().filter(|a| pegar(&a.saiu).is_none());
            let ha_janela = !pegar(&self.janelas).is_empty();
            if ha_janela {
                for a in vivas.clone() {
                    let f = a.pty.frente();
                    let mut antes = pegar(&a.frente);
                    if *antes != f {
                        antes.clone_from(&f);
                        drop(antes);
                        self.a_todas(&Volta::Frente { aba: a.numero, frente: f });
                    }
                }
            }
            if guardou.elapsed() > Duration::from_secs(20) {
                self.guardar_todas();
                guardou = Instant::now();
            }
            if ha_janela || vivas.count() > 0 {
                *pegar(&self.ultima_vez) = Some(Instant::now());
            } else if pegar(&self.ultima_vez).is_none_or(|t| t.elapsed() > Duration::from_secs(4)) {
                return;
            }
        }
    }

    fn guardar_todas(&self) {
        let abas: Vec<Arc<Aba>> = pegar(&self.abas).values().cloned().collect();
        abas.iter().for_each(|a| a.guardar());
    }

    fn a_todas(&self, p: &Volta) {
        let b: Arc<[u8]> = protocolo::papel(p).into();
        pegar(&self.janelas).iter().for_each(|j| j.mandar(b.clone()));
    }

    fn janela(self: Arc<Self>, canal: Fluxo, senha: &str) {
        // Quem liga e não diz nada não fica ocupando lugar.
        let _ = canal.set_read_timeout(Some(Duration::from_secs(10)));
        let (Ok(mut le), Ok(escreve)) = (canal.try_clone(), canal.try_clone()) else { return };
        let Ok(Quadro::Papel(p)) = protocolo::ler(&mut le) else { return };
        let Ok(Ida::Ola { versao, senha: veio, cores, historico }) = serde_json::from_slice(&p) else { return };
        if veio != senha {
            return;
        }
        let j = Arc::new(Janela { fila: Mutex::default(), mudou: Condvar::new(), viva: AtomicBool::new(true), vendo: Mutex::default(), canal });
        let quem_escreve = j.clone();
        thread::spawn(move || quem_escreve.escrever(escreve));
        if versao != VERSAO {
            j.papel(&Volta::Recusado(format!("este núcleo fala a versão {VERSAO}")));
            thread::sleep(Duration::from_millis(200));
            return j.derrubar();
        }
        let _ = j.canal.set_read_timeout(None);
        self.vestir(cores, historico);
        {
            // Com a lista na mão, nenhuma aba nasce entre a resposta e a entrada na lista.
            let abas = pegar(&self.abas);
            let vivas = abas
                .values()
                .map(|a| Viva { aba: a.numero, pid: a.pty.pid(), nota: pegar(&a.nota).clone(), saiu: *pegar(&a.saiu), frente: pegar(&a.frente).clone() })
                .collect();
            j.papel(&Volta::Ola { versao: VERSAO, abas: vivas });
            pegar(&self.janelas).push(j.clone());
        }
        while let Ok(q) = protocolo::ler(&mut le) {
            match q {
                Quadro::Dados(aba, b) => {
                    if let Some(a) = self.aba(aba) {
                        a.pty.escrever(b);
                    }
                }
                Quadro::Papel(p) => match serde_json::from_slice::<Ida>(&p) {
                    Ok(ida) => self.obedecer(&j, ida),
                    Err(_) => break,
                },
                _ => break,
            }
        }
        j.derrubar();
        pegar(&self.janelas).retain(|x| !Arc::ptr_eq(x, &j));
        *pegar(&self.ultima_vez) = Some(Instant::now());
    }

    fn aba(&self, n: u32) -> Option<Arc<Aba>> {
        pegar(&self.abas).get(&n).cloned()
    }

    fn vestir(&self, cores: CoresDoTema, historico: usize) {
        for a in pegar(&self.abas).values() {
            let mut t = pegar(&a.espelho);
            t.vestir(cores.clone());
            t.guardar_ate(historico);
            let r = t.respostas();
            if !r.is_empty() {
                a.pty.escrever(r);
            }
        }
        *pegar(&self.cores) = (cores, historico);
    }

    fn obedecer(self: &Arc<Self>, j: &Arc<Janela>, ida: Ida) {
        match ida {
            Ida::Ola { .. } => {}
            Ida::Abrir { aba, pedido, antes, aviso, guardar_em, nota } => match self.abrir(aba, &pedido, antes, &aviso, guardar_em, nota) {
                Ok(pid) => self.a_todas(&Volta::Abriu { aba, pid }),
                Err(e) => j.papel(&Volta::Falhou { aba, erro: motivo(&e, &pedido) }),
            },
            Ida::Ligar { aba } => {
                if let Some(a) = self.aba(aba) {
                    let mut t = pegar(&a.espelho);
                    let texto = t.despejar(usize::MAX);
                    j.mandar(protocolo::inteiro(aba, t.cols() as u16, t.rows() as u16, texto.as_bytes()).into());
                    pegar(&j.vendo).insert(aba);
                }
            }
            Ida::Desligar { aba } => {
                pegar(&j.vendo).remove(&aba);
            }
            Ida::Limpar { aba } => {
                if let Some(a) = self.aba(aba) {
                    // O shell redesenha o prompt no alto, e só depois o passado sai: há shell que
                    // empurra a tela para o passado antes de limpar.
                    a.pty.escrever(b"\x0c".to_vec());
                    let n = self.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(150));
                        n.mostrar(&a, b"\x1b[3J");
                    });
                }
            }
            Ida::Medida { aba, cols, rows } => {
                if let Some(a) = self.aba(aba) {
                    let mut t = pegar(&a.espelho);
                    if (t.cols(), t.rows()) != (cols.max(2) as usize, rows.max(1) as usize) {
                        t.medida(cols as usize, rows as usize);
                        // A janela muda de tamanho no mesmo ponto da conversa que o espelho.
                        let b: Arc<[u8]> = protocolo::medida(aba, cols, rows).into();
                        self.vendo(aba).iter().for_each(|j| j.mandar(b.clone()));
                        a.pty.medida(cols, rows);
                    }
                }
            }
            Ida::Nota { aba, nota } => {
                if let Some(a) = self.aba(aba) {
                    *pegar(&a.nota) = nota;
                }
            }
            Ida::Fechar { aba } => {
                let a = pegar(&self.abas).remove(&aba);
                if let Some(a) = a {
                    if let Some(p) = pegar(&a.guardar_em).take() {
                        let _ = std::fs::remove_file(p);
                    }
                    a.pty.encerrar();
                }
            }
            Ida::Cores { cores, historico } => self.vestir(cores, historico),
            Ida::Encerrar => self.encerrar.store(true, Ordering::Relaxed),
        }
    }

    fn vendo(&self, aba: u32) -> Vec<Arc<Janela>> {
        pegar(&self.janelas).iter().filter(|j| pegar(&j.vendo).contains(&aba)).cloned().collect()
    }

    fn abrir(self: &Arc<Self>, numero: u32, p: &Pedido, antes: Option<Guardado>, aviso: &str, guardar_em: Option<PathBuf>, nota: serde_json::Value) -> io::Result<u32> {
        if self.aba(numero).is_some() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let (cores, historico) = pegar(&self.cores).clone();
        let mut t = Terminal::novo(p.cols as usize, p.rows as usize, historico);
        if let Some(g) = antes {
            t.medida(g.cols as usize, g.rows as usize);
            t.alimentar(g.texto.as_bytes());
            t.medida(p.cols as usize, p.rows as usize);
            t.assentar(aviso);
        }
        if cfg!(windows) {
            t.deixar_a_tela();
        }
        t.vestir(cores);
        let (pty, leitura, espera) = Pty::abrir(p)?;
        let pid = pty.pid();
        let a = Arc::new(Aba { numero, pty, espelho: Mutex::new(t), nota: Mutex::new(nota), saiu: Mutex::default(), frente: Mutex::default(), guardar_em: Mutex::new(guardar_em), suja: AtomicBool::new(true) });
        pegar(&self.abas).insert(numero, a.clone());
        let acabou = Arc::new((Mutex::new(false), Condvar::new()));
        let (n, x, fim) = (self.clone(), a.clone(), acabou.clone());
        thread::spawn(move || {
            n.ler(&x, leitura);
            *pegar(&fim.0) = true;
            fim.1.notify_all();
        });
        let n = self.clone();
        thread::spawn(move || {
            let codigo = espera.esperar();
            #[cfg(windows)]
            {
                // O console ainda pode ter algo a mostrar; fechá-lo solta o resto.
                thread::sleep(Duration::from_millis(150));
                a.pty.fechar();
            }
            // Espera a última linha chegar. Quem ficou em segundo plano pode segurar o terminal.
            let trava = pegar(&acabou.0);
            drop(acabou.1.wait_timeout_while(trava, Duration::from_millis(700), |a| !*a));
            *pegar(&a.saiu) = Some(codigo);
            a.guardar();
            n.a_todas(&Volta::Saiu { aba: numero, codigo });
        });
        Ok(pid)
    }

    fn ler(&self, a: &Aba, mut leitura: impl Read) {
        let mut b = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = leitura.read(&mut b) {
            self.mostrar(a, &b[..n]).iter().for_each(|j| j.esperar_vazao());
        }
    }

    /// Passa pelo espelho e por todas as janelas que olham esta aba.
    fn mostrar(&self, a: &Aba, b: &[u8]) -> Vec<Arc<Janela>> {
        let vendo;
        let r;
        {
            let mut t = pegar(&a.espelho);
            t.alimentar(b);
            r = t.respostas();
            t.avisos();
            // Com o espelho na mão, a ordem de quem olha é a mesma de quem guarda.
            vendo = self.vendo(a.numero);
            if !vendo.is_empty() {
                let q: Arc<[u8]> = protocolo::dados(a.numero, b).into();
                vendo.iter().for_each(|j| j.mandar(q.clone()));
            }
        }
        if !r.is_empty() {
            a.pty.escrever(r);
        }
        a.suja.store(true, Ordering::Relaxed);
        vendo
    }
}

impl Aba {
    fn guardar(&self) {
        /// Linhas que vão para o disco.
        const TETO: usize = 4000;
        let em = pegar(&self.guardar_em);
        let Some(p) = &*em else { return };
        if !self.suja.swap(false, Ordering::Relaxed) {
            return;
        }
        let g = {
            let mut t = pegar(&self.espelho);
            Guardado { em: chrono::Utc::now().timestamp(), cols: t.cols() as u16, rows: t.rows() as u16, texto: t.despejar(TETO) }
        };
        let feito = serde_json::to_vec(&g).map_err(Into::into).and_then(|b| base::dados::gravar_ligeiro(p, &b));
        if let Err(e) = feito {
            eprintln!("histórico não guardado em {}: {e}", p.display());
            self.suja.store(true, Ordering::Relaxed);
        }
    }
}

fn motivo(e: &io::Error, p: &Pedido) -> String {
    match e.kind() {
        io::ErrorKind::NotFound => format!("Não achei {}.", p.programa.display()),
        io::ErrorKind::PermissionDenied => format!("O sistema não deixou abrir {}.", p.programa.display()),
        io::ErrorKind::AlreadyExists => "Este terminal já está aberto.".into(),
        _ => format!("Não deu para abrir {}: {e}", p.programa.display()),
    }
}
