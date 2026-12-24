//! O que o computador e cada aba estão gastando agora. Só lê, sem chamar programa nenhum.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as aqui;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as aqui;

use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Maquina {
    /// De 0 a 100.
    pub cpu: Option<f32>,
    pub cpu_graus: Option<f32>,
    /// Usada e total, em bytes.
    pub ram: Option<(u64, u64)>,
    pub placa: Option<f32>,
    pub placa_graus: Option<f32>,
    /// A placa está desligada para economizar. Perguntar o resto a acordaria.
    pub placa_dorme: bool,
    pub vram: Option<(u64, u64)>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Processo {
    pub nome: String,
    pub nucleos: f32,
    pub ram: u64,
}

/// O gasto de uma aba: o shell dela e tudo o que nasceu dele.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Gasto {
    /// Quantos núcleos inteiros ela ocupa.
    pub nucleos: f32,
    pub ram: u64,
    pub placa: Option<f32>,
    pub vram: u64,
    pub quantos: usize,
    /// Os que mais gastam.
    pub maiores: Vec<Processo>,
}

/// Guarda a leitura anterior: o gasto é a diferença entre duas.
pub struct Medidor(aqui::Medidor);

impl Default for Medidor {
    fn default() -> Self {
        Self(aqui::Medidor::novo())
    }
}

impl Medidor {
    pub fn maquina(&mut self) -> Maquina {
        self.0.maquina()
    }
    /// O gasto de cada aba, dada a raiz de cada uma.
    pub fn abas(&mut self, raizes: &[(u32, u32)]) -> HashMap<u32, Gasto> {
        if raizes.is_empty() { HashMap::new() } else { self.0.abas(raizes) }
    }
}

const MAIORES: usize = 5;

/// Um processo vivo, como cada sistema conta.
struct Vivo {
    pid: u32,
    pai: u32,
    nome: String,
    /// Tempo de processador já gasto, em segundos.
    tempo: f64,
    ram: u64,
    /// Quando nasceu, em qualquer medida que cresça: o número do processo volta a ser usado.
    nasceu: u64,
}

/// A soma por aba vista na leitura anterior.
#[derive(Default)]
struct Antes {
    quando: Option<std::time::Instant>,
    por_processo: HashMap<(u32, u64), f64>,
    por_aba: HashMap<u32, f64>,
}

impl Antes {
    /// Junta os processos de cada aba. `solto` diz de qual aba é um processo fora da árvore dela.
    fn somar(&mut self, vivos: &[Vivo], raizes: &[(u32, u32)], solto: impl Fn(&Vivo) -> Option<u32>) -> (HashMap<u32, Gasto>, HashMap<u32, u32>) {
        let agora = std::time::Instant::now();
        let passou = self.quando.replace(agora).map(|q| (agora - q).as_secs_f64()).filter(|s| *s > 0.05);
        let mut filhos: HashMap<u32, Vec<&Vivo>> = HashMap::new();
        for v in vivos {
            filhos.entry(v.pai).or_default().push(v);
        }
        let por_pid: HashMap<u32, &Vivo> = vivos.iter().map(|v| (v.pid, v)).collect();
        let mut dona: HashMap<u32, u32> = HashMap::new();
        for (aba, raiz) in raizes {
            let mut pilha: Vec<&Vivo> = por_pid.get(raiz).copied().into_iter().collect();
            while let Some(v) = pilha.pop() {
                if dona.insert(v.pid, *aba).is_none() {
                    // O pai que nasceu depois do filho é outro processo com o número do antigo.
                    pilha.extend(filhos.get(&v.pid).into_iter().flatten().filter(|f| f.nasceu >= v.nasceu && !dona.contains_key(&f.pid)));
                }
            }
        }
        for v in vivos {
            if !dona.contains_key(&v.pid)
                && let Some(a) = solto(v)
            {
                dona.insert(v.pid, a);
            }
        }
        let mut g: HashMap<u32, Gasto> = HashMap::new();
        let mut total: HashMap<u32, f64> = HashMap::new();
        let mut tempos = HashMap::new();
        for v in vivos {
            let Some(aba) = dona.get(&v.pid) else { continue };
            let chave = (v.pid, v.nasceu);
            let gasto = (v.tempo - self.por_processo.get(&chave).copied().unwrap_or(if passou.is_some() { 0. } else { v.tempo })).max(0.);
            tempos.insert(chave, v.tempo);
            *total.entry(*aba).or_default() += v.tempo;
            let x = g.entry(*aba).or_default();
            x.ram += v.ram;
            x.quantos += 1;
            x.maiores.push(Processo { nome: v.nome.clone(), nucleos: passou.map_or(0., |s| (gasto / s) as f32), ram: v.ram });
        }
        for (aba, x) in &mut g {
            // Quem morreu entregou o tempo dele ao pai: na soma da aba, nada se perde nem se repete.
            if let (Some(s), Some(antes)) = (passou, self.por_aba.get(aba)) {
                x.nucleos = ((total[aba] - antes).max(0.) / s) as f32;
            }
            x.maiores.sort_by(|a, b| b.nucleos.total_cmp(&a.nucleos).then(b.ram.cmp(&a.ram)));
            x.maiores.truncate(MAIORES);
        }
        (self.por_processo, self.por_aba) = (tempos, total);
        (g, dona)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn mede_a_maquina_e_uma_aba() {
        let mut m = Medidor::default();
        // Um processo que trabalha sem parar, filho deste.
        #[cfg(unix)]
        let mut filho = std::process::Command::new("/bin/sh").args(["-c", "while :; do :; done"]).spawn().unwrap();
        #[cfg(windows)]
        let mut filho = {
            // O `cmd` do Wine não repete sem fim: o próprio teste, chamado de novo, trabalha.
            std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "nucleo::recursos::testes::trabalha_sem_parar", "--nocapture", "--ignored"]).stdout(std::process::Stdio::null()).spawn().unwrap()
        };
        let raiz = [(7, filho.id())];
        m.maquina();
        m.abas(&raiz);
        std::thread::sleep(Duration::from_millis(700));
        let t = Instant::now();
        let (maquina, abas) = (m.maquina(), m.abas(&raiz));
        println!("{maquina:?} {abas:?} em {:?}", t.elapsed());
        filho.kill().unwrap();
        filho.wait().unwrap();
        assert!(maquina.cpu.is_some_and(|c| (0. ..=100.).contains(&c)));
        assert!(maquina.ram.is_some_and(|(u, t)| u > 0 && u < t));
        let g = &abas[&7];
        assert!(g.ram > 0);
        // O Wine não conta o tempo dos outros processos.
        if cfg!(windows) && std::env::var_os("WINEPREFIX").is_some() {
            return;
        }
        assert!((0.5..1.3).contains(&g.nucleos) && g.maiores[0].nucleos > 0.5, "{g:?}");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "só serve de carga para o teste de cima"]
    fn trabalha_sem_parar() {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) {
            std::hint::black_box(0);
        }
    }

    #[test]
    fn filho_que_morre_nao_conta_duas_vezes() {
        let v = |pid, pai, tempo| Vivo { pid, pai, nome: "x".into(), tempo, ram: 1, nasceu: pid as u64 };
        let mut a = Antes::default();
        a.somar(&[v(1, 0, 1.), v(2, 1, 5.)], &[(9, 1)], |_| None);
        a.quando = Instant::now().checked_sub(Duration::from_secs(1));
        // O filho gastou mais um segundo e morreu: o pai recebeu os seis.
        let (g, _) = a.somar(&[v(1, 0, 7.)], &[(9, 1)], |_| None);
        assert!((g[&9].nucleos - 1.).abs() < 0.05, "{g:?}");
    }
}
