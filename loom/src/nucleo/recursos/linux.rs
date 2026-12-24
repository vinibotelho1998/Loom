//! Lido do `/proc` e do `/sys`.
use super::{Antes, Gasto, Maquina, Vivo};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

fn texto(p: &Path) -> Option<String> {
    Some(fs::read_to_string(p).ok()?.trim().to_owned())
}

fn numero(p: &Path) -> Option<u64> {
    texto(p)?.parse().ok()
}

fn graus(p: &Option<PathBuf>) -> Option<f32> {
    Some(texto(p.as_ref()?)?.parse::<f32>().ok()? / 1000.)
}

fn pastas(p: &str, comeca: &str) -> Vec<PathBuf> {
    let mut v: Vec<_> = fs::read_dir(p).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(comeca)).map(|e| e.path()).collect();
    v.sort();
    v
}

/// O sensor com o primeiro destes rótulos, ou o primeiro de todos.
fn sensor(hwmon: &Path, rotulos: &[&str]) -> Option<PathBuf> {
    let todos: Vec<(String, PathBuf)> = pastas(hwmon.to_str()?, "temp")
        .into_iter()
        .filter(|p| p.to_string_lossy().ends_with("_input"))
        .map(|p| (texto(&PathBuf::from(p.to_string_lossy().replace("_input", "_label"))).unwrap_or_default(), p))
        .collect();
    rotulos.iter().find_map(|r| todos.iter().find(|t| t.0 == *r)).or(todos.first()).map(|t| t.1.clone())
}

#[derive(Default)]
struct Placa {
    pasta: PathBuf,
    sensor: Option<PathBuf>,
}

pub struct Medidor {
    cpu: Option<(u64, u64)>,
    sensor: Option<PathBuf>,
    placa: Option<Placa>,
    vezes: u32,
    antes: Antes,
    /// De qual aba é cada processo fora da árvore, pelo ambiente. O ambiente não muda depois.
    marcas: HashMap<(u32, u64), Option<u32>>,
    descritores: HashMap<(u32, u64), (Vec<PathBuf>, u32)>,
    trabalho: HashMap<String, u64>,
    ultima: Option<std::time::Instant>,
}

fn contadores() -> Option<(u64, u64)> {
    let t = fs::read_to_string("/proc/stat").ok()?;
    let n: Vec<u64> = t.lines().next()?.split_whitespace().skip(1).take(8).filter_map(|x| x.parse().ok()).collect();
    (n.len() == 8).then(|| (n.iter().sum(), n[3] + n[4]))
}

/// A placa com mais memória própria: quem tem duas quer ver a dedicada.
fn achar_placa() -> Option<Placa> {
    pastas("/sys/class/drm", "card")
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy()[4..].bytes().all(|b| b.is_ascii_digit())))
        .map(|p| p.join("device"))
        .filter_map(|p| Some((numero(&p.join("mem_info_vram_total")).filter(|t| *t > 0)?, p)))
        .max_by_key(|x| x.0)
        .map(|(_, pasta)| Placa { sensor: pastas(pasta.join("hwmon").to_str().unwrap_or(""), "hwmon").first().and_then(|h| sensor(h, &["edge"])), pasta })
}

fn processos() -> Vec<Vivo> {
    // SAFETY: só pergunta duas constantes do sistema.
    let (tique, pagina) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK) as f64, libc::sysconf(libc::_SC_PAGESIZE) as u64) };
    let mut v = Vec::new();
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        let Ok(b) = fs::read(e.path().join("stat")) else { continue };
        let t = String::from_utf8_lossy(&b);
        // O nome pode ter parênteses e espaços dentro.
        let (Some(i), Some(f)) = (t.find('('), t.rfind(')')) else { continue };
        let c: Vec<&str> = t[f + 1..].split_whitespace().collect();
        let n = |i: usize| c.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        if c.len() < 22 || c[0] == "X" {
            continue;
        }
        // Com o tempo dos filhos que ele já recolheu: cada compilador de um build nasce e morre
        // entre duas leituras.
        v.push(Vivo { pid, pai: n(1) as u32, nome: t[i + 1..f].to_owned(), tempo: (n(11) + n(12) + n(13) + n(14)) as f64 / tique, ram: n(21) * pagina, nasceu: n(19) });
    }
    v
}

fn marca(pid: u32) -> Option<u32> {
    let b = fs::read(format!("/proc/{pid}/environ")).ok()?;
    let v = b.split(|x| *x == 0).find_map(|l| l.strip_prefix(b"LOOM_ABA="))?;
    u32::from_str_radix(std::str::from_utf8(v).ok()?, 16).ok()
}

/// O cliente, os nanossegundos de trabalho e os bytes de memória de um descritor da placa.
fn cliente(t: &str) -> Option<(String, u64, u64)> {
    let campo = |n: &str| t.lines().find_map(|l| l.strip_prefix(n)?.strip_prefix(':')).map(str::trim);
    let medida = |v: &str| {
        let mut p = v.split_whitespace();
        let n: u64 = p.next()?.parse().ok()?;
        Some(n * match p.next() {
            Some("KiB") => 1 << 10,
            Some("MiB") => 1 << 20,
            Some("GiB") => 1 << 30,
            _ => 1,
        })
    };
    let id = format!("{}/{}", campo("drm-pdev").unwrap_or(""), campo("drm-client-id")?);
    let trabalho = ["drm-engine-gfx", "drm-engine-compute"].iter().filter_map(|m| medida(campo(m)?)).sum();
    let vram = ["drm-resident-vram", "drm-memory-vram", "drm-total-vram"].iter().find_map(|m| medida(campo(m)?)).unwrap_or(0);
    Some((id, trabalho, vram))
}

impl Medidor {
    pub fn novo() -> Self {
        Self {
            cpu: contadores(),
            sensor: pastas("/sys/class/hwmon", "hwmon").into_iter().find(|p| texto(&p.join("name")).is_some_and(|n| matches!(n.as_str(), "k10temp" | "zenpower" | "coretemp"))).and_then(|p| sensor(&p, &["Tctl", "Tdie", "Package id 0"])),
            placa: achar_placa(),
            vezes: 0,
            antes: Antes::default(),
            marcas: HashMap::new(),
            descritores: HashMap::new(),
            trabalho: HashMap::new(),
            ultima: None,
        }
    }

    pub fn maquina(&mut self) -> Maquina {
        self.vezes += 1;
        // A placa volta de um reinício com outro número: de vez em quando se procura de novo.
        if self.vezes.is_multiple_of(30) && self.placa.as_ref().is_none_or(|p| !p.pasta.exists()) {
            self.placa = achar_placa();
        }
        let agora = contadores();
        let cpu = self.cpu.zip(agora).filter(|(a, b)| b.0 > a.0).map(|(a, b)| {
            let (tudo, parado) = ((b.0 - a.0) as f32, b.1.saturating_sub(a.1) as f32);
            (100. * (tudo - parado) / tudo).clamp(0., 100.)
        });
        self.cpu = agora;
        let ram = fs::read_to_string("/proc/meminfo").ok().and_then(|t| {
            let n = |c: &str| t.lines().find_map(|l| l.strip_prefix(c))?.split_whitespace().next()?.parse::<u64>().ok();
            let (total, livre) = (n("MemTotal:")? * 1024, n("MemAvailable:")? * 1024);
            Some((total.saturating_sub(livre), total))
        });
        let mut m = Maquina { cpu, cpu_graus: graus(&self.sensor), ram, ..Default::default() };
        if let Some(p) = &self.placa {
            m.vram = numero(&p.pasta.join("mem_info_vram_used")).zip(numero(&p.pasta.join("mem_info_vram_total")));
            m.placa_dorme = texto(&p.pasta.join("power/runtime_status")).is_some_and(|t| t == "suspended");
            if !m.placa_dorme {
                m.placa = numero(&p.pasta.join("gpu_busy_percent")).map(|n| n as f32);
                m.placa_graus = graus(&p.sensor);
            }
        }
        m
    }

    pub fn abas(&mut self, raizes: &[(u32, u32)]) -> HashMap<u32, Gasto> {
        let vivos = processos();
        let abas: HashSet<u32> = raizes.iter().map(|r| r.0).collect();
        // O que sai da árvore com setsid ou nohup ainda leva a marca da aba no ambiente.
        let marcas = RefCell::new(std::mem::take(&mut self.marcas));
        let (mut g, dona) = self.antes.somar(&vivos, raizes, |v| {
            // Linha de execução do kernel não tem ambiente.
            if v.pid == 2 || v.pai == 2 {
                return None;
            }
            marcas.borrow_mut().entry((v.pid, v.nasceu)).or_insert_with(|| marca(v.pid)).filter(|a| abas.contains(a))
        });
        let agora = std::time::Instant::now();
        let passou = self.ultima.replace(agora).map(|q| (agora - q).as_nanos() as f64).filter(|n| *n > 5e7);
        let chaves: HashSet<(u32, u64)> = vivos.iter().map(|v| (v.pid, v.nasceu)).collect();
        self.marcas = marcas.into_inner();
        self.marcas.retain(|c, _| chaves.contains(c));
        self.descritores.retain(|c, _| chaves.contains(c));
        let (mut vistos, mut trabalho) = (HashSet::new(), HashMap::new());
        for v in &vivos {
            let Some(aba) = dona.get(&v.pid) else { continue };
            // Achar os descritores da placa custa uma leitura por descritor: processo novo é olhado
            // nas primeiras vezes, que é quando ele abre a placa, e depois só de vez em quando.
            let d = self.descritores.entry((v.pid, v.nasceu)).or_default();
            if d.1 < 3 || d.1.is_multiple_of(15) {
                d.0 = fs::read_dir(format!("/proc/{}/fd", v.pid)).into_iter().flatten().flatten().filter(|e| fs::read_link(e.path()).is_ok_and(|p| p.starts_with("/dev/dri"))).map(|e| format!("/proc/{}/fdinfo/{}", v.pid, e.file_name().to_string_lossy()).into()).collect();
            }
            d.1 += 1;
            for p in &d.0 {
                // O mesmo cliente aparece em cada processo que herdou o descritor.
                if let Some((id, t, vram)) = texto(p).as_deref().and_then(cliente)
                    && vistos.insert(id.clone())
                    && let Some(x) = g.get_mut(aba)
                {
                    let antes = self.trabalho.get(&id).copied().filter(|a| *a <= t);
                    let uso = passou.zip(antes).map_or(0., |(n, a)| (100. * (t - a) as f64 / n) as f32);
                    x.placa = Some((x.placa.unwrap_or(0.) + uso).min(100.));
                    x.vram += vram;
                    trabalho.insert(id, t);
                }
            }
        }
        self.trabalho = trabalho;
        g
    }
}
