//! Prioridade alta para linhas que não podem atrasar, como as de vídeo.

use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};

/// Dá prioridade à linha que chama.
pub fn priorizar() {
    // SAFETY: mexe só na linha atual.
    _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
}
