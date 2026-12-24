//! Base comum dos apps: cores, letras, ícones, peças, tarefas e a conversa com o sistema.
pub mod codigo;
pub mod cor;
pub mod dados;
pub mod icones;
#[cfg(not(target_os = "android"))]
pub mod janela;
#[cfg(all(feature = "laboratorio", not(target_os = "android")))]
pub mod laboratorio;
pub mod marcacao;
pub mod moldura;
pub mod pecas;
pub mod processo;
#[cfg(not(target_os = "android"))]
pub mod prova;
pub mod qr;
pub mod sistema;
pub mod tarefas;
pub mod tema;
pub mod texto;
