//! Lido das contas do próprio Windows.
use super::{Antes, Gasto, Maquina, Vivo};
use crate::nucleo::pty::processos;
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME},
        Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
        System::{
            Performance::{PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{PCWSTR, w},
};

fn n(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

fn contadores() -> Option<(u64, u64)> {
    let (mut parado, mut nucleo, mut usuario) = Default::default();
    // SAFETY: os três valores vivem durante a chamada.
    unsafe { GetSystemTimes(Some(&mut parado), Some(&mut nucleo), Some(&mut usuario)) }.ok()?;
    // O tempo do núcleo já inclui o parado.
    Some((n(nucleo) + n(usuario), n(parado)))
}

/// Os contadores da placa de vídeo.
struct Placa {
    consulta: PDH_HQUERY,
    uso: PDH_HCOUNTER,
    memoria: PDH_HCOUNTER,
    total: u64,
}

// SAFETY: a consulta não é presa à linha de execução que a abriu, e o medidor a usa de uma por vez.
unsafe impl Send for Placa {}

impl Drop for Placa {
    fn drop(&mut self) {
        // SAFETY: a consulta foi aberta por nós e não volta a ser usada.
        unsafe { PdhCloseQuery(self.consulta) };
    }
}

impl Placa {
    fn abrir() -> Option<Self> {
        // SAFETY: cada ponteiro aponta para um valor vivo, e a consulta é fechada no `drop`.
        unsafe {
            let fabrica: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let total = (0..8).map_while(|i| fabrica.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok()).filter(|d| d.Flags & 2 == 0).map(|d| d.DedicatedVideoMemory as u64).max().filter(|t| *t > 0)?;
            let mut p = Self { consulta: Default::default(), uso: Default::default(), memoria: Default::default(), total };
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut p.consulta) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(p.consulta, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut p.uso) != 0 || PdhAddEnglishCounterW(p.consulta, w!(r"\GPU Adapter Memory(*)\Dedicated Usage"), 0, &mut p.memoria) != 0 {
                return None;
            }
            PdhCollectQueryData(p.consulta);
            Some(p)
        }
    }

    fn valores(&self, c: PDH_HCOUNTER) -> Vec<(String, f64)> {
        let (mut bytes, mut quantos) = (0u32, 0u32);
        // SAFETY: a primeira chamada só pergunta o tamanho, e a segunda recebe um espaço desse
        // tamanho, alinhado para a estrutura; os textos apontam para dentro dele.
        unsafe {
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut quantos, None) != PDH_MORE_DATA {
                return Vec::new();
            }
            let mut b: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1);
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut quantos, Some(b.as_mut_ptr())) != 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(b.as_ptr(), quantos as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA || i.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA)
                .map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }

    /// O uso, e a memória usada e total. O uso é o da parte mais ocupada, como no Gerenciador de Tarefas.
    fn ler(&self) -> (Option<f32>, Option<(u64, u64)>) {
        // SAFETY: a consulta está aberta.
        if unsafe { PdhCollectQueryData(self.consulta) } != 0 {
            return (None, None);
        }
        let mut partes: HashMap<String, f64> = HashMap::new();
        for (nome, v) in self.valores(self.uso) {
            // pid_1234_luid_..._phys_0_eng_0_engtype_3D: sem o processo, sobra a parte da placa.
            let parte = nome.split_once("_luid_").map_or(nome.as_str(), |x| x.1).to_owned();
            *partes.entry(parte).or_default() += v;
        }
        let uso = partes.values().copied().max_by(f64::total_cmp).map(|v| v.clamp(0., 100.) as f32);
        let memoria = self.valores(self.memoria).into_iter().map(|x| x.1 as u64).max();
        (uso, memoria.map(|m| (m.min(self.total), self.total)))
    }
}

pub struct Medidor {
    cpu: Option<(u64, u64)>,
    placa: Option<Placa>,
    antes: Antes,
}

impl Medidor {
    pub fn novo() -> Self {
        Self { cpu: contadores(), placa: Placa::abrir(), antes: Antes::default() }
    }

    pub fn maquina(&mut self) -> Maquina {
        let agora = contadores();
        let cpu = self.cpu.zip(agora).filter(|(a, b)| b.0 > a.0).map(|(a, b)| {
            let (tudo, parado) = ((b.0 - a.0) as f32, b.1.saturating_sub(a.1) as f32);
            (100. * (tudo - parado) / tudo).clamp(0., 100.)
        });
        self.cpu = agora;
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: a estrutura diz o próprio tamanho.
        let ram = unsafe { GlobalMemoryStatusEx(&mut m) }.ok().map(|_| (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys));
        let (placa, vram) = self.placa.as_ref().map(Placa::ler).unwrap_or_default();
        Maquina { cpu, ram, placa, vram, ..Default::default() }
    }

    pub fn abas(&mut self, raizes: &[(u32, u32)]) -> HashMap<u32, Gasto> {
        let vivos: Vec<Vivo> = processos()
            .into_iter()
            .map(|(pid, pai, nome)| {
                let (mut tempo, mut ram, mut nasceu) = (0., 0, 0);
                // SAFETY: o processo é fechado logo depois, e as estruturas vivem durante as chamadas.
                unsafe {
                    if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let (mut criado, mut saiu, mut nucleo, mut usuario) = Default::default();
                        if GetProcessTimes(h, &mut criado, &mut saiu, &mut nucleo, &mut usuario).is_ok() {
                            (tempo, nasceu) = ((n(nucleo) + n(usuario)) as f64 / 1e7, n(criado));
                        }
                        let mut m = PROCESS_MEMORY_COUNTERS::default();
                        if GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).is_ok() {
                            ram = m.WorkingSetSize as u64;
                        }
                        let _ = CloseHandle(h);
                    }
                }
                Vivo { pid, pai, nome: nome.trim_end_matches(".exe").to_owned(), tempo, ram, nasceu }
            })
            .collect();
        self.antes.somar(&vivos, raizes, |_| None).0
    }
}
