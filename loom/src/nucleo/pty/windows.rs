use super::{Frente, Pedido, escritor};
use std::{
    ffi::OsStr,
    fs::File,
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, io::FromRawHandle},
    path::Path,
    sync::{Mutex, mpsc::Sender},
    thread,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject},
            Pipes::CreatePipe,
            Threading::{
                CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
    },
    core::{PCWSTR, PWSTR},
};

pub struct Pty {
    console: Mutex<Option<isize>>,
    grupo: isize,
    pid: u32,
    fila: Sender<Vec<u8>>,
}

pub struct Leitura(File);

impl Read for Leitura {
    fn read(&mut self, em: &mut [u8]) -> io::Result<usize> {
        match self.0.read(em) {
            Err(e) if matches!(e.kind(), io::ErrorKind::BrokenPipe) => Ok(0),
            r => r,
        }
    }
}

pub struct Espera(isize);

impl Espera {
    pub fn esperar(self) -> i32 {
        let mut codigo = 0;
        // SAFETY: o identificador é nosso e é fechado aqui, uma vez.
        unsafe {
            let h = HANDLE(self.0 as _);
            WaitForSingleObject(h, INFINITE);
            let _ = GetExitCodeProcess(h, &mut codigo);
            let _ = CloseHandle(h);
        }
        codigo as i32
    }
}

fn largo(t: impl AsRef<OsStr>) -> Vec<u16> {
    t.as_ref().encode_wide().chain([0]).collect()
}

/// Cita um argumento como o Windows espera.
fn citar(t: &str, em: &mut String) {
    if !t.is_empty() && !t.contains([' ', '\t', '"', '\n']) {
        return em.push_str(t);
    }
    em.push('"');
    let mut barras = 0;
    for l in t.chars() {
        match l {
            '\\' => barras += 1,
            '"' => {
                em.extend(std::iter::repeat_n('\\', barras + 1));
                barras = 0;
            }
            _ => barras = 0,
        }
        em.push(l);
    }
    em.extend(std::iter::repeat_n('\\', barras));
    em.push('"');
}

fn erro(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

fn medida(cols: u16, rows: u16) -> COORD {
    COORD { X: cols.clamp(2, 2000) as i16, Y: rows.clamp(1, 1000) as i16 }
}

fn grupo() -> isize {
    // SAFETY: a estrutura vive até o fim da chamada.
    unsafe {
        let Ok(g) = CreateJobObjectW(None, None) else { return 0 };
        let mut l = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        l.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let _ = SetInformationJobObject(g, JobObjectExtendedLimitInformation, (&raw const l).cast(), size_of_val(&l) as u32);
        g.0 as isize
    }
}

impl Pty {
    pub fn abrir(p: &Pedido) -> io::Result<(Self, Leitura, Espera)> {
        let mut linha = String::new();
        citar(&p.programa.to_string_lossy(), &mut linha);
        for a in &p.args {
            linha.push(' ');
            citar(a, &mut linha);
        }
        if let Some(c) = &p.cauda {
            linha.push(' ');
            linha.push_str(c);
        }
        let mut linha = largo(linha);
        // O Windows procura as variáveis em ordem alfabética, sem ligar para maiúsculas.
        let mut ambiente = p.ambiente.clone();
        ambiente.sort_by_key(|(n, _)| n.to_uppercase());
        let mut bloco: Vec<u16> = ambiente.iter().flat_map(|(n, v)| largo(format!("{n}={v}"))).collect();
        bloco.extend([0, 0]);
        let pasta = largo(if p.pasta.is_dir() { p.pasta.as_path() } else { Path::new("C:\\") });
        // SAFETY: tudo o que é passado por ponteiro vive até o fim do bloco, e cada identificador
        // aberto é fechado ou entregue a um dono só.
        unsafe {
            let (mut le, mut nosso_escreve, mut nosso_le, mut escreve) = (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
            CreatePipe(&mut le, &mut nosso_escreve, None, 0).map_err(erro)?;
            CreatePipe(&mut nosso_le, &mut escreve, None, 1 << 16).map_err(erro)?;
            let console = CreatePseudoConsole(medida(p.cols, p.rows), le, escreve, 0);
            let _ = CloseHandle(le);
            let _ = CloseHandle(escreve);
            let (entrada, saida) = (File::from_raw_handle(nosso_escreve.0), File::from_raw_handle(nosso_le.0));
            let console = console.map_err(erro)?;

            let mut tamanho = 0;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut tamanho);
            let mut lista = vec![0u64; tamanho.div_ceil(8)];
            let atributos = LPPROC_THREAD_ATTRIBUTE_LIST(lista.as_mut_ptr().cast());
            let mut inicio = STARTUPINFOEXW::default();
            inicio.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // Sem isto, o programa herdaria a saída de quem abriu o núcleo.
            inicio.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            inicio.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
            inicio.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
            inicio.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
            inicio.lpAttributeList = atributos;
            let mut filho = PROCESS_INFORMATION::default();
            let abriu = InitializeProcThreadAttributeList(Some(atributos), 1, None, &mut tamanho)
                .and_then(|()| UpdateProcThreadAttribute(atributos, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, Some(console.0 as *const _), size_of::<HPCON>(), None, None))
                .and_then(|()| {
                    CreateProcessW(
                        PCWSTR::null(),
                        Some(PWSTR(linha.as_mut_ptr())),
                        None,
                        None,
                        false,
                        EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
                        Some(bloco.as_ptr().cast()),
                        PCWSTR(pasta.as_ptr()),
                        &inicio.StartupInfo,
                        &mut filho,
                    )
                });
            DeleteProcThreadAttributeList(atributos);
            if let Err(e) = abriu {
                ClosePseudoConsole(console);
                return Err(erro(e));
            }
            // Entra no grupo antes de rodar: nada do que ele abrir escapa.
            let grupo = grupo();
            if grupo != 0 {
                let _ = AssignProcessToJobObject(HANDLE(grupo as _), filho.hProcess);
            }
            ResumeThread(filho.hThread);
            let _ = CloseHandle(filho.hThread);
            let mut entrada = entrada;
            let fila = escritor(move |b| entrada.write_all(b));
            Ok((Self { console: Mutex::new(Some(console.0)), grupo, pid: filho.dwProcessId, fila }, Leitura(saida), Espera(filho.hProcess.0 as isize)))
        }
    }

    pub fn escrever(&self, b: Vec<u8>) {
        let _ = self.fila.send(b);
    }

    pub fn medida(&self, cols: u16, rows: u16) {
        if let Some(c) = *self.console.lock().unwrap() {
            // SAFETY: o console só é fechado depois de sair daqui, com a trava na mão.
            unsafe { drop(ResizePseudoConsole(HPCON(c), medida(cols, rows))) }
        }
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Aqui não há grupo da frente: vale o filho mais novo do shell, seguindo até o fim.
    pub fn frente(&self) -> Frente {
        let todos = processos();
        let nome = |pid: u32| todos.iter().find(|p| p.0 == pid).map(|p| p.2.trim_end_matches(".exe").to_owned()).unwrap_or_default();
        let filho = |pai: u32| todos.iter().rfind(|p| p.1 == pai && !p.2.eq_ignore_ascii_case("conhost.exe") && !p.2.eq_ignore_ascii_case("OpenConsole.exe")).map(|p| p.0);
        match filho(self.pid) {
            Some(f) => Frente { livre: false, programa: nome(f) },
            None => Frente { livre: true, programa: nome(self.pid) },
        }
    }

    /// Fecha o terminal, que é como o Windows avisa os programas, e encerra quem ficou.
    pub fn encerrar(&self) {
        let grupo = self.grupo;
        self.fechar();
        thread::spawn(move || {
            thread::sleep(std::time::Duration::from_secs(3));
            // SAFETY: o grupo continua aberto até `Pty` cair, e um grupo vazio só devolve erro.
            unsafe { drop(TerminateJobObject(HANDLE(grupo as _), 1)) }
        });
    }

    /// Solta o console. Enquanto ele existe, a leitura nunca chega ao fim.
    pub fn fechar(&self) {
        if let Some(c) = self.console.lock().unwrap().take() {
            // Fechar espera a última saída ser lida: não pode segurar quem chamou.
            // SAFETY: saiu da trava, então ninguém mais usa este console.
            thread::spawn(move || unsafe { ClosePseudoConsole(HPCON(c)) });
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.fechar();
        if self.grupo != 0 {
            let g = self.grupo;
            thread::spawn(move || {
                thread::sleep(std::time::Duration::from_secs(4));
                // SAFETY: fechado uma vez só, aqui.
                unsafe { drop(CloseHandle(HANDLE(g as _))) }
            });
        }
    }
}


/// Número, pai e nome de cada processo.
pub fn processos() -> Vec<(u32, u32, String)> {
    let mut v = Vec::new();
    // SAFETY: a fotografia é fechada no fim e a estrutura diz o próprio tamanho.
    unsafe {
        let Ok(foto) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ha = Process32FirstW(foto, &mut p).is_ok();
        while ha {
            let fim = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(p.szExeFile.len());
            v.push((p.th32ProcessID, p.th32ParentProcessID, String::from_utf16_lossy(&p.szExeFile[..fim])));
            ha = Process32NextW(foto, &mut p).is_ok();
        }
        let _ = CloseHandle(foto);
    }
    v
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::{Duration, Instant};

    fn pedido(args: &[&str], cauda: Option<&str>) -> Pedido {
        let sistema = std::env::var("SystemRoot").unwrap_or("C:\\windows".into());
        Pedido {
            programa: format!("{sistema}\\system32\\cmd.exe").into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cauda: cauda.map(Into::into),
            ambiente: std::env::vars().filter(|(n, _)| !n.starts_with('=')).chain([("LOOM_X".into(), "ola".into())]).collect(),
            pasta: "C:\\".into(),
            cols: 80,
            rows: 25,
        }
    }

    #[test]
    fn cita_como_o_windows() {
        let c = |t: &str| {
            let mut s = String::new();
            citar(t, &mut s);
            s
        };
        assert_eq!(c("abc"), "abc");
        assert_eq!(c("a b"), "\"a b\"");
        assert_eq!(c(r"C:\x y\"), r#""C:\x y\\""#);
        assert_eq!(c(r#"a"b"#), r#""a\"b""#);
        assert_eq!(c(""), "\"\"");
    }

    #[test]
    fn abre_le_e_devolve_o_codigo() {
        let (pty, mut l, e) = Pty::abrir(&pedido(&["/d", "/c"], Some("echo [%LOOM_X%] & exit 7"))).unwrap();
        let le = thread::spawn(move || {
            let mut t = Vec::new();
            let _ = l.read_to_end(&mut t);
            String::from_utf8_lossy(&t).into_owned()
        });
        assert_eq!(e.esperar(), 7);
        thread::sleep(Duration::from_millis(300));
        pty.fechar();
        let t = le.join().unwrap();
        assert!(t.contains("[ola]"), "{t:?}");
    }

    #[test]
    fn digita_e_encerra() {
        let (pty, mut l, e) = Pty::abrir(&pedido(&["/d", "/k"], None)).unwrap();
        let (manda, recebe) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let mut b = [0; 4096];
            while let Ok(n @ 1..) = l.read(&mut b) {
                let _ = manda.send(String::from_utf8_lossy(&b[..n]).into_owned());
            }
        });
        let espera = |oque: &str| {
            let (mut t, ate) = (String::new(), Instant::now() + Duration::from_secs(20));
            while Instant::now() < ate {
                if let Ok(p) = recebe.recv_timeout(Duration::from_millis(200)) {
                    t.push_str(&p);
                }
                if t.contains(oque) {
                    return true;
                }
            }
            eprintln!("{t:?}");
            false
        };
        assert!(espera(">"));
        assert!(pty.frente().livre);
        pty.escrever(b"set /a 6*7\r".to_vec());
        assert!(espera("42"));
        let antes = Instant::now();
        pty.encerrar();
        e.esperar();
        assert!(antes.elapsed() < Duration::from_secs(8));
    }
}
