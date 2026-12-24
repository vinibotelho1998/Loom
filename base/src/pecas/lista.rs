use crate::{
    cor::com_alfa,
    tema::{cores, raio_da_ilha},
};
use egui::{Align, CornerRadius, CursorIcon, Id, Layout, Painter, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};

fn em<R>(ui: &mut Ui, onde: Rect, arranjo: Layout, f: impl FnOnce(&mut Ui) -> R) -> R {
    f(&mut ui.new_child(UiBuilder::new().max_rect(onde).layout(arranjo)))
}

/// Desenha num lugar certo, de cima para baixo. Ao contrário do `scope_builder`, não puxa o cursor
/// de quem chamou, então serve também no meio de uma lista.
pub fn dentro<R>(ui: &mut Ui, onde: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    em(ui, onde, Layout::top_down(Align::Min), f)
}

/// Num lugar certo, da esquerda para a direita.
pub fn em_fila<R>(ui: &mut Ui, onde: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    em(ui, onde, Layout::left_to_right(Align::Center), f)
}

/// Num lugar certo, da direita para a esquerda.
pub fn do_fim<R>(ui: &mut Ui, onde: Rect, f: impl FnOnce(&mut Ui) -> R) -> R {
    em(ui, onde, Layout::right_to_left(Align::Center), f)
}

/// Um retângulo que vai sendo repartido, do jeito que se corta papel.
#[derive(Clone, Copy, Debug)]
pub struct Corte(pub Rect);

impl Corte {
    pub fn topo(&mut self, altura: f32, vao: f32) -> Rect {
        let altura = altura.min(self.0.height());
        let r = Rect::from_min_size(self.0.min, vec2(self.0.width(), altura));
        self.0.min.y = (r.bottom() + vao).min(self.0.bottom());
        r
    }
    pub fn base(&mut self, altura: f32, vao: f32) -> Rect {
        let altura = altura.min(self.0.height());
        let r = Rect::from_min_max(pos2(self.0.left(), self.0.bottom() - altura), self.0.max);
        self.0.max.y = (r.top() - vao).max(self.0.top());
        r
    }
    pub fn esquerda(&mut self, largura: f32, vao: f32) -> Rect {
        let largura = largura.min(self.0.width());
        let r = Rect::from_min_size(self.0.min, vec2(largura, self.0.height()));
        self.0.min.x = (r.right() + vao).min(self.0.right());
        r
    }
    pub fn direita(&mut self, largura: f32, vao: f32) -> Rect {
        let largura = largura.min(self.0.width());
        let r = Rect::from_min_max(pos2(self.0.right() - largura, self.0.top()), self.0.max);
        self.0.max.x = (r.left() - vao).max(self.0.left());
        r
    }
}

/// O fundo de uma ilha.
pub fn pintar_ilha(p: &Painter, onde: Rect) {
    let c = cores();
    if !c.escuro {
        p.add(c.sombra_baixa().as_shape(onde, CornerRadius::same(raio_da_ilha())));
    }
    p.rect(onde, CornerRadius::same(raio_da_ilha()), c.painel, Stroke::new(1., if c.escuro { com_alfa(c.linha, 0.6) } else { com_alfa(c.linha, 0.8) }), StrokeKind::Inside);
}

/// Uma ilha com conteúdo dentro.
pub fn ilha<R>(ui: &mut Ui, onde: Rect, margem: f32, conteudo: impl FnOnce(&mut Ui) -> R) -> R {
    pintar_ilha(ui.painter(), onde);
    let onde = onde.shrink(margem);
    dentro(ui, onde, |ui| {
        ui.set_clip_rect(onde.intersect(ui.clip_rect()));
        conteudo(ui)
    })
}

/// O vão entre duas ilhas, que a pessoa arrasta para mudar a largura. Dois cliques voltam ao
/// tamanho de fábrica. Com `da_direita`, quem muda é a ilha da direita.
pub fn divisoria(ui: &mut Ui, sal: &str, vao: Rect, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>, padrao: f32, da_direita: bool) -> bool {
    let id = Id::unique(("divisoria", sal));
    let deitada = vao.width() > vao.height();
    let resp = ui.interact(vao.expand2(if deitada { vec2(0., 2.) } else { vec2(2., 0.) }), id, Sense::click_and_drag());
    let resp = resp.on_hover_and_drag_cursor(if deitada { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal });
    let antes = *valor;
    if resp.dragged()
        && let Some(ponto) = resp.interact_pointer_pos()
    {
        let pegada: f32 = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(id, || if deitada { ponto.y - vao.center().y } else { ponto.x - vao.center().x }));
        let anda = if deitada { ponto.y - vao.center().y - pegada } else { ponto.x - vao.center().x - pegada };
        *valor += if da_direita { -anda } else { anda };
    } else {
        ui.data_mut(|d| d.remove_temp::<f32>(id));
    }
    if resp.double_clicked() {
        *valor = padrao;
    }
    *valor = valor.clamp(*faixa.start(), faixa.end().max(*faixa.start()));
    let t = ui.ctx().animate_bool_with_time(id.with("aceso"), resp.hovered() || resp.dragged(), 0.12);
    if t > 0. {
        let centro = vao.center();
        let tamanho = if deitada { vec2(46., 3.) } else { vec2(3., 46.) };
        ui.painter().rect_filled(Rect::from_center_size(centro, tamanho), 2, com_alfa(cores().destaque, 0.8 * t));
    }
    (antes - *valor).abs() > 0.01
}

/// Uma lista que só desenha o que aparece. `alvo` leva a rolagem até uma linha.
pub fn linhas(ui: &mut Ui, sal: impl std::hash::Hash + std::fmt::Debug, altura: f32, total: usize, alvo: Option<usize>, cada: impl FnMut(&mut Ui, usize, Rect)) {
    linhas_por(ui, sal, total, altura * total as f32, |i| i as f32 * altura, |y| (y / altura) as usize, alvo, cada);
}

/// O mesmo, com uma altura para cada linha.
pub fn linhas_de(ui: &mut Ui, sal: impl std::hash::Hash + std::fmt::Debug, alturas: &[f32], alvo: Option<usize>, cada: impl FnMut(&mut Ui, usize, Rect)) {
    let mut topos = Vec::with_capacity(alturas.len() + 1);
    let mut y = 0.;
    for a in alturas {
        topos.push(y);
        y += a;
    }
    topos.push(y);
    linhas_por(ui, sal, alturas.len(), y, |i| topos[i], |y| topos.partition_point(|t| *t <= y).saturating_sub(1), alvo, cada);
}

#[allow(clippy::too_many_arguments)]
fn linhas_por(ui: &mut Ui, sal: impl std::hash::Hash + std::fmt::Debug, total: usize, tudo: f32, topo: impl Fn(usize) -> f32, qual: impl Fn(f32) -> usize, alvo: Option<usize>, mut cada: impl FnMut(&mut Ui, usize, Rect)) {
    let id = Id::unique(("linhas", &sal));
    ui.spacing_mut().item_spacing.y = 0.;
    let mut area = ScrollArea::vertical().id_salt(id).auto_shrink(false);
    if let Some(a) = alvo.filter(|a| *a < total) {
        let visivel = ui.available_height();
        let atual: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.);
        let (cima, base) = (topo(a), topo(a + 1));
        let novo = if cima < atual { cima } else if base > atual + visivel { base - visivel } else { atual };
        if (novo - atual).abs() > 0.5 {
            area = area.vertical_scroll_offset(novo.max(0.));
        }
    }
    let saida = area.show_viewport(ui, |ui, vista| {
        ui.set_height(tudo);
        // Quando rola, as linhas param antes da barra.
        let largura = ui.available_width() - if tudo > vista.height() + 0.5 { 10. } else { 0. };
        let origem = ui.max_rect().min;
        for i in qual(vista.top().max(0.))..total {
            let (cima, base) = (topo(i), topo(i + 1));
            if cima >= vista.bottom() {
                break;
            }
            let onde = Rect::from_min_size(pos2(origem.x, origem.y + cima), vec2(largura, base - cima));
            cada(ui, i, onde);
        }
    });
    ui.data_mut(|d| d.insert_temp(id, saida.state.clamped_offset().y));
}
