//! Ajustes e outros arquivos do app, gravados de um jeito que nunca fica pela metade.
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs,
    io::Write,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};

/// Lê um JSON. Se o arquivo não existe, devolve o padrão. Se está estragado, guarda uma cópia
/// ao lado antes de voltar ao padrão, para nada se perder.
pub fn ler<T: DeserializeOwned + Default>(arquivo: &Path) -> T {
    let Ok(bytes) = fs::read(arquivo) else { return T::default() };
    match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{} está ilegível, {e}. Ficou guardado como .corrompido", arquivo.display());
            let _ = fs::rename(arquivo, arquivo.with_added_extension("corrompido"));
            T::default()
        }
    }
}

/// Grava ajustes sem esperar o disco confirmar, porque quem chama é a janela. A troca do arquivo
/// continua sendo de uma vez: numa queda de energia fica a versão antiga ou a nova.
pub fn gravar(arquivo: &Path, valor: &impl Serialize) -> Result<()> {
    let mut texto = serde_json::to_vec_pretty(valor)?;
    texto.push(b'\n');
    trocar(arquivo, &texto, false, 0o600)
}

/// Para documentos: só volta quando o disco confirmou. Pode demorar, então vai numa tarefa.
pub fn gravar_bytes(arquivo: &Path, bytes: &[u8]) -> Result<()> {
    trocar(arquivo, bytes, true, 0o600)
}

/// O mesmo para o que é da pessoa, como um texto que ela salva: quem pode ler é o que o sistema decide.
pub fn gravar_documento(arquivo: &Path, bytes: &[u8]) -> Result<()> {
    trocar(arquivo, bytes, true, 0o666)
}

/// Como [`gravar_bytes`], sem esperar o disco. Para quando são muitos arquivos de uma vez.
pub fn gravar_ligeiro(arquivo: &Path, bytes: &[u8]) -> Result<()> {
    trocar(arquivo, bytes, false, 0o600)
}

/// Escreve num arquivo do lado e troca de uma vez. O modo vale para arquivo novo.
fn trocar(arquivo: &Path, bytes: &[u8], esperar: bool, modo: u32) -> Result<()> {
    static VEZ: AtomicU32 = AtomicU32::new(0);
    // Um atalho continua atalho: quem muda é o arquivo de verdade.
    let real = fs::canonicalize(arquivo).unwrap_or_else(|_| arquivo.to_path_buf());
    let pasta = real.parent().context("arquivo sem pasta")?;
    fs::create_dir_all(pasta).with_context(|| format!("Não consegui criar {}", pasta.display()))?;
    let nome = real.file_name().context("arquivo sem nome")?.to_string_lossy();
    let novo = pasta.join(format!(".{nome}.{}-{}", std::process::id(), VEZ.fetch_add(1, Ordering::Relaxed)));
    let feito = (|| {
        let mut opcoes = fs::OpenOptions::new();
        opcoes.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opcoes, modo);
        #[cfg(not(unix))]
        let _ = modo;
        let mut f = opcoes.open(&novo)?;
        if let Ok(m) = fs::metadata(&real) {
            let _ = f.set_permissions(m.permissions());
        }
        f.write_all(bytes)?;
        if esperar {
            f.sync_all()?;
        }
        drop(f);
        fs::rename(&novo, &real)
    })();
    if feito.is_err() {
        let _ = fs::remove_file(&novo);
    }
    feito.with_context(|| format!("Não consegui gravar {}", arquivo.display()))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vai_e_volta() {
        let pasta = std::env::temp_dir().join(format!("base-dados-{}", std::process::id()));
        let arq = pasta.join("fundo").join("a.json");
        assert_eq!(ler::<Vec<u32>>(&arq), Vec::<u32>::new());
        gravar(&arq, &vec![1u32, 2, 3]).unwrap();
        gravar(&arq, &vec![4u32]).unwrap();
        assert_eq!(ler::<Vec<u32>>(&arq), vec![4]);
        fs::write(&arq, b"{ isto nao fecha").unwrap();
        assert_eq!(ler::<Vec<u32>>(&arq), Vec::<u32>::new());
        assert!(pasta.join("fundo/a.json.corrompido").exists());
        assert_eq!(fs::read_dir(pasta.join("fundo")).unwrap().count(), 1, "sobrou arquivo temporário");
        #[cfg(unix)]
        {
            gravar(&arq, &1u32).unwrap();
            assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&arq).unwrap().permissions()) & 0o777, 0o600);
        }
        fs::remove_dir_all(&pasta).unwrap();
    }
}
