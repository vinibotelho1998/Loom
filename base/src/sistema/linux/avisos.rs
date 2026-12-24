//! Avisos do sistema, com clique que volta para o app.
use crate::sistema::{AvisoPreso, app, entregar};
use dbus::{
    arg::{RefArg, Variant},
    blocking::Connection,
    message::MatchRule,
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock,
        mpsc::{RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

struct Aviso {
    titulo: String,
    texto: String,
    /// O nome da ação que o sistema devolve e o comando que ela vale. "default" é o clique no próprio aviso.
    acoes: Vec<(String, String, String)>,
    /// Fica na tela até a pessoa agir, e outro com a mesma chave entra no lugar.
    chave: String,
}

enum Pedido {
    Mostrar(Aviso),
    Tirar(String),
}

/// O que cada aviso à vista faz com cada ação.
type Esperando = HashMap<u32, HashMap<String, String>>;

const NOME: &str = "org.freedesktop.Notifications";
const CAMINHO: &str = "/org/freedesktop/Notifications";

/// Mostra um aviso no canto da tela. O clique entrega o comando ao app.
pub(in crate::sistema) fn avisar(titulo: &str, texto: &str, comando: &str) {
    let clique = (!comando.is_empty()).then(|| abrir(comando));
    mandar(Pedido::Mostrar(Aviso { titulo: titulo.into(), texto: texto.into(), acoes: clique.into_iter().collect(), chave: String::new() }));
}

pub(in crate::sistema) fn avisar_preso(a: &AvisoPreso<'_>) {
    let botoes = a.botoes.iter().enumerate().map(|(i, (r, c))| (format!("b{i}"), (*r).to_owned(), (*c).to_owned()));
    mandar(Pedido::Mostrar(Aviso { titulo: a.titulo.into(), texto: a.texto.into(), acoes: std::iter::once(abrir(a.comando)).chain(botoes).collect(), chave: a.chave.into() }));
}

pub(in crate::sistema) fn tirar_aviso(chave: &str) {
    mandar(Pedido::Tirar(chave.into()));
}

fn abrir(comando: &str) -> (String, String, String) {
    ("default".into(), crate::texto::t("Abrir", "Open").into(), comando.into())
}

fn mandar(p: Pedido) {
    static FILA: OnceLock<Option<Sender<Pedido>>> = OnceLock::new();
    if let Some(f) = FILA.get_or_init(ligar) {
        let _ = f.send(p);
    }
}

fn ligar() -> Option<Sender<Pedido>> {
    let con = Connection::new_session().ok()?;
    let (envio, chegada) = channel::<Pedido>();
    thread::Builder::new()
        .name("avisos".into())
        .spawn(move || {
            let esperando = Arc::new(Mutex::new(Esperando::new()));
            let clicado = esperando.clone();
            let _ = con.add_match(MatchRule::new_signal(NOME, "ActionInvoked"), move |(id, qual): (u32, String), _, _| {
                if let Some(c) = clicado.lock().unwrap().remove(&id).and_then(|v| v.get(&qual).cloned()) {
                    entregar(&c);
                }
                true
            });
            // O número que o sistema deu ao aviso de cada chave, enquanto ele está na tela.
            let presos = Arc::new(Mutex::new(HashMap::<String, u32>::new()));
            let (fechado, solto) = (esperando.clone(), presos.clone());
            let _ = con.add_match(MatchRule::new_signal(NOME, "NotificationClosed"), move |(id, _): (u32, u32), _, _| {
                fechado.lock().unwrap().remove(&id);
                solto.lock().unwrap().retain(|_, n| *n != id);
                true
            });
            loop {
                // Com aviso na tela, espera o clique. Sem nenhum, dorme até o próximo.
                let espera = if esperando.lock().unwrap().is_empty() { Duration::from_secs(3600) } else { Duration::from_millis(250) };
                let p = con.with_proxy(NOME, CAMINHO, Duration::from_secs(4));
                let pedido = chegada.recv_timeout(espera);
                // Primeiro o que aconteceu com os avisos de antes.
                while con.process(Duration::ZERO).unwrap_or(false) {}
                match pedido {
                    Ok(Pedido::Mostrar(a)) => {
                        let preso = !a.chave.is_empty();
                        let mut dicas: HashMap<&str, Variant<Box<dyn RefArg>>> = HashMap::new();
                        dicas.insert("desktop-entry", Variant(Box::new(app().id.to_owned())));
                        if preso {
                            dicas.insert("urgency", Variant(Box::new(2u8)));
                        }
                        // O texto aceita marcação, então os sinais dela viram letras comuns.
                        let corpo = a.texto.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
                        let botoes: Vec<&str> = a.acoes.iter().flat_map(|(n, r, _)| [n.as_str(), r.as_str()]).collect();
                        let no_lugar = presos.lock().unwrap().get(&a.chave).copied().unwrap_or(0);
                        let feito: Result<(u32,), _> = p.method_call(NOME, "Notify", (app().nome, no_lugar, app().id, a.titulo, corpo, botoes, dicas, if preso { 0i32 } else { -1 }));
                        if let Ok((id,)) = feito {
                            if preso {
                                presos.lock().unwrap().insert(a.chave, id);
                            }
                            if !a.acoes.is_empty() {
                                esperando.lock().unwrap().insert(id, a.acoes.into_iter().map(|(n, _, c)| (n, c)).collect());
                            }
                        }
                    }
                    Ok(Pedido::Tirar(chave)) => {
                        let id = presos.lock().unwrap().remove(&chave);
                        if let Some(id) = id {
                            esperando.lock().unwrap().remove(&id);
                            let _: Result<(), _> = p.method_call(NOME, "CloseNotification", (id,));
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        })
        .ok()?;
    Some(envio)
}
