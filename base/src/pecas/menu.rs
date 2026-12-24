use super::cortado;
use crate::{
    cor::com_alfa,
    icones::{self, Icone},
    tema::{cores, forte, normal, raio_do_item, raio_do_menu},
};
use egui::{
    Color32, CornerRadius, Frame, Id, Margin, Popup, PopupAnchor, PopupCloseBehavior, Pos2, Rect, RectAlign, Response, Sense, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, containers::menu::SubMenu, pos2, vec2,
};
use std::borrow::Cow;

fn moldura() -> Frame {
    let c = cores();
    Frame::new()
        .fill(c.flutuante)
        .stroke(Stroke::new(1., c.linha))
        .corner_radius(CornerRadius::same(raio_do_menu()))
        .shadow(c.sombra_alta())
        .inner_margin(Margin::same(6))
}

/// Uma linha de menu.
#[must_use = "o item só aparece quando entra num menu"]
pub struct Item<'a> {
    icone: Option<Icone>,
    texto: Cow<'a, str>,
    detalhe: Cow<'a, str>,
    atalho: &'a str,
    perigo: bool,
    marcado: Option<bool>,
    motivo: Option<Cow<'a, str>>,
}

impl<'a> Item<'a> {
    pub fn novo(icone: impl Into<Option<Icone>>, texto: impl Into<Cow<'a, str>>) -> Self {
        Self { icone: icone.into(), texto: texto.into(), detalhe: Cow::Borrowed(""), atalho: "", perigo: false, marcado: None, motivo: None }
    }
    /// Texto apagado no fim da linha.
    pub fn detalhe(mut self, texto: impl Into<Cow<'a, str>>) -> Self {
        self.detalhe = texto.into();
        self
    }
    pub fn atalho(mut self, teclas: &'a str) -> Self {
        self.atalho = teclas;
        self
    }
    pub fn perigo(mut self) -> Self {
        self.perigo = true;
        self
    }
    /// Mostra o sinal de escolhido.
    pub fn marcado(mut self, marcado: bool) -> Self {
        self.marcado = Some(marcado);
        self
    }
    /// Desliga e explica o motivo na dica.
    pub fn desligado_se(mut self, motivo: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.motivo = motivo.map(Into::into);
        self
    }
}

pub struct Menu<'u> {
    pub ui: &'u mut Ui,
}

impl Menu<'_> {
    /// Um item simples. Devolve verdade quando a pessoa escolhe.
    pub fn item(&mut self, icone: impl Into<Option<Icone>>, texto: &str) -> bool {
        self.com(Item::novo(icone, texto))
    }

    pub fn com(&mut self, item: Item<'_>) -> bool {
        let resp = self.linha(&item, false);
        let escolhido = item.motivo.is_none() && resp.clicked();
        if let Some(m) = item.motivo {
            resp.on_hover_text(m.as_ref());
        }
        if escolhido {
            self.ui.close();
        }
        escolhido
    }

    fn linha(&mut self, item: &Item<'_>, sub: bool) -> Response {
        let c = cores();
        let ui = &mut *self.ui;
        let ligado = item.motivo.is_none() && ui.is_enabled();
        let fim = if item.atalho.is_empty() { item.detalhe.as_ref() } else { item.atalho };
        let fim = (!fim.is_empty()).then(|| cortado(ui.painter(), fim, normal(12.), Color32::PLACEHOLDER, 170.));
        // Num menu com ícones, o item sem ícone começa na mesma coluna dos outros.
        let coluna = ui.scope_id().with("coluna de ícones");
        let antes = if item.icone.is_some() || item.marcado.is_some() {
            ui.data_mut(|d| d.insert_temp(coluna, true));
            26.
        } else if ui.data(|d| d.get_temp(coluna)).unwrap_or(false) {
            26.
        } else {
            0.
        };
        let depois = fim.as_ref().map_or(0., |g| g.size().x + 22.) + if sub { 20. } else { 0. };
        let texto = cortado(ui.painter(), &item.texto, normal(13.5), Color32::PLACEHOLDER, 340.);
        let natural = 20. + antes + texto.size().x + depois;
        let largura = if ui.is_sizing_pass() { natural } else { natural.min(ui.available_width()).max(ui.available_width()) };
        let (onde, resp) = ui.allocate_exact_size(vec2(largura.max(120.), 30.), if ligado { Sense::click() } else { Sense::hover() });
        resp.widget_info(|| match item.marcado {
            Some(m) => WidgetInfo::selected(Role::MenuItemRadio, ligado, m, item.texto.as_ref()),
            None => WidgetInfo::labeled(Role::MenuItem, ligado, item.texto.as_ref()),
        });
        let aberto = sub && SubMenu::id_from_widget_id(resp.id) == ui.scope_id();
        let aceso = ligado && (resp.hovered() || resp.has_focus() || aberto);
        let p = ui.painter();
        if aceso {
            p.rect_filled(onde, raio_do_item(), if item.perigo { c.ruim.fundo } else { c.realce });
        }
        let forca = if ligado { 1. } else { 0.42 };
        let cor = com_alfa(if item.perigo { c.ruim.texto } else { c.texto }, forca);
        let mut x = onde.left() + 10.;
        let desenho = match item.marcado {
            Some(true) => Some(Icone::Certo),
            Some(false) => item.icone,
            None => item.icone,
        };
        if let Some(i) = desenho {
            let tom = if item.marcado == Some(true) { c.marca.texto } else if item.perigo { c.ruim.texto } else { c.suave };
            icones::pintar(p, Rect::from_min_size(pos2(x, onde.top()), vec2(16., onde.height())), i, 16., com_alfa(tom, forca));
        }
        x += antes;
        let mut direita = onde.right() - 10.;
        if sub {
            icones::pintar(p, Rect::from_min_size(pos2(direita - 13., onde.top()), vec2(14., onde.height())), Icone::SetaDireita, 14., com_alfa(c.apagado, forca));
            direita -= 20.;
        }
        if let Some(g) = fim {
            direita -= g.size().x;
            p.galley(pos2(direita, onde.center().y - g.size().y / 2.), g, com_alfa(c.apagado, forca));
            direita -= 12.;
        }
        let texto = if texto.size().x > direita - x { cortado(p, &item.texto, normal(13.5), Color32::PLACEHOLDER, direita - x) } else { texto };
        p.galley(pos2(x, onde.center().y - texto.size().y / 2.), texto, cor);
        resp
    }

    pub fn separar(&mut self) {
        let (onde, _) = self.ui.allocate_exact_size(vec2(self.ui.available_width().min(if self.ui.is_sizing_pass() { 40. } else { f32::INFINITY }), 9.), Sense::hover());
        self.ui.painter().hline((onde.left() + 4.)..=(onde.right() - 4.), onde.center().y, Stroke::new(1., cores().linha));
    }

    pub fn titulo(&mut self, texto: &str) {
        let g = cortado(self.ui.painter(), texto, forte(11.5), cores().apagado, 300.);
        let (onde, _) = self.ui.allocate_exact_size(vec2(g.size().x + 20., 25.), Sense::hover());
        self.ui.painter().galley(pos2(onde.left() + 10., onde.center().y - g.size().y / 2. + 1.), g, cores().apagado);
    }

    /// Um item que abre outro menu do lado.
    pub fn sub<R>(&mut self, icone: impl Into<Option<Icone>>, texto: &str, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
        self.sub_com(Item::novo(icone, texto), itens)
    }

    pub fn sub_com<R>(&mut self, item: Item<'_>, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
        let resp = self.linha(&item, true);
        if let Some(m) = item.motivo {
            resp.on_hover_text(m.as_ref());
            return None;
        }
        SubMenu::new().show(self.ui, &resp, |ui| rolavel(ui, itens)).map(|r| r.inner)
    }
}

/// O corpo de um menu. Rola quando é mais alto que a janela.
fn rolavel<R>(ui: &mut Ui, itens: impl FnOnce(&mut Menu<'_>) -> R) -> R {
    ui.spacing_mut().item_spacing = vec2(0., 1.);
    let teto = (ui.ctx().content_rect().height() * 0.72).max(160.);
    // Sem o mínimo, o egui corta todo menu em 400 de altura.
    egui::ScrollArea::vertical().min_scrolled_height(teto).max_height(teto).auto_shrink([true, true]).show(ui, |ui| itens(&mut Menu { ui })).inner
}

fn mostrar<R>(balao: Popup<'_>, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    balao.close_behavior(PopupCloseBehavior::CloseOnClickOutside).frame(moldura()).gap(5.).show(|ui| rolavel(ui, itens)).map(|r| r.inner)
}

/// O menu do botão direito.
pub fn menu_de_contexto<R>(resp: &Response, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    mostrar(Popup::context_menu(resp), itens)
}

/// O menu de um botão. Abre embaixo, com pelo menos a largura pedida.
pub fn menu_do_botao<R>(resp: &Response, largura: f32, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    let balao = Popup::menu(resp).id(Id::unique(("menu", resp.id))).align(RectAlign::BOTTOM_START);
    mostrar(balao, |m| {
        m.ui.set_min_width((largura - 14.).max(0.));
        itens(m)
    })
}

/// Um menu aberto por quem chama, num ponto da tela. Fecha quando `aberto` vira falso.
pub fn menu_em<R>(ui: &Ui, id: Id, ponto: Pos2, aberto: &mut bool, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    let balao = Popup::new(id, ui.ctx().clone(), ponto, ui.layer_id()).kind(egui::PopupKind::Menu).open_bool(aberto);
    mostrar(balao, itens)
}

/// Um quadro que abre embaixo de um botão, do tamanho pedido, para o que não é lista de menu.
/// Quem escolhe algo nele chama `ui.close()`.
pub fn balao_do_botao<R>(resp: &Response, tamanho: Vec2, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    quadro(Popup::menu(resp).id(Id::unique(("menu", resp.id))), tamanho, f)
}
/// O mesmo quadro embaixo de um lugar da tela, aberto por quem chama. Fecha quando `aberto` vira falso.
pub fn balao_em<R>(ui: &Ui, id: Id, onde: Rect, aberto: &mut bool, tamanho: Vec2, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let balao = Popup::new(id, ui.ctx().clone(), PopupAnchor::ParentRect(onde), ui.layer_id()).kind(egui::PopupKind::Popup).open_bool(aberto);
    quadro(balao, tamanho, f)
}
fn quadro<R>(balao: Popup<'_>, tamanho: Vec2, f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let mostra = |ui: &mut Ui| {
        let teto = ui.ctx().content_rect().height() - 90.;
        let tamanho = vec2(tamanho.x, tamanho.y.min(teto.max(140.)));
        ui.set_min_size(tamanho);
        ui.set_max_size(tamanho);
        f(ui)
    };
    balao.align(RectAlign::BOTTOM_START).close_behavior(PopupCloseBehavior::CloseOnClickOutside).frame(moldura()).gap(5.).show(mostra).map(|r| r.inner)
}
/// O menu ou o quadro deste botão está aberto.
pub fn menu_aberto(resp: &Response) -> bool {
    Popup::is_id_open(&resp.ctx, Id::unique(("menu", resp.id)))
}
