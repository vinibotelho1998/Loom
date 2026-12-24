//! Linux, com o que o ambiente de trabalho já oferece.
mod avisos;
mod bandeja;
mod encerrar;
mod imprimir;
pub mod plasma;
mod prioridade;
mod tema;

use super::{app, casa, pasta_da_variavel, transferencia::Tipo};
use anyhow::{Context, Result, bail, ensure};
pub(super) use avisos::{avisar, avisar_preso, tirar_aviso};
pub use bandeja::Bandeja;
pub use prioridade::priorizar;
pub(super) use encerrar::ouvir_encerramento;
#[cfg(test)]
pub(crate) use encerrar::simular_encerramento;
pub(super) use imprimir::imprimir;
use std::{
    ffi::{CString, OsStr},
    fmt::Write as _,
    fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};
pub use tema::{sistema_escuro, vigiar_tema};

pub fn preparar() {}

// ---- processos ----

pub fn comando(nome: impl AsRef<OsStr>) -> Command {
    Command::new(nome)
}

pub(crate) fn executavel(caminho: &Path) -> bool {
    caminho.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Grupo próprio, para o programa não receber o Ctrl+C nem o fim deste.
pub(crate) fn separar(cmd: &mut Command) -> &mut Command {
    cmd.process_group(0)
}

/// Prepara um filho que este app acompanha. Com `preso`, ele termina junto com a thread que o
/// criou, mesmo que o app caia.
pub fn proteger(cmd: &mut Command, preso: bool) -> &mut Command {
    let pai = std::process::id();
    // SAFETY: entre fork e exec só há chamadas de sistema, sem alocar memória.
    unsafe {
        cmd.pre_exec(move || {
            if libc::setpgid(0, 0) == -1 || (preso && libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1) {
                return Err(io::Error::last_os_error());
            }
            if preso && libc::getppid() as u32 != pai {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        })
    }
}

/// O filho e tudo o que ele abriu.
pub struct Grupo(i32);

impl Grupo {
    pub fn de(filho: &Child, _: bool) -> Self {
        Self(filho.id() as i32)
    }

    /// Pede para terminar. Com `ja`, não espera ninguém.
    pub fn encerrar(&self, ja: bool) {
        // SAFETY: o grupo foi criado para este filho. Um número que não existe só devolve erro.
        unsafe { libc::kill(-self.0, if ja { libc::SIGKILL } else { libc::SIGTERM }) };
    }
}

// ---- pastas ----

pub fn dados() -> PathBuf {
    pasta_da_variavel("XDG_DATA_HOME", || casa().join(".local/share")).join(app().pasta)
}
pub fn configuracao() -> PathBuf {
    pasta_da_variavel("XDG_CONFIG_HOME", || casa().join(".config")).join(app().pasta)
}
pub fn cache() -> PathBuf {
    pasta_da_variavel("XDG_CACHE_HOME", || casa().join(".cache")).join(app().pasta)
}
/// Registros e o que pode se perder sem problema.
pub fn estado() -> PathBuf {
    pasta_da_variavel("XDG_STATE_HOME", || casa().join(".local/state")).join(app().pasta)
}

fn do_usuario(nome: &str) -> Option<PathBuf> {
    let saida = Command::new("xdg-user-dir").arg(nome).output().ok().filter(|o| o.status.success())?;
    let p = PathBuf::from(String::from_utf8(saida.stdout).ok()?.trim());
    (p.is_absolute() && p != casa()).then_some(p)
}
pub fn documentos() -> PathBuf {
    do_usuario("DOCUMENTS").unwrap_or_else(casa)
}
pub fn videos() -> PathBuf {
    do_usuario("VIDEOS").unwrap_or_else(casa)
}
pub fn imagens() -> PathBuf {
    do_usuario("PICTURES").unwrap_or_else(casa)
}
pub fn downloads() -> PathBuf {
    do_usuario("DOWNLOAD").unwrap_or_else(casa)
}

pub fn espaco_livre(pasta: &Path) -> Option<u64> {
    let caminho = CString::new(pasta.as_os_str().as_bytes()).ok()?;
    // SAFETY: a estrutura é preenchida pela chamada e só é lida quando ela dá certo.
    unsafe {
        let mut d: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(caminho.as_ptr(), &mut d) == 0).then(|| d.f_bavail as u64 * d.f_frsize as u64)
    }
}

// ---- área de trabalho ----

pub(crate) fn abrir(alvo: &OsStr) -> bool {
    super::soltar(Command::new("xdg-open").arg(alvo)).is_ok()
}

/// Abre a pasta com o arquivo já escolhido.
pub(super) fn mostrar_na_pasta(caminho: &Path) -> bool {
    let pedido = dbus::blocking::Connection::new_session().and_then(|c| {
        let p = c.with_proxy("org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", Duration::from_secs(4));
        p.method_call::<(), _, _, _>("org.freedesktop.FileManager1", "ShowItems", (vec![uri(caminho)], String::new()))
    });
    pedido.is_ok() || caminho.parent().is_some_and(super::abrir_caminho)
}

/// Manda para a lixeira do sistema, de onde dá para restaurar.
pub fn lixeira(caminhos: &[PathBuf]) -> Result<()> {
    for lote in caminhos.chunks(200) {
        let saida = Command::new("gio").args(["trash", "--"]).args(lote).stdin(Stdio::null()).output().context("Falta o programa gio para usar a lixeira")?;
        if !saida.status.success() {
            bail!("A lixeira recusou: {}", crate::texto::limpo(String::from_utf8_lossy(&saida.stderr).trim()));
        }
    }
    Ok(())
}

pub fn uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(b) {
            s.push(char::from(*b));
        } else {
            let _ = write!(s, "%{b:02X}");
        }
    }
    s
}

/// Coloca os arquivos na área de transferência, como se fossem copiados no gerenciador.
pub(super) fn copiar_arquivos(arquivos: &[PathBuf]) -> Result<()> {
    copiar("text/uri-list", arquivos.iter().map(|p| uri(p) + "\r\n").collect::<String>().as_bytes())
}

/// Para copiar sem janela. Dentro dela, `ctx.copy_text` basta.
pub(super) fn copiar_texto(texto: &str) -> Result<()> {
    copiar("text/plain;charset=utf-8", texto.as_bytes())
}

/// O que se cola com o botão do meio. Só existe no Linux.
pub(super) fn copiar_selecao(texto: &str) -> Result<()> {
    por_em("text/plain;charset=utf-8", texto.as_bytes(), true)
}

fn copiar(tipo: &str, conteudo: &[u8]) -> Result<()> {
    por_em(tipo, conteudo, false)
}

fn por_em(tipo: &str, conteudo: &[u8], primaria: bool) -> Result<()> {
    let mut cmd = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let mut c = Command::new("wl-copy");
        c.args(["--type", tipo]).args(primaria.then_some("--primary"));
        c
    } else {
        let mut c = Command::new("xclip");
        c.args(["-selection", if primaria { "primary" } else { "clipboard" }, "-t", tipo]);
        c
    };
    let mut filho = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Instale o wl-clipboard, ou o xclip fora do Wayland, para copiar")?;
    filho.stdin.take().unwrap().write_all(conteudo)?;
    ensure!(filho.wait()?.success(), "A área de transferência recusou a cópia.");
    Ok(())
}

fn nomes_do_tipo(t: Tipo) -> Vec<&'static str> {
    match t {
        Tipo::Texto => vec!["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"],
        Tipo::Html => vec!["text/html", "text/html;charset=utf-8"],
        Tipo::Rtf => vec!["text/rtf", "application/rtf", "text/richtext"],
        Tipo::Png => vec!["image/png"],
        Tipo::Arquivos => vec!["text/uri-list"],
        Tipo::Proprio(n) => vec![n],
    }
}

/// Uma lista de endereços de arquivo em caminhos, um por linha.
fn caminhos(lista: &str) -> Vec<u8> {
    let mut v = Vec::new();
    for l in lista.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let Some(c) = l.strip_prefix("file://") else { continue };
        let c = c.find('/').map_or("", |i| &c[i..]);
        let mut b = c.bytes();
        while let Some(x) = b.next() {
            let hexa = |c: Option<u8>| c.and_then(|c| char::from(c).to_digit(16)).map(|c| c as u8);
            v.push(match x {
                b'%' => match (hexa(b.next()), hexa(b.next())) {
                    (Some(a), Some(b)) => a * 16 + b,
                    _ => b'%',
                },
                x => x,
            });
        }
        v.push(b'\n');
    }
    v
}

pub(super) fn copiar_tipos(c: &[(Tipo, Vec<u8>)]) -> Result<()> {
    use wl_clipboard_rs::copy::{MimeSource, MimeType, Options, Source};
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        // Fora do Wayland vai um formato só: o mais rico que os outros programas entendem.
        let q = [Tipo::Html, Tipo::Png, Tipo::Texto, Tipo::Arquivos].iter().find_map(|t| c.iter().find(|x| x.0 == *t)).context("Nada para copiar.")?;
        return copiar(nomes_do_tipo(q.0)[0], &q.1);
    }
    let mut v = Vec::new();
    for (t, b) in c {
        for n in nomes_do_tipo(*t) {
            v.push(MimeSource { source: Source::Bytes(b.clone().into_boxed_slice()), mime_type: MimeType::Specific((*n).to_owned()) });
        }
    }
    let mut o = Options::new();
    o.omit_additional_text_mime_types(true);
    o.copy_multi(v).map_err(|e| anyhow::anyhow!("A área de transferência recusou a cópia: {e}"))
}

pub(super) fn colar_tipos(querem: &[Tipo]) -> Option<(Tipo, Vec<u8>)> {
    let querem = querem.to_vec();
    let (vai, volta) = std::sync::mpsc::channel();
    // Quem copiou pode estar travado, e a janela não espera por ele.
    std::thread::spawn(move || {
        let _ = vai.send(ler_tipos(&querem));
    });
    volta.recv_timeout(std::time::Duration::from_millis(1500)).ok().flatten()
}

fn ler_tipos(querem: &[Tipo]) -> Option<(Tipo, Vec<u8>)> {
    use std::io::Read;
    use wl_clipboard_rs::paste::{ClipboardType, MimeType, Seat, get_contents, get_mime_types};
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let xclip = |tipo: &str| Command::new("xclip").args(["-selection", "clipboard", "-o", "-t", tipo]).stderr(Stdio::null()).output().ok().filter(|s| s.status.success()).map(|s| s.stdout);
    let tem: std::collections::HashSet<String> = if wayland {
        get_mime_types(ClipboardType::Regular, Seat::Unspecified).ok()?
    } else {
        String::from_utf8_lossy(&xclip("TARGETS")?).lines().map(str::to_owned).collect()
    };
    querem.iter().find_map(|t| {
        let n = nomes_do_tipo(*t).into_iter().find(|n| tem.contains(*n))?;
        let b = if wayland {
            let mut b = Vec::new();
            get_contents(ClipboardType::Regular, Seat::Unspecified, MimeType::Specific(n)).ok()?.0.take(256 << 20).read_to_end(&mut b).ok()?;
            b
        } else {
            xclip(n)?
        };
        let b = match t {
            Tipo::Arquivos => caminhos(&String::from_utf8_lossy(&b)),
            // O Firefox entrega a página em UTF-16.
            Tipo::Html if b.starts_with(&[0xFF, 0xFE]) => String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).into_bytes(),
            _ => b,
        };
        (!b.is_empty()).then_some((*t, b))
    })
}

/// Abre o app junto com o sistema, ou deixa de abrir.
pub(super) fn abrir_com_o_sistema(ligar: bool, argumentos: &str) -> Result<()> {
    let arquivo = pasta_da_variavel("XDG_CONFIG_HOME", || casa().join(".config")).join("autostart").join(format!("{}.desktop", app().id));
    if !ligar {
        return match fs::remove_file(&arquivo) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    let exe = std::env::current_exe()?;
    let texto = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec=\"{}\" {argumentos}\nIcon={}\nX-GNOME-Autostart-enabled=true\n",
        app().nome,
        exe.display(),
        app().id
    );
    crate::dados::gravar_bytes(&arquivo, texto.as_bytes())
}

pub(super) fn abre_com_o_sistema() -> bool {
    pasta_da_variavel("XDG_CONFIG_HOME", || casa().join(".config")).join("autostart").join(format!("{}.desktop", app().id)).is_file()
}

// ---- conversa entre instâncias ----

fn endereco(pasta: &str) -> PathBuf {
    // SAFETY: só lê o número do usuário.
    let reserva = || std::env::temp_dir().join(format!("{pasta}-{}", unsafe { libc::getuid() }));
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(reserva, |p| PathBuf::from(p).join(pasta)).with_extension("sock")
}

/// Fala com a instância aberta. None quando não há nenhuma.
pub fn mandar(comando: &str) -> Option<String> {
    mandar_a(app().pasta, comando)
}

/// Como `mandar`, para outro programa nosso, pela pasta dele.
pub fn mandar_a(pasta: &str, comando: &str) -> Option<String> {
    let mut con = UnixStream::connect(endereco(pasta)).ok()?;
    con.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    writeln!(con, "{}", comando.replace('\n', " ")).ok()?;
    let mut resposta = String::new();
    BufReader::new(con).read_line(&mut resposta).ok()?;
    Some(resposta.trim().to_owned())
}

pub fn servir(atender: impl Fn(&str) -> String + Send + 'static) -> io::Result<()> {
    let caminho = endereco(app().pasta);
    // Quem chega aqui já tentou conectar e não havia ninguém do outro lado.
    let _ = fs::remove_file(&caminho);
    let escuta = UnixListener::bind(&caminho)?;
    let _ = fs::set_permissions(&caminho, fs::Permissions::from_mode(0o600));
    thread::spawn(move || {
        for con in escuta.incoming().flatten() {
            let _ = con.set_read_timeout(Some(Duration::from_secs(2)));
            let mut linha = String::new();
            if BufReader::new(io::Read::take(&con, 65536)).read_line(&mut linha).is_err() {
                continue;
            }
            let _ = writeln!(&con, "{}", atender(linha.trim()));
        }
    });
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn uri_escapa_espaco_e_acento() {
        assert_eq!(uri(Path::new("/a b/ç.jpg")), "file:///a%20b/%C3%A7.jpg");
    }
}
