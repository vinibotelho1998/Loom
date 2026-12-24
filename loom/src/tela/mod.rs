//! A janela do Loom: o estado, os comandos e o que todas as telas dividem.
pub mod aba;
pub mod ajustes;
pub mod bandeja;
pub mod caixas;
pub mod conversas;
pub mod cores;
pub mod lateral;
pub mod letra;
pub mod mosaico;
pub mod novo;
pub mod olheiro;
pub mod painel;
pub mod pintura;
pub mod uso;
#[cfg(target_os = "linux")]
pub mod vigilia;
pub mod visor;

use crate::{
    nucleo::{
        abas::{Abas, Nota},
        ajustes::{Ajustes, AoFechar, Cursor},
        cliente::{Cliente, Noticia},
        coletor, colagem,
        contas::Contas,
        conversas::AbaViva,
        limite,
        mosaico::Rumo,
        protocolo::Ida,
        raiz,
        shells::{self, Shell},
    },
    terminal::FormatoDoCursor,
};
use aba::{Aba, Onde};
use base::{
    dados,
    icones::Icone,
    janela::Programa,
    moldura::{C, CS, ComMoldura, Comandos, Dialogo, Moldura, N, Pergunta, Teclas},
    pecas::{Botao, Corte, Entrada, Janela, TomDoRecado, divisoria, rodape},
    sistema,
    tarefas::{Ponta, Tarefas},
    tema::{Escolha, Marca, cores, normal},
};
use egui::{Context, Key, Modifiers, Rect, Ui, pos2};
use olheiro::{Aberta, Gastos, Olheiro, Retrato, Uso};
use pintura::{Jeito, Pintor};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

pub const MARCA: Marca = Marca { matiz: 292., croma: 0.15, luz: (0.74, 0.52), neutro: (292., 0.01) };

/// O que ocupa a área central.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Vista {
    #[default]
    Terminais,
    Conversas,
    Uso,
}

pub struct Loom {
    pub ctx: Context,
    pub ajustes: Ajustes,
    vistos: Ajustes,
    gravar_em: Option<Instant>,
    pub tarefas: Tarefas<Self>,
    moldura: Moldura<Self>,
    /// Grava no disco. Falso nos testes de tela.
    pub guardar: bool,
    pub depois: Vec<Box<dyn FnOnce(&mut Self)>>,
    pub contas: Arc<Contas>,
    pub shells: Vec<Shell>,
    pub cliente: Option<Cliente>,
    /// Por que não há núcleo, quando não há.
    pub sem_nucleo: Option<String>,
    pub ligando: bool,
    pub abas: Abas,
    pub vivas: BTreeMap<u32, Aba>,
    pub fechadas: Vec<(u32, Nota)>,
    pub a_subir: Vec<u32>,
    subiu_em: Option<Instant>,
    guardar_abas_em: Option<Instant>,
    /// Pastas abertas há pouco.
    pub pastas: Vec<String>,
    guardar_pastas: bool,
    pub pintor: Pintor,
    /// Nada enquanto a letra do terminal ainda não entrou.
    letra: Option<String>,
    escuro: Option<(bool, String, usize)>,
    /// O último tamanho de um terminal, para o próximo já nascer com ele.
    pub medida: (u16, u16),
    pub vista: Vista,
    pub grade: bool,
    pub focar_terminal: bool,
    pub com_foco: bool,
    pub olheiro: Olheiro,
    olheiro_mudou: bool,
    olheiro_em: Option<Instant>,
    a_vista_antes: bool,
    pub retrato: Retrato,
    pub gastos: Gastos,
    pub uso: Uso,
    pub lateral: lateral::Lateral,
    pub tela_uso: uso::Tela,
    pub tela_conversas: conversas::Tela,
    pub sabido: ajustes::Sabido,
    #[cfg(target_os = "linux")]
    pub vigia: vigilia::Vigia,
    bandeja: bandeja::Icone,
    /// A pasta que a pessoa acabou de escolher no seletor do sistema.
    pub pasta_escolhida: Option<PathBuf>,
    fechar: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Pedido {
    Novo,
    NovoEm,
    NovoNaPasta(String),
    NovoNaConta(String),
    NovoShell(String),
    NovoElevado,
    Fechar,
    Reabrir,
    Dividir(Rumo),
    Ampliar,
    Separar,
    Igualar,
    Vizinho(Rumo),
    Grade,
    Buscar,
    Paleta,
    Proxima(i32),
    Numero(usize),
    Aba(u32),
    ProximaEsperando,
    Renomear,
    Prompt(bool),
    Limpar,
    Terminais,
    Conversas,
    Uso,
    Ajustes,
    Lateral,
    Maior,
    Menor,
    Tamanho,
    AbrirPasta,
    AbrirNoEditor,
    CopiarCaminho,
    Teclas,
    Sobre,
}

const CTAB: Modifiers = Modifiers { alt: false, ctrl: true, shift: false, mac_cmd: false, command: false };
const CSTAB: Modifiers = Modifiers { shift: true, ..CTAB };
const A: Modifiers = Modifiers::ALT;

static COMANDOS: LazyLock<Comandos<Pedido>> = LazyLock::new(|| {
    let mut v = vec![
        (Some((CS, Key::T)), Pedido::Novo, Icone::Mais, "Novo terminal"),
        (Some((CS, Key::N)), Pedido::NovoEm, Icone::Pasta, "Novo terminal, escolhendo conta e pasta"),
        (Some((CS, Key::W)), Pedido::Fechar, Icone::Fechar, "Fechar este terminal"),
        (Some((CS, Key::Z)), Pedido::Reabrir, Icone::Desfazer, "Reabrir o último fechado"),
        (Some((CS, Key::D)), Pedido::Dividir(Rumo::Direita), Icone::Colunas, "Dividir para o lado"),
        (Some((CS, Key::E)), Pedido::Dividir(Rumo::Baixo), Icone::Linhas, "Dividir para baixo"),
        (Some((CS, Key::Enter)), Pedido::Ampliar, Icone::TelaCheia, "Ampliar este terminal"),
        (None, Pedido::Separar, Icone::Janela, "Separar em uma tela própria"),
        (None, Pedido::Igualar, Icone::Grade, "Igualar os tamanhos"),
        (Some((CS, Key::ArrowLeft)), Pedido::Vizinho(Rumo::Esquerda), Icone::FlechaEsquerda, "Ir para o terminal à esquerda"),
        (Some((CS, Key::ArrowRight)), Pedido::Vizinho(Rumo::Direita), Icone::FlechaDireita, "Ir para o terminal à direita"),
        (Some((CS, Key::ArrowUp)), Pedido::Vizinho(Rumo::Cima), Icone::FlechaCima, "Ir para o terminal acima"),
        (Some((CS, Key::ArrowDown)), Pedido::Vizinho(Rumo::Baixo), Icone::FlechaBaixo, "Ir para o terminal abaixo"),
        (Some((CS, Key::G)), Pedido::Grade, Icone::Grade, "Ver todos em grade"),
        (Some((CS, Key::F)), Pedido::Buscar, Icone::Busca, "Procurar neste terminal"),
        (Some((CS, Key::P)), Pedido::Paleta, Icone::Raio, "Todos os comandos"),
        (Some((CTAB, Key::Tab)), Pedido::Proxima(1), Icone::SetaBaixo, "Próximo terminal"),
        (Some((CSTAB, Key::Tab)), Pedido::Proxima(-1), Icone::SetaCima, "Terminal anterior"),
        (Some((CS, Key::Space)), Pedido::ProximaEsperando, Icone::Sino, "Ir para quem está esperando você"),
        (Some((N, Key::F2)), Pedido::Renomear, Icone::Editar, "Dar um nome a este terminal"),
        (Some((CS, Key::PageUp)), Pedido::Prompt(true), Icone::FlechaCima, "Voltar ao comando anterior"),
        (Some((CS, Key::PageDown)), Pedido::Prompt(false), Icone::FlechaBaixo, "Ir ao próximo comando"),
        (Some((CS, Key::K)), Pedido::Limpar, Icone::Lixeira, "Limpar o que já passou"),
        (None, Pedido::Terminais, Icone::Terminal, "Terminais"),
        (Some((CS, Key::H)), Pedido::Conversas, Icone::Historico, "Conversas"),
        (Some((CS, Key::U)), Pedido::Uso, Icone::Grafico, "Uso e limites"),
        (Some((C, Key::Comma)), Pedido::Ajustes, Icone::Ajustes, "Ajustes"),
        (Some((CS, Key::B)), Pedido::Lateral, Icone::PainelLado, "Recolher a lateral"),
        (Some((C, Key::Plus)), Pedido::Maior, Icone::Mais, "Letra maior"),
        (Some((C, Key::Equals)), Pedido::Maior, Icone::Mais, ""),
        (Some((C, Key::Minus)), Pedido::Menor, Icone::Menos, "Letra menor"),
        (Some((C, Key::Num0)), Pedido::Tamanho, Icone::Desfazer, "Letra do tamanho normal"),
        (None, Pedido::AbrirPasta, Icone::PastaAberta, "Abrir a pasta deste terminal"),
        (None, Pedido::AbrirNoEditor, Icone::ArquivoCodigo, "Abrir a pasta no editor"),
        (None, Pedido::CopiarCaminho, Icone::Copiar, "Copiar o caminho da pasta"),
        (Some((N, Key::F1)), Pedido::Teclas, Icone::Teclado, "Atalhos do teclado"),
        (None, Pedido::Sobre, Icone::Info, "Sobre o Loom"),
    ];
    const NUMEROS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    v.extend(NUMEROS.into_iter().enumerate().map(|(i, k)| (Some((A, k)), Pedido::Numero(i), Icone::Terminal, "")));
    Comandos::novos(v)
});

pub fn atalho(p: &Pedido) -> &'static str {
    COMANDOS.tecla(p)
}

const TAMANHO: f32 = 14.;

impl Loom {
    pub fn novo(ctx: &Context) -> Self {
        let mut a = Self::com(ctx, Ajustes::ler(), Contas::ler());
        a.guardar = true;
        a.abas = Abas::ler();
        a.pastas = dados::ler(&raiz::nossa().join("pastas.json"));
        a.olheiro = Olheiro::abrir(a.tarefas.ponta(), a.contas.clone());
        a.trocar_letra();
        a.ligar();
        a.tarefas.fazer(
            || {
                colagem::limpar();
                coletor::reparar_principal()
            },
            |a: &mut Self, r| {
                if let Err(e) = r {
                    a.dizer_erro("A linha de estado do Claude ficou como estava", &format!("{e:#}"));
                }
            },
        );
        a
    }

    /// Só a tela, sem ler nem gravar nada e sem núcleo.
    pub fn com(ctx: &Context, ajustes: Ajustes, contas: Contas) -> Self {
        Self {
            ctx: ctx.clone(),
            vistos: ajustes.clone(),
            gravar_em: None,
            tarefas: Tarefas::novas(ctx),
            moldura: Moldura::default(),
            guardar: false,
            depois: Vec::new(),
            contas: Arc::new(contas),
            shells: shells::descobrir(),
            cliente: None,
            sem_nucleo: None,
            ligando: false,
            abas: Abas::default(),
            vivas: BTreeMap::new(),
            fechadas: Vec::new(),
            a_subir: Vec::new(),
            subiu_em: None,
            guardar_abas_em: None,
            pastas: Vec::new(),
            guardar_pastas: false,
            pintor: Pintor::novo(cores::paleta(&ajustes.cores, true)),
            letra: None,
            escuro: None,
            medida: (110, 32),
            vista: Vista::default(),
            grade: false,
            focar_terminal: true,
            com_foco: true,
            olheiro: Olheiro::parado(),
            olheiro_mudou: true,
            olheiro_em: None,
            a_vista_antes: true,
            retrato: Retrato::default(),
            gastos: Gastos::default(),
            uso: Uso::default(),
            lateral: lateral::Lateral::default(),
            tela_uso: uso::Tela::default(),
            tela_conversas: conversas::Tela::default(),
            sabido: ajustes::Sabido::default(),
            #[cfg(target_os = "linux")]
            vigia: vigilia::Vigia::default(),
            bandeja: bandeja::Icone::default(),
            pasta_escolhida: None,
            fechar: false,
            ajustes,
        }
    }

    // ---- o núcleo ----

    /// Liga nos terminais, abrindo o núcleo se preciso.
    pub fn ligar(&mut self) {
        self.ligando = true;
        self.sem_nucleo = None;
        let escuro = self.esta_escuro();
        let (tema, historico) = (cores::paleta(&self.ajustes.cores, escuro), self.ajustes.historico);
        self.escuro = Some((escuro, self.ajustes.cores.clone(), historico));
        self.pintor.vestir(tema.clone());
        let ponta: Ponta<Self> = self.tarefas.ponta();
        let ctx = self.ctx.clone();
        self.tarefas.fazer(
            move || {
                Cliente::ligar(&tema, historico, move |n| match n {
                    // O desenho já mudou na cópia: basta acordar a janela.
                    Noticia::Mudou(_) => ctx.request_repaint(),
                    n => drop(ponta.contar(move |a| a.noticia(n))),
                })
            },
            |a: &mut Self, r| {
                a.ligando = false;
                match r {
                    Ok((c, vivas)) => {
                        a.cliente = Some(c);
                        a.reencontrar(vivas);
                        for f in std::mem::take(&mut a.lateral.ao_ligar) {
                            f(a);
                        }
                    }
                    Err(e) => a.sem_nucleo = Some(e.to_string()),
                }
            },
        );
    }

    fn esta_escuro(&self) -> bool {
        match self.ajustes.tema {
            Escolha::Claro => false,
            Escolha::Escuro => true,
            Escolha::Sistema => sistema::sistema_escuro().or_else(|| self.ctx.system_theme().map(|t| t == egui::Theme::Dark)).unwrap_or(true),
        }
    }

    pub fn nucleo_caiu(&mut self) {
        self.cliente = None;
        self.vivas.clear();
        if !self.fechar {
            self.sem_nucleo = Some("O programa que guarda os terminais fechou de repente.".into());
        }
    }

    // ---- contas ----

    pub fn trocar_contas(&mut self, c: Contas) {
        self.contas = Arc::new(c);
        self.olheiro_mudou = true;
    }

    pub fn mudar_contas(&mut self, f: impl FnOnce(&mut Contas) -> anyhow::Result<()>) -> bool {
        let mut c = (*self.contas).clone();
        let r = f(&mut c);
        // Mesmo com erro no meio, o que já mudou no disco precisa aparecer.
        self.contas = Arc::new(c);
        self.olheiro.contas(self.contas.clone());
        if let Err(e) = &r {
            self.dizer_erro("Não consegui mudar a conta", &format!("{e:#}"));
        }
        r.is_ok()
    }

    pub fn avisar_limites(&mut self) {
        if !self.ajustes.aviso_de_limite || !self.guardar {
            return;
        }
        let mut v = Vec::new();
        for (m, a) in &self.uso.contas {
            for j in &a.janelas {
                let (janela, faixa) = match j.minutos {
                    300 => ("sessão de 5 horas", "five_hour"),
                    10080 => ("semana", "seven_day"),
                    _ => continue,
                };
                let conta = if m.fonte.conta.is_empty() { "__padrao__" } else { &m.fonte.conta };
                if let Some(usado) = j.usado {
                    v.push(limite::Medida { chave: format!("{}:{conta}:{faixa}", m.fonte.programa.id()), ferramenta: m.fonte.programa.nome().into(), conta: m.nome.clone(), janela, usado, zera: j.zera.unwrap_or(0.) });
                }
            }
        }
        for (titulo, texto) in limite::avisar(&v, coletor::agora()) {
            sistema::avisar(&titulo, &texto, "uso");
        }
    }

    pub fn chegou_uso(&mut self, u: Uso) {
        self.uso = u;
        self.avisar_limites();
    }

    pub fn erro_do_uso(&mut self, e: String) {
        self.dizer_erro("Não consegui guardar o uso medido", &e);
    }

    // ---- telas ----

    pub fn nos_terminais(&self) -> bool {
        self.vista == Vista::Terminais
    }

    pub fn ir_para_os_terminais(&mut self) {
        self.vista = Vista::Terminais;
        self.focar_terminal = true;
    }

    pub fn aba_atual(&self) -> Option<u32> {
        self.abas.foco()
    }

    pub fn jeito(&self) -> Jeito {
        Jeito { tamanho: self.ajustes.tamanho_fonte, entrelinha: self.ajustes.entrelinha, espaco: self.ajustes.espaco_letra }
    }

    pub fn cursor(&self) -> FormatoDoCursor {
        match self.ajustes.cursor {
            Cursor::Bar => FormatoDoCursor::Barra,
            Cursor::Block => FormatoDoCursor::Bloco,
            Cursor::Underline => FormatoDoCursor::Sublinhado,
        }
    }

    fn trocar_letra(&mut self) {
        self.letra = Some(self.ajustes.fonte.clone());
        let falta = letra::usar(&self.ctx, &self.ajustes.fonte);
        self.pintor.esquecer(falta);
    }

    fn cuidar_da_aparencia(&mut self) {
        if self.letra.as_ref() != Some(&self.ajustes.fonte) {
            self.trocar_letra();
        }
        let agora = (self.esta_escuro(), self.ajustes.cores.clone(), self.ajustes.historico);
        if self.escuro.as_ref() != Some(&agora) {
            let tema = cores::paleta(&agora.1, agora.0);
            self.pintor.vestir(tema.clone());
            if let Some(c) = &mut self.cliente {
                c.vestir(&tema, agora.2);
            }
            self.escuro = Some(agora);
        }
    }

    fn cuidar_dos_ajustes(&mut self) {
        let agora = Instant::now();
        if self.vistos != self.ajustes {
            self.vistos = self.ajustes.clone();
            self.gravar_em = Some(agora + Duration::from_millis(500));
        }
        for (q, abas) in [(self.gravar_em, false), (self.guardar_abas_em, true)] {
            match q {
                Some(q) if q > agora => self.ctx.request_repaint_after(q - agora),
                Some(_) if abas => self.gravar_abas(),
                Some(_) => self.gravar_ajustes(),
                None => {}
            }
        }
        if std::mem::take(&mut self.guardar_pastas)
            && self.guardar
            && let Err(e) = dados::gravar(&raiz::nossa().join("pastas.json"), &self.pastas)
        {
            self.dizer_erro("Não consegui lembrar a pasta", &format!("{e:#}"));
        }
    }

    fn gravar_ajustes(&mut self) {
        self.gravar_em = None;
        if self.guardar
            && let Err(e) = self.ajustes.gravar()
        {
            self.dizer_erro("Não consegui gravar os ajustes", &format!("{e:#}"));
        }
    }

    /// Conta ao olheiro como as abas estão, de tempos em tempos ou quando algo mudou.
    fn contar_ao_olheiro(&mut self) {
        let a_vista = self.ctx.input(|i| !i.viewport().minimized.unwrap_or(false) && (i.focused || !i.viewport().occluded.unwrap_or(false)));
        let hora = self.olheiro_em.is_none_or(|q| q.elapsed() > Duration::from_millis(900));
        if !self.olheiro_mudou && !hora && a_vista == self.a_vista_antes {
            return;
        }
        let mudou = std::mem::take(&mut self.olheiro_mudou);
        self.olheiro_em = Some(Instant::now());
        self.a_vista_antes = a_vista;
        let abas = self
            .vivas
            .iter()
            .filter_map(|(a, v)| {
                let n = self.abas.notas.get(a)?;
                let mut pastas: Vec<PathBuf> = [v.pasta.as_str(), n.pasta.as_str()].into_iter().filter(|p| !p.is_empty()).map(PathBuf::from).collect();
                pastas.dedup();
                Some(Aberta {
                    viva: AbaViva { aba: *a, conta: n.conta.clone(), pastas, conversa: n.conversa.clone(), aberta: n.aberta, ocupada: v.saiu.is_none() && !v.abrindo && !v.frente.livre, calada: None },
                    saida: v.vista.as_ref().and_then(|v| crate::nucleo::cliente::olhar(v).saida),
                    pid: if v.saiu.is_none() { v.pid } else { 0 },
                })
            })
            .collect();
        self.olheiro.abas(abas, a_vista, self.ajustes.mostrar_recursos);
        if mudou {
            self.olheiro.olhar_ja();
        }
    }

    // ---- pedidos ----

    fn atender(&mut self, p: Pedido) {
        let atual = self.aba_atual();
        match p {
            Pedido::Novo => self.novo_igual(),
            Pedido::NovoEm => novo::abrir(self),
            Pedido::NovoNaPasta(p) => drop(self.abrir(aba::Novo { pasta: p.into(), ..Default::default() }, Onde::Tela)),
            Pedido::NovoNaConta(c) => {
                let pasta = self.pasta_atual();
                self.abrir(aba::Novo { conta: Some(c), pasta, ..Default::default() }, Onde::Tela);
            }
            Pedido::NovoShell(s) => {
                let pasta = self.pasta_atual();
                self.abrir(aba::Novo { shell: s, conta: Some(String::new()), comando: Some(String::new()), pasta, ..Default::default() }, Onde::Tela);
            }
            Pedido::NovoElevado => {
                let pasta = self.pasta_atual();
                self.abrir(aba::Novo { conta: Some(String::new()), comando: Some(String::new()), pasta, elevada: true, ..Default::default() }, Onde::Tela);
            }
            Pedido::Fechar => atual.into_iter().for_each(|a| self.fechar_aba(a)),
            Pedido::Reabrir => self.reabrir_fechada(),
            Pedido::Dividir(r) => match atual {
                Some(a) if self.nos_terminais() => self.dividir(a, r),
                _ => self.novo_igual(),
            },
            Pedido::Ampliar => {
                if let Some(t) = self.abas.telas.get_mut(self.abas.ativa)
                    && (t.ampliado.is_some() || t.abas().len() > 1)
                {
                    t.ampliado = if t.ampliado.is_some() { None } else { Some(t.foco) };
                    self.guardar_abas();
                }
            }
            Pedido::Separar => atual.into_iter().for_each(|a| self.separar(a)),
            Pedido::Igualar => {
                if let Some(t) = self.abas.telas.get_mut(self.abas.ativa) {
                    t.igualar();
                    self.guardar_abas();
                }
            }
            Pedido::Vizinho(r) => {
                if let Some(v) = self.abas.tela().and_then(|t| t.vizinho(t.foco, r)) {
                    self.ir_para_a_aba(v);
                }
            }
            Pedido::Grade => {
                self.vista = Vista::Terminais;
                self.grade = !self.grade && self.vivas.len() > 1;
                self.focar_terminal = true;
            }
            Pedido::Buscar => {
                if let Some(v) = atual.and_then(|a| self.vivas.get_mut(&a)) {
                    self.vista = Vista::Terminais;
                    v.visor.abrir_busca();
                }
            }
            Pedido::Paleta => self.moldura.paleta.abrir(),
            Pedido::Proxima(d) => {
                let ordem = self.ordem_da_lateral();
                if let Some(i) = atual.and_then(|a| ordem.iter().position(|x| *x == a)) {
                    let i = if self.nos_terminais() { (i as i32 + d).rem_euclid(ordem.len() as i32) as usize } else { i };
                    self.ir_para_a_aba(ordem[i]);
                }
            }
            Pedido::Numero(i) => {
                if let Some(a) = self.ordem_da_lateral().get(i).copied() {
                    self.ir_para_a_aba(a);
                }
            }
            Pedido::Aba(a) => self.ir_para_a_aba(a),
            Pedido::ProximaEsperando => self.ir_para_quem_espera(),
            Pedido::Renomear => atual.into_iter().for_each(|a| self.renomear(a)),
            Pedido::Prompt(cima) => {
                if let Some(v) = atual.and_then(|a| self.vivas.get_mut(&a))
                    && let Some(t) = &v.vista
                {
                    v.visor.ir_ao_prompt(&crate::nucleo::cliente::olhar(t).terminal, cima);
                }
            }
            Pedido::Limpar => atual.into_iter().for_each(|a| self.limpar(a)),
            Pedido::Terminais => self.ir_para_os_terminais(),
            Pedido::Conversas => self.vista = if self.vista == Vista::Conversas { Vista::Terminais } else { Vista::Conversas },
            Pedido::Uso => self.vista = if self.vista == Vista::Uso { Vista::Terminais } else { Vista::Uso },
            Pedido::Ajustes => ajustes::abrir(self, ajustes::Secao::Aparencia),
            Pedido::Lateral => self.ajustes.lateral_fechada = !self.ajustes.lateral_fechada,
            Pedido::Maior => self.ajustes.tamanho_fonte = (self.ajustes.tamanho_fonte + 1.).min(28.),
            Pedido::Menor => self.ajustes.tamanho_fonte = (self.ajustes.tamanho_fonte - 1.).max(9.),
            Pedido::Tamanho => self.ajustes.tamanho_fonte = TAMANHO,
            Pedido::AbrirPasta => {
                let p = self.pasta_atual();
                sistema::abrir_caminho(&p);
            }
            Pedido::AbrirNoEditor => {
                let p = self.pasta_atual();
                self.abrir_no_editor(&p.to_string_lossy());
            }
            Pedido::CopiarCaminho => {
                let p = self.pasta_atual();
                self.copiar(&p.to_string_lossy(), "Caminho copiado.");
            }
            Pedido::Teclas => {
                const DE_FORA: &[(&str, &str)] = &[
                    ("Abrir o endereço ou o arquivo", "Ctrl clique"),
                    ("Selecionar em bloco", "Alt arrastar"),
                    ("Selecionar dentro de um programa que usa o rato", "Shift arrastar"),
                    ("Rolar uma página", "Shift PageUp"),
                    ("Ir para um terminal pelo lugar dele", "Alt 1 a 9"),
                    ("Mudar o tamanho da letra", "Ctrl roda"),
                ];
                self.mostrar(Teclas(DE_FORA));
            }
            Pedido::Sobre => self.mostrar(base::moldura::Sobre {
                frase: "Terminais, contas e agentes de código no mesmo tear. O que está rodando continua vivo com a janela fechada.".into(),
                linhas: [("Dados", sistema::curto(&raiz::raiz())), ("Preços", "recorte da tabela do LiteLLM, MIT, Berri AI".into()), ("Uso", "regras do ccusage, MIT, ryoppippi".into())].map(|(a, b)| (a.to_owned(), b)).into(),
            }),
        }
    }

    pub fn pasta_atual(&self) -> PathBuf {
        self.aba_atual().map_or_else(sistema::casa, |a| self.pasta_da_aba(a))
    }

    /// Outro terminal na mesma pasta e conta do atual.
    fn novo_igual(&mut self) {
        let conta = self.aba_atual().and_then(|a| self.nota(a)).map(|n| n.conta.clone());
        let pasta = self.pasta_atual();
        self.abrir(aba::Novo { conta, pasta, ..Default::default() }, Onde::Tela);
    }

    pub fn dividir(&mut self, aba: u32, rumo: Rumo) {
        let Some(n) = self.nota(aba).cloned() else { return };
        let pasta = self.pasta_da_aba(aba);
        // Quem divide costuma querer um shell ao lado do programa, não outro programa.
        self.abrir(aba::Novo { shell: n.shell, conta: Some(n.conta), pasta, comando: Some(String::new()), ..Default::default() }, Onde::Ao(aba, rumo));
    }

    pub fn separar(&mut self, aba: u32) {
        let Some(i) = self.abas.tela_de(aba) else { return };
        if self.abas.telas[i].abas().len() > 1 {
            self.abas.telas[i].tirar(aba);
            self.abas.telas.insert(i + 1, crate::nucleo::mosaico::Tela::nova(aba));
        }
        self.ir_para_a_aba(aba);
    }

    pub fn limpar(&mut self, aba: u32) {
        let livre = self.vivas.get(&aba).is_some_and(|v| v.frente.livre && v.saiu.is_none());
        if !livre {
            return self.dizer(TomDoRecado::Info, "Há um programa rodando. Limpe quando ele terminar.");
        }
        if let Some(c) = &self.cliente {
            c.mandar(&Ida::Limpar { aba });
        }
        if let Some(v) = self.vivas.get_mut(&aba) {
            v.visor.ir_ao_fim();
        }
    }

    pub fn renomear(&mut self, aba: u32) {
        let nome = self.nome_da_aba(aba);
        self.mostrar(base::moldura::Pedir::novo("Dar um nome", "Nome do terminal", "Guardar").texto("Vazio, ele volta a seguir a conversa ou a pasta.").icone(Icone::Editar).valor(nome.clone()).vazio_vale().pronto(move |a: &mut Self, t, _| {
            if let Some(n) = a.abas.notas.get_mut(&aba)
                && t.trim() != nome
            {
                n.apelido = t.trim().chars().take(60).collect();
                a.guardar_abas();
            }
        }));
    }

    pub fn abrir_no_editor(&mut self, pasta: &str) {
        if let Err(e) = crate::nucleo::abrir::abrir(pasta, false, std::path::Path::new(pasta), &self.ajustes.editor) {
            self.dizer(TomDoRecado::Erro, e);
        }
    }

    pub fn ir_para_quem_espera(&mut self) {
        let atual = self.aba_atual();
        let v: Vec<u32> = self.quem_espera();
        // Da que está na tela para a seguinte, em volta.
        let i = atual.and_then(|a| v.iter().position(|x| *x == a)).map_or(0, |i| (i + 1) % v.len().max(1));
        match v.get(i) {
            Some(a) => self.ir_para_a_aba(*a),
            None => self.dizer(TomDoRecado::Info, "Ninguém está esperando você."),
        }
    }

    // ---- fechar ----

    fn rodando(&self) -> usize {
        self.vivas.keys().filter(|a| self.trabalha(**a)).count()
    }

    fn encerrar_tudo(&mut self) {
        self.fechar = true;
        self.gravar_abas();
        if let Some(c) = &self.cliente {
            c.mandar(&Ida::Encerrar);
            // A fila anda numa linha própria: um instante para o pedido sair.
            std::thread::sleep(Duration::from_millis(120));
        }
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn deixar_rodando(&mut self) {
        self.fechar = true;
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn largar(&mut self, ctx: &Context) {
        let soltos: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if soltos.is_empty() || !self.nos_terminais() {
            return;
        }
        let ponto = ctx.input(|i| i.pointer.latest_pos());
        let Some(aba) = ponto.and_then(|p| self.lateral.paineis.iter().find(|(_, r)| r.contains(p)).map(|x| x.0)).or(self.aba_atual()) else { return };
        self.colar_caminhos(aba, &soltos);
    }
}

/// O que fazer com os terminais quando a janela fecha.
struct Fechando {
    quantos: usize,
    lembrar: bool,
}

impl Dialogo<Loom> for Fechando {
    fn ver(&mut self, app: &mut Loom, ctx: &Context) -> bool {
        let c = cores();
        let mut escolha = None;
        let (fechar, saiu) = Janela::nova("fechando", "Fechar o Loom").icone(Icone::Terminal, c.marca).largura(480.).ver(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 10.;
            let t = if self.quantos == 1 { "Há um programa rodando. Ele pode continuar sem a janela, e o Loom o encontra quando abrir de novo.".to_owned() } else { format!("Há {} programas rodando. Eles podem continuar sem a janela, e o Loom os encontra quando abrir de novo.", self.quantos) };
            base::pecas::paragrafo(ui, t, normal(13.5), c.suave);
            if base::pecas::caixa(ui, self.lembrar, "Fazer sempre assim", "Fazer sempre assim").clicked() {
                self.lembrar = !self.lembrar;
            }
            rodape(ui, |ui| {
                if Botao::novo("Deixar rodando").principal().ver(ui).clicked() || base::moldura::entrou(ui) {
                    escolha = Some(AoFechar::Manter);
                }
                if Botao::novo("Encerrar tudo").perigo().ver(ui).clicked() {
                    escolha = Some(AoFechar::Encerrar);
                }
                Botao::novo("Cancelar").leve().ver(ui).clicked()
            })
        });
        if let Some(e) = escolha {
            if self.lembrar {
                app.ajustes.ao_fechar = e;
            }
            if e == AoFechar::Manter { app.deixar_rodando() } else { app.encerrar_tudo() }
            return false;
        }
        !(fechar || saiu)
    }
}

impl ComMoldura for Loom {
    type Pedido = Pedido;
    fn moldura(&mut self) -> &mut Moldura<Self> {
        &mut self.moldura
    }
    fn comandos() -> &'static Comandos<Pedido> {
        &COMANDOS
    }
    fn pedir(&mut self, p: Pedido) {
        self.atender(p);
    }

    fn entradas(&self, _: &str) -> Vec<Entrada<Pedido>> {
        let por = |valor, icone, nome: String, detalhe: String| Entrada { valor, icone, nome, detalhe, atalho: String::new() };
        let atual = self.aba_atual();
        let mut v: Vec<Entrada<Pedido>> = self.ordem_da_lateral().into_iter().filter(|a| Some(*a) != atual || !self.nos_terminais()).map(|a| por(Pedido::Aba(a), Icone::Terminal, self.nome_da_aba(a), self.o_que_faz(a).0)).collect();
        v.extend(COMANDOS.entradas(|p| !matches!(p, Pedido::Paleta | Pedido::Numero(_)) && (atual.is_some() || !matches!(p, Pedido::Fechar | Pedido::Dividir(_) | Pedido::Ampliar | Pedido::Separar | Pedido::Igualar | Pedido::Vizinho(_) | Pedido::Buscar | Pedido::Renomear | Pedido::Limpar | Pedido::Prompt(_) | Pedido::Proxima(_)))));
        for c in &self.contas.lista {
            v.push(por(Pedido::NovoNaConta(c.id.clone()), Icone::Pessoa, format!("Novo terminal com {}", c.nome), self.contas.da_conta(c).map_or(String::new(), |f| f.nome.clone())));
        }
        for s in &self.shells {
            v.push(por(Pedido::NovoShell(s.id.clone()), Icone::Terminal, format!("Novo terminal só com {}", s.nome), "sem abrir programa".into()));
        }
        v.push(por(Pedido::NovoElevado, Icone::Cadeado, "Novo terminal como administrador".into(), String::new()));
        for p in &self.pastas {
            v.push(por(Pedido::NovoNaPasta(p.clone()), Icone::Pasta, format!("Novo terminal em {}", crate::nucleo::conversas::projeto(p)), sistema::curto(std::path::Path::new(p))));
        }
        v
    }
}

impl Programa for Loom {
    fn tema(&self) -> Escolha {
        self.ajustes.tema
    }
    fn zoom(&self) -> f32 {
        self.ajustes.zoom
    }

    fn recado(&mut self, _: &Context, comando: &str) {
        if let Some(a) = comando.strip_prefix("aba ").and_then(|a| u32::from_str_radix(a, 16).ok()) {
            self.ir_para_a_aba(a);
        } else if let Some(p) = comando.strip_prefix("abrir ") {
            let p = PathBuf::from(p);
            // Ao abrir o programa com uma pasta, o núcleo ainda está chegando.
            let f = move |a: &mut Self| {
                a.abrir(aba::Novo { pasta: p, ..Default::default() }, Onde::Tela);
            };
            if self.cliente.is_some() { f(self) } else { self.lateral.ao_ligar.push(Box::new(f)) }
        } else if comando == "novo" {
            let f = |a: &mut Self| a.novo_igual();
            if self.cliente.is_some() { f(self) } else { self.lateral.ao_ligar.push(Box::new(f)) }
        } else if comando == "uso" {
            self.vista = Vista::Uso;
        } else if comando == "sair" {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn antes(&mut self, ctx: &Context) {
        for v in self.tarefas.voltas() {
            v(self);
        }
        self.com_foco = ctx.input(|i| i.focused);
        self.cuidar_da_aparencia();
        self.subir_as_que_faltam();
        self.digitar_o_combinado();
        self.ver_teclas(ctx);
        self.largar(ctx);
        // Ctrl e a roda mudam a letra do terminal, e não a tela toda.
        if self.nos_terminais() {
            let d = ctx.input(|i| i.events.iter().map(|e| if let egui::Event::MouseWheel { delta, modifiers, .. } = e && modifiers.command { delta.y } else { 0. }).sum::<f32>());
            if d != 0. {
                self.ajustes.tamanho_fonte = (self.ajustes.tamanho_fonte + d.signum()).clamp(9., 28.);
            }
        }
        self.cuidar_dos_ajustes();
        self.contar_ao_olheiro();
        self.pedir_periodo();
        #[cfg(target_os = "linux")]
        self.cuidar_do_vigilia();
        self.cuidar_da_bandeja();
    }

    fn tela(&mut self, ui: &mut Ui) {
        let mut corte = Corte(ui.max_rect().shrink(8.));
        let largura = if self.ajustes.lateral_fechada { lateral::TRILHO } else { self.ajustes.largura_lateral.min(corte.0.width() * 0.45) };
        let l = corte.esquerda(largura, 8.);
        if !self.ajustes.lateral_fechada {
            let vao = Rect::from_min_max(pos2(l.right(), l.top()), pos2(corte.0.left(), l.bottom()));
            divisoria(ui, "lateral", vao, &mut self.ajustes.largura_lateral, 200.0..=520., 276., false);
        }
        self.ver_lateral(ui, l);
        self.lateral.paineis.clear();
        match self.vista {
            Vista::Terminais => self.ver_terminais(ui, corte.0),
            Vista::Conversas => self.ver_conversas(ui, corte.0),
            Vista::Uso => self.ver_uso(ui, corte.0),
        }
        for f in std::mem::take(&mut self.depois) {
            f(self);
        }
        let ctx = ui.ctx().clone();
        self.ver_moldura(&ctx);
    }

    fn pode_fechar(&mut self, _: &Context) -> bool {
        if self.fechar || self.cliente.is_none() {
            return true;
        }
        match (self.ajustes.ao_fechar, self.rodando()) {
            (AoFechar::Encerrar, _) => {
                self.encerrar_tudo();
                false
            }
            (AoFechar::Manter, _) => true,
            // Sem nada rodando, encerra: as abas voltam com o texto na próxima vez.
            (AoFechar::Perguntar, 0) => {
                self.encerrar_tudo();
                false
            }
            (AoFechar::Perguntar, quantos) => {
                if self.livre() {
                    self.mostrar(Fechando { quantos, lembrar: false });
                }
                false
            }
        }
    }

    fn fim(&mut self) {
        self.gravar_abas();
        self.gravar_ajustes();
        std::thread::sleep(Duration::from_millis(60));
    }
}

/// Uma pergunta simples, para as telas.
pub fn perguntar(titulo: &str, texto: String, botao: &str, sim: impl FnOnce(&mut Loom, bool) + 'static) -> Pergunta<Loom> {
    Pergunta::nova(titulo, texto, botao).perigo().sim(sim)
}
