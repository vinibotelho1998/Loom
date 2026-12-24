//! Copiar e colar com mais de um formato ao mesmo tempo, do mais completo para o mais simples. Quem
//! recebe escolhe o que entende.
use super::{Fora, anotado, provando};
use anyhow::Result;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tipo {
    /// Letras em UTF-8.
    Texto,
    /// Um pedaço de página da web, em UTF-8 e sem o cabeçalho que o Windows exige.
    Html,
    Rtf,
    Png,
    /// Um caminho por linha.
    Arquivos,
    /// Só o próprio programa entende. O nome é de um tipo como `application/x-programa`.
    Proprio(&'static str),
}

pub type Copia = Vec<(Tipo, Vec<u8>)>;

static NA_PROVA: Mutex<Copia> = Mutex::new(Vec::new());

/// Troca o que está copiado por isto.
pub fn copiar(c: Copia) -> Result<()> {
    let texto = c.iter().find(|x| x.0 == Tipo::Texto).map(|x| String::from_utf8_lossy(&x.1).into_owned()).unwrap_or_default();
    if anotado(|| Fora::Copiou(texto)) {
        *NA_PROVA.lock().unwrap() = c;
        return Ok(());
    }
    super::atual::copiar_tipos(&c)
}

/// O primeiro destes formatos que existe no que está copiado. Pode esperar o outro programa, até um
/// segundo e meio.
pub fn colar(querem: &[Tipo]) -> Option<(Tipo, Vec<u8>)> {
    if provando() {
        let c = NA_PROVA.lock().unwrap();
        return querem.iter().find_map(|q| c.iter().find(|x| x.0 == *q)).cloned();
    }
    super::atual::colar_tipos(querem)
}

/// Só num teste: o que outro programa teria copiado.
pub fn por_na_prova(c: Copia) {
    *NA_PROVA.lock().unwrap() = c;
}

/// O cabeçalho que o Windows pede em volta de um pedaço de página.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn html_do_windows(miolo: &str) -> Vec<u8> {
    const MODELO: usize = 105;
    let (antes, depois) = ("<html><body>\r\n<!--StartFragment-->", "<!--EndFragment-->\r\n</body></html>");
    let cabeca = |a: usize, b: usize, c: usize, d: usize| format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n");
    debug_assert_eq!(cabeca(0, 0, 0, 0).len(), MODELO);
    let c = MODELO + antes.len();
    let mut s = cabeca(MODELO, c + miolo.len() + depois.len(), c, c + miolo.len());
    s.push_str(antes);
    s.push_str(miolo);
    s.push_str(depois);
    s.into_bytes()
}
/// Tira o cabeçalho, com ou sem as marcas de onde começa o pedaço.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn html_de_fora(b: &[u8]) -> Vec<u8> {
    if !b.starts_with(b"Version:") {
        return b.to_vec();
    }
    let topo = String::from_utf8_lossy(&b[..b.len().min(1024)]).into_owned();
    let numero = |n: &str| topo.lines().find_map(|l| l.trim().strip_prefix(n)).and_then(|v| v.trim().parse::<usize>().ok()).filter(|v| *v <= b.len());
    match (numero("StartHTML:"), numero("EndHTML:"), numero("StartFragment:"), numero("EndFragment:")) {
        // O começo da página traz os estilos.
        (Some(a), Some(z), ..) if a < z => b[a..z].to_vec(),
        (.., Some(a), Some(z)) if a < z => b[a..z].to_vec(),
        _ => b.iter().position(|c| *c == b'<').map_or_else(Vec::new, |i| b[i..].to_vec()),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_cabecalho_do_windows_aponta_para_o_lugar_certo() {
        let b = html_do_windows("<b>ação</b>");
        let t = String::from_utf8(b.clone()).unwrap();
        let n = |c: &str| t.lines().find_map(|l| l.strip_prefix(c)).unwrap().parse::<usize>().unwrap();
        assert_eq!(&b[n("StartFragment:")..n("EndFragment:")], "<b>ação</b>".as_bytes());
        assert_eq!(n("EndHTML:"), b.len());
        assert!(html_de_fora(&b).starts_with(b"<html>"));
        assert_eq!(html_de_fora(b"<p>x"), b"<p>x");
    }

    #[test]
    fn na_prova_nada_sai_daqui() {
        crate::sistema::em_prova();
        copiar(vec![(Tipo::Rtf, b"{\\rtf1}".to_vec()), (Tipo::Texto, b"oi".to_vec())]).unwrap();
        assert_eq!(colar(&[Tipo::Html, Tipo::Texto, Tipo::Rtf]), Some((Tipo::Texto, b"oi".to_vec())));
        assert_eq!(colar(&[Tipo::Png]), None);
        assert_eq!(super::super::anotados(), [Fora::Copiou("oi".into())]);
    }
}
