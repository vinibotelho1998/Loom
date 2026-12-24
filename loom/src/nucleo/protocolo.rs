//! A conversa entre a janela e o núcleo: quadros com o tamanho na frente, num canal desta máquina.
use super::pty::{Frente, Pedido};
use crate::terminal::CoresDoTema;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Read, Write},
    path::PathBuf,
};

/// Muda quando a conversa muda. Cada versão tem um núcleo próprio, então uma janela nova nunca
/// fala com um núcleo velho.
pub const VERSAO: u32 = 1;

/// Da janela para o núcleo.
#[derive(Serialize, Deserialize, Debug)]
pub enum Ida {
    Ola {
        versao: u32,
        #[serde(default)]
        senha: String,
        cores: CoresDoTema,
        /// Quantas linhas cada terminal guarda.
        historico: usize,
    },
    Abrir {
        aba: u32,
        pedido: Box<Pedido>,
        /// O texto da última vez, para o terminal voltar com ele.
        #[serde(default)]
        antes: Option<Guardado>,
        #[serde(default)]
        aviso: String,
        /// Onde guardar o histórico. Vazio é não guardar.
        #[serde(default)]
        guardar_em: Option<PathBuf>,
        nota: serde_json::Value,
    },
    /// Quer ver o terminal: vem ele inteiro e depois o que mudar.
    Ligar { aba: u32 },
    Desligar { aba: u32 },
    /// Limpa a tela e joga fora o que já passou.
    Limpar { aba: u32 },
    Medida { aba: u32, cols: u16, rows: u16 },
    /// Um papel da janela preso à aba, para a próxima janela ler.
    Nota { aba: u32, nota: serde_json::Value },
    Fechar { aba: u32 },
    Cores { cores: CoresDoTema, historico: usize },
    /// Fecha tudo e termina.
    Encerrar,
}

/// Do núcleo para a janela.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum Volta {
    Ola { versao: u32, abas: Vec<Viva> },
    Recusado(String),
    Abriu { aba: u32, pid: u32 },
    Falhou { aba: u32, erro: String },
    Saiu { aba: u32, codigo: i32 },
    Frente { aba: u32, frente: Frente },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Viva {
    pub aba: u32,
    pub pid: u32,
    pub nota: serde_json::Value,
    pub saiu: Option<i32>,
    pub frente: Frente,
}

/// Um terminal guardado em disco.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct Guardado {
    /// Segundos desde 1970.
    pub em: i64,
    pub cols: u16,
    pub rows: u16,
    pub texto: String,
}

/// O que passa pelo canal.
#[derive(Debug, PartialEq)]
pub enum Quadro {
    Papel(Vec<u8>),
    Dados(u32, Vec<u8>),
    Inteiro(u32, u16, u16, Vec<u8>),
    Medida(u32, u16, u16),
}

const TETO: usize = 64 << 20;

fn montar(tipo: u8, partes: &[&[u8]]) -> Vec<u8> {
    let n: usize = partes.iter().map(|p| p.len()).sum();
    let mut v = Vec::with_capacity(n + 5);
    v.extend(((n + 1) as u32).to_le_bytes());
    v.push(tipo);
    partes.iter().for_each(|p| v.extend_from_slice(p));
    v
}

pub fn papel(p: &impl Serialize) -> Vec<u8> {
    montar(0, &[&serde_json::to_vec(p).unwrap_or_default()])
}

pub fn dados(aba: u32, b: &[u8]) -> Vec<u8> {
    montar(1, &[&aba.to_le_bytes(), b])
}

pub fn inteiro(aba: u32, cols: u16, rows: u16, b: &[u8]) -> Vec<u8> {
    montar(2, &[&aba.to_le_bytes(), &cols.to_le_bytes(), &rows.to_le_bytes(), b])
}

pub fn medida(aba: u32, cols: u16, rows: u16) -> Vec<u8> {
    montar(3, &[&aba.to_le_bytes(), &cols.to_le_bytes(), &rows.to_le_bytes()])
}

pub fn ler(de: &mut impl Read) -> io::Result<Quadro> {
    let ruim = || io::Error::new(io::ErrorKind::InvalidData, "quadro fora do formato");
    let mut cabeca = [0; 5];
    de.read_exact(&mut cabeca)?;
    let n = u32::from_le_bytes([cabeca[0], cabeca[1], cabeca[2], cabeca[3]]) as usize;
    if n == 0 || n > TETO {
        return Err(ruim());
    }
    let mut v = Vec::with_capacity((n - 1).min(1 << 20));
    de.take(n as u64 - 1).read_to_end(&mut v)?;
    if v.len() != n - 1 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let u32_em = |i: usize| v.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(ruim);
    let u16_em = |i: usize| v.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(ruim);
    Ok(match cabeca[4] {
        0 => Quadro::Papel(v),
        1 => Quadro::Dados(u32_em(0)?, v.split_off(4)),
        2 => Quadro::Inteiro(u32_em(0)?, u16_em(4)?, u16_em(6)?, v.split_off(8)),
        3 => Quadro::Medida(u32_em(0)?, u16_em(4)?, u16_em(6)?),
        _ => return Err(ruim()),
    })
}

pub fn mandar(em: &mut impl Write, b: &[u8]) -> io::Result<()> {
    em.write_all(b)?;
    em.flush()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta() {
        let mut v = papel(&Ida::Ligar { aba: 7 });
        v.extend(dados(9, b"oi"));
        v.extend(inteiro(1, 80, 24, b""));
        v.extend(medida(2, 3, 4));
        let mut r = &v[..];
        let Quadro::Papel(p) = ler(&mut r).unwrap() else { panic!() };
        assert!(matches!(serde_json::from_slice(&p).unwrap(), Ida::Ligar { aba: 7 }));
        assert_eq!(ler(&mut r).unwrap(), Quadro::Dados(9, b"oi".to_vec()));
        assert_eq!(ler(&mut r).unwrap(), Quadro::Inteiro(1, 80, 24, vec![]));
        assert_eq!(ler(&mut r).unwrap(), Quadro::Medida(2, 3, 4));
        assert_eq!(ler(&mut r).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        assert!(ler(&mut &[255u8; 9][..]).is_err());
        assert!(ler(&mut &montar(1, &[&[1, 2]])[..]).is_err());
    }
}
