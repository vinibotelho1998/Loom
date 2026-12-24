//! Abrir o que se clica no terminal: endereço no navegador, arquivo no editor, na linha certa.
use base::sistema::{abrir_caminho, abrir_endereco, achar, casa, comando, soltar};
use std::path::{Path, PathBuf};

/// Os editores conhecidos: o comando e o nome.
pub const EDITORES: [(&str, &str); 11] = [
    ("code", "VS Code"),
    ("cursor", "Cursor"),
    ("windsurf", "Windsurf"),
    ("codium", "VSCodium"),
    ("zed", "Zed"),
    ("subl", "Sublime Text"),
    ("kate", "Kate"),
    ("gnome-text-editor", "Editor de Texto"),
    ("idea", "IntelliJ IDEA"),
    ("notepad++", "Notepad++"),
    ("notepad", "Bloco de Notas"),
];

pub fn editores() -> Vec<(&'static str, &'static str)> {
    EDITORES.into_iter().filter(|(c, _)| achar_editor(c).is_some()).collect()
}

fn achar_editor(c: &str) -> Option<PathBuf> {
    achar(c).or_else(|| {
        let da = |v: &str, resto: &str| std::env::var_os(v).map(|p| PathBuf::from(p).join(resto)).filter(|p| p.is_file());
        (cfg!(windows) && c == "notepad++").then(|| da("ProgramFiles", r"Notepad++\notepad++.exe").or_else(|| da("ProgramFiles(x86)", r"Notepad++\notepad++.exe"))).flatten()
    })
}

/// O arquivo, a linha e a coluna de um texto como `src/a.rs:12:3`.
pub fn separar(alvo: &str, pasta: &Path) -> Option<(PathBuf, u32, u32)> {
    let mut numeros = Vec::new();
    let mut resto = alvo;
    while numeros.len() < 2
        && let Some((a, n)) = resto.rsplit_once(':')
        && let Ok(n) = n.parse::<u32>()
    {
        numeros.insert(0, n);
        resto = a;
    }
    let p = match resto.strip_prefix("~/") {
        Some(r) => casa().join(r),
        None => pasta.join(resto),
    };
    p.exists().then(|| (p, numeros.first().copied().unwrap_or(0), numeros.get(1).copied().unwrap_or(0)))
}

/// Um endereço `file://` no caminho dele, só quando é deste computador.
fn de_file(alvo: &str) -> Option<PathBuf> {
    let r = alvo.strip_prefix("file://")?;
    let (maquina, caminho) = r.split_at(r.find('/')?);
    let daqui = maquina.is_empty() || maquina.eq_ignore_ascii_case("localhost") || nome_da_maquina().is_some_and(|n| n.eq_ignore_ascii_case(maquina));
    let texto = sem_por_cento(caminho.split(['?', '#']).next().unwrap_or(""));
    // No Windows vem como /C:/pasta.
    let texto = if cfg!(windows) { texto.trim_start_matches('/').replace('/', "\\") } else { texto };
    daqui.then(|| PathBuf::from(texto))
}

fn nome_da_maquina() -> Option<String> {
    if cfg!(windows) { std::env::var("COMPUTERNAME").ok() } else { std::fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|t| t.trim().to_owned()) }
}

fn sem_por_cento(t: &str) -> String {
    let b = t.as_bytes();
    let (mut v, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let par = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        v.push(par.unwrap_or(b[i]));
        i += if par.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&v).into_owned()
}

/// Arquivo que o sistema executaria ao abrir. Um texto no terminal não pode rodar nada com um clique.
fn executa(p: &Path) -> bool {
    let ruim = p.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        "exe com bat cmd ps1 psm1 vbs vbe js jse wsf wsh msi msp scr pif cpl hta lnk url reg jar sh bash zsh fish run desktop appimage bin command py pyw rb pl".split(' ').any(|x| x == e)
    });
    #[cfg(unix)]
    let ruim = ruim || std::os::unix::fs::MetadataExt::mode(&match p.metadata() { Ok(m) => m, Err(_) => return true }) & 0o111 != 0 && p.is_file();
    ruim
}

/// Abre um arquivo no editor escolhido.
pub fn no_editor(editor: &str, p: &Path, linha: u32, coluna: u32) -> Result<(), String> {
    let editor = editor.trim();
    let exe = (!editor.is_empty()).then(|| achar_editor(editor)).flatten();
    let Some(exe) = exe.filter(|_| p.is_file() || matches!(editor, "code" | "cursor" | "windsurf" | "codium" | "zed" | "subl")) else {
        if p.is_file() && executa(p) {
            return Err("Esse arquivo é um programa ou um script. Escolha um editor nos ajustes para abri-lo sem executar.".into());
        }
        return abrir_caminho(p).then_some(()).ok_or_else(|| "Não consegui abrir esse arquivo.".into());
    };
    let mut c = comando(&exe);
    let t = p.to_string_lossy().into_owned();
    let (l, k) = (linha.max(1), coluna.max(1));
    match editor {
        _ if linha == 0 => c.arg(&t),
        "code" | "cursor" | "windsurf" | "codium" => c.args(["-g", &format!("{t}:{l}:{k}")]),
        "zed" | "subl" => c.arg(format!("{t}:{l}:{k}")),
        "kate" => c.args(["-l", &l.to_string(), "-c", &k.to_string(), &t]),
        "gnome-text-editor" => c.args([&t, &format!("+{l}:{k}")]),
        "idea" => c.args(["--line", &l.to_string(), &t]),
        "notepad++" => c.args([&format!("-n{l}"), &format!("-c{k}"), &t]),
        _ => c.arg(&t),
    };
    soltar(&mut c).map(drop).map_err(|e| format!("Não consegui abrir o editor: {e}"))
}

/// Abre o que foi clicado.
pub fn abrir(alvo: &str, arquivo: bool, pasta: &Path, editor: &str) -> Result<(), String> {
    let local = if arquivo { None } else { de_file(alvo) };
    if arquivo || alvo.starts_with("file:") {
        let achado = match local {
            Some(p) => p.exists().then_some((p, 0, 0)),
            None if arquivo => separar(alvo, pasta),
            None => None,
        };
        let Some((p, l, c)) = achado else { return Err(format!("Não achei {alvo} a partir da pasta deste terminal.")) };
        return no_editor(editor, &p, l, c);
    }
    let esquema = alvo.split(':').next().unwrap_or("").to_lowercase();
    if !matches!(esquema.as_str(), "http" | "https" | "ftp" | "mailto") {
        return Err(format!("O Loom não abre endereços {esquema}: por segurança."));
    }
    abrir_endereco(alvo).then_some(()).ok_or_else(|| "Não consegui abrir o navegador.".into())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn separa_linha_e_coluna() {
        let d = std::env::temp_dir().join(format!("loom-abrir-{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/a b.rs"), "").unwrap();
        assert_eq!(separar("src/a b.rs:12:3", &d), Some((d.join("src/a b.rs"), 12, 3)));
        assert_eq!(separar("src/a b.rs:12", &d), Some((d.join("src/a b.rs"), 12, 0)));
        assert_eq!(separar("src/nada.rs:12", &d), None);
        let f = format!("file://{}/src/a%20b.rs", d.display());
        #[cfg(unix)]
        assert_eq!(de_file(&f), Some(d.join("src/a b.rs")));
        assert_eq!(de_file(&f.replace("file://", "file://outra.maquina")), None);
        assert!(abrir("javascript:alert(1)", false, &d, "").is_err());
        assert!(executa(Path::new("/x/a.SH")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
