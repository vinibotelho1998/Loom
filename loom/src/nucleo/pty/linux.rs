use super::{Frente, Pedido, escritor};
use std::{
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::{CommandExt, ExitStatusExt},
    },
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

pub struct Pty {
    mestre: File,
    pid: i32,
    fechando: Arc<AtomicBool>,
    fila: Sender<Vec<u8>>,
}

fn ultimo(r: i32) -> io::Result<i32> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

fn abrir_par(cols: u16, rows: u16) -> io::Result<(File, File)> {
    // SAFETY: as estruturas vivem durante as chamadas e cada descritor passa a ter um dono só.
    unsafe {
        let mestre = File::from_raw_fd(ultimo(libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC))?);
        let m = mestre.as_raw_fd();
        ultimo(libc::grantpt(m))?;
        ultimo(libc::unlockpt(m))?;
        let mut nome = [0 as libc::c_char; 128];
        if libc::ptsname_r(m, nome.as_mut_ptr(), nome.len()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let escravo = File::from_raw_fd(ultimo(libc::open(nome.as_ptr(), libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC))?);
        // Apagar uma letra com acento apaga a letra toda, não um byte dela.
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(escravo.as_raw_fd(), &mut t) == 0 {
            t.c_iflag |= libc::IUTF8;
            libc::tcsetattr(escravo.as_raw_fd(), libc::TCSANOW, &t);
        }
        medir(m, cols, rows)?;
        ultimo(libc::fcntl(m, libc::F_SETFL, libc::fcntl(m, libc::F_GETFL) | libc::O_NONBLOCK))?;
        Ok((mestre, escravo))
    }
}

fn medir(fd: i32, cols: u16, rows: u16) -> io::Result<()> {
    let w = libc::winsize { ws_row: rows.max(1), ws_col: cols.max(1), ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: `w` vive até o fim da chamada.
    ultimo(unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &w) }).map(drop)
}

/// Espera o descritor ficar pronto. Falso quando o tempo acaba.
fn pronto(fd: i32, oque: i16, ms: i32) -> io::Result<bool> {
    let mut p = libc::pollfd { fd, events: oque, revents: 0 };
    // SAFETY: um descritor só, vivo durante a chamada.
    match unsafe { libc::poll(&mut p, 1, ms) } {
        0 => Ok(false),
        n if n > 0 => Ok(true),
        _ => match io::Error::last_os_error() {
            e if e.kind() == io::ErrorKind::Interrupted => Ok(false),
            e => Err(e),
        },
    }
}

/// O que o programa escreve.
pub struct Leitura(File);

impl Read for Leitura {
    fn read(&mut self, em: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.0.read(em) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    pronto(self.0.as_raw_fd(), libc::POLLIN, -1)?;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                // O último programa fechou o terminal.
                Err(e) if e.raw_os_error() == Some(libc::EIO) => return Ok(0),
                r => return r,
            }
        }
    }
}

/// O programa, para esperar o fim dele.
pub struct Espera(Child);

impl Espera {
    /// O código de saída, com 128 mais o sinal quando foi um sinal que encerrou.
    pub fn esperar(mut self) -> i32 {
        self.0.wait().map_or(-1, |s| s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0)))
    }
}

impl Pty {
    pub fn abrir(p: &Pedido) -> io::Result<(Self, Leitura, Espera)> {
        let (mestre, escravo) = abrir_par(p.cols, p.rows)?;
        let mut cmd = Command::new(&p.programa);
        cmd.args(&p.args).env_clear().envs(p.ambiente.iter().map(|(n, v)| (n, v)));
        cmd.current_dir(if p.pasta.is_dir() { &p.pasta } else { std::path::Path::new("/") });
        cmd.stdin(escravo.try_clone()?).stdout(escravo.try_clone()?).stderr(escravo);
        // SAFETY: entre nascer e virar o programa, só chamadas permitidas ali.
        unsafe {
            cmd.pre_exec(|| {
                ultimo(libc::setsid())?;
                ultimo(libc::ioctl(0, libc::TIOCSCTTY, 0))?;
                // Quem abriu o núcleo pode ter pedido para ignorar sinais; o shell precisa deles.
                for s in [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGCHLD, libc::SIGTSTP, libc::SIGTTIN, libc::SIGTTOU, libc::SIGPIPE] {
                    libc::signal(s, libc::SIG_DFL);
                }
                Ok(())
            });
        }
        let filho = cmd.spawn()?;
        // O comando guarda cópias do outro lado: sem soltar, o fim do programa nunca apareceria.
        drop(cmd);
        let fechando = Arc::new(AtomicBool::new(false));
        let (saida, parar) = (mestre.try_clone()?, fechando.clone());
        let fila = escritor(move |mut b| {
            let mut saida = &saida;
            while !b.is_empty() {
                if parar.load(Ordering::Relaxed) {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                match saida.write(b) {
                    Ok(n) => b = &b[n..],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        pronto(saida.as_raw_fd(), libc::POLLOUT, 200)?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        });
        let leitura = Leitura(mestre.try_clone()?);
        Ok((Self { mestre, pid: filho.id() as i32, fechando, fila }, leitura, Espera(filho)))
    }

    pub fn escrever(&self, b: Vec<u8>) {
        let _ = self.fila.send(b);
    }

    pub fn medida(&self, cols: u16, rows: u16) {
        let _ = medir(self.mestre.as_raw_fd(), cols, rows);
    }

    pub fn pid(&self) -> u32 {
        self.pid as u32
    }

    fn grupo_da_frente(&self) -> Option<i32> {
        // SAFETY: o descritor está aberto enquanto `self` existe.
        Some(unsafe { libc::tcgetpgrp(self.mestre.as_raw_fd()) }).filter(|g| *g > 1)
    }

    pub fn frente(&self) -> Frente {
        let Some(g) = self.grupo_da_frente() else { return Frente::default() };
        let nome = std::fs::read_to_string(format!("/proc/{g}/comm")).unwrap_or_default().trim().to_owned();
        // O tmux se apresenta como "tmux: client".
        let nome = nome.split_once(": ").map_or(nome.as_str(), |(n, _)| n).to_owned();
        Frente { livre: g == self.pid, programa: nome }
    }

    /// Avisa o shell e quem está na frente, e só força quem não saiu a tempo.
    pub fn encerrar(&self) {
        self.fechando.store(true, Ordering::Relaxed);
        // SAFETY: getpgrp não falha.
        let nosso = unsafe { libc::getpgrp() };
        let mut grupos = vec![self.pid];
        grupos.extend(self.grupo_da_frente());
        grupos.dedup();
        grupos.retain(|g| *g > 1 && *g != nosso);
        // SAFETY: os números foram conferidos acima; um grupo que já saiu só devolve erro.
        let mandar = move |grupos: &[i32], s: i32| grupos.iter().for_each(|g| unsafe { let _ = libc::kill(-g, s); });
        mandar(&grupos, libc::SIGHUP);
        mandar(&grupos, libc::SIGCONT);
        thread::spawn(move || {
            let ate = Instant::now() + Duration::from_secs(3);
            let vivo = |g: &i32| unsafe { libc::kill(-g, 0) } == 0;
            while Instant::now() < ate && grupos.iter().any(vivo) {
                thread::sleep(Duration::from_millis(50));
            }
            grupos.retain(vivo);
            mandar(&grupos, libc::SIGKILL);
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn rodar(comando: &str, entrada: &[u8]) -> (String, i32) {
        let p = Pedido {
            programa: "/bin/sh".into(),
            args: vec!["-c".into(), comando.into()],
            ambiente: vec![("PATH".into(), "/usr/bin:/bin".into()), ("X".into(), "á".into())],
            pasta: "/tmp".into(),
            cols: 77,
            rows: 21,
            ..Default::default()
        };
        let (pty, mut l, e) = Pty::abrir(&p).unwrap();
        if !entrada.is_empty() {
            pty.escrever(entrada.to_vec());
        }
        let mut t = Vec::new();
        l.read_to_end(&mut t).unwrap();
        (String::from_utf8_lossy(&t).into_owned(), e.esperar())
    }

    #[test]
    fn abre_mede_e_devolve_o_codigo() {
        assert_eq!(rodar("stty size; echo $X; pwd; tty >/dev/null && echo tty; exit 7", b""), ("21 77\r\ná\r\n/tmp\r\ntty\r\n".into(), 7));
        assert_eq!(rodar("kill -9 $$", b"").1, 137);
        let (t, _) = rodar("read a; echo \"[$a]\"", "olá\r".as_bytes());
        assert!(t.ends_with("[olá]\r\n"), "{t:?}");
    }

    #[test]
    fn encerra_mesmo_quem_ignora() {
        let p = Pedido { programa: "/bin/sh".into(), args: vec!["-c".into(), "trap '' HUP; echo vai; sleep 60".into()], ambiente: vec![("PATH".into(), "/usr/bin:/bin".into())], pasta: "/".into(), cols: 80, rows: 24, ..Default::default() };
        let (pty, mut l, e) = Pty::abrir(&p).unwrap();
        let mut b = [0; 16];
        assert!(l.read(&mut b).unwrap() > 0);
        let antes = Instant::now();
        pty.encerrar();
        assert_eq!(e.esperar(), 137);
        assert!(antes.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn sabe_quem_esta_na_frente() {
        let p = Pedido { programa: "/bin/bash".into(), args: vec!["--norc".into(), "-i".into()], ambiente: vec![("PATH".into(), "/usr/bin:/bin".into()), ("PS1".into(), "ok> ".into())], pasta: "/".into(), cols: 80, rows: 24, ..Default::default() };
        let (pty, mut l, _) = Pty::abrir(&p).unwrap();
        thread::spawn(move || io::copy(&mut l, &mut io::sink()));
        let espera = |livre: bool, programa: &str| {
            let ate = Instant::now() + Duration::from_secs(5);
            while Instant::now() < ate {
                if pty.frente() == (Frente { livre, programa: programa.into() }) {
                    return true;
                }
                thread::sleep(Duration::from_millis(20));
            }
            false
        };
        assert!(espera(true, "bash"));
        pty.escrever(b"sleep 30\r".to_vec());
        assert!(espera(false, "sleep"));
        pty.escrever(b"\x03".to_vec());
        assert!(espera(true, "bash"));
        pty.encerrar();
    }
}
