//! Os shells instalados e como cada um roda um comando ao nascer e recebe um caminho.
use base::sistema::achar;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shell {
    pub id: String,
    pub nome: String,
    pub caminho: PathBuf,
    pub args: Vec<String>,
}

fn shell(id: &str, nome: &str, caminho: PathBuf, args: &[&str]) -> Shell {
    Shell { id: id.into(), nome: nome.into(), caminho, args: args.iter().map(|a| a.to_string()).collect() }
}

/// O que está instalado, com o da pessoa na frente.
pub fn descobrir() -> Vec<Shell> {
    if cfg!(windows) {
        let mut v = Vec::new();
        for (id, nome, exe, args) in [("pwsh", "PowerShell 7", "pwsh", &["-NoLogo"][..]), ("powershell", "Windows PowerShell", "powershell", &["-NoLogo"]), ("cmd", "Prompt de Comando", "cmd", &[])] {
            if let Some(c) = achar(exe) {
                v.push(shell(id, nome, c, args));
            }
        }
        if let Some(c) = git_bash() {
            v.push(shell("bash", "Git Bash", c, &["--login", "-i"]));
        }
        if let Some(c) = achar("wsl") {
            v.push(shell("wsl", "WSL", c, &[]));
        }
        return v;
    }
    let mut v: Vec<Shell> = [("bash", "Bash"), ("zsh", "Zsh"), ("fish", "Fish"), ("nu", "Nushell")].iter().filter_map(|(id, nome)| Some(shell(id, nome, achar(id)?, &[]))).collect();
    if let Some(dela) = std::env::var_os("SHELL").map(PathBuf::from).filter(|p| p.is_file())
        && let Some(id) = dela.file_name().map(|n| n.to_string_lossy().into_owned())
    {
        match v.iter().position(|s| s.id == id) {
            Some(i) => {
                let s = v.remove(i);
                v.insert(0, s);
            }
            None => {
                let mut nome = id.clone();
                nome[..1].make_ascii_uppercase();
                v.insert(0, shell(&id, &nome, dela, &[]));
            }
        }
    }
    v
}

/// O bash do Git. O do System32 e o do WindowsApps abrem o WSL, que tem outra casa e outro git.
fn git_bash() -> Option<PathBuf> {
    if let Some(p) = achar("git").and_then(|g| Some(g.parent()?.parent()?.join("bin").join("bash.exe"))).filter(|p| p.is_file()) {
        return Some(p);
    }
    let da = |v: &str, resto: &str| std::env::var_os(v).map(|p| PathBuf::from(p).join(resto)).filter(|p| p.is_file());
    da("ProgramFiles", r"Git\bin\bash.exe").or_else(|| da("ProgramFiles(x86)", r"Git\bin\bash.exe")).or_else(|| da("LOCALAPPDATA", r"Programs\Git\bin\bash.exe")).or_else(|| {
        achar("bash").filter(|p| {
            let p = p.to_string_lossy().to_lowercase();
            !p.contains(r"\system32\") && !p.contains(r"\windowsapps\")
        })
    })
}

/// O programa e os argumentos de um terminal novo. O último é o fim da linha já citado, para quem
/// cita do próprio jeito.
pub type Linha = (PathBuf, Vec<String>, Option<String>);

impl Shell {
    /// O shell sozinho.
    pub fn so(&self) -> Linha {
        (self.caminho.clone(), self.args.clone(), None)
    }

    /// Sobe já rodando o comando e continua aberto quando ele acaba. Digitar depois de um tempo
    /// caía no meio do prompt de quem demora a subir. Nada quando não se sabe como.
    pub fn com(&self, comando: &str) -> Option<Linha> {
        let comando = comando.trim();
        if comando.is_empty() {
            return Some(self.so());
        }
        let mut a = self.args.clone();
        let mut mais = |v: &[&str]| a.extend(v.iter().map(|x| x.to_string()));
        match self.id.as_str() {
            "pwsh" | "powershell" => mais(&["-NoExit", "-Command", comando]),
            // O cmd não entende a citação dos outros programas.
            "cmd" => return Some((self.caminho.clone(), a, Some(format!("/K {comando}")))),
            "bash" if cfg!(windows) => mais(&["-c", &format!("{comando}; exec bash --login -i")]),
            _ if cfg!(windows) => return None,
            "fish" => mais(&["-i", "-C", comando]),
            "bash" | "zsh" | "sh" | "dash" | "ksh" => {
                // Sem o trap, Ctrl+C no programa levava junto o resto da linha e a aba fechava.
                let volta = citar_unix(&self.caminho.to_string_lossy());
                mais(&["-i", "-c", &format!("trap : INT; {comando}; trap - INT; exec {volta} -i")]);
            }
            _ => return None,
        }
        Some((self.caminho.clone(), a, None))
    }

    /// Um caminho pronto para colar neste shell. Nada quando ele tem algo que o shell executaria.
    pub fn citar(&self, p: &Path) -> Option<String> {
        let t = p.to_string_lossy();
        if t.contains(char::is_control) {
            return None;
        }
        let simples = |extra: &str| !t.is_empty() && t.chars().all(|l| l.is_alphanumeric() || "/._-+:@,".contains(l) || extra.contains(l));
        Some(match self.id.as_str() {
            "cmd" if t.contains(['"', '%', '!']) => return None,
            "cmd" => if simples("\\") { t.into() } else { format!("\"{t}\"") },
            "pwsh" | "powershell" => if simples("\\") { t.into() } else { format!("'{}'", t.replace('\'', "''")) },
            "fish" => if simples("") { t.into() } else { format!("'{}'", t.replace('\\', "\\\\").replace('\'', "\\'")) },
            _ if simples("") => t.into(),
            _ => citar_unix(&t),
        })
    }

    /// Este shell deixa colar várias linhas sem rodar cada uma?
    pub fn da_familia_unix(&self) -> bool {
        !matches!(self.id.as_str(), "cmd" | "pwsh" | "powershell")
    }
}

pub fn citar_unix(t: &str) -> String {
    format!("'{}'", t.replace('\'', r"'\''"))
}

/// Como abrir um shell com privilégio dentro do próprio terminal, e por que não quando não dá.
#[derive(Clone, PartialEq, Debug)]
pub enum Elevar {
    Com(PathBuf),
    Nao(&'static str),
}

pub fn elevar() -> Elevar {
    #[cfg(windows)]
    {
        if let Some(p) = achar("gsudo") {
            return Elevar::Com(p);
        }
        // Só o modo que roda na mesma janela serve; os outros abrem um console à parte.
        return match (achar("sudo"), modo_do_sudo()) {
            (None, _) => Elevar::Nao("Este Windows não tem o comando sudo. Ele vem no Windows 11, ou no programa gsudo."),
            (Some(p), Some(3)) => Elevar::Com(p),
            _ => Elevar::Nao("Ligue o sudo em Configurações, Sistema, Para desenvolvedores, e escolha o modo Embutido."),
        };
    }
    #[cfg(not(windows))]
    match achar("sudo").or_else(|| achar("doas")) {
        Some(p) => Elevar::Com(p),
        None => Elevar::Nao("Não achei o sudo neste computador."),
    }
}

#[cfg(windows)]
fn modo_do_sudo() -> Option<u32> {
    use windows::{
        Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW},
        core::w,
    };
    let (mut v, mut n) = (0u32, 4u32);
    // SAFETY: o valor e o tamanho dele vivem durante a chamada.
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Sudo"), w!("Enabled"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.is_ok().then_some(v)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cita_do_jeito_de_cada_um() {
        let c = |id: &str, t: &str| shell(id, "", "/bin/x".into(), &[]).citar(Path::new(t));
        assert_eq!(c("bash", "/a/b.png").unwrap(), "/a/b.png");
        assert_eq!(c("bash", "/a b/c'd").unwrap(), r"'/a b/c'\''d'");
        assert_eq!(c("fish", "/a b/c'd").unwrap(), r"'/a b/c\'d'");
        assert_eq!(c("pwsh", r"C:\a b\c'd").unwrap(), r"'C:\a b\c''d'");
        assert_eq!(c("cmd", r"C:\a b").unwrap(), "\"C:\\a b\"");
        assert_eq!(c("cmd", r"C:\%a%"), None);
        assert_eq!(c("bash", "/a\nrm"), None);
        assert_eq!(c("bash", "/a$(x)").unwrap(), "'/a$(x)'");
    }

    /// O comando roda, Ctrl+C nele não fecha a aba, e o shell continua.
    #[cfg(unix)]
    #[test]
    fn o_shell_fica_depois_do_comando() {
        use crate::nucleo::pty::{Pedido, Pty};
        use std::{io::Read, time::Duration};
        for id in ["bash", "zsh", "fish"] {
            let Some(c) = achar(id) else { continue };
            let casa = std::env::temp_dir().join(format!("loom-shell-{}-{id}", std::process::id()));
            std::fs::create_dir_all(&casa).unwrap();
            std::fs::write(casa.join(".zshrc"), "").unwrap();
            let (programa, args, _) = shell(id, id, c, &[]).com("echo co''mecou; sleep 30").unwrap();
            let p = Pedido { programa, args, ambiente: vec![("PATH".into(), "/usr/bin:/bin".into()), ("HOME".into(), casa.to_string_lossy().into()), ("TERM".into(), "xterm-256color".into())], pasta: "/".into(), cols: 100, rows: 30, ..Default::default() };
            let (pty, mut l, _) = Pty::abrir(&p).unwrap();
            let (manda, recebe) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut t = crate::terminal::Terminal::novo(100, 30, 100);
                let mut b = [0; 4096];
                while let Ok(n @ 1..) = l.read(&mut b) {
                    t.alimentar(&b[..n]);
                    let v: Vec<String> = (t.primeira()..t.fim()).map(|l| t.texto_da_linha(l).0).collect();
                    let _ = manda.send((v.join("\n"), t.respostas()));
                }
            });
            let espera = |oque: &str| {
                let ate = std::time::Instant::now() + Duration::from_secs(15);
                let mut ultimo = String::new();
                while std::time::Instant::now() < ate {
                    if let Ok((t, r)) = recebe.recv_timeout(Duration::from_millis(100)) {
                        pty.escrever(r);
                        if t.contains(oque) {
                            return;
                        }
                        ultimo = t;
                    }
                }
                panic!("{id}: não veio {oque:?} em {ultimo:?}");
            };
            espera("comecou");
            std::thread::sleep(Duration::from_millis(300));
            pty.escrever(b"\x03".to_vec());
            std::thread::sleep(Duration::from_millis(700));
            pty.escrever(b"echo con''tinua\r".to_vec());
            espera("continua");
            pty.encerrar();
            let _ = std::fs::remove_dir_all(&casa);
        }
    }
}
