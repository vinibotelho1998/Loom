//! As linhas de fundo. Uma lê conversas, limites e o gasto da máquina, outra soma o uso. As duas
//! mandam um retrato pronto, e só quando ele mudou.
use super::Loom;
use crate::nucleo::{
    coletor::{Leitor, Leitura, limites},
    contas::Contas,
    conversas::{AbaViva, Conversa, Vigia},
    raiz::raiz,
    recursos::{Gasto, Maquina, Medidor},
    uso::{
        Medida,
        precos::Precos,
        relatorio::{self, Agora, Medivel, Resumo},
    },
};
use base::tarefas::Ponta;
use chrono::NaiveDate;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

/// Uma aba como a tela a vê, para o olheiro casar com as conversas.
#[derive(Clone, Default)]
pub struct Aberta {
    pub viva: AbaViva,
    pub saida: Option<Instant>,
    pub pid: u32,
}

/// O período que a tela de uso quer ver.
#[derive(Clone, PartialEq, Debug)]
pub struct Periodo {
    pub chaves: Vec<String>,
    pub de: NaiveDate,
    pub ate: NaiveDate,
}

#[derive(Default)]
struct Papel {
    contas: Arc<Contas>,
    abas: Vec<Aberta>,
    /// A janela está à vista: o gasto da máquina só interessa aí.
    a_vista: bool,
    recursos: bool,
    olhar_ja: bool,
    periodo: Option<Periodo>,
    medir_ja: bool,
}

#[derive(Default)]
struct Mesa {
    papel: Mutex<Papel>,
    acorda: Condvar,
    acorda_uso: Condvar,
    fim: AtomicBool,
}

/// O que se sabe do mundo agora.
#[derive(Default, Clone, PartialEq)]
pub struct Retrato {
    pub conversas: Vec<Conversa>,
    pub leituras: Vec<Leitura>,
    /// Pelo id da conta, com `__padrao__` na de sempre.
    pub limites: HashMap<String, Leitura>,
    /// O galho do git de cada pasta de aba.
    pub galhos: HashMap<PathBuf, String>,
}

#[derive(Default, Clone, PartialEq)]
pub struct Gastos {
    pub maquina: Option<Maquina>,
    pub abas: HashMap<u32, Gasto>,
}

/// O uso de cada conta agora, e o do período que a tela pediu.
#[derive(Default, Clone)]
pub struct Uso {
    pub contas: Vec<(Medivel, Agora)>,
    pub resumo: Option<(Periodo, Resumo)>,
    pub primeiro: Option<NaiveDate>,
    /// Arquivos lidos e quantos são, enquanto a leitura não acaba.
    pub andando: Option<(usize, usize)>,
    pub pronto: bool,
}

pub struct Olheiro(Arc<Mesa>);

fn pegar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Olheiro {
    pub fn abrir(ponta: Ponta<Loom>, contas: Arc<Contas>) -> Self {
        let mesa = Arc::new(Mesa { papel: Mutex::new(Papel { contas, a_vista: true, recursos: true, ..Default::default() }), ..Default::default() });
        let (m, p) = (mesa.clone(), ponta.clone());
        let _ = thread::Builder::new().name("olheiro".into()).spawn(move || olhar(&m, &p));
        let m = mesa.clone();
        let _ = thread::Builder::new().name("uso".into()).spawn(move || medir(&m, &ponta));
        Self(mesa)
    }

    /// Sem linha nenhuma por trás, para os testes.
    pub fn parado() -> Self {
        Self(Arc::default())
    }

    pub fn contas(&self, c: Arc<Contas>) {
        let mut p = pegar(&self.0.papel);
        p.contas = c;
        (p.olhar_ja, p.medir_ja) = (true, true);
        drop(p);
        self.0.acorda.notify_all();
        self.0.acorda_uso.notify_all();
    }

    pub fn abas(&self, abas: Vec<Aberta>, a_vista: bool, recursos: bool) {
        let mut p = pegar(&self.0.papel);
        let voltou = a_vista && !p.a_vista;
        (p.abas, p.a_vista, p.recursos) = (abas, a_vista, recursos);
        if voltou {
            p.olhar_ja = true;
            self.0.acorda.notify_all();
        }
    }

    pub fn olhar_ja(&self) {
        pegar(&self.0.papel).olhar_ja = true;
        self.0.acorda.notify_all();
    }

    pub fn periodo(&self, q: Option<Periodo>) {
        let mut p = pegar(&self.0.papel);
        if p.periodo != q {
            p.medir_ja = q.is_some();
            p.periodo = q;
            self.0.acorda_uso.notify_all();
        }
    }

    pub fn medir_ja(&self) {
        pegar(&self.0.papel).medir_ja = true;
        self.0.acorda_uso.notify_all();
    }
}

impl Drop for Olheiro {
    fn drop(&mut self) {
        self.0.fim.store(true, Ordering::Relaxed);
        // Com a trava na mão, ninguém está entre olhar o aviso e dormir.
        let _p = pegar(&self.0.papel);
        self.0.acorda.notify_all();
        self.0.acorda_uso.notify_all();
    }
}

fn quando_mudou(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

fn olhar(mesa: &Mesa, ponta: &Ponta<Loom>) {
    let (mut leitor, mut vigia, mut medidor) = (Leitor::default(), Vigia::default(), Medidor::default());
    let (mut antes, mut gastos_antes) = (Retrato::default(), Gastos::default());
    let mut primeiro = true;
    let perfis = raiz().join("perfis.json");
    let mut vistos = quando_mudou(&perfis);
    while !mesa.fim.load(Ordering::Relaxed) {
        let (contas, abas, a_vista, recursos) = {
            let mut p = pegar(&mesa.papel);
            p.olhar_ja = false;
            (p.contas.clone(), p.abas.clone(), p.a_vista, p.recursos)
        };
        // As contas também mudam por fora, no Loom antigo.
        let agora = quando_mudou(&perfis);
        if agora != vistos {
            vistos = agora;
            let novas = Contas::ler();
            if novas != *contas && !ponta.contar(move |a| a.trocar_contas(novas)) {
                return;
            }
        }
        let leituras = leitor.ler();
        let vivas: Vec<AbaViva> = abas.iter().map(|a| AbaViva { calada: a.saida.map(|q| q.elapsed().as_secs_f64()), ..a.viva.clone() }).collect();
        let conversas = vigia.olhar(&contas, &leituras, &vivas);
        let mut galhos = HashMap::new();
        for p in abas.iter().filter_map(|a| a.viva.pastas.first()) {
            if !galhos.contains_key(p)
                && let Some(g) = galho(p)
            {
                galhos.insert(p.clone(), g);
            }
        }
        let limites = limites(&leituras);
        let r = Retrato { conversas, leituras, limites, galhos };
        if r != antes || primeiro {
            (antes, primeiro) = (r.clone(), false);
            if !ponta.contar(move |a| a.chegou_retrato(r)) {
                return;
            }
        }
        if a_vista && recursos {
            let pids: Vec<(u32, u32)> = abas.iter().filter(|a| a.pid != 0).map(|a| (a.viva.aba, a.pid)).collect();
            let g = Gastos { maquina: Some(medidor.maquina()), abas: medidor.abas(&pids) };
            if g != gastos_antes {
                gastos_antes = g.clone();
                if !ponta.contar(move |a| a.gastos = g) {
                    return;
                }
            }
        }
        let espera = Duration::from_millis(if a_vista { 2000 } else { 4000 });
        let p = pegar(&mesa.papel);
        if !p.olhar_ja && !mesa.fim.load(Ordering::Relaxed) {
            drop(mesa.acorda.wait_timeout_while(p, espera, |p| !p.olhar_ja && !mesa.fim.load(Ordering::Relaxed)));
        }
    }
}

/// O galho de uma pasta, lido direto do repositório, sem chamar o git.
pub fn galho(pasta: &Path) -> Option<String> {
    let git = pasta.ancestors().map(|p| p.join(".git")).find(|p| p.exists())?;
    let git = if git.is_dir() {
        git
    } else {
        // Uma árvore de trabalho à parte, ou um submódulo.
        let t = std::fs::read_to_string(&git).ok()?;
        git.parent()?.join(t.strip_prefix("gitdir:")?.trim())
    };
    let t = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let t = t.trim();
    Some(match t.strip_prefix("ref: refs/heads/") {
        Some(g) => g.to_owned(),
        None => t.get(..7)?.to_owned(),
    })
}

fn medir(mesa: &Mesa, ponta: &Ponta<Loom>) {
    let mut medida = Medida::ler();
    let precos = Precos::ler();
    let mut leitor = Leitor::default();
    let montar = |m: &Medida, contas: &[Medivel], periodo: &Option<Periodo>, andando| Uso {
        contas: contas.iter().map(|c| (c.clone(), m.agora(&precos, c))).collect(),
        resumo: periodo.clone().map(|p| {
            let r = m.resumo(&precos, &p.chaves, p.de, p.ate);
            (p, r)
        }),
        primeiro: m.primeiro_dia(),
        andando,
        pronto: true,
    };
    let mut lida: Option<Instant> = None;
    loop {
        if mesa.fim.load(Ordering::Relaxed) {
            return;
        }
        let (contas, periodo) = {
            let mut p = pegar(&mesa.papel);
            p.medir_ja = false;
            (p.contas.clone(), p.periodo.clone())
        };
        let contas = relatorio::contas(&contas);
        // Trocar o período não pede nova leitura do disco: primeiro responde com o que já tem.
        if !medida.vazia() || lida.is_some() {
            let u = montar(&medida, &contas, &periodo, None);
            if !ponta.contar(move |a| a.chegou_uso(u)) {
                return;
            }
        }
        if lida.is_none_or(|q| q.elapsed() > Duration::from_secs(5)) {
            let fontes: Vec<_> = contas.iter().map(|c| c.fonte.clone()).collect();
            let mut ultimo = Instant::now();
            let mut mudou = medida.lembrar(&leitor.ler());
            mudou |= medida.passada(&fontes, &mesa.fim, |m, feitas, total| {
                if ultimo.elapsed() > Duration::from_millis(900) {
                    ultimo = Instant::now();
                    let periodo = pegar(&mesa.papel).periodo.clone();
                    let u = montar(m, &contas, &periodo, Some((feitas, total)));
                    ponta.contar(move |a| a.chegou_uso(u));
                }
            });
            lida = Some(Instant::now());
            if mudou && let Err(e) = medida.gravar() {
                let e = format!("{e:#}");
                ponta.contar(move |a| a.erro_do_uso(e));
            }
            let u = montar(&medida, &contas, &pegar(&mesa.papel).periodo.clone(), None);
            if !ponta.contar(move |a| a.chegou_uso(u)) {
                return;
            }
        }
        let p = pegar(&mesa.papel);
        if !p.medir_ja && !mesa.fim.load(Ordering::Relaxed) {
            drop(mesa.acorda_uso.wait_timeout_while(p, Duration::from_secs(60), |p| !p.medir_ja && !mesa.fim.load(Ordering::Relaxed)));
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn galho_sem_chamar_o_git() {
        let d = std::env::temp_dir().join(format!("loom-galho-{}", std::process::id()));
        let r = d.join("repo");
        std::fs::create_dir_all(r.join(".git/worktrees/x")).unwrap();
        std::fs::create_dir_all(r.join("src/fundo")).unwrap();
        std::fs::create_dir_all(d.join("outra")).unwrap();
        std::fs::write(r.join(".git/HEAD"), "ref: refs/heads/feat/tela-nova\n").unwrap();
        std::fs::write(r.join(".git/worktrees/x/HEAD"), "0123456789abcdef\n").unwrap();
        std::fs::write(d.join("outra/.git"), format!("gitdir: {}\n", r.join(".git/worktrees/x").display())).unwrap();
        assert_eq!(galho(&r.join("src/fundo")).as_deref(), Some("feat/tela-nova"));
        assert_eq!(galho(&d.join("outra")).as_deref(), Some("0123456"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
