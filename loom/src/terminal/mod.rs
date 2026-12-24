//! O terminal: um leitor de sequências, a grade que elas desenham e as teclas no caminho de volta.
//! Nada aqui conhece janela nem processo.
mod acoes;
pub mod celula;
mod despejo;
pub mod grade;
mod leitor;
pub mod selecao;
pub mod teclas;

pub use celula::{Celula, Cor, Estilo, Linha, Sinal, marca};
pub use acoes::cor_das_256;
pub use grade::{Aviso, CoresDoTema, FormatoDoCursor, Modos, Rato, Terminal};
