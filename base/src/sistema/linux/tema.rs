//! O tema claro ou escuro do ambiente. No Wayland a janela não recebe essa informação.
use dbus::{
    arg::{RefArg, Variant},
    blocking::Connection,
    message::MatchRule,
};
use std::{
    sync::atomic::{AtomicU8, Ordering},
    thread,
    time::Duration,
};

const NOME: &str = "org.freedesktop.portal.Settings";
const GRUPO: &str = "org.freedesktop.appearance";
const CHAVE: &str = "color-scheme";

/// 0 ainda não sei, 1 escuro, 2 claro.
static ATUAL: AtomicU8 = AtomicU8::new(0);

fn ler(con: &Connection) -> Option<u8> {
    let p = con.with_proxy("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Duration::from_millis(1500));
    let (v,): (Variant<Box<dyn RefArg>>,) = p.method_call(NOME, "Read", (GRUPO, CHAVE)).ok()?;
    numero(&*v.0)
}

/// O valor pode vir embrulhado mais de uma vez.
fn numero(v: &dyn RefArg) -> Option<u8> {
    v.as_u64().map(|n| n as u8).or_else(|| v.as_iter()?.next().and_then(numero))
}

/// O que o ambiente pede agora. None quando ele não diz.
pub fn sistema_escuro() -> Option<bool> {
    match ATUAL.load(Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// Lê o tema e passa a acompanhar as mudanças, avisando a cada uma.
pub fn vigiar_tema(mudou: impl Fn() + Send + 'static) {
    let Ok(con) = Connection::new_session() else { return };
    ATUAL.store(ler(&con).unwrap_or(0), Ordering::Relaxed);
    let _ = thread::Builder::new().name("tema".into()).spawn(move || {
        let feito = con.add_match(MatchRule::new_signal(NOME, "SettingChanged"), move |(g, c, v): (String, String, Variant<Box<dyn RefArg>>), _, _| {
            if g == GRUPO && c == CHAVE {
                ATUAL.store(numero(&*v.0).unwrap_or(0), Ordering::Relaxed);
                mudou();
            }
            true
        });
        while feito.is_ok() && con.process(Duration::from_secs(3600)).is_ok() {}
    });
}
