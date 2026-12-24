//! O lado da janela: liga no núcleo e mantém uma cópia fiel de cada terminal que ela mostra.
use super::{
    canal::{self, Fluxo},
    protocolo::{self, Guardado, Ida, Quadro, VERSAO, Viva, Volta},
    pty::{Frente, Pedido},
};
use crate::terminal::{Aviso, CoresDoTema, Terminal};
use std::{
    collections::HashMap,
    io,
    net::Shutdown,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Sender, channel},
    },
    thread,
    time::Instant,
};

/// Um terminal à vista, com a hora da última saída dele.
pub struct Tela {
    pub terminal: Terminal,
    pub saida: Option<Instant>,
    /// O núcleo já mandou o terminal inteiro.
    pub chegou: bool,
}

pub type Vista = Arc<Mutex<Tela>>;

pub fn olhar(v: &Vista) -> MutexGuard<'_, Tela> {
    v.lock().unwrap_or_else(PoisonError::into_inner)
}

/// O que a janela fica sabendo.
#[derive(Debug, PartialEq)]
pub enum Noticia {
    Abriu(u32, u32),
    Falhou(u32, String),
    Saiu(u32, i32),
    Frente(u32, Frente),
    /// O terminal pediu algo ao mundo de fora.
    Avisos(u32, Vec<Aviso>),
    /// Mudou o que está desenhado.
    Mudou(u32),
    /// O núcleo sumiu.
    Caiu,
}

type Vistas = Arc<Mutex<HashMap<u32, Vista>>>;

pub struct Cliente {
    fila: Sender<Vec<u8>>,
    vistas: Vistas,
    canal: Fluxo,
    historico: usize,
}

impl Cliente {
    /// Liga, abrindo o núcleo quando preciso, e diz o que já estava aberto nele.
    pub fn ligar(cores: &CoresDoTema, historico: usize, ouvir: impl Fn(Noticia) + Send + 'static) -> io::Result<(Self, Vec<Viva>)> {
        let (canal, senha) = canal::ligar_ou_abrir()?;
        Self::pelo_canal(canal, senha, cores, historico, ouvir)
    }

    fn pelo_canal(canal: Fluxo, senha: String, cores: &CoresDoTema, historico: usize, ouvir: impl Fn(Noticia) + Send + 'static) -> io::Result<(Self, Vec<Viva>)> {
        let (mut le, mut escreve) = (io::BufReader::with_capacity(128 * 1024, canal.try_clone()?), canal.try_clone()?);
        canal.set_read_timeout(Some(std::time::Duration::from_secs(8)))?;
        protocolo::mandar(&mut escreve, &protocolo::papel(&Ida::Ola { versao: VERSAO, senha, cores: cores.clone(), historico }))?;
        let Quadro::Papel(p) = protocolo::ler(&mut le)? else { return Err(io::ErrorKind::InvalidData.into()) };
        let vivas = match serde_json::from_slice(&p)? {
            Volta::Ola { abas, .. } => abas,
            Volta::Recusado(m) => return Err(io::Error::other(m)),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        };
        canal.set_read_timeout(None)?;
        let (fila, sai) = channel::<Vec<u8>>();
        thread::spawn(move || {
            for b in sai {
                if protocolo::mandar(&mut escreve, &b).is_err() {
                    break;
                }
            }
        });
        let vistas = Vistas::default();
        let v = vistas.clone();
        thread::spawn(move || {
            while let Ok(q) = protocolo::ler(&mut le) {
                receber(&v, q, &ouvir);
            }
            ouvir(Noticia::Caiu);
        });
        Ok((Self { fila, vistas, canal, historico }, vivas))
    }

    pub fn mandar(&self, p: &Ida) {
        let _ = self.fila.send(protocolo::papel(p));
    }

    pub fn escrever(&self, aba: u32, b: &[u8]) {
        if !b.is_empty() {
            let _ = self.fila.send(protocolo::dados(aba, b));
        }
    }

    /// Abre um terminal e já fica vendo.
    pub fn abrir(&self, aba: u32, pedido: Pedido, antes: Option<Guardado>, aviso: String, guardar_em: Option<PathBuf>, nota: serde_json::Value) -> Vista {
        let v = self.vista(aba, pedido.cols, pedido.rows);
        self.mandar(&Ida::Abrir { aba, pedido: Box::new(pedido), antes, aviso, guardar_em, nota });
        self.mandar(&Ida::Ligar { aba });
        v
    }

    /// Passa a ver um terminal que já estava aberto.
    pub fn ver(&self, aba: u32) -> Vista {
        let v = self.vista(aba, 80, 24);
        self.mandar(&Ida::Ligar { aba });
        v
    }

    fn vista(&self, aba: u32, cols: u16, rows: u16) -> Vista {
        let mut terminal = Terminal::novo(cols as usize, rows as usize, self.historico);
        if cfg!(windows) {
            terminal.deixar_a_tela();
        }
        let v = Arc::new(Mutex::new(Tela { terminal, saida: None, chegou: false }));
        self.vistas.lock().unwrap_or_else(PoisonError::into_inner).insert(aba, v.clone());
        v
    }

    pub fn fechar(&self, aba: u32) {
        self.vistas.lock().unwrap_or_else(PoisonError::into_inner).remove(&aba);
        self.mandar(&Ida::Fechar { aba });
    }

    pub fn vestir(&mut self, cores: &CoresDoTema, historico: usize) {
        self.historico = historico;
        for v in self.vistas.lock().unwrap_or_else(PoisonError::into_inner).values() {
            olhar(v).terminal.guardar_ate(historico);
        }
        self.mandar(&Ida::Cores { cores: cores.clone(), historico });
    }
}

impl Drop for Cliente {
    fn drop(&mut self) {
        let _ = self.canal.shutdown(Shutdown::Read);
    }
}

fn receber(vistas: &Vistas, q: Quadro, ouvir: &impl Fn(Noticia)) {
    let achar = |aba: u32| vistas.lock().unwrap_or_else(PoisonError::into_inner).get(&aba).cloned();
    match q {
        Quadro::Papel(p) => match serde_json::from_slice(&p) {
            Ok(Volta::Abriu { aba, pid }) => ouvir(Noticia::Abriu(aba, pid)),
            Ok(Volta::Falhou { aba, erro }) => ouvir(Noticia::Falhou(aba, erro)),
            Ok(Volta::Saiu { aba, codigo }) => ouvir(Noticia::Saiu(aba, codigo)),
            Ok(Volta::Frente { aba, frente }) => ouvir(Noticia::Frente(aba, frente)),
            _ => {}
        },
        Quadro::Inteiro(aba, cols, rows, b) => {
            let Some(v) = achar(aba) else { return };
            let avisos = {
                let mut t = olhar(&v);
                t.terminal.medida(cols as usize, rows as usize);
                t.terminal.alimentar(b"\x1bc\x1b[3J");
                t.terminal.alimentar(&b);
                t.terminal.respostas();
                t.chegou = true;
                // O que já tinha sido pedido antes não se pede de novo: só o nome e a pasta valem.
                let mut a = t.terminal.avisos();
                a.retain(|a| matches!(a, Aviso::Titulo(_) | Aviso::Pasta(_)));
                a
            };
            if !avisos.is_empty() {
                ouvir(Noticia::Avisos(aba, avisos));
            }
            ouvir(Noticia::Mudou(aba));
        }
        Quadro::Dados(aba, b) => {
            let Some(v) = achar(aba) else { return };
            let (avisos, segura) = {
                let mut t = olhar(&v);
                t.terminal.alimentar(&b);
                // Quem responde às perguntas é o núcleo.
                t.terminal.respostas();
                t.saida = Some(Instant::now());
                (t.terminal.avisos(), t.terminal.segurando().is_some())
            };
            if !avisos.is_empty() {
                ouvir(Noticia::Avisos(aba, avisos));
            }
            if !segura {
                ouvir(Noticia::Mudou(aba));
            }
        }
        Quadro::Medida(aba, cols, rows) => {
            if let Some(v) = achar(aba) {
                olhar(&v).terminal.medida(cols as usize, rows as usize);
                ouvir(Noticia::Mudou(aba));
            }
        }
    }
}
