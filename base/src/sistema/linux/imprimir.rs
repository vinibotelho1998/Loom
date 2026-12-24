//! A impressão pela janela do próprio ambiente, que escolhe a impressora, as páginas e as cópias.
use anyhow::{Context as _, Result, anyhow, bail};
use dbus::{
    arg::{PropMap, RefArg, Variant},
    blocking::Connection,
    message::MatchRule,
};
use std::{
    fs::File,
    os::fd::OwnedFd,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const CAMINHO: &str = "/org/freedesktop/portal/desktop";
const NOME: &str = "org.freedesktop.portal.Print";
/// Tempo que a janela de impressão pode ficar aberta sem resposta.
const PACIENCIA: Duration = Duration::from_secs(1800);

fn valor(v: impl RefArg + 'static) -> Variant<Box<dyn RefArg>> {
    Variant(Box::new(v))
}

/// Faz um pedido ao portal e espera a resposta dele, que chega depois e por outro caminho.
fn pedir(con: &Connection, passo: u32, chamar: impl FnOnce(&dbus::blocking::Proxy<'_, &Connection>, PropMap) -> Result<(dbus::Path<'static>,), dbus::Error>) -> Result<Option<PropMap>> {
    let sinal = format!("impressao{}_{passo}", std::process::id());
    let quem = con.unique_name().trim_start_matches(':').replace('.', "_");
    let esperado = format!("{CAMINHO}/request/{quem}/{sinal}");
    let chegou: Arc<Mutex<Vec<(String, u32, PropMap)>>> = Arc::default();
    let c = chegou.clone();
    // A escuta começa antes do pedido, para uma resposta ligeira não se perder.
    let regra = MatchRule::new_signal("org.freedesktop.portal.Request", "Response");
    let escuta = con.add_match(regra, move |(r, v): (u32, PropMap), _, m| {
        c.lock().unwrap().push((m.path().map(|p| p.to_string()).unwrap_or_default(), r, v));
        true
    })?;
    let mut opcoes = PropMap::new();
    opcoes.insert("handle_token".into(), valor(sinal));
    let p = con.with_proxy(PORTAL, CAMINHO, Duration::from_secs(20));
    let (feito,) = chamar(&p, opcoes)?;
    let feito = feito.to_string();
    let ate = Instant::now() + PACIENCIA;
    let achado = loop {
        let i = chegou.lock().unwrap().iter().position(|x| x.0 == feito || x.0 == esperado);
        if let Some(i) = i {
            break Some(chegou.lock().unwrap().remove(i));
        }
        if Instant::now() > ate {
            break None;
        }
        con.process(Duration::from_millis(500))?;
    };
    let _ = con.remove_match(escuta);
    match achado {
        Some((_, 0, v)) => Ok(Some(v)),
        Some((_, 1, _)) => Ok(None),
        Some(_) => bail!("a janela de impressão do sistema falhou"),
        None => bail!("a janela de impressão não respondeu"),
    }
}

fn pelo_portal(titulo: &str, arquivo: File, medida: (f32, f32)) -> Result<bool> {
    let con = Connection::new_session()?;
    let deitada = medida.0 > medida.1;
    let (l, a) = if deitada { (medida.1, medida.0) } else { medida };
    let lado = if deitada { "landscape" } else { "portrait" };
    let mut ajustes = PropMap::new();
    ajustes.insert("orientation".into(), valor(lado.to_owned()));
    let mut folha = PropMap::new();
    let mm = |v: f32| f64::from(v) * 25.4 / 72.;
    folha.insert("Width".into(), valor(mm(l)));
    folha.insert("Height".into(), valor(mm(a)));
    for m in ["MarginTop", "MarginBottom", "MarginLeft", "MarginRight"] {
        folha.insert(m.into(), valor(0f64));
    }
    folha.insert("Orientation".into(), valor(lado.to_owned()));
    let Some(r) = pedir(&con, 1, |p, o| p.method_call(NOME, "PreparePrint", ("", titulo, ajustes, folha, o)))? else { return Ok(false) };
    let token = r.get("token").and_then(|v| v.0.as_u64()).map(|v| v as u32);
    let fd = OwnedFd::from(arquivo);
    let r = pedir(&con, 2, |p, mut o| {
        if let Some(t) = token {
            o.insert("token".into(), valor(t));
        }
        p.method_call(NOME, "Print", ("", titulo, fd, o))
    })?;
    Ok(r.is_some())
}

/// Direto para a impressora comum, quando o ambiente não tem a janela de impressão.
fn direto(titulo: &str, caminho: &std::path::Path) -> Result<()> {
    let programa = ["lp", "lpr"].into_iter().find(|p| crate::sistema::achar(p).is_some()).context("não achei nenhuma impressora neste computador")?;
    let mut c = Command::new(programa);
    c.args([if programa == "lp" { "-t" } else { "-T" }, titulo]).arg(caminho).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let s = c.output()?;
    if s.status.success() {
        return Ok(());
    }
    let erro = String::from_utf8_lossy(&s.stderr).trim().to_owned();
    Err(anyhow!(if erro.is_empty() { "a impressora não aceitou o documento".into() } else { erro }))
}

pub(in crate::sistema) fn imprimir(titulo: &str, pdf: &[u8], medida: (f32, f32)) -> Result<bool> {
    let pasta = crate::sistema::cache();
    std::fs::create_dir_all(&pasta)?;
    let caminho = pasta.join(format!("imprimir-{}.pdf", std::process::id()));
    crate::dados::gravar_bytes(&caminho, pdf)?;
    let feito = match File::open(&caminho).map_err(Into::into).and_then(|f| pelo_portal(titulo, f, medida)) {
        Ok(foi) => Ok(foi),
        Err(do_portal) => direto(titulo, &caminho).map(|()| true).map_err(|e| {
            eprintln!("O portal de impressão falhou: {do_portal:#}");
            e
        }),
    };
    let _ = std::fs::remove_file(&caminho);
    feito
}
