use super::Botao;
use crate::{
    icones::{self, Icone},
    tema::{Tom, cores, raio_da_peca, titulo},
};
use egui::{Align, Align2, Area, Context, CornerRadius, Frame, Id, Layout, Margin, Modal, Order, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder, UiKind, pos2, vec2};
use std::borrow::Cow;

/// Espaço à direita do conteúdo, para a barra de rolagem não passar por cima dele.
const CALHA: f32 = 14.;

/// Uma janela por cima do app. O resto fica parado atrás da cortina.
#[must_use = "a janela só aparece com ver"]
pub struct Janela<'a> {
    id: Id,
    titulo: Cow<'a, str>,
    icone: Option<(Icone, Tom)>,
    largura: f32,
    altura: Option<f32>,
    fecha_fora: bool,
}

impl<'a> Janela<'a> {
    pub fn nova(id: impl std::hash::Hash + std::fmt::Debug, titulo: impl Into<Cow<'a, str>>) -> Self {
        Self { id: Id::unique(("janela", id)), titulo: titulo.into(), icone: None, largura: 460., altura: None, fecha_fora: true }
    }
    pub fn icone(mut self, icone: Icone, tom: Tom) -> Self {
        self.icone = Some((icone, tom));
        self
    }
    pub fn largura(mut self, largura: f32) -> Self {
        self.largura = largura;
        self
    }
    /// Altura fixa, para janelas com listas ou várias páginas.
    pub fn altura(mut self, altura: f32) -> Self {
        self.altura = Some(altura);
        self
    }
    /// Clicar fora não fecha. Para quando há texto digitado.
    pub fn firme(mut self) -> Self {
        self.fecha_fora = false;
        self
    }

    /// Mostra e devolve se a pessoa pediu para fechar, junto com o que o conteúdo devolveu.
    pub fn ver<R>(self, ctx: &Context, conteudo: impl FnOnce(&mut Ui) -> R) -> (bool, R) {
        let c = cores();
        let tela = ctx.content_rect();
        let largura = self.largura.min(tela.width() - 40.);
        let surge = ctx.animate_bool_with_time_and_easing(self.id.with("surge"), true, 0.14, egui::emath::easing::cubic_out);
        let area = Area::new(self.id)
            .kind(UiKind::Modal)
            .sense(egui::Sense::hover())
            .anchor(Align2::CENTER_CENTER, vec2(0., -tela.height() * 0.03 + 10. * (1. - surge)))
            .order(Order::Foreground);
        let mut fechar = false;
        let moldura = Frame::new()
            .fill(c.flutuante)
            .stroke(Stroke::new(1., c.linha))
            .corner_radius(CornerRadius::same(raio_da_peca() * 2))
            .shadow(c.sombra_alta())
            .inner_margin(Margin { left: 22, right: 22 - CALHA as i8, top: 18, bottom: 20 });
        let r = Modal::new(self.id).area(area).backdrop_color(c.cortina.gamma_multiply(surge)).frame(moldura).show(ctx, |ui| {
            ui.set_width(largura - 44. + CALHA);
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            ui.horizontal(|ui| {
                if let Some((i, tom)) = self.icone {
                    let (onde, _) = ui.allocate_exact_size(vec2(34., 34.), egui::Sense::hover());
                    ui.painter().rect_filled(onde, raio_da_peca() + 2, tom.fundo);
                    icones::pintar(ui.painter(), onde, i, 19., tom.texto);
                    ui.add_space(2.);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(CALHA - ui.spacing().item_spacing.x);
                    if Botao::so_icone(Icone::Fechar, crate::texto::t("Fechar", "Close")).ver(ui).clicked() {
                        fechar = true;
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        super::linha(ui, self.titulo.as_ref(), titulo(17.), c.texto);
                    });
                });
            });
            ui.add_space(4.);
            let teto = (tela.height() - 190.).max(160.);
            if let Some(a) = self.altura {
                ui.allocate_ui(vec2(ui.available_width() - CALHA, a.min(teto)), |ui| {
                    ui.set_min_height(a.min(teto));
                    conteudo(ui)
                })
                .inner
            } else {
                // Sem o mínimo, a rolagem ficaria presa na altura que a janela tinha no quadro anterior.
                ScrollArea::vertical().max_height(teto).min_scrolled_height(teto).auto_shrink([false, true]).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - CALHA);
                    conteudo(ui)
                }).inner
            }
        });
        let fora = r.should_close();
        if fora && (self.fecha_fora || !r.backdrop_response.clicked()) {
            fechar = true;
        }
        if fechar {
            ctx.data_mut(|d| d.remove_temp::<bool>(self.id));
            ctx.animate_bool_with_time(self.id.with("surge"), false, 0.);
        }
        (fechar, r.inner)
    }
}

/// A linha de botões no pé de uma janela, encostada na direita. O primeiro fica no canto.
/// Quando a janela não cabe na tela e rola, os botões ficam sempre à vista.
pub fn rodape<R>(ui: &mut Ui, botoes: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(10.);
    let (mut onde, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let fundo = ui.clip_rect().bottom();
    if onde.bottom() > fundo + 1. {
        let c = cores();
        onde = onde.translate(vec2(0., fundo - onde.bottom()));
        let faixa = Rect::from_min_max(pos2(onde.left() - 3., onde.top() - 10.), pos2(onde.right() + 3., fundo));
        // Segura o clique, para não cair no campo que ficou por baixo.
        ui.interact(faixa, ui.scope_id().with("pé"), Sense::click());
        ui.painter().rect_filled(faixa, 0., c.flutuante);
        ui.painter().hline(faixa.x_range(), faixa.top(), Stroke::new(1., c.linha));
    }
    botoes(&mut ui.new_child(UiBuilder::new().max_rect(onde).layout(Layout::right_to_left(Align::Center))))
}
