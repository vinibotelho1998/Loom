//! Por onde a janela e o núcleo se falam. No Linux, um soquete que só a pessoa abre. No Windows,
//! uma porta que só esta máquina enxerga, com uma senha que só a pessoa lê.
use super::{protocolo::VERSAO, raiz};
use std::{fs, io, path::PathBuf, time::Duration};

#[cfg(unix)]
pub type Fluxo = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type Fluxo = std::net::TcpStream;

/// Quem atende. Enquanto existe, nenhum outro núcleo sobe.
pub struct Porta {
    #[cfg(unix)]
    ouve: std::os::unix::net::UnixListener,
    #[cfg(windows)]
    ouve: std::net::TcpListener,
    pub senha: String,
    _trava: fs::File,
}

fn pasta() -> PathBuf {
    if cfg!(unix)
        && let Some(p) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir())
    {
        // Raízes diferentes, como a dos testes, não dividem o mesmo núcleo.
        let r = raiz::raiz();
        let n = r.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        return p.join(format!("loom-{n:016x}"));
    }
    raiz::nossa().join("nucleo")
}

fn arquivo(fim: &str) -> PathBuf {
    pasta().join(format!("nucleo-{VERSAO}.{fim}"))
}

#[cfg(unix)]
mod aqui {
    use super::*;
    use std::os::{
        fd::AsRawFd,
        unix::{
            fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
            net::UnixListener,
        },
    };

    impl Porta {
        /// Nada quando já há um núcleo atendendo.
        pub fn abrir() -> io::Result<Option<Self>> {
            let p = pasta();
            fs::DirBuilder::new().recursive(true).mode(0o700).create(&p)?;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o700))?;
            let trava = fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(arquivo("trava"))?;
            // SAFETY: o descritor vive tanto quanto a porta.
            if unsafe { libc::flock(trava.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return Ok(None);
            }
            let s = arquivo("sock");
            let _ = fs::remove_file(&s);
            let ouve = UnixListener::bind(&s)?;
            fs::set_permissions(&s, fs::Permissions::from_mode(0o600))?;
            Ok(Some(Self { ouve, senha: String::new(), _trava: trava }))
        }

        pub fn atender(&self) -> io::Result<Fluxo> {
            loop {
                let (f, _) = self.ouve.accept()?;
                if mesmo_dono(&f) {
                    return Ok(f);
                }
            }
        }
    }

    impl Porta {
        /// Tira o endereço, para a próxima janela abrir um núcleo novo em vez de bater neste.
        pub fn apagar(&self) {
            let _ = fs::remove_file(arquivo("sock"));
        }
    }

    pub fn mesmo_dono(f: &Fluxo) -> bool {
        let mut c = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
        let mut n = size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: a estrutura e o tamanho dela vivem durante a chamada.
        unsafe { libc::getsockopt(f.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut c).cast(), &mut n) == 0 && c.uid == libc::getuid() }
    }

    pub fn ligar() -> io::Result<(Fluxo, String)> {
        let f = Fluxo::connect(arquivo("sock"))?;
        if mesmo_dono(&f) { Ok((f, String::new())) } else { Err(io::ErrorKind::PermissionDenied.into()) }
    }
}

#[cfg(windows)]
mod aqui {
    use super::*;
    use std::{
        net::{Ipv4Addr, TcpListener},
        os::windows::fs::OpenOptionsExt,
    };

    impl Porta {
        pub fn abrir() -> io::Result<Option<Self>> {
            fs::create_dir_all(pasta())?;
            // Aberto sem dividir com ninguém: um segundo núcleo não consegue abrir.
            let Ok(trava) = fs::OpenOptions::new().create(true).truncate(false).write(true).share_mode(0).open(arquivo("trava")) else { return Ok(None) };
            let ouve = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            let senha = senha();
            base::dados::gravar_bytes(&arquivo("json"), format!("{} {senha}", ouve.local_addr()?.port()).as_bytes()).map_err(|e| io::Error::other(e.to_string()))?;
            Ok(Some(Self { ouve, senha, _trava: trava }))
        }

        pub fn atender(&self) -> io::Result<Fluxo> {
            let (f, _) = self.ouve.accept()?;
            let _ = f.set_nodelay(true);
            Ok(f)
        }
    }

    impl Porta {
        /// Tira o endereço, para a próxima janela abrir um núcleo novo em vez de bater neste.
        pub fn apagar(&self) {
            let _ = fs::remove_file(arquivo("json"));
        }
    }

    /// Sessenta e quatro algarismos do sorteio do próprio sistema.
    fn senha() -> String {
        use std::hash::{BuildHasher, Hasher, RandomState};
        (0..4).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
    }

    pub fn ligar() -> io::Result<(Fluxo, String)> {
        let t = fs::read_to_string(arquivo("json"))?;
        let (porta, senha) = t.split_once(' ').ok_or(io::ErrorKind::InvalidData)?;
        let porta: u16 = porta.parse().map_err(|_| io::ErrorKind::InvalidData)?;
        let f = Fluxo::connect_timeout(&(Ipv4Addr::LOCALHOST, porta).into(), Duration::from_secs(2))?;
        let _ = f.set_nodelay(true);
        Ok((f, senha.to_owned()))
    }
}

pub use aqui::ligar;

/// Liga no núcleo, abrindo um quando não há nenhum.
pub fn ligar_ou_abrir() -> io::Result<(Fluxo, String)> {
    if let Ok(f) = ligar() {
        return Ok(f);
    }
    let mut cmd = std::process::Command::new(este_programa()?);
    cmd.arg("--nucleo").current_dir(base::sistema::casa());
    base::sistema::soltar(&mut cmd)?;
    let mut erro = io::Error::from(io::ErrorKind::TimedOut);
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(25));
        match ligar() {
            Ok(f) => return Ok(f),
            Err(e) => erro = e,
        }
    }
    Err(erro)
}

/// O executável, mesmo depois de uma atualização ter trocado o arquivo debaixo dele.
pub fn este_programa() -> io::Result<PathBuf> {
    // Os testes não rodam dentro do executável do Loom.
    if let Some(p) = std::env::var_os("LOOM_PROGRAMA") {
        return Ok(p.into());
    }
    let p = std::env::current_exe()?;
    Ok(match p.to_string_lossy().strip_suffix(" (deleted)") {
        Some(t) => t.into(),
        None => p,
    })
}
