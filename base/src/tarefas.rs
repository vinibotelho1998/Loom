//! O que demora roda fora da tela e devolve o resultado para ela no quadro seguinte.
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

type Trabalho = Box<dyn FnOnce() + Send>;
type Volta<A> = Box<dyn FnOnce(&mut A) + Send>;

const MAXIMO: usize = 12;

#[derive(Default)]
struct Fila {
    esperando: Mutex<(VecDeque<Trabalho>, usize)>,
    chegou: Condvar,
    andando: AtomicUsize,
}

impl Fila {
    /// Uma thread que serve trabalhos e some depois de um tempo parada.
    fn servir(self: Arc<Self>) {
        loop {
            let trabalho = {
                let mut f = self.esperando.lock().unwrap();
                loop {
                    if let Some(t) = f.0.pop_front() {
                        break t;
                    }
                    f.1 += 1;
                    let (g, espera) = self.chegou.wait_timeout(f, Duration::from_secs(20)).unwrap();
                    f = g;
                    f.1 -= 1;
                    if espera.timed_out() && f.0.is_empty() {
                        self.andando.fetch_sub(1, Ordering::Relaxed);
                        return;
                    }
                }
            };
            // Um trabalho que falha não derruba os próximos.
            let _ = catch_unwind(AssertUnwindSafe(trabalho));
        }
    }
}

/// As tarefas de um app `A`.
pub struct Tarefas<A> {
    fila: Arc<Fila>,
    envio: Sender<Volta<A>>,
    chegada: Receiver<Volta<A>>,
    ctx: egui::Context,
    abertas: Arc<AtomicUsize>,
}

impl<A: 'static> Tarefas<A> {
    pub fn novas(ctx: &egui::Context) -> Self {
        let (envio, chegada) = channel();
        Self { fila: Arc::default(), envio, chegada, ctx: ctx.clone(), abertas: Arc::default() }
    }

    /// Faz `trabalho` fora da tela e entrega o resultado a `depois`, já com o app na mão.
    pub fn fazer<T: Send + 'static>(&self, trabalho: impl FnOnce() -> T + Send + 'static, depois: impl FnOnce(&mut A, T) + Send + 'static) {
        self.abertas.fetch_add(1, Ordering::Relaxed);
        let (envio, ctx, abertas) = (self.envio.clone(), self.ctx.clone(), self.abertas.clone());
        self.por_na_fila(Box::new(move || {
            struct Fim(Arc<AtomicUsize>, egui::Context);
            impl Drop for Fim {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::Relaxed);
                    self.1.request_repaint();
                }
            }
            let _fim = Fim(abertas, ctx);
            let r = trabalho();
            let _ = envio.send(Box::new(move |a: &mut A| depois(a, r)));
        }));
    }

    /// Uma ponta que outras threads usam para mandar notícia no meio do trabalho.
    pub fn ponta(&self) -> Ponta<A> {
        Ponta { envio: self.envio.clone(), ctx: self.ctx.clone() }
    }

    fn por_na_fila(&self, t: Trabalho) {
        let mut f = self.fila.esperando.lock().unwrap();
        f.0.push_back(t);
        if f.1 > 0 {
            self.fila.chegou.notify_one();
        }
        if f.0.len() > f.1 && self.fila.andando.load(Ordering::Relaxed) < MAXIMO {
            self.fila.andando.fetch_add(1, Ordering::Relaxed);
            let fila = self.fila.clone();
            thread::Builder::new().name("tarefa".into()).spawn(move || fila.servir()).expect("thread de trabalho");
        }
    }

    /// O que já voltou. Quem chama aplica cada um no app.
    pub fn voltas(&self) -> Vec<Volta<A>> {
        self.chegada.try_iter().collect()
    }

    /// Quantas ainda não terminaram.
    pub fn abertas(&self) -> usize {
        self.abertas.load(Ordering::Relaxed)
    }
}

pub struct Ponta<A> {
    envio: Sender<Volta<A>>,
    ctx: egui::Context,
}

impl<A> Clone for Ponta<A> {
    fn clone(&self) -> Self {
        Self { envio: self.envio.clone(), ctx: self.ctx.clone() }
    }
}

impl<A: 'static> Ponta<A> {
    /// Falso quando o app já fechou.
    pub fn contar(&self, noticia: impl FnOnce(&mut A) + Send + 'static) -> bool {
        let foi = self.envio.send(Box::new(noticia)).is_ok();
        self.ctx.request_repaint();
        foi
    }
}

/// Senha de atendimento: só a última pedida ainda vale. Serve para jogar fora a resposta de uma
/// pergunta que a pessoa já trocou por outra.
#[derive(Clone, Default, Debug)]
pub struct Vez(Arc<AtomicU64>);

#[derive(Clone, Debug)]
pub struct Senha(Arc<AtomicU64>, u64);

impl Vez {
    pub fn nova(&self) -> Senha {
        Senha(self.0.clone(), self.0.fetch_add(1, Ordering::Relaxed) + 1)
    }
    /// Ninguém mais é atendido com as senhas de antes.
    pub fn cancelar(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

impl Senha {
    pub fn vale(&self) -> bool {
        self.0.load(Ordering::Relaxed) == self.1
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Instant;

    fn esperar(t: &Tarefas<Vec<usize>>, app: &mut Vec<usize>, quantos: usize) {
        let inicio = Instant::now();
        while app.len() < quantos && inicio.elapsed() < Duration::from_secs(10) {
            t.voltas().into_iter().for_each(|v| v(app));
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn todas_voltam_mesmo_com_uma_quebrada() {
        let t = Tarefas::<Vec<usize>>::novas(&egui::Context::default());
        t.fazer(|| if true { panic!("de propósito") } else { 0usize }, |a, r| a.push(r));
        for i in 0..200 {
            t.fazer(move || i, |a, r| a.push(r));
        }
        let mut app = vec![];
        esperar(&t, &mut app, 200);
        app.sort_unstable();
        assert_eq!(app, (0..200).collect::<Vec<_>>());
        while t.abertas() > 0 {
            thread::yield_now();
        }
    }

    #[test]
    fn varias_ao_mesmo_tempo() {
        let t = Tarefas::<Vec<usize>>::novas(&egui::Context::default());
        let inicio = Instant::now();
        for _ in 0..8 {
            t.fazer(|| thread::sleep(Duration::from_millis(100)), |a, ()| a.push(1));
        }
        let mut app = vec![];
        esperar(&t, &mut app, 8);
        assert!(inicio.elapsed() < Duration::from_millis(500), "{:?}", inicio.elapsed());
    }

    #[test]
    fn so_a_ultima_senha_vale() {
        let v = Vez::default();
        let a = v.nova();
        assert!(a.vale());
        let b = v.nova();
        assert!(!a.vale() && b.vale());
        v.cancelar();
        assert!(!b.vale());
    }
}
