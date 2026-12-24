//! A área de trabalho do KDE: falar com ela, saber se ficou para trás numa atualização do sistema e
//! abrir só ela de novo. As janelas abertas ficam onde estão.

use std::{
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, anyhow, bail};
use dbus::{
    arg::{AppendAll, ReadAll},
    blocking::{Connection, stdintf::org_freedesktop_dbus::Properties},
};

const PLASMA: &str = "org.kde.plasmashell";
const UNIDADE: &str = "plasma-plasmashell.service";
const BARRAMENTO: (&str, &str) = ("org.freedesktop.DBus", "/org/freedesktop/DBus");
const SYSTEMD: (&str, &str) = ("org.freedesktop.systemd1", "/org/freedesktop/systemd1");
const GERENTE: &str = "org.freedesktop.systemd1.Manager";

/// A conversa com a sessão da pessoa. Nunca numa prova.
pub fn sessao() -> Result<Connection> {
    if super::super::provando() {
        bail!("numa prova, ninguém fala com o Plasma");
    }
    Connection::new_session().context("falar com a sua sessão")
}

fn chamar<R: ReadAll>(c: &Connection, onde: (&str, &str), metodo: (&str, &str), a: impl AppendAll, teto: u64) -> Result<R, dbus::Error> {
    c.with_proxy(onde.0, onde.1, Duration::from_secs(teto)).method_call(metodo.0, metodo.1, a)
}

fn resumo(e: &dbus::Error) -> String {
    e.message().unwrap_or("sem explicação").lines().next().unwrap_or_default().to_owned()
}

/// Roda um roteiro dentro do Plasma e devolve o que ele escreveu.
pub fn roteiro(texto: &str) -> Result<String> {
    let r: Result<(String,), _> = chamar(&sessao()?, (PLASMA, "/PlasmaShell"), ("org.kde.PlasmaShell", "evaluateScript"), (texto,), 10);
    r.map(|(t,)| t).map_err(|e| match e.name() {
        Some("org.freedesktop.DBus.Error.ServiceUnknown") => anyhow!("Não achei a área de trabalho do Plasma. No Linux, este programa precisa do KDE Plasma 6."),
        _ => anyhow!("O Plasma recusou: {}", resumo(&e)),
    })
}

/// O processo da área de trabalho que está no ar.
fn processo(c: &Connection) -> Option<u32> {
    chamar::<(u32,)>(c, BARRAMENTO, (BARRAMENTO.0, "GetConnectionUnixProcessID"), (PLASMA,), 5).ok().map(|(p,)| p)
}

/// As bibliotecas do Qt que o programa usa já não são as que estão no disco. Acontece quando o KDE é
/// atualizado com a sessão aberta: dali em diante ele não consegue carregar mais nada novo.
fn usa_o_que_ja_saiu(mapas: &str) -> bool {
    mapas.lines().any(|l| l.ends_with(" (deleted)") && ["/libQt6Core.so", "/libQt6Qml.so", "/libQt6Quick.so"].iter().any(|b| l.contains(b)))
}

/// O KDE foi atualizado, e a área de trabalho que está aberta ainda é a de antes.
pub fn ficou_para_tras() -> bool {
    let mapas = || std::fs::read_to_string(format!("/proc/{}/maps", processo(&sessao().ok()?)?)).ok();
    mapas().is_some_and(|m| usa_o_que_ja_saiu(&m))
}

fn estado(c: &Connection) -> Option<String> {
    let (p,): (dbus::Path<'static>,) = chamar(c, SYSTEMD, (GERENTE, "GetUnit"), (UNIDADE,), 5).ok()?;
    c.with_proxy(SYSTEMD.0, p, Duration::from_secs(5)).get("org.freedesktop.systemd1.Unit", "ActiveState").ok()
}

/// Espera algo acontecer, olhando dez vezes por segundo.
fn ate(segundos: u64, mut pronto: impl FnMut() -> bool) -> bool {
    let fim = Instant::now() + Duration::from_secs(segundos);
    while !pronto() {
        if Instant::now() > fim {
            return false;
        }
        sleep(Duration::from_millis(100));
    }
    true
}

/// Fecha a área de trabalho e a barra, abre as duas de novo e espera até responderem.
pub fn reabrir() -> Result<()> {
    let c = sessao()?;
    let antes = processo(&c);
    let explicar = |e: dbus::Error| anyhow!("O sistema não deixou reiniciar a área de trabalho: {}", resumo(&e));
    if matches!(estado(&c).as_deref(), Some("active" | "failed" | "activating")) {
        // Quem barra quem reinicia vezes demais é esta conta, e só a do Plasma é zerada.
        _ = chamar::<()>(&c, SYSTEMD, (GERENTE, "ResetFailedUnit"), (UNIDADE,), 5);
        chamar::<(dbus::Path<'static>,)>(&c, SYSTEMD, (GERENTE, "RestartUnit"), (UNIDADE, "replace"), 20).map_err(explicar)?;
    } else {
        if antes.is_some() {
            chamar::<()>(&c, (PLASMA, "/MainApplication"), ("org.qtproject.Qt.QCoreApplication", "quit"), (), 10).map_err(explicar)?;
            if !ate(30, || processo(&c).is_none()) {
                bail!("A área de trabalho não quis fechar.");
            }
        }
        super::super::soltar(Command::new("plasmashell").arg("--no-respawn")).context("abrir a área de trabalho")?;
    }
    let voltou = || processo(&c).is_some_and(|p| Some(p) != antes) && roteiro("print(desktops().length)").is_ok_and(|t| t.trim().parse::<u32>().is_ok_and(|n| n > 0));
    if !ate(50, voltou) {
        bail!("A área de trabalho ainda não voltou. Se ela não aparecer, saia da sessão e entre de novo.");
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sabe_quando_o_qt_ja_e_outro() {
        let novo = "7f00-7f01 r-xp 00000000 00:1f 12 /usr/lib/libQt6Core.so.6.12.1\n7f02-7f03 rw-s 00000000 00:01 9 /memfd:pulse (deleted)\n";
        assert!(!usa_o_que_ja_saiu(novo));
        assert!(!usa_o_que_ja_saiu("7f00-7f01 r--p 0 00:1f 12 /home/a/.cache/x.qmlc (deleted)"));
        assert!(usa_o_que_ja_saiu("7f00-7f01 r-xp 00000000 00:1f 12 /usr/lib/libQt6Core.so.6.12.0 (deleted)\n"));
        assert!(!usa_o_que_ja_saiu(""));
    }

    #[test]
    fn numa_prova_ninguem_mexe_na_area_de_trabalho() {
        crate::sistema::em_prova();
        assert!(roteiro("print(1)").is_err() && reabrir().is_err() && !ficou_para_tras());
    }
}
