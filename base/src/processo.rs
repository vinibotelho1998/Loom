//! Programas de fora que este app roda e espera: com limite de tempo, de tamanho e jeito de
//! parar no meio.
use crate::sistema::{Grupo, proteger};
use std::{
    io::{self, Read, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

/// Um jeito de pedir para parar, que pode ser copiado para outras threads.
#[derive(Clone, Default, Debug)]
pub struct Parar(Arc<AtomicBool>);

impl Parar {
    pub fn agora(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn pedido(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default, Clone)]
pub struct Saida {
    /// None quando o programa foi encerrado antes de terminar.
    pub codigo: Option<i32>,
    pub saida: Vec<u8>,
    pub erro: Vec<u8>,
    /// Passou do limite de tamanho e o resto foi deixado de lado.
    pub cortada: bool,
    pub esgotou: bool,
    pub parada: bool,
    pub durou: Duration,
}

impl Saida {
    pub fn certo(&self) -> bool {
        self.codigo == Some(0)
    }
    pub fn texto(&self) -> String {
        String::from_utf8_lossy(&self.saida).into_owned()
    }
    pub fn texto_do_erro(&self) -> String {
        String::from_utf8_lossy(&self.erro).into_owned()
    }
}

type AoLer<'a> = &'a mut dyn FnMut(&str);

#[must_use = "o programa só roda com rodar"]
pub struct Pedido<'a> {
    cmd: Command,
    entrada: Option<Vec<u8>>,
    teto: Duration,
    limite: usize,
    preso: bool,
    parar: Option<Parar>,
    linhas: Option<AoLer<'a>>,
}

impl<'a> Pedido<'a> {
    pub fn novo(cmd: Command) -> Self {
        Self { cmd, entrada: None, teto: Duration::from_secs(60), limite: 64 << 20, preso: true, parar: None, linhas: None }
    }
    pub fn entrada(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.entrada = Some(bytes.into());
        self
    }
    pub fn teto(mut self, tempo: Duration) -> Self {
        self.teto = tempo;
        self
    }
    /// Depois deste tamanho a saída é cortada e o programa encerrado, sem virar erro.
    pub fn limite(mut self, bytes: usize) -> Self {
        self.limite = bytes;
        self
    }
    /// Deixa terminar mesmo que este app feche no meio. Para o que não pode ficar pela metade.
    pub fn ate_o_fim(mut self) -> Self {
        self.preso = false;
        self
    }
    pub fn parar(mut self, parar: &Parar) -> Self {
        self.parar = Some(parar.clone());
        self
    }
    /// Recebe a saída de erro conforme chega, em pedaços que terminam em quebra de linha ou em
    /// volta ao começo, que é como os programas mostram progresso.
    pub fn ao_andar(mut self, ouvir: AoLer<'a>) -> Self {
        self.linhas = Some(ouvir);
        self
    }

    pub fn rodar(mut self) -> io::Result<Saida> {
        enum Chegou {
            Saida(Vec<u8>),
            Erro(Vec<u8>),
            Fim,
        }
        let inicio = Instant::now();
        proteger(&mut self.cmd, self.preso);
        let mut filho = self
            .cmd
            .stdin(if self.entrada.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let grupo = Grupo::de(&filho, self.preso);
        if let (Some(bytes), Some(mut boca)) = (self.entrada.take(), filho.stdin.take()) {
            thread::spawn(move || boca.write_all(&bytes));
        }
        let (envio, chegada) = channel();
        let ler = |mut de: Box<dyn Read + Send>, para: std::sync::mpsc::Sender<Chegou>, embrulha: fn(Vec<u8>) -> Chegou| {
            thread::spawn(move || {
                let mut pedaco = vec![0u8; 64 << 10];
                while let Ok(n) = de.read(&mut pedaco) {
                    if n == 0 || para.send(embrulha(pedaco[..n].to_vec())).is_err() {
                        break;
                    }
                }
                let _ = para.send(Chegou::Fim);
            })
        };
        ler(Box::new(filho.stdout.take().unwrap()), envio.clone(), Chegou::Saida);
        ler(Box::new(filho.stderr.take().unwrap()), envio, Chegou::Erro);

        let mut r = Saida::default();
        let mut resto = Vec::new();
        let mut abertos = 2;
        let mut encerrando: Option<Instant> = None;
        let mut saiu: Option<(Instant, Option<i32>)> = None;
        loop {
            match chegada.recv_timeout(Duration::from_millis(if abertos == 0 { 2 } else { 25 })) {
                Ok(Chegou::Saida(b)) => {
                    let cabe = self.limite.saturating_sub(r.saida.len());
                    r.saida.extend_from_slice(&b[..b.len().min(cabe)]);
                    if b.len() > cabe && !r.cortada {
                        r.cortada = true;
                        grupo.encerrar(false);
                        encerrando = Some(Instant::now());
                    }
                }
                Ok(Chegou::Erro(b)) => {
                    if let Some(ouvir) = &mut self.linhas {
                        resto.extend_from_slice(&b);
                        while let Some(i) = resto.iter().position(|c| *c == b'\n' || *c == b'\r') {
                            let linha: Vec<u8> = resto.drain(..=i).collect();
                            ouvir(String::from_utf8_lossy(&linha[..i]).trim_end());
                        }
                    }
                    let cabe = (1usize << 20).saturating_sub(r.erro.len());
                    r.erro.extend_from_slice(&b[..b.len().min(cabe)]);
                }
                Ok(Chegou::Fim) => abertos -= 1,
                Err(RecvTimeoutError::Disconnected) => abertos = 0,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if saiu.is_none()
                && let Some(s) = filho.try_wait()?
            {
                saiu = Some((Instant::now(), s.code()));
            }
            if let Some((quando, codigo)) = saiu {
                // Um neto pode segurar a saída aberta para sempre. Espera só mais um pouco.
                if abertos == 0 || quando.elapsed() > Duration::from_millis(400) {
                    r.codigo = codigo;
                    break;
                }
            }
            match encerrando {
                None => {
                    r.esgotou = inicio.elapsed() > self.teto;
                    r.parada = self.parar.as_ref().is_some_and(Parar::pedido);
                    if r.esgotou || r.parada {
                        grupo.encerrar(false);
                        encerrando = Some(Instant::now());
                    }
                }
                Some(q) if q.elapsed() > Duration::from_millis(1500) => grupo.encerrar(true),
                Some(_) => {}
            }
        }
        if r.cortada || r.esgotou || r.parada {
            r.codigo = None;
        }
        if let Some(ouvir) = &mut self.linhas
            && !resto.is_empty()
        {
            ouvir(String::from_utf8_lossy(&resto).trim_end());
        }
        r.durou = inicio.elapsed();
        Ok(r)
    }
}

#[cfg(all(test, unix))]
mod testes {
    use super::*;

    fn sh<'a>(texto: &str) -> Pedido<'a> {
        let mut c = Command::new("sh");
        c.args(["-c", texto]);
        Pedido::novo(c)
    }

    #[test]
    fn saida_erro_e_codigo() {
        let r = sh("echo oi; echo ruim >&2; exit 3").rodar().unwrap();
        assert_eq!((r.codigo, r.texto().as_str(), r.texto_do_erro().as_str()), (Some(3), "oi\n", "ruim\n"));
        assert!(r.durou < Duration::from_millis(800));
    }

    #[test]
    fn entrada_grande_nao_trava() {
        let muito = vec![b'x'; 3 << 20];
        let r = sh("cat").entrada(muito.clone()).rodar().unwrap();
        assert!(r.certo() && r.saida == muito);
        assert!(sh("true").entrada(muito).rodar().unwrap().certo());
    }

    #[test]
    fn corta_quando_passa_do_tamanho() {
        let r = sh("yes").limite(100_000).rodar().unwrap();
        assert!(r.cortada && r.saida.len() == 100_000 && r.codigo.is_none());
    }

    #[test]
    fn tempo_e_parada() {
        let r = sh("sleep 30").teto(Duration::from_millis(100)).rodar().unwrap();
        assert!(r.esgotou && r.durou < Duration::from_secs(2));
        let p = Parar::default();
        let q = p.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            q.agora();
        });
        // Nem quem ignora o pedido educado escapa, nem os filhos dele.
        let r = sh("trap '' TERM; sleep 30 & while true; do sleep 1; done").parar(&p).rodar().unwrap();
        assert!(r.parada && r.durou < Duration::from_secs(4), "{:?}", r.durou);
    }

    #[test]
    fn neto_segurando_a_saida() {
        let r = sh("sleep 20 & echo pronto").rodar().unwrap();
        assert_eq!(r.texto(), "pronto\n");
        assert!(r.durou < Duration::from_secs(2), "{:?}", r.durou);
    }

    #[test]
    fn progresso_chega_em_pedacos() {
        let mut visto = Vec::new();
        let mut ouvir = |l: &str| visto.push(l.to_owned());
        sh(r"printf 'a 1%%\ra 50%%\ra 100%%\nfim' >&2").ao_andar(&mut ouvir).rodar().unwrap();
        assert_eq!(visto, ["a 1%", "a 50%", "a 100%", "fim"]);
    }
}
