//! Android. As pastas e o que mexe com o aparelho vêm da camada em Java, que se apresenta em `ligar`.
use super::{RetratoDaBandeja, transferencia::Tipo};
use anyhow::{Context, Result, bail};
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::OnceLock,
};

/// Quem fala com o Java: o que fazer e os dados, e volta a resposta.
pub type Ponte = fn(&str, &[u8]) -> Result<Vec<u8>>;

struct Aparelho {
    arquivos: PathBuf,
    cache: PathBuf,
    ponte: Ponte,
}

static APARELHO: OnceLock<Aparelho> = OnceLock::new();

/// Antes de tudo: onde o app guarda as coisas e por onde falar com o aparelho.
pub fn ligar(arquivos: &Path, cache: &Path, ponte: Ponte) {
    _ = APARELHO.set(Aparelho { arquivos: arquivos.to_owned(), cache: cache.to_owned(), ponte });
}

/// Pede algo ao aparelho.
pub fn pedir(oque: &str, dados: &[u8]) -> Result<Vec<u8>> {
    (APARELHO.get().context("o aparelho ainda não se apresentou")?.ponte)(oque, dados)
}

fn pasta(nome: &str) -> PathBuf {
    APARELHO.get().map_or_else(std::env::temp_dir, |a| a.arquivos.clone()).join(nome)
}

pub fn preparar() {}
pub fn priorizar() {}
pub(super) fn ouvir_encerramento() {}

pub fn comando(nome: impl AsRef<OsStr>) -> Command {
    Command::new(nome)
}
pub(crate) fn executavel(caminho: &Path) -> bool {
    caminho.is_file()
}
pub(crate) fn separar(cmd: &mut Command) -> &mut Command {
    cmd
}
pub fn proteger(cmd: &mut Command, _: bool) -> &mut Command {
    cmd
}
pub struct Grupo;
impl Grupo {
    pub fn de(_: &Child, _: bool) -> Self {
        Self
    }
    pub fn encerrar(&self, _: bool) {}
}

pub fn dados() -> PathBuf {
    pasta("dados")
}
pub fn configuracao() -> PathBuf {
    pasta("ajustes")
}
pub fn estado() -> PathBuf {
    pasta("estado")
}
pub fn cache() -> PathBuf {
    APARELHO.get().map_or_else(std::env::temp_dir, |a| a.cache.clone())
}
pub fn documentos() -> PathBuf {
    cache()
}
pub fn videos() -> PathBuf {
    cache()
}
pub fn imagens() -> PathBuf {
    cache()
}
pub fn downloads() -> PathBuf {
    cache()
}
pub fn espaco_livre(_: &Path) -> Option<u64> {
    None
}

pub(crate) fn abrir(alvo: &OsStr) -> bool {
    alvo.to_str().is_some_and(|a| pedir("abrir", a.as_bytes()).is_ok())
}
pub(super) fn mostrar_na_pasta(_: &Path) -> bool {
    false
}
pub fn lixeira(_: &[PathBuf]) -> Result<()> {
    bail!("O Android não tem lixeira")
}
pub(super) fn copiar_texto(texto: &str) -> Result<()> {
    pedir("copiar", texto.as_bytes()).map(|_| ())
}
pub(super) fn copiar_selecao(_: &str) -> Result<()> {
    Ok(())
}
pub(super) fn copiar_arquivos(_: &[PathBuf]) -> Result<()> {
    bail!("No Android, compartilhe o arquivo")
}
pub(super) fn copiar_tipos(c: &[(Tipo, Vec<u8>)]) -> Result<()> {
    let texto = c.iter().find(|x| x.0 == Tipo::Texto).context("sem texto para copiar")?;
    copiar_texto(&String::from_utf8_lossy(&texto.1))
}
pub(super) fn colar_tipos(_: &[Tipo]) -> Option<(Tipo, Vec<u8>)> {
    None
}
pub(super) fn avisar(titulo: &str, texto: &str, comando: &str) {
    let p = serde_json::json!({"titulo": titulo, "texto": texto, "comando": comando});
    _ = pedir("avisar", p.to_string().as_bytes());
}
pub(super) fn avisar_preso(a: &super::AvisoPreso<'_>) {
    avisar(a.titulo, a.texto, a.comando);
}
pub(super) fn tirar_aviso(_: &str) {}
pub(super) fn abrir_com_o_sistema(_: bool, _: &str) -> Result<()> {
    bail!("No Android quem decide isso é o próprio aplicativo")
}
pub(super) fn abre_com_o_sistema() -> bool {
    false
}

// Só há uma instância, e ela não tem bandeja.
pub fn mandar(_: &str) -> Option<String> {
    None
}
pub fn mandar_a(_: &str, _: &str) -> Option<String> {
    None
}
pub fn servir(_: impl Fn(&str) -> String + Send + 'static) -> io::Result<()> {
    Ok(())
}
pub struct Bandeja;
impl Bandeja {
    pub fn ligar(_: &[&[u8]], _: RetratoDaBandeja) -> Option<Self> {
        None
    }
    pub fn visivel(&self) -> bool {
        false
    }
    pub fn atualizar(&self, _: RetratoDaBandeja) {}
}
pub fn sistema_escuro() -> Option<bool> {
    None
}
pub fn vigiar_tema(_: impl Fn() + Send + 'static) {}
