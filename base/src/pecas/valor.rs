use super::{Campo, cortado};
use crate::{
    icones::{self, Icone},
    tema::{cores, normal},
    texto::{decimal, ler_decimal, t},
};
use egui::{
    Id, Key, Modifiers, Rect, Sense, Ui, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use std::{borrow::Cow, ops::RangeInclusive, time::Duration};

type Ler<'a> = &'a dyn Fn(&str) -> Option<f32>;

/// Um campo de número. O que se escreve vale no Enter ou ao sair dele, e as setas mudam na hora.
#[must_use = "o campo só aparece com ver"]
pub struct Valor<'a> {
    nome: Cow<'a, str>,
    valor: Option<f32>,
    sinal: &'a str,
    vazio: &'a str,
    faixa: RangeInclusive<f32>,
    passo: f32,
    casas: usize,
    largura: f32,
    altura: f32,
    ligado: bool,
    ler: Option<Ler<'a>>,
    id: Option<Id>,
}

/// O valor seguinte num passo redondo, para cima ou para baixo.
fn andar(v: f32, passo: f32, mais: bool) -> f32 {
    let n = v / passo;
    let folga = 1e-3;
    passo * if mais { (n + folga).floor() + 1. } else { (n - folga).ceil() - 1. }
}

impl<'a> Valor<'a> {
    /// Sem valor, como quando a escolha mistura vários, o campo aparece vazio.
    pub fn novo(nome: impl Into<Cow<'a, str>>, valor: Option<f32>) -> Self {
        Self { nome: nome.into(), valor, sinal: "", vazio: "", faixa: 0.0..=f32::MAX, passo: 1., casas: 2, largura: 104., altura: 30., ligado: true, ler: None, id: None }
    }
    /// A unidade, escrita à direita.
    pub fn sinal(mut self, sinal: &'a str) -> Self {
        self.sinal = sinal;
        self
    }
    /// O que aparece quando não há valor.
    pub fn vazio(mut self, vazio: &'a str) -> Self {
        self.vazio = vazio;
        self
    }
    pub fn faixa(mut self, faixa: RangeInclusive<f32>) -> Self {
        self.faixa = faixa;
        self
    }
    pub fn passo(mut self, passo: f32) -> Self {
        self.passo = passo;
        self
    }
    pub fn casas(mut self, casas: usize) -> Self {
        self.casas = casas;
        self
    }
    pub fn largura(mut self, largura: f32) -> Self {
        self.largura = largura;
        self
    }
    pub fn altura(mut self, altura: f32) -> Self {
        self.altura = altura;
        self
    }
    pub fn ligado(mut self, ligado: bool) -> Self {
        self.ligado = ligado;
        self
    }
    /// Outro jeito de entender o que a pessoa escreveu, como uma medida em outra unidade.
    pub fn ler(mut self, ler: Ler<'a>) -> Self {
        self.ler = Some(ler);
        self
    }
    /// Quem mostra coisas diferentes no mesmo lugar dá um nome para cada uma, e o que foi escrito
    /// para uma nunca vale para a outra.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// O valor novo, quando mudou.
    pub fn ver(self, ui: &mut Ui) -> Option<f32> {
        let c = cores();
        let id = self.id.unwrap_or_else(|| ui.next_auto_id().with("valor"));
        let escrever = |v: f32| decimal(v, self.casas);
        let ler = |t: &str| self.ler.map_or_else(|| ler_decimal(t), |f| f(t)).map(|v| v.clamp(*self.faixa.start(), *self.faixa.end()));
        let mostra = self.valor.map(escrever).unwrap_or_default();
        let guardado: Option<String> = ui.data(|d| d.get_temp(id));
        let mut texto = guardado.clone().unwrap_or_else(|| mostra.clone());
        let mut novo = None;
        let mut mudar = |texto: &mut String, mais: bool| {
            let v = andar(ler(texto).or(self.valor).unwrap_or(0.), self.passo, mais).clamp(*self.faixa.start(), *self.faixa.end());
            *texto = escrever(v);
            novo = Some(v);
        };
        let com_foco = ui.memory(|m| m.has_focus(id));
        if com_foco && self.ligado {
            let (sobe, desce) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::ArrowDown)));
            if sobe != desce {
                mudar(&mut texto, sobe);
            }
        }

        let largura = self.largura.min(ui.available_width()).max(56.);
        let sinal = cortado(ui.painter(), self.sinal, normal(12.), c.apagado, 40.);
        let folga = sinal.size().x + 17.;
        let r = Campo::novo(&mut texto, self.vazio).nome(self.nome.as_ref()).altura(self.altura).largura(largura).ligado(self.ligado).folga(folga).id(id).ver(ui);
        // A moldura do campo, a partir da caixa de texto que fica dentro dela.
        let onde = Rect::from_min_size(pos2(r.rect.left() - 10., r.rect.center().y - self.altura / 2.), vec2(largura, self.altura));
        let p = ui.painter().clone();
        p.galley(pos2(onde.right() - 20. - sinal.size().x, onde.center().y - sinal.size().y / 2.), sinal, c.apagado);

        let setas = Rect::from_min_max(pos2(onde.right() - 18., onde.top() + 3.), onde.max - vec2(3., 3.));
        for (mais, icone, nome) in [(true, Icone::SetaCima, t("Aumentar", "Increase")), (false, Icone::SetaBaixo, t("Diminuir", "Decrease"))] {
            let r = if mais { Rect::from_min_max(setas.min, pos2(setas.right(), setas.center().y)) } else { Rect::from_min_max(pos2(setas.left(), setas.center().y), setas.max) };
            let b = ui.interact(r, id.with(mais), if self.ligado { Sense::click_and_drag() } else { Sense::hover() });
            b.widget_info(|| WidgetInfo::labeled(Role::Button, self.ligado, format!("{nome}: {}", self.nome)));
            if b.hovered() && self.ligado {
                p.rect_filled(r, 4., c.realce);
            }
            let cor = if b.hovered() { c.texto } else { c.apagado };
            icones::pintar(&p, r, icone, 11., if self.ligado { cor } else { c.linha_forte });
            // Segurando, continua andando.
            let agora = ui.input(|i| i.time);
            if b.is_pointer_button_down_on() {
                let proxima: f64 = if ui.input(|i| i.pointer.any_pressed()) { agora } else { ui.data(|d| d.get_temp(b.id)).unwrap_or(f64::MAX) };
                if agora >= proxima {
                    mudar(&mut texto, mais);
                    let espera = if ui.input(|i| i.pointer.any_pressed()) { 0.42 } else { 0.07 };
                    ui.data_mut(|d| d.insert_temp(b.id, agora + espera));
                }
                ui.ctx().request_repaint_after(Duration::from_millis(30));
            } else if b.clicked() && ui.input(|i| i.pointer.interact_pos()).is_none() {
                // Apertado pelo teclado ou por um leitor de tela.
                mudar(&mut texto, mais);
            }
        }

        // Ao entrar no campo, o número fica escolhido para ser trocado.
        let escolher = |ui: &Ui, texto: &str| {
            let mut e = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            e.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(texto.chars().count()))));
            e.store(ui.ctx(), id);
        };
        if r.gained_focus() {
            if ui.input(|i| i.pointer.any_down()) {
                ui.data_mut(|d| d.insert_temp(id.with("entrou"), true));
            } else {
                escolher(ui, &texto);
            }
        }
        if r.clicked() && ui.data_mut(|d| d.remove_temp::<bool>(id.with("entrou"))).is_some() {
            escolher(ui, &texto);
        }

        if ui.memory(|m| m.has_focus(id)) {
            if texto != mostra || guardado.is_some() {
                ui.data_mut(|d| d.insert_temp(id, texto));
            }
        } else if guardado.is_some() || r.changed() {
            ui.data_mut(|d| d.remove::<String>(id));
            let desistiu = ui.input(|i| i.key_pressed(Key::Escape));
            if novo.is_none() && !desistiu && texto != mostra {
                novo = ler(&texto);
            }
        }
        novo.filter(|v| self.valor.is_none_or(|a| (a - v).abs() > 1e-4))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn as_setas_param_nos_passos_redondos() {
        let perto = |a: f32, b: f32| assert!((a - b).abs() < 1e-4, "{a} {b}");
        perto(andar(1.25, 0.1, true), 1.3);
        perto(andar(1.3, 0.1, true), 1.4);
        perto(andar(1.25, 0.1, false), 1.2);
        perto(andar(0., 6., false), -6.);
        perto(andar(11., 1., true), 12.);
    }
}
