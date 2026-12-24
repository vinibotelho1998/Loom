//! Um programa dentro de um terminal de mentira. Cada sistema tem o seu, com a mesma cara.
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

#[cfg(unix)]
mod linux;
#[cfg(unix)]
use linux as aqui;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as aqui;

pub use aqui::Pty;
#[cfg(windows)]
pub(super) use aqui::processos;

/// O que abrir. O ambiente vem inteiro de quem pede: o núcleo pode ter nascido em outra hora.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Pedido {
    pub programa: PathBuf,
    pub args: Vec<String>,
    /// No Windows, o fim da linha de comando já citado, quando o programa cita do jeito dele.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cauda: Option<String>,
    pub ambiente: Vec<(String, String)>,
    pub pasta: PathBuf,
    pub cols: u16,
    pub rows: u16,
}

/// Quem está em primeiro plano dentro do terminal.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Frente {
    /// Verdade quando o shell está parado no prompt.
    pub livre: bool,
    pub programa: String,
}

/// A escrita anda numa linha própria: um programa que não lê não trava quem digita.
fn escritor(mut escrever: impl FnMut(&[u8]) -> io::Result<()> + Send + 'static) -> Sender<Vec<u8>> {
    let (ponta, fila): (Sender<Vec<u8>>, Receiver<Vec<u8>>) = channel();
    thread::spawn(move || {
        for b in fila {
            if escrever(&b).is_err() {
                break;
            }
        }
    });
    ponta
}
