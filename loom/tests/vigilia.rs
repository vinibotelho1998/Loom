//! A porta do Vigília, falando com ela como ele fala.
#![cfg(target_os = "linux")]
use loom::nucleo::vigilia::Porta;
use serde_json::json;
use std::{io::{BufRead, BufReader, Write}, os::unix::{fs::PermissionsExt, net::UnixStream}, time::Duration};

#[test]
fn uma_porta_so_e_resposta_inteira() {
    let d = std::env::temp_dir().join(format!("loom-vigilia-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
    // SAFETY: este arquivo tem um teste só, e nada mais lê o ambiente agora.
    unsafe { std::env::set_var("XDG_RUNTIME_DIR", &d) };
    let p = Porta::abrir(|| {}).unwrap();
    assert!(Porta::abrir(|| {}).is_none(), "duas janelas não atendem juntas");
    let falar = |t: &'static str| {
        let s = d.join("loom-vigilia/controle.sock");
        std::thread::spawn(move || {
            let mut c = UnixStream::connect(s).unwrap();
            c.write_all(t.as_bytes()).unwrap();
            let mut l = String::new();
            BufReader::new(c).read_line(&mut l).unwrap();
            l
        })
    };
    let r = falar("{\"action\":\"list\"}\n");
    let c = loop {
        if let Some(c) = p.chamadas().pop() {
            break c;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(c.acao, "list");
    c.responder(json!({"ok": true, "tabs": []}));
    assert_eq!(r.join().unwrap(), "{\"ok\":true,\"tabs\":[]}\n");
    assert_eq!(falar("lixo\n").join().unwrap(), "{\"ok\":false}\n");
    drop(p);
    assert!(!d.join("loom-vigilia/controle.sock").exists());
    std::fs::remove_dir_all(&d).unwrap();
}
