//! O pedido do sistema para terminar: desligar, sair da sessão, fechar o terminal ou `kill`.
use crate::sistema::encerrar;
use std::{
    fs::File,
    io::Read,
    os::fd::{AsRawFd, FromRawFd},
    sync::atomic::{AtomicI32, Ordering::Relaxed},
    thread,
};

/// Quanto o app tem para sair sozinho.
const PRAZO_MS: i32 = 5000;

static PONTA: AtomicI32 = AtomicI32::new(-1);

extern "C" fn tocar(_: libc::c_int) {
    // SAFETY: dentro de um sinal só vale o que o sistema garante, e `write` está na lista.
    unsafe {
        let erro = *libc::__errno_location();
        let _ = libc::write(PONTA.load(Relaxed), b"x".as_ptr().cast(), 1);
        *libc::__errno_location() = erro;
    }
}

/// Quem este app abre não herda nada disto: ao trocar de programa, os sinais voltam ao normal.
pub(in crate::sistema) fn ouvir_encerramento() {
    let mut canos = [0; 2];
    // SAFETY: a lista tem os dois lugares que a chamada preenche.
    if unsafe { libc::pipe2(canos.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return;
    }
    PONTA.store(canos[1], Relaxed);
    // SAFETY: a ponta acabou de ser aberta e não tem outro dono.
    let mut leitor = unsafe { File::from_raw_fd(canos[0]) };
    let espera = thread::Builder::new().name("encerrar".into()).spawn(move || {
        if leitor.read_exact(&mut [0]).is_err() {
            return;
        }
        encerrar();
        // Um segundo pedido, ou a demora, termina na hora.
        let mut f = libc::pollfd { fd: leitor.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: um descritor só, vivo até aqui. A saída é imediata, sem passar por mais nada.
        unsafe {
            libc::poll(&mut f, 1, PRAZO_MS);
            libc::_exit(128 + libc::SIGTERM)
        }
    });
    if espera.is_err() {
        return;
    }
    for sinal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: a estrutura zerada é válida, e a função só escreve um byte num cano.
        unsafe {
            let mut a: libc::sigaction = std::mem::zeroed();
            a.sa_sigaction = tocar as extern "C" fn(libc::c_int) as libc::sighandler_t;
            a.sa_flags = libc::SA_RESTART;
            libc::sigaction(sinal, &a, std::ptr::null_mut());
        }
    }
}

#[cfg(test)]
pub(crate) fn simular_encerramento() -> bool {
    // SAFETY: manda um sinal a este mesmo processo.
    unsafe { libc::kill(libc::getpid(), libc::SIGTERM) == 0 }
}
