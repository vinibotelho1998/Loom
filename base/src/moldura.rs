//! O que toda janela principal tem: comandos com tecla, paleta, recados com ação e diálogos.
//!
//! O app guarda uma `Moldura` e diz, em `ComMoldura`, quais são os comandos dele. No fim de `antes`
//! chama `ver_teclas`, e no fim de `tela` chama `ver_moldura`.
use crate::{
    icones::Icone,
    pecas::{self, Botao, Campo, Entrada, Janela, Paleta, Recados, TomDoRecado, caixa, opcao, paragrafo, paragrafo_copiavel, rodape},
    sistema,
    tema::{cores, mono, normal, titulo},
    texto::t as fala,
};
use egui::{Align, Context, Key, KeyboardShortcut, Layout, Modifiers, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use std::collections::HashMap;

/// Uma janela por cima das telas. `ver` devolve falso quando ela acabou.
pub trait Dialogo<A> {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool;
}

pub const C: Modifiers = Modifiers::COMMAND;
pub const CS: Modifiers = Modifiers { alt: false, ctrl: false, shift: true, mac_cmd: false, command: true };
pub const CA: Modifiers = Modifiers { alt: true, ctrl: false, shift: false, mac_cmd: false, command: true };
pub const N: Modifiers = Modifiers::NONE;

pub type Comando<P> = (Option<(Modifiers, Key)>, P, Icone, &'static str);

/// Tecla, pedido, desenho e nome. A mesma lista serve às teclas, à paleta e à janela de atalhos.
pub struct Comandos<P> {
    pub lista: Vec<Comando<P>>,
    teclas: Vec<String>,
    ordem: Vec<usize>,
}

impl<P: PartialEq + Clone> Comandos<P> {
    /// Estes ficam para quem tem o foco: a tecla deles também vale dentro de um campo de texto,
    /// onde quer dizer outra coisa. Quem os atende usa [`Comandos::da_tecla`].
    pub fn com_reservados(mut self, quais: impl Fn(&P) -> bool) -> Self {
        self.ordem.retain(|i| !quais(&self.lista[*i].1));
        self
    }
    /// O pedido desta combinação, reservado ou não.
    pub fn da_tecla(&self, m: Modifiers, k: Key) -> Option<&P> {
        self.lista.iter().find(|(t, ..)| t.is_some_and(|(tm, tk)| tk == k && tm.shift == m.shift && tm.alt == m.alt && (tm.command || tm.ctrl) == (m.command || m.ctrl))).map(|c| &c.1)
    }
    pub fn novos(lista: Vec<Comando<P>>) -> Self {
        let teclas = lista.iter().map(|(t, ..)| t.map(|(m, k)| nome_da_tecla(m, k)).unwrap_or_default()).collect();
        // As combinações com mais teclas primeiro, para Ctrl+Shift não cair no Ctrl sozinho.
        let mut ordem: Vec<usize> = (0..lista.len()).filter(|i| lista[*i].0.is_some()).collect();
        ordem.sort_by_key(|i| lista[*i].0.map_or(0, |(m, _)| -(i32::from(m.shift) + i32::from(m.alt))));
        Self { lista, teclas, ordem }
    }
    /// O nome da tecla deste pedido, ou nada.
    pub fn tecla(&self, p: &P) -> &str {
        self.lista.iter().position(|(_, q, ..)| q == p).map_or("", |i| self.teclas[i].as_str())
    }
    pub fn apertado(&self, ctx: &Context) -> Option<P> {
        let i = ctx.input_mut(|i| self.ordem.iter().copied().find(|n| self.lista[*n].0.is_some_and(|(m, k)| i.consume_shortcut(&KeyboardShortcut::new(m, k)))))?;
        Some(self.lista[i].1.clone())
    }
    /// Nome e tecla de cada um, sem repetir.
    pub fn nomes(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = Vec::new();
        for (i, (_, _, _, nome)) in self.lista.iter().enumerate() {
            let t = &self.teclas[i];
            let repete = v.iter().any(|u| u.0 == *nome);
            match v.last_mut() {
                _ if t.is_empty() => {}
                // Ctrl+1 até Ctrl+9 viram uma linha só.
                Some(u) if u.0 == *nome => {
                    let algarismo = |t: &str| t.rsplit('+').next().filter(|k| k.len() == 1).and_then(|k| k.chars().next()).filter(char::is_ascii_digit);
                    let primeira = u.1.split(" a ").next().unwrap_or_default().to_owned();
                    if let (Some(d), Some(_)) = (algarismo(t), algarismo(&primeira)) {
                        u.1 = format!("{primeira} a {d}");
                    }
                }
                // Quando o mesmo comando tem outra tecla, vale mostrar a primeira.
                _ if repete => {}
                _ => v.push(((*nome).to_owned(), t.clone())),
            }
        }
        v
    }
    /// Os comandos que passam no filtro, prontos para a paleta.
    pub fn entradas(&self, serve: impl Fn(&P) -> bool) -> Vec<Entrada<P>> {
        let mut v: Vec<Entrada<P>> = Vec::new();
        for (i, (_, p, icone, nome)) in self.lista.iter().enumerate() {
            if serve(p) && !v.iter().any(|e| e.valor == *p) {
                v.push(Entrada { valor: p.clone(), icone: *icone, nome: (*nome).to_owned(), detalhe: String::new(), atalho: self.teclas[i].clone() });
            }
        }
        v
    }
}

pub fn nome_da_tecla(m: Modifiers, k: Key) -> String {
    let k = match k {
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::Comma => ",",
        Key::Slash => "/",
        Key::Equals => "=",
        Key::Minus => "-",
        Key::Enter => "Enter",
        Key::Delete => "Del",
        Key::Space => fala("Espaço", "Space"),
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Period => ".",
        Key::PageUp => "PgUp",
        Key::PageDown => "PgDn",
        k => k.symbol_or_name(),
    };
    format!("{}{}{}{k}", if m.command || m.ctrl { "Ctrl+" } else { "" }, if m.alt { "Alt+" } else { "" }, if m.shift { "Shift+" } else { "" })
}

type Acao<A> = Box<dyn FnOnce(&mut A)>;

pub struct Moldura<A> {
    pub dialogos: Vec<Box<dyn Dialogo<A>>>,
    pub recados: Recados,
    pub paleta: Paleta,
    acoes: HashMap<u64, Acao<A>>,
    proxima: u64,
}

impl<A> Default for Moldura<A> {
    fn default() -> Self {
        Self { dialogos: Vec::new(), recados: Recados::default(), paleta: Paleta::default(), acoes: HashMap::new(), proxima: 0 }
    }
}

pub trait ComMoldura: Sized + 'static {
    type Pedido: Clone + PartialEq + 'static;
    fn moldura(&mut self) -> &mut Moldura<Self>;
    fn comandos() -> &'static Comandos<Self::Pedido>;
    fn pedir(&mut self, p: Self::Pedido);
    /// O que a paleta oferece para o que está escrito.
    fn entradas(&self, texto: &str) -> Vec<Entrada<Self::Pedido>>;

    fn dizer(&mut self, tom: TomDoRecado, texto: impl Into<String>) {
        self.moldura().recados.dizer(tom, texto);
    }
    fn dizer_com(&mut self, tom: TomDoRecado, texto: impl Into<String>, nome: &str, acao: impl FnOnce(&mut Self) + 'static) {
        let m = self.moldura();
        m.proxima += 1;
        m.acoes.insert(m.proxima, Box::new(acao));
        let n = m.proxima;
        m.recados.com_acao(tom, texto, Some((nome, n)));
    }
    /// Um erro curto vai no recado. O comprido abre numa janela, por um botão.
    fn dizer_erro(&mut self, titulo: &str, erro: &str) {
        let inteiro = erro.trim().to_owned();
        let resumo: String = inteiro.lines().next().unwrap_or_default().chars().take(180).collect();
        let t = if titulo.is_empty() { resumo.clone() } else { format!("{titulo}: {resumo}") };
        if inteiro == resumo {
            return self.dizer(TomDoRecado::Erro, t);
        }
        let titulo = if titulo.is_empty() { fala("O que aconteceu", "What happened").to_owned() } else { titulo.to_owned() };
        self.dizer_com(TomDoRecado::Erro, t, fala("Detalhes", "Details"), move |a| a.mostrar(Texto::novo(titulo, inteiro)));
    }
    /// Copia e conta que copiou. Quando a área de transferência não responde, conta isso.
    fn copiar(&mut self, texto: &str, frase: &str) {
        match crate::sistema::copiar_texto(texto) {
            Ok(()) if frase.is_empty() => {}
            Ok(()) => self.dizer(TomDoRecado::Certo, frase),
            Err(e) => self.dizer_erro(fala("Não consegui copiar", "Could not copy"), &format!("{e:#}")),
        }
    }
    fn mostrar(&mut self, d: impl Dialogo<Self> + 'static) {
        self.moldura().dialogos.push(Box::new(d));
    }
    fn livre(&mut self) -> bool {
        let m = self.moldura();
        m.dialogos.is_empty() && !m.paleta.aberta
    }

    fn ver_teclas(&mut self, ctx: &Context) {
        if self.livre()
            && let Some(p) = Self::comandos().apertado(ctx)
        {
            self.pedir(p);
        }
    }

    fn ver_moldura(&mut self, ctx: &Context) {
        // Só a janela de cima responde, mas as de baixo continuam à vista.
        let abertas = std::mem::take(&mut self.moldura().dialogos);
        let mut ficam = Vec::with_capacity(abertas.len());
        for mut d in abertas {
            if d.ver(self, ctx) {
                ficam.push(d);
            }
        }
        ficam.append(&mut self.moldura().dialogos);
        self.moldura().dialogos = ficam;
        let mut paleta = std::mem::take(&mut self.moldura().paleta);
        let escolha = if paleta.aberta { paleta.ver(ctx, fala("O que você quer fazer?", "What do you want to do?"), |t| self.entradas(t)) } else { None };
        self.moldura().paleta = paleta;
        if let Some(p) = escolha {
            self.pedir(p);
        }
        let m = self.moldura();
        if let Some(n) = m.recados.ver(ctx)
            && let Some(f) = m.acoes.remove(&n)
        {
            f(self);
        }
    }
}

type Sim<A> = Box<dyn FnOnce(&mut A, bool)>;

/// Sim ou não, com uma caixa opcional.
pub struct Pergunta<A> {
    titulo: String,
    texto: String,
    botao: String,
    itens: Vec<String>,
    perigo: bool,
    caixa: Option<(String, bool)>,
    /// Pede para digitar isto antes de liberar o botão.
    digitar: Option<(String, String)>,
    sim: Option<Sim<A>>,
}

impl<A> Pergunta<A> {
    pub fn nova(titulo: impl Into<String>, texto: impl Into<String>, botao: impl Into<String>) -> Self {
        Self { titulo: titulo.into(), texto: texto.into(), botao: botao.into(), itens: vec![], perigo: false, caixa: None, digitar: None, sim: None }
    }
    pub fn perigo(mut self) -> Self {
        self.perigo = true;
        self
    }
    pub fn itens(mut self, itens: impl IntoIterator<Item = String>) -> Self {
        self.itens = itens.into_iter().collect();
        self
    }
    pub fn caixa(mut self, texto: impl Into<String>, valor: bool) -> Self {
        self.caixa = Some((texto.into(), valor));
        self
    }
    pub fn digitar(mut self, nome: impl Into<String>) -> Self {
        self.digitar = Some((nome.into(), String::new()));
        self
    }
    /// Recebe o valor da caixa, ou falso se não houver.
    pub fn sim(mut self, f: impl FnOnce(&mut A, bool) + 'static) -> Self {
        self.sim = Some(Box::new(f));
        self
    }
}

pub fn entrou(ui: &Ui) -> bool {
    ui.input(|i| i.key_pressed(Key::Enter))
}

impl<A> Dialogo<A> for Pergunta<A> {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let tom = if self.perigo { c.ruim } else { c.marca };
        let (fechar, foi) = Janela::nova("pergunta", self.titulo.as_str()).icone(if self.perigo { Icone::Alerta } else { Icone::Duvida }, tom).largura(480.).ver(ctx, |ui| {
            if !self.texto.is_empty() {
                paragrafo(ui, self.texto.as_str(), normal(13.5), c.suave);
            }
            if !self.itens.is_empty() {
                egui::Frame::new().fill(c.realce).corner_radius(10).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.;
                    for i in self.itens.iter().take(12) {
                        pecas::linha(ui, i.as_str(), mono(12.), c.texto);
                    }
                    if self.itens.len() > 12 {
                        pecas::linha(ui, format!("{} {}", fala("e mais", "and more:"), self.itens.len() - 12), normal(12.5), c.suave);
                    }
                });
            }
            if let Some((texto, valor)) = &mut self.caixa {
                ui.add_space(2.);
                if caixa(ui, *valor, texto, "").clicked() {
                    *valor = !*valor;
                }
            }
            let mut pode = true;
            if let Some((nome, escrito)) = &mut self.digitar {
                ui.add_space(4.);
                paragrafo(ui, format!("{} {nome}", fala("Para confirmar, digite", "To confirm, type")), normal(13.), c.texto);
                Campo::novo(escrito, nome.as_str()).com_foco().ver(ui);
                pode = escrito.trim() == nome.as_str();
            }
            rodape(ui, |ui| {
                let b = Botao::novo(self.botao.as_str()).ligado(pode);
                let sim = if self.perigo { b.perigo() } else { b.principal() }.ver(ui).clicked() || pode && entrou(ui);
                let nao = Botao::novo(fala("Cancelar", "Cancel")).ver(ui).clicked();
                (sim, nao)
            })
        });
        if foi.0
            && let Some(f) = self.sim.take()
        {
            f(app, self.caixa.as_ref().is_some_and(|c| c.1));
        }
        !(fechar || foi.0 || foi.1)
    }
}

type Pronto<A> = Box<dyn FnOnce(&mut A, String, bool)>;

/// Pede uma linha, com conferência enquanto a pessoa escreve.
pub struct Pedir<A> {
    titulo: String,
    texto: String,
    icone: Icone,
    rotulo: String,
    segredo: bool,
    valor: String,
    botao: String,
    caixa: Option<(String, bool)>,
    vazio_vale: bool,
    conferir: Box<dyn Fn(&str) -> Option<String>>,
    pronto: Option<Pronto<A>>,
}

impl<A> Pedir<A> {
    pub fn novo(titulo: impl Into<String>, rotulo: impl Into<String>, botao: impl Into<String>) -> Self {
        Self {
            titulo: titulo.into(),
            texto: String::new(),
            icone: Icone::Editar,
            rotulo: rotulo.into(),
            segredo: false,
            valor: String::new(),
            botao: botao.into(),
            caixa: None,
            vazio_vale: false,
            conferir: Box::new(|_| None),
            pronto: None,
        }
    }
    pub fn texto(mut self, t: impl Into<String>) -> Self {
        self.texto = t.into();
        self
    }
    pub fn icone(mut self, i: Icone) -> Self {
        self.icone = i;
        self
    }
    pub fn valor(mut self, t: impl Into<String>) -> Self {
        self.valor = t.into();
        self
    }
    pub fn caixa(mut self, t: impl Into<String>, valor: bool) -> Self {
        self.caixa = Some((t.into(), valor));
        self
    }
    /// Esconde o que se escreve.
    pub fn segredo(mut self) -> Self {
        self.segredo = true;
        self
    }
    pub fn vazio_vale(mut self) -> Self {
        self.vazio_vale = true;
        self
    }
    /// Devolve o que está errado, ou None.
    pub fn conferir(mut self, f: impl Fn(&str) -> Option<String> + 'static) -> Self {
        self.conferir = Box::new(f);
        self
    }
    pub fn pronto(mut self, f: impl FnOnce(&mut A, String, bool) + 'static) -> Self {
        self.pronto = Some(Box::new(f));
        self
    }
}

impl<A> Dialogo<A> for Pedir<A> {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let (fechar, foi) = Janela::nova("pedir", self.titulo.as_str()).icone(self.icone, c.marca).largura(460.).ver(ctx, |ui| {
            if !self.texto.is_empty() {
                paragrafo(ui, self.texto.as_str(), normal(13.5), c.suave);
                ui.add_space(2.);
            }
            let limpo = self.valor.trim().to_owned();
            let erro = if limpo.is_empty() { None } else { (self.conferir)(&limpo) };
            Campo::novo(&mut self.valor, self.rotulo.as_str()).senha(self.segredo).com_foco().erro(erro.is_some()).ver(ui);
            if let Some(e) = &erro {
                paragrafo(ui, e.as_str(), normal(12.5), c.ruim.texto);
            }
            if let Some((texto, valor)) = &mut self.caixa {
                ui.add_space(2.);
                if caixa(ui, *valor, texto, "").clicked() {
                    *valor = !*valor;
                }
            }
            let pode = erro.is_none() && (self.vazio_vale || !limpo.is_empty());
            rodape(ui, |ui| {
                let sim = Botao::novo(self.botao.as_str()).principal().ligado(pode).ver(ui).clicked() || pode && entrou(ui);
                (sim, Botao::novo(fala("Cancelar", "Cancel")).ver(ui).clicked())
            })
        });
        if foi.0
            && let Some(f) = self.pronto.take()
        {
            f(app, self.valor.trim().to_owned(), self.caixa.as_ref().is_some_and(|c| c.1));
        }
        !(fechar || foi.0 || foi.1)
    }
}

type Escolhido<A> = Box<dyn FnOnce(&mut A, usize)>;

/// Uma entre poucas saídas, cada uma com explicação.
pub struct Escolher<A> {
    titulo: String,
    texto: String,
    opcoes: Vec<(String, String)>,
    atual: usize,
    icone: Icone,
    botao: String,
    pronto: Option<Escolhido<A>>,
}

impl<A> Escolher<A> {
    pub fn novo(titulo: impl Into<String>, texto: impl Into<String>, opcoes: &[(&str, &str)], botao: impl Into<String>, pronto: impl FnOnce(&mut A, usize) + 'static) -> Self {
        let opcoes = opcoes.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
        Self { titulo: titulo.into(), texto: texto.into(), opcoes, atual: 0, icone: Icone::Duvida, botao: botao.into(), pronto: Some(Box::new(pronto)) }
    }
    pub fn icone(mut self, i: Icone) -> Self {
        self.icone = i;
        self
    }
    pub fn escolhida(mut self, i: usize) -> Self {
        self.atual = i;
        self
    }
}

impl<A> Dialogo<A> for Escolher<A> {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let (fechar, foi) = Janela::nova("escolher", self.titulo.as_str()).icone(self.icone, c.marca).largura(500.).ver(ctx, |ui| {
            paragrafo(ui, self.texto.as_str(), normal(13.5), c.suave);
            ui.add_space(4.);
            for (i, (nome, texto)) in self.opcoes.iter().enumerate() {
                if opcao(ui, self.atual == i, nome, texto).clicked() {
                    self.atual = i;
                }
            }
            rodape(ui, |ui| {
                let sim = Botao::novo(self.botao.as_str()).principal().ver(ui).clicked() || entrou(ui);
                (sim, Botao::novo(fala("Cancelar", "Cancel")).ver(ui).clicked())
            })
        });
        if foi.0
            && let Some(f) = self.pronto.take()
        {
            f(app, self.atual);
        }
        !(fechar || foi.0 || foi.1)
    }
}

/// Um texto comprido para ler e copiar, como um erro inteiro.
pub struct Texto {
    titulo: String,
    texto: String,
}

impl Texto {
    pub fn novo(titulo: impl Into<String>, texto: impl Into<String>) -> Self {
        Self { titulo: titulo.into(), texto: texto.into() }
    }
}

impl<A: ComMoldura> Dialogo<A> for Texto {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let (fechar, foi) = Janela::nova("texto", self.titulo.as_str()).icone(Icone::Terminal, c.neutro).largura(680.).ver(ctx, |ui| {
            egui::Frame::new().fill(c.realce).corner_radius(10).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| paragrafo_copiavel(ui, self.texto.as_str(), mono(12.), c.texto));
            });
            rodape(ui, |ui| {
                let ok = Botao::novo(fala("Fechar", "Close")).principal().ver(ui).clicked();
                if Botao::novo(fala("Copiar", "Copy")).icone(Icone::Copiar).ver(ui).clicked() {
                    ui.ctx().copy_text(self.texto.clone());
                    app.dizer(TomDoRecado::Certo, fala("Texto copiado", "Text copied"));
                }
                ok
            })
        });
        !(fechar || foi)
    }
}

/// Todas as teclas do app, e as que não são de comando nenhum.
pub struct Teclas(pub &'static [(&'static str, &'static str)]);

impl<A: ComMoldura> Dialogo<A> for Teclas {
    fn ver(&mut self, _: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let (fechar, ()) = Janela::nova("teclas", fala("Atalhos do teclado", "Keyboard shortcuts")).icone(Icone::Teclado, c.marca).largura(760.).altura(560.).ver(ctx, |ui| {
            let mut v = A::comandos().nomes();
            v.extend(self.0.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())));
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let meio = v.len().div_ceil(2).max(1);
                let largura = (ui.available_width() - 34.) / 2.;
                let (tudo, _) = ui.allocate_exact_size(vec2(ui.available_width(), meio as f32 * 33.), Sense::hover());
                for (i, (nome, t)) in v.iter().enumerate() {
                    let r = Rect::from_min_size(tudo.min + vec2((i / meio) as f32 * (largura + 24.), (i % meio) as f32 * 33.), vec2(largura, 33.));
                    ui.painter().hline(r.x_range(), r.bottom(), egui::Stroke::new(1., c.linha));
                    let mut u = ui.new_child(UiBuilder::new().max_rect(r).layout(Layout::right_to_left(Align::Center)));
                    pecas::tecla(&mut u, t);
                    let livre = Rect::from_min_max(r.min, pos2(u.min_rect().left() - 8., r.bottom()));
                    pecas::escrever(ui.painter(), livre, nome, normal(13.5), c.texto);
                }
            });
        });
        !fechar
    }
}

/// O ícone do app, dentro da janela.
pub fn simbolo(ui: &Ui, onde: Rect) {
    let id = egui::Id::unique("simbolo do app");
    let guardada = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
    let t = guardada.or_else(|| {
        let i = image::load_from_memory(sistema::app().icone).ok()?.to_rgba8();
        let img = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw());
        let t = ui.ctx().load_texture("simbolo", img, egui::TextureOptions::LINEAR);
        ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        Some(t)
    });
    if let Some(t) = t {
        ui.painter().image(t.id(), onde, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), egui::Color32::WHITE);
    }
}

/// O que é o app, a versão e onde ficam as coisas dele.
pub struct Sobre {
    pub frase: String,
    pub linhas: Vec<(String, String)>,
}

impl<A: ComMoldura> Dialogo<A> for Sobre {
    fn ver(&mut self, app: &mut A, ctx: &Context) -> bool {
        let c = cores();
        let nome = sistema::app().nome;
        let versao = format!("{nome} {}", sistema::app().versao);
        let (fechar, fim) = Janela::nova("sobre", format!("{} {nome}", fala("Sobre o", "About"))).largura(460.).ver(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.), Sense::hover());
            simbolo(ui, Rect::from_min_size(r.min, vec2(84., 84.)));
            let livre = Rect::from_min_max(pos2(r.left() + 102., r.top() + 12.), r.max);
            pecas::escrever(ui.painter(), livre.with_max_y(livre.top() + 30.), &versao, titulo(20.), c.texto);
            ui.scope_builder(UiBuilder::new().max_rect(livre.with_min_y(livre.top() + 32.)), |ui| paragrafo(ui, self.frase.as_str(), normal(13.), c.suave));
            ui.add_space(8.);
            for (nome, valor) in &self.linhas {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.;
                    let (r, _) = ui.allocate_exact_size(vec2(96., 20.), Sense::hover());
                    pecas::escrever(ui.painter(), r, nome, normal(12.5), c.apagado);
                    paragrafo_copiavel(ui, valor.as_str(), mono(12.), c.texto);
                });
            }
            rodape(ui, |ui| {
                let fim = Botao::novo(fala("Fechar", "Close")).principal().ver(ui).clicked();
                if Botao::novo(fala("Copiar", "Copy")).icone(Icone::Copiar).ver(ui).clicked() {
                    let mut t = versao.clone();
                    for (n, v) in &self.linhas {
                        t.push_str(&format!("\n{n}: {v}"));
                    }
                    ui.ctx().copy_text(t);
                    app.dizer(TomDoRecado::Certo, fala("Copiado", "Copied"));
                }
                fim
            })
        });
        !(fechar || fim)
    }
}
