//! Tudo o que depende do sistema operacional. As duas versões oferecem as mesmas funções, e o
//! resto do código só conversa com este módulo.
#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod atual;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod atual;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod atual;
pub use atual::*;
pub mod transferencia;

use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, Once, OnceLock},
    thread,
};

/// Quem é o app: o que muda de um para outro na conversa com o sistema.
pub struct App {
    /// Nome técnico, igual ao do atalho no Linux. Exemplo: br.com.arbor.Arbor
    pub id: &'static str,
    pub nome: &'static str,
    /// Nome das pastas e do executável, em minúsculas.
    pub pasta: &'static str,
    pub versao: &'static str,
    /// O ícone em PNG.
    pub icone: &'static [u8],
}

static APP: OnceLock<&'static App> = OnceLock::new();
static SEM_APP: App = App { id: "br.com.base.Base", nome: "Base", pasta: "base-dos-apps", versao: "0", icone: &[] };

pub fn app() -> &'static App {
    APP.get().copied().unwrap_or(&SEM_APP)
}

/// Primeira coisa do `main`: diz quem é o app e acerta o que o sistema precisa.
pub fn iniciar(app: &'static App) {
    let _ = APP.set(app);
    preparar();
}

static AO_ENCERRAR: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

/// O que fazer quando o computador desliga, a sessão acaba ou alguém manda terminar. Depois
/// disto o app tem poucos segundos para sair sozinho. Vale a última função dada.
pub fn ao_encerrar(f: impl Fn() + Send + 'static) {
    static LIGADO: Once = Once::new();
    *AO_ENCERRAR.lock().unwrap() = Some(Box::new(f));
    LIGADO.call_once(atual::ouvir_encerramento);
}

#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn encerrar() {
    if let Some(f) = &*AO_ENCERRAR.lock().unwrap() {
        f();
    }
}

pub fn casa() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn pasta_da_variavel(variavel: &str, padrao: impl FnOnce() -> PathBuf) -> PathBuf {
    std::env::var_os(variavel).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(padrao)
}

/// Um caminho curto para mostrar: a pasta pessoal vira um til.
pub fn curto(caminho: &Path) -> String {
    match caminho.strip_prefix(casa()) {
        Ok(p) if p.as_os_str().is_empty() => "~".into(),
        Ok(p) => format!("~{}{}", std::path::MAIN_SEPARATOR, p.display()),
        Err(_) => caminho.display().to_string(),
    }
}

/// Acha um programa instalado, pelo nome.
pub fn achar(nome: &str) -> Option<PathBuf> {
    if Path::new(nome).components().count() > 1 {
        return Path::new(nome).is_file().then(|| nome.into());
    }
    let finais: Vec<String> = if cfg!(windows) {
        let mut v: Vec<String> = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into()).split(';').map(str::to_lowercase).collect();
        v.push(String::new());
        v
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .flat_map(|pasta| finais.iter().map(move |f| pasta.join(format!("{nome}{f}"))).collect::<Vec<_>>())
        .find(|p| executavel(p))
}

/// Abre um programa e segue a vida. Ele continua aberto depois que o app fecha.
pub fn soltar(cmd: &mut Command) -> io::Result<()> {
    let mut filho = separar(cmd).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    thread::spawn(move || filho.wait());
    Ok(())
}

/// Endereços e arquivos que não podem ser abertos sem querer.
pub fn endereco_seguro(endereco: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|p| endereco.starts_with(p)) && !endereco.contains(|c: char| c.is_control() || c.is_whitespace())
}

/// Abre um endereço no navegador. Só passa o que é claramente um endereço.
pub fn abrir_endereco(endereco: &str) -> bool {
    endereco_seguro(endereco) && (anotado(|| Fora::Abriu(endereco.to_owned())) || abrir(OsStr::new(endereco)))
}

pub fn abrir_caminho(caminho: &Path) -> bool {
    caminho.exists() && (anotado(|| Fora::Abriu(caminho.display().to_string())) || abrir(caminho.as_os_str()))
}

// ---- o que chega na área de trabalho da pessoa ----

/// O que o app fez para fora dele. Num teste nada disso acontece de verdade, só fica anotado:
/// ninguém pode perder o que tinha copiado porque um teste rodou.
#[derive(Clone, Debug, PartialEq)]
pub enum Fora {
    Copiou(String),
    Selecionou(String),
    CopiouArquivos(Vec<PathBuf>),
    Abriu(String),
    Mostrou(PathBuf),
    Avisou { titulo: String, texto: String, comando: String },
    /// A chave do aviso preso que saiu.
    TirouAviso(String),
    ComOSistema(bool),
    /// O título e o tamanho em bytes.
    Imprimiu(String, usize),
}

static ANOTADOS: Mutex<Option<Vec<Fora>>> = Mutex::new(None);
static COM_O_SISTEMA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Daqui em diante, neste processo, nada chega na área de trabalho. Quem chama é a `Prova`.
pub fn em_prova() {
    ANOTADOS.lock().unwrap().get_or_insert_default();
}
/// O que foi feito para fora desde a última vez.
pub fn anotados() -> Vec<Fora> {
    ANOTADOS.lock().unwrap().as_mut().map(std::mem::take).unwrap_or_default()
}
/// Verdadeiro dentro de um teste: nada pode sair do programa.
pub fn provando() -> bool {
    ANOTADOS.lock().unwrap().is_some()
}
fn anotado(f: impl FnOnce() -> Fora) -> bool {
    ANOTADOS.lock().unwrap().as_mut().map(|v| v.push(f())).is_some()
}

/// Para copiar sem janela. Dentro dela, `ctx.copy_text` basta.
pub fn copiar_texto(texto: &str) -> anyhow::Result<()> {
    if anotado(|| Fora::Copiou(texto.to_owned())) { Ok(()) } else { atual::copiar_texto(texto) }
}
/// O que se cola com o botão do meio. Só existe no Linux.
pub fn copiar_selecao(texto: &str) -> anyhow::Result<()> {
    if anotado(|| Fora::Selecionou(texto.to_owned())) { Ok(()) } else { atual::copiar_selecao(texto) }
}
/// Coloca os arquivos na área de transferência, como se fossem copiados no gerenciador.
pub fn copiar_arquivos(arquivos: &[PathBuf]) -> anyhow::Result<()> {
    if anotado(|| Fora::CopiouArquivos(arquivos.to_vec())) { Ok(()) } else { atual::copiar_arquivos(arquivos) }
}
/// Abre a pasta com o arquivo já escolhido.
pub fn mostrar_na_pasta(caminho: &Path) -> bool {
    anotado(|| Fora::Mostrou(caminho.to_owned())) || atual::mostrar_na_pasta(caminho)
}
/// Numa prova, anota a impressão e diz que já foi. Fora dela não faz nada.
pub fn impressao_de_prova(titulo: &str, bytes: usize) -> bool {
    anotado(|| Fora::Imprimiu(titulo.to_owned(), bytes))
}
/// Manda um PDF para a janela de impressão do ambiente. Falso quando a pessoa desistiu. A medida é a da primeira página,
/// em pontos, para a janela já abrir com o papel certo.
#[cfg(target_os = "linux")]
pub fn imprimir_pdf(titulo: &str, pdf: &[u8], medida: (f32, f32)) -> anyhow::Result<bool> {
    if impressao_de_prova(titulo, pdf.len()) { Ok(true) } else { atual::imprimir(titulo, pdf, medida) }
}
/// Mostra um aviso no canto da tela. O clique entrega o comando ao app.
pub fn avisar(titulo: &str, texto: &str, comando: &str) {
    if !anotado(|| Fora::Avisou { titulo: titulo.to_owned(), texto: texto.to_owned(), comando: comando.to_owned() }) {
        atual::avisar(titulo, texto, comando);
    }
}
/// Um aviso que a pessoa precisa ver. Não some sozinho, e outro com a mesma chave entra no lugar dele.
pub struct AvisoPreso<'a> {
    pub chave: &'a str,
    pub titulo: &'a str,
    pub texto: &'a str,
    /// O que chega ao app com um clique no aviso.
    pub comando: &'a str,
    /// Rótulo e comando de cada botão. No Windows não aparecem: o clique abre o app.
    pub botoes: &'a [(&'a str, &'a str)],
}
pub fn avisar_preso(a: &AvisoPreso<'_>) {
    if !anotado(|| Fora::Avisou { titulo: a.titulo.to_owned(), texto: a.texto.to_owned(), comando: a.comando.to_owned() }) {
        atual::avisar_preso(a);
    }
}
/// Tira o aviso preso com esta chave.
pub fn tirar_aviso(chave: &str) {
    if !anotado(|| Fora::TirouAviso(chave.to_owned())) {
        atual::tirar_aviso(chave);
    }
}
/// Abre o app junto com o sistema, ou deixa de abrir.
pub fn abrir_com_o_sistema(ligar: bool, argumentos: &str) -> anyhow::Result<()> {
    if anotado(|| Fora::ComOSistema(ligar)) {
        COM_O_SISTEMA.store(ligar, std::sync::atomic::Ordering::Relaxed);
        return Ok(());
    }
    atual::abrir_com_o_sistema(ligar, argumentos)
}
pub fn abre_com_o_sistema() -> bool {
    if provando() { COM_O_SISTEMA.load(std::sync::atomic::Ordering::Relaxed) } else { atual::abre_com_o_sistema() }
}

// ---- recados de fora ----

static CAIXA: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ACORDAR: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// Um comando que veio de fora da janela: da bandeja, de um aviso clicado ou de outra
/// instância. A janela recolhe no quadro seguinte.
pub fn entregar(comando: &str) {
    CAIXA.lock().unwrap().push(comando.to_owned());
    if let Some(f) = ACORDAR.get() {
        f();
    }
}

pub fn recolher() -> Vec<String> {
    std::mem::take(&mut *CAIXA.lock().unwrap())
}

/// Quem vive sem janela diz aqui o que tocar quando chega um comando. Depois é só recolher.
pub fn ao_receber(f: impl Fn() + Send + Sync + 'static) {
    let _ = ACORDAR.set(Box::new(f));
}

#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn acordar_com(ctx: &egui::Context) {
    let ctx = ctx.clone();
    ao_receber(move || ctx.request_repaint());
}

/// Uma linha do menu da bandeja. Sem linha é um separador.
#[derive(Clone, PartialEq, Debug)]
pub struct LinhaDaBandeja {
    pub rotulo: String,
    /// Nome do ícone no tema do sistema. Só aparece no Linux.
    pub icone: &'static str,
    /// O que chega na janela quando a pessoa escolhe.
    pub comando: String,
    pub ligada: bool,
}

impl LinhaDaBandeja {
    pub fn nova(rotulo: impl Into<String>, icone: &'static str, comando: impl Into<String>) -> Self {
        Self { rotulo: rotulo.into(), icone, comando: comando.into(), ligada: true }
    }
}

/// O que a bandeja mostra agora.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct RetratoDaBandeja {
    pub texto: String,
    /// Qual dos desenhos dados na abertura.
    pub desenho: usize,
    pub menu: Vec<Option<LinhaDaBandeja>>,
}

/// Escolhas de arquivo e pasta, na janela do próprio sistema. Param a thread que chamou, então
/// rodam em uma tarefa.
#[cfg(not(target_os = "android"))]
pub mod escolher {
    use std::path::{Path, PathBuf};

    fn janela(titulo: &str, inicio: Option<&Path>) -> rfd::FileDialog {
        let d = rfd::FileDialog::new().set_title(titulo);
        match inicio.filter(|p| p.is_dir()) {
            Some(p) => d.set_directory(p),
            None => d,
        }
    }

    pub fn pasta(titulo: &str, inicio: Option<&Path>) -> Option<PathBuf> {
        if super::provando() {
            return None;
        }
        janela(titulo, inicio).pick_folder()
    }

    /// Os filtros são pares de nome e terminações.
    pub fn arquivo(titulo: &str, inicio: Option<&Path>, filtros: &[(&str, &[&str])]) -> Option<PathBuf> {
        if super::provando() {
            return None;
        }
        filtros.iter().fold(janela(titulo, inicio), |d, (n, f)| d.add_filter(*n, f)).pick_file()
    }

    pub fn arquivos(titulo: &str, inicio: Option<&Path>, filtros: &[(&str, &[&str])]) -> Vec<PathBuf> {
        if super::provando() {
            return Vec::new();
        }
        filtros.iter().fold(janela(titulo, inicio), |d, (n, f)| d.add_filter(*n, f)).pick_files().unwrap_or_default()
    }

    pub fn onde_salvar(titulo: &str, inicio: Option<&Path>, nome: &str, filtros: &[(&str, &[&str])]) -> Option<PathBuf> {
        if super::provando() {
            return None;
        }
        filtros.iter().fold(janela(titulo, inicio), |d, (n, f)| d.add_filter(*n, f)).set_file_name(nome).save_file()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn enderecos() {
        for bom in ["https://github.com/a/b", "http://localhost:3000", "mailto:a@b.c"] {
            assert!(endereco_seguro(bom), "{bom}");
        }
        for ruim in ["file:///etc/passwd", "javascript:alert(1)", "https://a b", "-x", "", "https://a\nb"] {
            assert!(!endereco_seguro(ruim), "{ruim}");
        }
    }

    #[test]
    fn caminho_curto() {
        assert_eq!(curto(&casa()), "~");
        assert!(curto(&casa().join("a").join("b")).starts_with('~'));
        assert!(!curto(&std::env::temp_dir().join("x")).starts_with('~') || std::env::temp_dir().starts_with(casa()));
    }

    #[test]
    fn acha_programa() {
        assert!(achar(if cfg!(windows) { "cmd" } else { "sh" }).is_some());
        assert!(achar("programa-que-nao-existe-xyz").is_none());
    }
}
