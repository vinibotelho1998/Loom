//! Ícone da bandeja e avisos, numa janela escondida com thread própria. O Windows só mostra um
//! aviso por meio de um ícone, então quem não tem bandeja ganha um que some logo depois.
use super::largo;
use crate::sistema::{RetratoDaBandeja, app, entregar};
use image::imageops::{FilterType, resize};
use std::{
    cell::RefCell,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc::channel,
    },
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NONE, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW},
            WindowsAndMessaging::{
                AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW,
                HICON, KillTimer, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
                SetTimer, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP,
                WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
            },
        },
    },
    core::{PCWSTR, w},
};

const DA_BANDEJA: u32 = WM_APP + 1;
const MUDOU: u32 = WM_APP + 2;
/// Clique no aviso que aparece no canto da tela.
const AVISO_CLICADO: u32 = 0x0405;
const TIRAR_ICONE: usize = 7;

static JANELA: AtomicIsize = AtomicIsize::new(0);
static RECRIADA: OnceLock<u32> = OnceLock::new();
/// Verdade quando o app quer o ícone sempre à vista.
static FIXO: AtomicBool = AtomicBool::new(false);
static RETRATO: Mutex<Option<RetratoDaBandeja>> = Mutex::new(None);
static DO_AVISO: Mutex<String> = Mutex::new(String::new());

thread_local! {
    static ICONES: RefCell<Vec<HICON>> = const { RefCell::new(Vec::new()) };
    static NA_BARRA: RefCell<bool> = const { RefCell::new(false) };
}

/// A janela escondida, que também serve de dona da área de transferência.
pub(crate) fn janela() -> Option<HWND> {
    let j = JANELA.load(Ordering::Relaxed);
    (j != 0).then_some(HWND(j as _))
}

fn icone(png: &[u8]) -> HICON {
    const N: u32 = 32;
    let Ok(img) = image::load_from_memory(png) else { return HICON::default() };
    let bgra: Vec<u8> = resize(&img.to_rgba8(), N, N, FilterType::Lanczos3).pixels().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let mascara = [0u8; (N * N / 8) as usize];
    // SAFETY: os dois vetores têm o tamanho que 32 por 32 pixels pede.
    unsafe { CreateIcon(None, N as i32, N as i32, 1, 32, mascara.as_ptr(), bgra.as_ptr()) }.unwrap_or_default()
}

fn copiar_em(destino: &mut [u16], texto: &str) {
    let ultimo = destino.len() - 1;
    let letras: Vec<u16> = texto.encode_utf16().take(ultimo).collect();
    destino[..letras.len()].copy_from_slice(&letras);
    destino[letras.len()..].fill(0);
}

fn dados(j: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: j, uID: 1, ..Default::default() }
}

/// Põe ou acerta o ícone. Falar com o Explorer pode fazer o Windows entregar outra mensagem a
/// esta mesma janela no meio da chamada, então nada fica emprestado nem trancado aqui.
fn mostrar_icone(j: HWND) {
    let r = RETRATO.lock().unwrap().clone().unwrap_or_default();
    let desenho = ICONES.with_borrow(|i| i.get(r.desenho).or(i.first()).copied().unwrap_or_default());
    let novo = NA_BARRA.with_borrow(|n| !*n);
    let mut d = dados(j);
    d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
    d.uCallbackMessage = DA_BANDEJA;
    d.hIcon = desenho;
    copiar_em(&mut d.szTip, &if r.texto.is_empty() { app().nome.to_owned() } else { format!("{}, {}", app().nome, r.texto) });
    // SAFETY: a estrutura está completa e vive até o fim da chamada.
    let feito = unsafe { Shell_NotifyIconW(if novo { NIM_ADD } else { NIM_MODIFY }, &d).as_bool() };
    if novo {
        NA_BARRA.set(feito);
    }
}

fn tirar_icone(j: HWND) {
    // SAFETY: a estrutura está completa e vive até o fim da chamada.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &dados(j));
    }
    NA_BARRA.set(false);
}

fn abrir_menu(j: HWND) {
    let Some(r) = RETRATO.lock().unwrap().clone() else { return };
    // SAFETY: o menu é criado, mostrado e destruído aqui, na thread dona da janela.
    let escolhido = unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (i, linha) in r.menu.iter().enumerate() {
            let _ = match linha {
                Some(l) => {
                    let tipo = if l.ligada { MF_STRING } else { MF_STRING | MF_GRAYED };
                    AppendMenuW(m, tipo, i + 1, PCWSTR(largo(l.rotulo.replace('&', "&&")).as_ptr()))
                }
                None => AppendMenuW(m, MF_SEPARATOR, 0, None),
            };
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Sem isto o menu não some ao clicar fora.
        let _ = SetForegroundWindow(j);
        let escolhido = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, j, None).0;
        let _ = PostMessageW(Some(j), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(m);
        escolhido
    };
    if let Some(Some(l)) = usize::try_from(escolhido).ok().and_then(|i| i.checked_sub(1)).and_then(|i| r.menu.get(i)) {
        entregar(&l.comando);
    }
}

unsafe extern "system" fn tratar(j: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        DA_BANDEJA => match l.0 as u32 {
            WM_LBUTTONUP => entregar("mostrar"),
            AVISO_CLICADO => {
                let c = std::mem::take(&mut *DO_AVISO.lock().unwrap());
                entregar(if c.is_empty() { "mostrar" } else { &c });
            }
            WM_RBUTTONUP => abrir_menu(j),
            _ => {}
        },
        MUDOU if FIXO.load(Ordering::Relaxed) => mostrar_icone(j),
        MUDOU => tirar_icone(j),
        WM_TIMER if w.0 == TIRAR_ICONE => {
            // SAFETY: o relógio foi criado para esta janela.
            let _ = unsafe { KillTimer(Some(j), TIRAR_ICONE) };
            if !FIXO.load(Ordering::Relaxed) {
                tirar_icone(j);
            }
        }
        // O Explorer reiniciou e perdeu todos os ícones.
        m if Some(&m) == RECRIADA.get() => {
            NA_BARRA.set(false);
            if FIXO.load(Ordering::Relaxed) {
                mostrar_icone(j);
            }
        }
        // SAFETY: repasse dos mesmos argumentos recebidos.
        _ => return unsafe { DefWindowProcW(j, mensagem, w, l) },
    }
    LRESULT(0)
}

/// A janela escondida, criada na primeira vez que alguém precisa.
fn garantir(desenhos: &[&[u8]]) -> Option<HWND> {
    static ABERTA: OnceLock<()> = OnceLock::new();
    ABERTA.get_or_init(|| {
        let desenhos: Vec<Vec<u8>> = desenhos.iter().map(|d| d.to_vec()).collect();
        let (pronto, espera) = channel();
        let _ = thread::Builder::new().name("bandeja".into()).spawn(move || {
            // SAFETY: janela, ícone e fila de mensagens pertencem a esta thread até o fim.
            unsafe {
                let modulo = GetModuleHandleW(None).unwrap_or_default();
                let nome = largo(format!("{}Bandeja", app().nome));
                let classe = WNDCLASSW { lpfnWndProc: Some(tratar), hInstance: modulo.into(), lpszClassName: PCWSTR(nome.as_ptr()), ..Default::default() };
                RegisterClassW(&classe);
                let _ = RECRIADA.set(RegisterWindowMessageW(w!("TaskbarCreated")));
                ICONES.set(desenhos.iter().map(|d| icone(d)).collect());
                let Ok(j) = CreateWindowExW(WINDOW_EX_STYLE(0), classe.lpszClassName, classe.lpszClassName, WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(modulo.into()), None)
                else {
                    return;
                };
                JANELA.store(j.0 as isize, Ordering::Relaxed);
                let _ = pronto.send(());
                let mut m = MSG::default();
                while GetMessageW(&mut m, None, 0, 0).as_bool() {
                    DispatchMessageW(&m);
                }
            }
        });
        let _ = espera.recv_timeout(Duration::from_secs(3));
    });
    janela()
}

fn avisar_janela() {
    if let Some(j) = janela() {
        // SAFETY: a janela existe até o fim do processo.
        let _ = unsafe { PostMessageW(Some(j), MUDOU, WPARAM(0), LPARAM(0)) };
    }
}

/// Mostra um aviso no canto da tela. O clique entrega o comando ao app.
pub(in crate::sistema) fn avisar(titulo: &str, texto: &str, comando: &str) {
    let Some(j) = garantir(&[app().icone]) else { return };
    *DO_AVISO.lock().unwrap() = comando.to_owned();
    let mut d = dados(j);
    d.uFlags = NIF_INFO | NIF_MESSAGE;
    d.uCallbackMessage = DA_BANDEJA;
    d.dwInfoFlags = NIIF_NONE;
    copiar_em(&mut d.szInfoTitle, titulo);
    copiar_em(&mut d.szInfo, texto);
    // SAFETY: a estrutura está completa e vive até o fim da chamada.
    unsafe {
        if !FIXO.load(Ordering::Relaxed) {
            let mut novo = dados(j);
            novo.uFlags = NIF_TIP | NIF_MESSAGE;
            novo.uCallbackMessage = DA_BANDEJA;
            copiar_em(&mut novo.szTip, app().nome);
            let _ = Shell_NotifyIconW(NIM_ADD, &novo);
            SetTimer(Some(j), TIRAR_ICONE, 20_000, None);
        }
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

/// O balão do Windows não tem botões: o clique abre o app, e lá estão eles.
pub(in crate::sistema) fn avisar_preso(a: &crate::sistema::AvisoPreso<'_>) {
    avisar(a.titulo, a.texto, a.comando);
}

pub(in crate::sistema) fn tirar_aviso(_: &str) {
    let Some(j) = janela() else { return };
    // Um balão sem texto tira o que estava lá.
    let mut d = dados(j);
    d.uFlags = NIF_INFO;
    // SAFETY: a estrutura está completa e vive até o fim da chamada.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

/// O ícone na bandeja. Some quando é descartado.
pub struct Bandeja(());

impl Bandeja {
    /// Os desenhos são PNGs, e o retrato diz qual deles vale.
    pub fn ligar(desenhos: &[&[u8]], retrato: RetratoDaBandeja) -> Option<Self> {
        garantir(desenhos)?;
        *RETRATO.lock().unwrap() = Some(retrato);
        FIXO.store(true, Ordering::Relaxed);
        avisar_janela();
        Some(Self(()))
    }

    /// Verdade enquanto a pessoa pode ver o ícone.
    pub fn visivel(&self) -> bool {
        janela().is_some()
    }

    pub fn atualizar(&self, retrato: RetratoDaBandeja) {
        let mut atual = RETRATO.lock().unwrap();
        if atual.as_ref() != Some(&retrato) {
            *atual = Some(retrato);
            drop(atual);
            avisar_janela();
        }
    }
}

impl Drop for Bandeja {
    fn drop(&mut self) {
        FIXO.store(false, Ordering::Relaxed);
        if let Some(j) = janela() {
            // SAFETY: a estrutura está completa e vive até o fim da chamada.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &dados(j));
            }
        }
    }
}
