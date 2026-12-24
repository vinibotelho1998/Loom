//! Abre a janela do app e cuida do que todos têm em comum: tema, zoom, tamanho guardado, uma
//! instância só e os recados que vêm de fora.
use crate::{
    dados,
    sistema::{self, App},
    tema::{self, Escolha, Marca},
};
use egui::{Context, FontDefinitions, IconData, UserAttentionType, Vec2, ViewportBuilder, ViewportCommand, vec2};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Um app visto de fora.
pub trait Programa: 'static {
    /// Uma vez por quadro, antes da tela.
    fn antes(&mut self, _ctx: &Context) {}
    /// Um comando da bandeja, de um aviso clicado ou de outra instância.
    fn recado(&mut self, _ctx: &Context, _comando: &str) {}
    fn tela(&mut self, ui: &mut egui::Ui);
    fn tema(&self) -> Escolha {
        Escolha::Sistema
    }
    fn zoom(&self) -> f32 {
        1.
    }
    /// Falso segura a janela aberta, por exemplo para perguntar algo antes.
    fn pode_fechar(&mut self, _ctx: &Context) -> bool {
        true
    }
    /// No modo sem janela, uma vez por volta. Falso encerra.
    fn sem_janela(&mut self, _ctx: &Context) -> bool {
        false
    }
    /// Este comando só faz sentido com a janela aberta.
    fn pede_janela(&self, _comando: &str) -> bool {
        true
    }
    /// Já sem janela, a última chance de gravar. Também passa por aqui quando o computador
    /// desliga, e aí sem perguntar nada em `pode_fechar`.
    fn fim(&mut self) {}
}

pub struct Abertura {
    pub app: &'static App,
    pub marca: Marca,
    pub tamanho: Vec2,
    pub minimo: Vec2,
}

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(default)]
struct Medida {
    largura: f32,
    altura: f32,
    cheia: bool,
}

struct Moldura<P> {
    programa: P,
    marca: Marca,
    ultimo: Option<(Escolha, Option<bool>)>,
    medida: Medida,
    #[cfg(feature = "laboratorio")]
    roteiro: crate::laboratorio::Roteiro,
}

/// O sistema mandou terminar. Não há mais quem responda a uma pergunta, mas dá tempo de gravar.
static ENCERRANDO: AtomicBool = AtomicBool::new(false);

fn encerrando() -> bool {
    ENCERRANDO.load(Ordering::Relaxed)
}

fn ouvir_o_fim(ctx: &Context) {
    let ctx = ctx.clone();
    sistema::ao_encerrar(move || {
        ENCERRANDO.store(true, Ordering::Relaxed);
        ctx.request_repaint();
    });
}

fn arquivo_da_medida() -> std::path::PathBuf {
    sistema::estado().join("janela.json")
}

/// Roda sem janela nenhuma, só com a bandeja. Volta com o comando que pediu a janela, ou com nada quando acabou.
pub fn escondida<P: Programa>(criar: impl FnOnce(&Context) -> P) -> Option<String> {
    const VOLTA: Duration = Duration::from_secs(1);
    const MENOR: Duration = Duration::from_millis(10);
    let ctx = Context::default();
    // Aqui nada é desenhado, então as letras nem são carregadas.
    ctx.set_fonts(FontDefinitions::empty());
    let sino = Arc::new((Mutex::new(Instant::now()), Condvar::new()));
    let s = sino.clone();
    // O observador ouve todo pedido. O aviso comum só tocaria no primeiro, porque sem
    // janela não há quadro para o egui dar o pedido por atendido.
    ctx.set_repaint_observer(move |i| {
        let quando = Instant::now() + i.delay.clamp(MENOR, VOLTA);
        let mut proximo = s.0.lock().unwrap();
        if quando < *proximo {
            *proximo = quando;
            s.1.notify_one();
        }
    });
    sistema::acordar_com(&ctx);
    ouvir_o_fim(&ctx);
    let mut p = criar(&ctx);
    let mut limpeza = Instant::now();
    let pedido = loop {
        *sino.0.lock().unwrap() = Instant::now() + VOLTA;
        if limpeza.elapsed() > 60 * VOLTA {
            // O egui guarda quem pediu cada quadro até o próximo: um quadro vazio esquece tudo.
            limpeza = Instant::now();
            ctx.run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
        }
        let mut quer = None;
        for comando in sistema::recolher() {
            if quer.is_none() && p.pede_janela(&comando) {
                quer = Some(comando);
            } else {
                p.recado(&ctx, &comando);
            }
        }
        if encerrando() {
            break None;
        }
        if quer.is_some() {
            break quer;
        }
        if !p.sem_janela(&ctx) {
            break None;
        }
        let mut proximo = sino.0.lock().unwrap();
        while let Some(falta) = proximo.checked_duration_since(Instant::now()).filter(|f| !f.is_zero()) {
            proximo = sino.1.wait_timeout(proximo, falta).unwrap().0;
        }
    };
    p.fim();
    pedido
}

/// Troca este processo por outro do mesmo programa, para ir da janela para a bandeja ou voltar.
pub fn trocar_por(argumentos: &[&str]) -> anyhow::Result<()> {
    let mut c = std::process::Command::new(std::env::current_exe()?);
    c.args(argumentos).env(TROCA, "1");
    #[cfg(unix)]
    return Err(std::os::unix::process::CommandExt::exec(&mut c).into());
    #[cfg(windows)]
    {
        c.spawn()?;
        std::process::exit(0)
    }
}
const TROCA: &str = "APP_EM_TROCA";

/// Leva os argumentos para a instância que já está aberta. Verdade quando havia uma.
pub fn passar_adiante(comando: &str) -> bool {
    // Numa troca, a instância que atende é a que está saindo.
    if std::env::var_os(TROCA).is_some() {
        let ate = Instant::now() + Duration::from_secs(5);
        while sistema::mandar("").is_some() && Instant::now() < ate {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    sistema::mandar(if comando.is_empty() { "mostrar" } else { comando }).is_some()
}

/// Passa a receber comandos de outras instâncias.
pub fn ouvir() {
    let feito = sistema::servir(|comando| {
        // Sem comando, é só a instância nova vendo se esta já saiu.
        if !comando.is_empty() {
            sistema::entregar(comando);
        }
        "certo".into()
    });
    if let Err(e) = feito {
        eprintln!("Outra instância não vai conseguir falar com esta: {e}");
    }
}

/// Abre a janela e só volta quando ela fecha.
pub fn abrir<P: Programa>(a: Abertura, criar: impl FnOnce(&Context) -> P + 'static) -> anyhow::Result<()> {
    let guardada: Medida = dados::ler(&arquivo_da_medida());
    let tamanho = if guardada.largura >= a.minimo.x && guardada.altura >= a.minimo.y { vec2(guardada.largura, guardada.altura) } else { a.tamanho };
    let mut janela = ViewportBuilder::default()
        .with_title(a.app.nome)
        .with_app_id(a.app.id)
        .with_inner_size(tamanho)
        .with_min_inner_size(a.minimo)
        .with_maximized(guardada.cheia)
        .with_drag_and_drop(true);
    if let Some(i) = icone(a.app.icone) {
        janela = janela.with_icon(Arc::new(i));
    }
    let opcoes = eframe::NativeOptions { viewport: janela, persist_window: false, centered: true, system_font_fallback: true, ..Default::default() };
    let marca = a.marca;
    eframe::run_native(
        a.app.id,
        opcoes,
        Box::new(move |cc| {
            sistema::acordar_com(&cc.egui_ctx);
            ouvir_o_fim(&cc.egui_ctx);
            tema::preparar(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            sistema::vigiar_tema(move || ctx.request_repaint());
            let mut m = Moldura {
                programa: criar(&cc.egui_ctx),
                marca,
                ultimo: None,
                medida: guardada,
                #[cfg(feature = "laboratorio")]
                roteiro: crate::laboratorio::Roteiro::do_ambiente(&cc.egui_ctx),
            };
            m.vestir(&cc.egui_ctx);
            Ok(Box::new(m))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Não consegui abrir a janela: {e}"))
}

fn icone(png: &[u8]) -> Option<IconData> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(IconData { rgba: img.into_raw(), width, height })
}

/// Traz a janela para a frente, do jeito que o sistema deixar.
pub fn mostrar(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Informational));
}

impl<P: Programa> Moldura<P> {
    /// Reaplica as cores só quando algo mudou.
    fn vestir(&mut self, ctx: &Context) {
        let escuro = sistema::sistema_escuro().or_else(|| ctx.system_theme().map(|t| t == egui::Theme::Dark));
        let agora = (self.programa.tema(), escuro);
        if self.ultimo != Some(agora) {
            self.ultimo = Some(agora);
            tema::aplicar(ctx, &self.marca, agora.0, escuro.unwrap_or(true));
        }
        let zoom = self.programa.zoom();
        if (ctx.zoom_factor() - zoom).abs() > 0.001 {
            ctx.set_zoom_factor(zoom);
        }
    }
}

impl<P: Programa> eframe::App for Moldura<P> {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        for comando in sistema::recolher() {
            if comando == "mostrar" {
                mostrar(ctx);
            }
            self.programa.recado(ctx, &comando);
        }
        self.programa.antes(ctx);
        self.vestir(ctx);
        #[cfg(feature = "laboratorio")]
        self.roteiro.andar(ctx);
        // Fora do input: pedir algo ao contexto lá dentro trava o app.
        let zoom = ctx.zoom_factor();
        let (fechando, medida) = ctx.input(|i| {
            let v = i.viewport();
            // No Wayland a janela não sabe onde está, e o retângulo dela vem vazio.
            let t = v.inner_rect.unwrap_or(i.viewport_rect()).size() * zoom;
            (v.close_requested(), (v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false), t))
        });
        self.medida.cheia = medida.0;
        if !medida.0 && medida.1.x > 100. {
            (self.medida.largura, self.medida.altura) = medida.1.into();
        }
        if encerrando() {
            if !fechando {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else if fechando && !self.programa.pode_fechar(ctx) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.programa.tela(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        tema::cores().fundo.to_normalized_gamma_f32()
    }

    #[cfg(feature = "laboratorio")]
    fn raw_input_hook(&mut self, ctx: &Context, entrada: &mut egui::RawInput) {
        self.roteiro.injetar(ctx, entrada);
    }

    #[cfg(feature = "laboratorio")]
    fn output_hook(&mut self, _: &Context, saida: &mut egui::FullOutput) {
        self.roteiro.ouvir(saida);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Err(e) = dados::gravar(&arquivo_da_medida(), &self.medida) {
            eprintln!("{e:#}");
        }
        self.programa.fim();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    /// Anda a cada 40 ms, por meio segundo, com alguém de fora batendo na porta no meio.
    struct Relogio {
        voltas: Arc<AtomicUsize>,
        comeco: Instant,
        passo: Duration,
        ate: Duration,
    }
    impl Programa for Relogio {
        fn tela(&mut self, _: &mut egui::Ui) {}
        fn sem_janela(&mut self, ctx: &Context) -> bool {
            self.voltas.fetch_add(1, SeqCst);
            ctx.request_repaint_after(self.passo);
            self.comeco.elapsed() < self.ate
        }
    }

    #[test]
    fn sem_janela_anda_no_passo_pedido() {
        let voltas = Arc::new(AtomicUsize::new(0));
        let v = voltas.clone();
        let fim = escondida(move |_| Relogio { voltas: v, comeco: Instant::now(), passo: Duration::from_millis(40), ate: Duration::from_millis(400) });
        assert!(fim.is_none());
        let n = voltas.load(SeqCst);
        assert!((5..=12).contains(&n), "{n} voltas em 400 ms de 40 em 40");
    }

    const SEM_TELA: i32 = 77;

    /// Só deixa a marca de que se despediu.
    struct Calmo(std::path::PathBuf);
    impl Programa for Calmo {
        fn tela(&mut self, _: &mut egui::Ui) {}
        fn sem_janela(&mut self, ctx: &Context) -> bool {
            ctx.request_repaint_after(Duration::from_secs(30));
            true
        }
        fn fim(&mut self) {
            std::fs::write(&self.0, "tchau").unwrap();
        }
    }

    #[test]
    #[ignore = "é o processo que o teste de baixo encerra"]
    fn filho_a_encerrar() {
        let Some(marca) = std::env::var_os("BASE_MARCA_DO_FIM") else { return };
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(400));
            if !sistema::simular_encerramento() {
                std::process::exit(SEM_TELA);
            }
        });
        assert!(escondida(move |_| Calmo(marca.into())).is_none());
    }

    #[test]
    fn o_fim_da_sessao_ainda_da_tempo_de_gravar() {
        let marca = std::env::temp_dir().join(format!("base-fim-{}", std::process::id()));
        let s = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "janela::testes::filho_a_encerrar", "--ignored"])
            .env("BASE_MARCA_DO_FIM", &marca)
            .output()
            .unwrap();
        if cfg!(windows) && s.status.code() == Some(SEM_TELA) {
            eprintln!("pulado: aqui não há tela");
            return;
        }
        assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stdout));
        assert_eq!(std::fs::read_to_string(&marca).unwrap(), "tchau");
        let _ = std::fs::remove_file(marca);
    }

    #[test]
    fn sem_janela_todo_aviso_de_fora_acorda() {
        let voltas = Arc::new(AtomicUsize::new(0));
        let v = voltas.clone();
        escondida(move |ctx| {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for _ in 0..6 {
                    std::thread::sleep(Duration::from_millis(50));
                    ctx.request_repaint();
                }
            });
            Relogio { voltas: v, comeco: Instant::now(), passo: Duration::from_secs(30), ate: Duration::from_millis(280) }
        });
        let n = voltas.load(SeqCst);
        assert!((6..=9).contains(&n), "{n} voltas para 6 avisos");
    }
}
