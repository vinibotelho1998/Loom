//! Conversa entre a instância aberta e a que só leva um comando, por um canal nomeado.
use super::largo;
use crate::sistema::app;
use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    thread,
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX},
        System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
        },
    },
    core::PCWSTR,
};

fn endereco(pasta: &str) -> String {
    // Um canal por usuário, para duas contas abertas não se misturarem.
    let usuario: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
    format!(r"\\.\pipe\{pasta}-{usuario}")
}

/// Fala com a instância aberta. None quando não há nenhuma.
pub fn mandar(comando: &str) -> Option<String> {
    mandar_a(app().pasta, comando)
}

/// Como `mandar`, para outro programa nosso, pela pasta dele.
pub fn mandar_a(pasta: &str, comando: &str) -> Option<String> {
    let mut canal = None;
    for _ in 0..40 {
        match OpenOptions::new().read(true).write(true).open(endereco(pasta)) {
            Ok(c) => {
                canal = Some(c);
                break;
            }
            // Ela está atendendo outro comando neste instante.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
    let mut canal = canal?;
    writeln!(canal, "{}", comando.replace('\n', " ")).ok()?;
    let mut resposta = String::new();
    BufReader::new(canal).read_line(&mut resposta).ok()?;
    Some(resposta.trim().to_owned())
}

fn criar() -> io::Result<File> {
    let nome = largo(endereco(app().pasta));
    // SAFETY: o nome termina em zero. O identificador passa a ser do File.
    unsafe {
        let canal = CreateNamedPipeW(
            PCWSTR(nome.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        );
        if canal.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(File::from_raw_handle(canal.0))
    }
}

pub fn servir(atender: impl Fn(&str) -> String + Send + 'static) -> io::Result<()> {
    let canal = criar()?;
    thread::spawn(move || {
        let alca = HANDLE(canal.as_raw_handle());
        loop {
            // SAFETY: o canal pertence a esta thread e continua aberto.
            let ligou = unsafe { ConnectNamedPipe(alca, None) };
            if ligou.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
                thread::sleep(Duration::from_millis(100));
            } else {
                let mut linha = String::new();
                if BufReader::new((&canal).take(65536)).read_line(&mut linha).is_ok() {
                    let _ = writeln!(&canal, "{}", atender(linha.trim()));
                }
            }
            // SAFETY: espera quem pediu ler a resposta antes de desligar.
            unsafe {
                let _ = FlushFileBuffers(alca);
                let _ = DisconnectNamedPipe(alca);
            }
        }
    });
    Ok(())
}
