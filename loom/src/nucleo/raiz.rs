//! Onde moram os arquivos do Loom. O que é novo fica numa pasta própria: a versão antiga continua
//! abrindo com os arquivos dela.
use std::{path::PathBuf, sync::OnceLock};

/// A pasta de sempre, `~/.loom`, com as contas e o que elas anotam.
pub fn raiz() -> PathBuf {
    static RAIZ: OnceLock<PathBuf> = OnceLock::new();
    RAIZ.get_or_init(|| std::env::var_os("LOOM_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| base::sistema::casa().join(".loom"))).clone()
}

/// A pasta desta versão.
pub fn nossa() -> PathBuf {
    raiz().join("2")
}

pub fn historico(aba: u32) -> PathBuf {
    nossa().join("historico").join(format!("{aba:08x}.json"))
}
