use super::paragrafo;
use crate::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    tema::{Tom, cores, forte, media, normal, raio_da_peca, titulo},
};
use egui::{
    Align, Align2, Color32, CornerRadius, Layout, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, emath::Rot2,
    epaint::PathStroke, pos2, vec2,
};

/// Uma pílula pequena com o tom do recado.
pub fn etiqueta(ui: &mut Ui, texto: &str, tom: Tom) -> Response {
    let g = ui.painter().layout_no_wrap(texto.to_owned(), media(11.5), tom.texto);
    let (onde, resp) = ui.allocate_exact_size(vec2(g.size().x + 14., 20.), Sense::hover());
    ui.painter().rect_filled(onde, 7, tom.fundo);
    ui.painter().galley(onde.center() - g.size() / 2., g, tom.texto);
    resp
}

/// Quanto a pílula pintada vai ocupar.
pub fn largura_da_etiqueta(p: &Painter, icone: bool, texto: &str, maximo: f32) -> f32 {
    let antes = if icone { 15. } else { 0. };
    super::cortado(p, texto, media(11.5), Color32::PLACEHOLDER, (maximo - 14. - antes).max(10.)).size().x + 13. + antes
}

/// A mesma pílula, pintada num ponto. Devolve o retângulo ocupado.
pub fn pintar_etiqueta(p: &Painter, esquerda: Pos2, icone: Option<Icone>, texto: &str, tom: Tom, maximo: f32) -> Rect {
    let antes = if icone.is_some() { 15. } else { 0. };
    let g = super::cortado(p, texto, media(11.5), tom.texto, (maximo - 14. - antes).max(10.));
    let onde = Rect::from_min_size(pos2(esquerda.x, esquerda.y - 9.5), vec2(g.size().x + 13. + antes, 19.));
    p.rect_filled(onde, 6, tom.fundo);
    if let Some(i) = icone {
        icones::pintar(p, Rect::from_min_size(onde.min + vec2(5., 0.), vec2(12., 19.)), i, 12., tom.texto);
    }
    p.galley(pos2(onde.left() + 6.5 + antes, onde.center().y - g.size().y / 2.), g, tom.texto);
    onde
}

/// Uma tecla ou combinação, como Ctrl+K.
pub fn tecla(ui: &mut Ui, texto: &str) {
    let c = cores();
    ui.spacing_mut().item_spacing.x = 3.;
    let mut partes: Vec<&str> = texto.split('+').filter(|p| !p.is_empty()).collect();
    if ui.layout().prefer_right_to_left() {
        partes.reverse();
    }
    ui.horizontal(|ui| {
        for parte in partes {
            let g = ui.painter().layout_no_wrap(parte.to_owned(), media(11.), c.suave);
            let (onde, _) = ui.allocate_exact_size(vec2((g.size().x + 10.).max(20.), 19.), Sense::hover());
            ui.painter().rect(onde, CornerRadius::same(5), c.realce, Stroke::new(1., c.linha_forte), StrokeKind::Inside);
            ui.painter().galley(onde.center() - g.size() / 2., g, c.suave);
        }
    });
}

pub fn pintar_girando(ui: &Ui, centro: Pos2, lado: f32, cor: Color32) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let raio = lado / 2. - 1.;
    let volta = (ui.input(|i| i.time) * 1.1).fract() as f32 * std::f32::consts::TAU;
    let p = ui.painter();
    p.circle_stroke(centro, raio, Stroke::new(1.8, com_alfa(cor, 0.2)));
    let arco: Vec<Pos2> = (0..=22).map(|i| centro + Rot2::from_angle(volta + i as f32 / 22. * 4.) * vec2(raio, 0.)).collect();
    p.add(Shape::line(arco, PathStroke::new(1.8, cor)));
}

/// Aviso de espera.
pub fn girando(ui: &mut Ui, lado: f32) -> Response {
    let (onde, resp) = ui.allocate_exact_size(vec2(lado, lado), Sense::hover());
    pintar_girando(ui, onde.center(), lado, cores().destaque);
    resp
}

/// Barra de progresso. Sem valor, a parte cheia vai e volta.
pub fn progresso(ui: &mut Ui, valor: Option<f32>, largura: f32) -> Response {
    let c = cores();
    let (onde, resp) = ui.allocate_exact_size(vec2(largura, 6.), Sense::hover());
    let p = ui.painter().with_clip_rect(onde.intersect(ui.clip_rect()));
    p.rect_filled(onde, 3, c.linha);
    let cheia = match valor {
        Some(v) => {
            let v = ui.ctx().animate_value_with_time(resp.id, v.clamp(0., 1.), 0.2);
            Rect::from_min_size(onde.min, vec2(onde.width() * v, 6.))
        }
        None => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            let t = (ui.input(|i| i.time) * 0.8).fract() as f32;
            Rect::from_min_size(pos2(onde.left() + onde.width() * (t * 1.35 - 0.35), onde.top()), vec2(onde.width() * 0.35, 6.))
        }
    };
    p.rect_filled(cheia, 3, c.destaque);
    resp
}

/// Tela sem nada para mostrar: desenho, título, explicação e o que dá para fazer.
pub fn vazio(ui: &mut Ui, icone: Icone, nome: &str, texto: &str, acoes: impl FnOnce(&mut Ui)) {
    let c = cores();
    let altura = 190.;
    ui.add_space(((ui.available_height() - altura) * 0.42).max(12.));
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        let (onde, _) = ui.allocate_exact_size(vec2(64., 64.), Sense::hover());
        ui.painter().rect_filled(onde, 20, misturar(c.painel, c.marca.fundo, 0.75));
        icones::pintar(ui.painter(), onde, icone, 30., c.marca.texto);
        ui.add_space(8.);
        ui.label(egui::RichText::new(nome).font(titulo(16.)).color(c.texto));
        if !texto.is_empty() {
            ui.allocate_ui(vec2(ui.available_width().min(420.), 0.), |ui| {
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(texto).font(normal(13.5)).color(c.suave)).wrap().halign(Align::Center));
                });
            });
        }
        ui.add_space(6.);
        acoes(ui);
    });
}

/// Um recado fixo dentro da tela, com desenho e ações na direita.
pub fn faixa(ui: &mut Ui, tom: Tom, icone: Icone, texto: &str, acoes: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(tom.fundo).corner_radius(raio_da_peca() + 1).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            icones::mostrar(ui, icone, 17., tom.texto);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                acoes(ui);
                ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(false), |ui| {
                    paragrafo(ui, texto, normal(13.), tom.texto);
                });
            });
        });
    });
}

/// Número grande com nome embaixo.
#[allow(dead_code)]
pub fn numero(p: &Painter, onde: Rect, valor: &str, nome: &str) {
    let c = cores();
    p.text(onde.left_top() + vec2(14., 12.), Align2::LEFT_TOP, valor, forte(22.), c.texto);
    p.text(onde.left_bottom() + vec2(14., -12.), Align2::LEFT_BOTTOM, nome, normal(12.5), c.suave);
}
