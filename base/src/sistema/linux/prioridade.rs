//! Prioridade alta para linhas que não podem atrasar, como as de vídeo.

use std::time::Duration;

/// Dá prioridade à linha que chama. Pede ao rtkit, o mesmo serviço que cuida do som do
/// sistema, e não precisa de administrador. Se ele não estiver aí, tudo segue como antes.
pub fn priorizar() {
    if super::super::provando() {
        return;
    }
    let Ok(c) = dbus::blocking::Connection::new_system() else { return };
    // SAFETY: só devolve o número desta linha.
    let linha = unsafe { libc::gettid() } as u64;
    let rtkit = "org.freedesktop.RealtimeKit1";
    let p = c.with_proxy(rtkit, "/org/freedesktop/RealtimeKit1", Duration::from_secs(1));
    _ = p.method_call::<(), _, _, _>(rtkit, "MakeThreadHighPriority", (linha, -11i32));
}
