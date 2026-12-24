//! O Windows avisa que vai desligar ou sair da sessão por uma mensagem às janelas. Esta existe
//! só para isso, porque um app perto do relógio pode não ter outra.
use super::largo;
use crate::sistema::{app, encerrar};
use std::{thread, time::Duration};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, WINDOW_EX_STYLE, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW,
            WS_OVERLAPPED,
        },
    },
    core::PCWSTR,
};

/// O Windows espera uns cinco segundos por cada janela antes de cortar.
const PRAZO: Duration = Duration::from_secs(4);

fn nome() -> Vec<u16> {
    largo(format!("{}Encerrar", app().nome))
}

unsafe extern "system" fn tratar(j: HWND, mensagem: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        WM_QUERYENDSESSION => LRESULT(1),
        // Enquanto esta resposta não volta, o app pode terminar com calma.
        WM_ENDSESSION if w.0 != 0 => {
            encerrar();
            thread::sleep(PRAZO);
            LRESULT(0)
        }
        // SAFETY: repasse dos mesmos argumentos recebidos.
        _ => unsafe { DefWindowProcW(j, mensagem, w, l) },
    }
}

pub(in crate::sistema) fn ouvir_encerramento() {
    let _ = thread::Builder::new().name("encerrar".into()).spawn(|| {
        // SAFETY: a janela e a fila de mensagens pertencem a esta thread até o fim.
        unsafe {
            let modulo = GetModuleHandleW(None).unwrap_or_default();
            let nome = nome();
            let classe = WNDCLASSW { lpfnWndProc: Some(tratar), hInstance: modulo.into(), lpszClassName: PCWSTR(nome.as_ptr()), ..Default::default() };
            RegisterClassW(&classe);
            let feita = CreateWindowExW(WINDOW_EX_STYLE(0), classe.lpszClassName, classe.lpszClassName, WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(modulo.into()), None);
            if feita.is_err() {
                return;
            }
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        }
    });
}

/// Falso quando não há tela, como num servidor: sem ela o Windows não cria a janela.
#[cfg(test)]
pub(crate) fn simular_encerramento() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
    let nome = nome();
    // SAFETY: o texto vive até o fim da chamada, e a janela é deste processo.
    unsafe {
        FindWindowW(PCWSTR(nome.as_ptr()), None).is_ok_and(|j| PostMessageW(Some(j), WM_ENDSESSION, WPARAM(1), LPARAM(0)).is_ok())
    }
}
