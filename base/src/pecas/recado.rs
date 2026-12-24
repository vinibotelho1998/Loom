use super::Botao;
use crate::{
    icones::{self, Icone},
    tema::{Tom, cores, normal, raio_do_menu},
};
use egui::{Align2, Area, Context, CornerRadius, Frame, Id, Label, Margin, Order, RichText, Stroke, TextWrapMode, vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TomDoRecado {
    Certo,
    Info,
    Aviso,
    Erro,
}

impl TomDoRecado {
    fn tom(self) -> (Icone, Tom) {
        let c = cores();
        match self {
            Self::Certo => (Icone::CertoRedondo, c.bom),
            Self::Info => (Icone::Info, c.info),
            Self::Aviso => (Icone::Alerta, c.aviso),
            Self::Erro => (Icone::Erro, c.ruim),
        }
    }
}

struct Recado {
    id: u64,
    tom: TomDoRecado,
    texto: String,
    acao: Option<(String, u64)>,
    nasceu: Instant,
    dura: Duration,
    saindo: bool,
}

/// Avisos curtos que aparecem embaixo e somem sozinhos.
#[derive(Default)]
pub struct Recados {
    lista: Vec<Recado>,
    proximo: u64,
    /// Quanto mais alto eles ficam, quando há algo importante no pé da janela.
    pub acima: f32,
}

impl Recados {
    pub fn dizer(&mut self, tom: TomDoRecado, texto: impl Into<String>) {
        self.com_acao(tom, texto, None);
    }

    /// Com um botão. O número volta em `ver` quando a pessoa clica.
    pub fn com_acao(&mut self, tom: TomDoRecado, texto: impl Into<String>, acao: Option<(&str, u64)>) {
        let texto = texto.into();
        // O mesmo recado de novo só ganha mais tempo.
        if let Some(r) = self.lista.iter_mut().find(|r| r.texto == texto && !r.saindo) {
            r.nasceu = Instant::now();
            return;
        }
        let leitura = 2600 + texto.chars().count() as u64 * 45;
        let dura = Duration::from_millis(if tom == TomDoRecado::Erro || acao.is_some() { leitura + 3000 } else { leitura });
        self.proximo += 1;
        self.lista.push(Recado { id: self.proximo, tom, texto, acao: acao.map(|(n, v)| (n.to_owned(), v)), nasceu: Instant::now(), dura, saindo: false });
        if self.lista.len() > 4 {
            self.lista.remove(0);
        }
    }

    /// Os textos que estão na tela agora.
    pub fn textos(&self) -> Vec<&str> {
        self.lista.iter().map(|r| r.texto.as_str()).collect()
    }

    /// Mostra a pilha. Devolve o número da ação escolhida.
    pub fn ver(&mut self, ctx: &Context) -> Option<u64> {
        let c = cores();
        let mut escolhida = None;
        let mut base = 20. + self.acima;
        let mut some = Vec::new();
        for r in self.lista.iter_mut().rev() {
            let id = Id::unique(("recado", r.id));
            let t = ctx.animate_bool_with_time_and_easing(id, !r.saindo, 0.16, egui::emath::easing::cubic_out);
            if r.saindo && t <= 0.01 {
                some.push(r.id);
                continue;
            }
            let (icone, tom) = r.tom.tom();
            let resp = Area::new(id)
                .order(Order::Tooltip)
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -base + 14. * (1. - t)))
                .show(ctx, |ui| {
                    ui.set_opacity(t);
                    Frame::new()
                        .fill(c.flutuante)
                        .stroke(Stroke::new(1., c.linha_forte))
                        .corner_radius(CornerRadius::same(raio_do_menu() + 1))
                        .shadow(c.sombra_alta())
                        .inner_margin(Margin { left: 12, right: 8, top: 7, bottom: 7 })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 9.;
                                icones::mostrar(ui, icone, 18., tom.cor);
                                // Numa janela estreita, como a de um celular, o recado quebra linha antes.
                                let teto = (ui.ctx().content_rect().width() - 110.).clamp(120., 430.);
                                let largo = crate::tema::medir(ui, &r.texto, normal(13.5)).x > teto;
                                let texto = Label::new(RichText::new(&r.texto).font(normal(13.5)).color(c.texto));
                                if largo {
                                    ui.scope(|ui| {
                                        ui.set_max_width(teto);
                                        ui.add(texto.wrap());
                                    });
                                } else {
                                    ui.add(texto.wrap_mode(TextWrapMode::Extend));
                                }
                                if let Some((nome, valor)) = &r.acao
                                    && Botao::novo(nome.as_str()).pequeno().ver(ui).clicked()
                                {
                                    escolhida = Some(*valor);
                                    r.saindo = true;
                                }
                                if Botao::so_icone(Icone::Fechar, crate::texto::t("Fechar aviso", "Dismiss")).pequeno().ver(ui).clicked() {
                                    r.saindo = true;
                                }
                            });
                        });
                })
                .response;
            base += (resp.rect.height() + 8.) * t;
            if resp.contains_pointer() {
                r.nasceu = r.nasceu.max(Instant::now() - r.dura + Duration::from_millis(1500));
            }
            let resta = r.dura.saturating_sub(r.nasceu.elapsed());
            if resta.is_zero() {
                r.saindo = true;
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(resta);
            }
        }
        self.lista.retain(|r| !some.contains(&r.id));
        escolhida
    }
}
