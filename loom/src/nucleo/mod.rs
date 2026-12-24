//! Tudo o que não é tela.
pub mod abas;
pub mod abrir;
pub mod ajustes;
mod canal;
pub mod cliente;
pub mod colagem;
pub mod coletor;
pub mod contas;
pub mod conversas;
pub mod limite;
pub mod mosaico;
pub mod protocolo;
pub mod pty;
pub mod raiz;
pub mod recursos;
pub mod servidor;
pub mod shells;
pub mod uso;
#[cfg(target_os = "linux")]
pub mod vigilia;
