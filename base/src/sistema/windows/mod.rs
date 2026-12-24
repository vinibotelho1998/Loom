//! Windows 10 e 11, direto pelas funções do sistema.
mod bandeja;
mod canal;
mod encerrar;
mod prioridade;

use super::{
    app, casa, pasta_da_variavel,
    transferencia::{Tipo, html_de_fora, html_do_windows},
};
use anyhow::{Context, Result, ensure};
pub use bandeja::Bandeja;
pub use prioridade::priorizar;
pub(super) use bandeja::{avisar, avisar_preso, tirar_aviso};
pub use canal::{mandar, mandar_a, servir};
pub(super) use encerrar::ouvir_encerramento;
#[cfg(test)]
pub(crate) use encerrar::simular_encerramento;
use std::{
    ffi::OsStr,
    os::windows::{ffi::OsStrExt, io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, HGLOBAL, SetHandleInformation},
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Com::{CoIncrementMTAUsage, CoTaskMemFree},
            Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
            DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
            Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Shell::{
                FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FOLDERID_Documents, FOLDERID_Downloads,
                FOLDERID_Pictures, FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEOPSTRUCTW, SHFileOperationW, SHGetKnownFolderPath, SetCurrentProcessExplicitAppUserModelID,
                ShellExecuteW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{GUID, PCWSTR, w},
};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIB: u32 = 8;

/// Texto do Windows, em UTF-16 e com zero no fim.
pub(crate) fn largo(texto: impl AsRef<OsStr>) -> Vec<u16> {
    texto.as_ref().encode_wide().chain([0]).collect()
}

pub fn preparar() {
    let id = largo(app().id);
    // SAFETY: chamadas simples, feitas antes de qualquer janela. O texto vive até o fim.
    unsafe {
        // Assim nenhuma thread precisa escolher um modo do COM, e a principal fica livre para
        // o que a janela exige.
        let _ = CoIncrementMTAUsage();
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Junta as janelas do app sob o ícone certo na barra.
        let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr()));
        // Aberto por um terminal, responde nele. Por um atalho, não abre janela preta.
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        // Quem nos chamou e espera a nossa saída acabar não pode ficar preso aos programas que soltamos.
        for s in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let _ = GetStdHandle(s).and_then(|h| SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)));
        }
    }
}

/// A janela já informa o tema no Windows.
pub fn sistema_escuro() -> Option<bool> {
    None
}
pub fn vigiar_tema(_: impl Fn() + Send + 'static) {}

// ---- processos ----

/// Todo programa auxiliar nasce sem janela de terminal.
pub fn comando(nome: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(nome);
    cmd.creation_flags(CREATE_NO_WINDOW.0);
    cmd
}

pub(crate) fn executavel(caminho: &Path) -> bool {
    caminho.is_file()
}

pub(crate) fn separar(cmd: &mut Command) -> &mut Command {
    cmd.creation_flags(CREATE_NEW_PROCESS_GROUP.0)
}

/// Aqui o cuidado é tomado logo depois de o processo nascer, em `Grupo::de`.
pub fn proteger(cmd: &mut Command, _: bool) -> &mut Command {
    cmd.creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0)
}

/// O filho e tudo o que ele abriu.
pub struct Grupo(isize);

impl Grupo {
    /// Com `preso`, o Windows encerra o grupo quando este app termina, por bem ou por mal.
    pub fn de(filho: &Child, preso: bool) -> Self {
        // SAFETY: a estrutura vive até o fim da chamada e os identificadores estão abertos.
        unsafe {
            let Ok(grupo) = CreateJobObjectW(None, None) else { return Self(0) };
            if preso {
                let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(grupo, JobObjectExtendedLimitInformation, (&raw const limites).cast(), size_of_val(&limites) as u32);
            }
            let _ = AssignProcessToJobObject(grupo, HANDLE(filho.as_raw_handle()));
            Self(grupo.0 as isize)
        }
    }

    pub fn encerrar(&self, _: bool) {
        if self.0 != 0 {
            // SAFETY: o grupo só fecha no fim da vida deste objeto.
            let _ = unsafe { TerminateJobObject(HANDLE(self.0 as _), 1) };
        }
    }
}

impl Drop for Grupo {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: o identificador é deste objeto e não volta a ser usado.
            let _ = unsafe { CloseHandle(HANDLE(self.0 as _)) };
        }
    }
}

// ---- pastas ----

fn local() -> PathBuf {
    pasta_da_variavel("LOCALAPPDATA", || casa().join("AppData").join("Local"))
}
pub fn dados() -> PathBuf {
    local().join(app().nome)
}
pub fn configuracao() -> PathBuf {
    pasta_da_variavel("APPDATA", || casa().join("AppData").join("Roaming")).join(app().nome)
}
pub fn cache() -> PathBuf {
    dados().join("cache")
}
pub fn estado() -> PathBuf {
    dados().join("estado")
}

fn conhecida(qual: &GUID) -> PathBuf {
    // SAFETY: o texto devolvido é copiado e liberado como o Windows pede.
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(qual, KF_FLAG_DEFAULT, None) else { return casa() };
        let texto = p.to_string();
        CoTaskMemFree(Some(p.0.cast()));
        texto.map_or_else(|_| casa(), PathBuf::from)
    }
}
pub fn documentos() -> PathBuf {
    conhecida(&FOLDERID_Documents)
}
pub fn videos() -> PathBuf {
    conhecida(&FOLDERID_Videos)
}
pub fn imagens() -> PathBuf {
    conhecida(&FOLDERID_Pictures)
}
pub fn downloads() -> PathBuf {
    conhecida(&FOLDERID_Downloads)
}

pub fn espaco_livre(pasta: &Path) -> Option<u64> {
    let caminho = largo(pasta);
    let mut livre = 0u64;
    // SAFETY: o caminho termina em zero e vive até o fim da chamada.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(caminho.as_ptr()), Some(&mut livre), None, None) }.ok()?;
    Some(livre)
}

// ---- área de trabalho ----

pub(crate) fn abrir(alvo: &OsStr) -> bool {
    let alvo = largo(alvo);
    // SAFETY: os textos terminam em zero e vivem até o fim da chamada.
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(alvo.as_ptr()), None, None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

/// Abre a pasta com o arquivo já escolhido.
pub(super) fn mostrar_na_pasta(caminho: &Path) -> bool {
    let mut cmd = Command::new("explorer.exe");
    // O Explorer tem regra própria para aspas, então o argumento vai como está.
    cmd.raw_arg(format!("/select,\"{}\"", caminho.display()));
    super::soltar(&mut cmd).is_ok()
}

/// Manda para a lixeira do sistema, de onde dá para restaurar.
pub fn lixeira(caminhos: &[PathBuf]) -> Result<()> {
    // Cada caminho termina com um zero e a lista com mais um.
    let mut lista: Vec<u16> = caminhos.iter().flat_map(largo).collect();
    lista.push(0);
    let mut pedido = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(lista.as_ptr()),
        // Num disco sem lixeira, o Windows avisa antes de apagar de vez.
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING).0 as u16,
        ..Default::default()
    };
    // SAFETY: a estrutura e a lista vivem até o fim da chamada.
    let feito = unsafe { SHFileOperationW(&mut pedido) == 0 && !pedido.fAnyOperationsAborted.as_bool() };
    ensure!(feito, "O Windows não mandou para a lixeira.");
    Ok(())
}

/// Coloca os arquivos na área de transferência, como se fossem copiados no Explorer.
pub(super) fn copiar_arquivos(arquivos: &[PathBuf]) -> Result<()> {
    // Cabeçalho DROPFILES: onde começa a lista, um ponto sem uso e o aviso de UTF-16.
    let mut bytes: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
    for a in arquivos {
        bytes.extend(largo(a).iter().flat_map(|c| c.to_le_bytes()));
    }
    bytes.extend([0, 0]);
    copiar(CF_HDROP, &bytes)
}

/// Para copiar sem janela. Dentro dela, `ctx.copy_text` basta.
pub(super) fn copiar_selecao(_: &str) -> Result<()> {
    Ok(())
}

pub(super) fn copiar_texto(texto: &str) -> Result<()> {
    // Os programas do Windows esperam a quebra de linha de dois caracteres.
    let texto = texto.replace("\r\n", "\n").replace('\n', "\r\n");
    copiar(CF_UNICODETEXT, &largo(texto).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
}

fn copiar(formato: u32, bytes: &[u8]) -> Result<()> {
    entregar_copia(&[(formato, bytes.to_vec())])
}

/// Outro programa pode estar usando a área de transferência por um instante.
fn abrir_a_area() -> bool {
    let dono = bandeja::janela();
    (0..20).any(|_| {
        // SAFETY: quem abre fecha logo em seguida.
        unsafe { OpenClipboard(dono) }.is_ok() || {
            thread::sleep(Duration::from_millis(15));
            false
        }
    })
}

fn entregar_copia(partes: &[(u32, Vec<u8>)]) -> Result<()> {
    // SAFETY: cada memória tem o tamanho pedido e passa a ser do Windows depois da entrega.
    unsafe {
        let mut blocos = Vec::new();
        for (formato, bytes) in partes {
            let bloco: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let destino = GlobalLock(bloco).cast::<u8>();
            ensure!(!destino.is_null(), "Faltou memória para copiar.");
            destino.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(bloco);
            blocos.push((*formato, bloco));
        }
        ensure!(abrir_a_area(), "Outro programa está usando a área de transferência.");
        let mut feito = EmptyClipboard();
        for (formato, bloco) in blocos {
            feito = feito.and_then(|()| SetClipboardData(formato, Some(HANDLE(bloco.0))).map(|_| ()));
        }
        let _ = CloseClipboard();
        feito?;
    }
    Ok(())
}

fn formato_do_tipo(t: Tipo) -> u32 {
    let registrar = |n: &str| {
        let n = largo(n);
        // SAFETY: o nome termina em zero e vive até o fim da chamada.
        unsafe { RegisterClipboardFormatW(PCWSTR(n.as_ptr())) }
    };
    match t {
        Tipo::Texto => CF_UNICODETEXT,
        Tipo::Html => registrar("HTML Format"),
        Tipo::Rtf => registrar("Rich Text Format"),
        Tipo::Png => registrar("PNG"),
        Tipo::Arquivos => CF_HDROP,
        Tipo::Proprio(n) => registrar(n),
    }
}

pub(super) fn copiar_tipos(c: &[(Tipo, Vec<u8>)]) -> Result<()> {
    let mut v = Vec::new();
    for (t, b) in c {
        let b = match t {
            Tipo::Texto => largo(String::from_utf8_lossy(b).replace("\r\n", "\n").replace('\n', "\r\n")).iter().flat_map(|c| c.to_le_bytes()).collect(),
            Tipo::Html => html_do_windows(&String::from_utf8_lossy(b)),
            Tipo::Png => {
                // Quem não entende PNG entende o mapa de pontos do próprio Windows.
                v.extend(mapa_de_pontos(b).map(|m| (CF_DIB, m)));
                b.clone()
            }
            Tipo::Arquivos => continue,
            _ => b.clone(),
        };
        v.push((formato_do_tipo(*t), b));
    }
    entregar_copia(&v)
}

/// Um PNG no formato CF_DIB: o cabeçalho e as linhas de baixo para cima, em azul, verde, vermelho e transparência.
fn mapa_de_pontos(png: &[u8]) -> Option<Vec<u8>> {
    let i = image::load_from_memory(png).ok()?.to_rgba8();
    let (l, a) = i.dimensions();
    let mut v = Vec::with_capacity(40 + i.len());
    v.extend(40u32.to_le_bytes());
    v.extend((l as i32).to_le_bytes());
    v.extend((a as i32).to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(32u16.to_le_bytes());
    v.extend([0u8; 4]);
    v.extend((l * a * 4).to_le_bytes());
    v.extend([0u8; 16]);
    for y in (0..a).rev() {
        for x in 0..l {
            // Sobre branco, porque muitos programas não olham a transparência.
            let [r, g, b, t] = i.get_pixel(x, y).0;
            let s = |c: u8| ((u32::from(c) * u32::from(t) + 255 * (255 - u32::from(t))) / 255) as u8;
            v.extend([s(b), s(g), s(r), 255]);
        }
    }
    Some(v)
}

/// O caminho contrário: um mapa de pontos vira um arquivo BMP, só pondo o cabeçalho de arquivo na frente.
fn do_mapa_de_pontos(b: &[u8]) -> Option<Vec<u8>> {
    let u32_em = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    let (cabeca, bits, compressao, cores) = (u32_em(0)?, u16::from_le_bytes([*b.get(14)?, *b.get(15)?]), u32_em(16)?, u32_em(32)?);
    let paleta = if bits <= 8 && cores == 0 { 1u32 << bits } else { cores };
    let mascaras = if compressao == 3 && cabeca == 40 { 12 } else { 0 };
    let comeco = 14 + cabeca + paleta * 4 + mascaras;
    let mut v = b"BM".to_vec();
    v.extend((14 + b.len() as u32).to_le_bytes());
    v.extend([0u8; 4]);
    v.extend(comeco.to_le_bytes());
    v.extend(b);
    let i = image::load_from_memory_with_format(&v, image::ImageFormat::Bmp).ok()?;
    let mut s = std::io::Cursor::new(Vec::new());
    i.write_to(&mut s, image::ImageFormat::Png).ok()?;
    Some(s.into_inner())
}

pub(super) fn colar_tipos(querem: &[Tipo]) -> Option<(Tipo, Vec<u8>)> {
    let ler = |formato: u32| -> Option<Vec<u8>> {
        // SAFETY: o bloco é do Windows e fica parado enquanto está trancado. Copia-se tudo antes de soltar.
        unsafe {
            IsClipboardFormatAvailable(formato).ok()?;
            let bloco = HGLOBAL(GetClipboardData(formato).ok()?.0);
            let p = GlobalLock(bloco).cast::<u8>();
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, GlobalSize(bloco)).to_vec();
            let _ = GlobalUnlock(bloco);
            Some(v)
        }
    };
    let sem_zero = |mut b: Vec<u8>| {
        b.truncate(b.iter().position(|c| *c == 0).unwrap_or(b.len()));
        b
    };
    if !abrir_a_area() {
        return None;
    }
    let achado = querem.iter().find_map(|t| {
        let b = match t {
            Tipo::Texto => {
                let v: Vec<u16> = ler(CF_UNICODETEXT)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
                String::from_utf16_lossy(&v).replace("\r\n", "\n").into_bytes()
            }
            Tipo::Html => html_de_fora(&sem_zero(ler(formato_do_tipo(*t))?)),
            Tipo::Rtf => sem_zero(ler(formato_do_tipo(*t))?),
            Tipo::Png => ler(formato_do_tipo(*t)).or_else(|| do_mapa_de_pontos(&ler(CF_DIB)?))?,
            Tipo::Arquivos => {
                let b = ler(CF_HDROP)?;
                let comeco = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
                let v: Vec<u16> = b.get(comeco..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                v.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(|p| String::from_utf16_lossy(p) + "\n").collect::<String>().into_bytes()
            }
            Tipo::Proprio(_) => ler(formato_do_tipo(*t))?,
        };
        (!b.is_empty()).then_some((*t, b))
    });
    // SAFETY: foi aberta logo acima.
    let _ = unsafe { CloseClipboard() };
    achado
}

const PARTIDA: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Abre o app junto com o sistema, ou deixa de abrir.
pub(super) fn abrir_com_o_sistema(ligar: bool, argumentos: &str) -> Result<()> {
    let nome = largo(app().nome);
    // SAFETY: os textos terminam em zero e vivem até o fim da chamada.
    unsafe {
        if ligar {
            let exe = std::env::current_exe().context("sem caminho do programa")?;
            let valor = largo(format!("\"{}\" {argumentos}", exe.display()));
            RegSetKeyValueW(HKEY_CURRENT_USER, PARTIDA, PCWSTR(nome.as_ptr()), REG_SZ.0, Some(valor.as_ptr().cast()), valor.len() as u32 * 2).ok()?;
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, PARTIDA, PCWSTR(nome.as_ptr()));
            if r != ERROR_FILE_NOT_FOUND {
                r.ok()?;
            }
        }
    }
    Ok(())
}

pub(super) fn abre_com_o_sistema() -> bool {
    let nome = largo(app().nome);
    // SAFETY: só pergunta se o valor existe, sem ler.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PARTIDA, PCWSTR(nome.as_ptr()), RRF_RT_REG_SZ, None, None, None) }.is_ok()
}
