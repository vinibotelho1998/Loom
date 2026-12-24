//! Escolher uma cor: o quadradinho que abre o seletor, com o código escrito e as prontas.
use super::{Campo, anel, balao_do_botao, dica, foco_do_teclado, menu_aberto, sobre};
use crate::{cor::misturar, tema::cores};
use egui::{Color32, Id, Mesh, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, epaint::Vertex, pos2, vec2};
use std::{fmt::Debug, hash::Hash};

/// As cores de um clique, com o código e o nome.
pub type Prontas<'a> = &'a [(&'a str, &'a str)];

/// Lê `#rgb` ou `#rrggbb`.
pub fn ler_cor(texto: &str) -> Option<Color32> {
    let s = texto.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    let canal = |i: u32| match s.len() {
        3 => Some(((n >> (i * 4)) & 15) as u8 * 17),
        6 => Some((n >> (i * 8)) as u8),
        _ => None,
    };
    Some(Color32::from_rgb(canal(2)?, canal(1)?, canal(0)?))
}
/// A cor escrita, ou preto quando não der para ler.
pub fn cor_de(texto: &str) -> Color32 {
    ler_cor(texto).unwrap_or(Color32::BLACK)
}
pub fn texto_de(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

/// Uma faixa com as cores passando de uma para a outra, com as pontas redondas.
pub fn degrade(p: &Painter, r: Rect, lista: &[Color32]) {
    let (Some(a), Some(b)) = (lista.first(), lista.last()) else { return };
    let raio = r.height() / 2.;
    p.circle_filled(pos2(r.left() + raio, r.center().y), raio, *a);
    p.circle_filled(pos2(r.right() - raio, r.center().y), raio, *b);
    let miolo = r.shrink2(vec2(raio, 0.));
    let mut m = Mesh::default();
    let n = lista.len().max(2);
    for i in 0..n {
        let x = miolo.left() + miolo.width() * i as f32 / (n - 1) as f32;
        let c = lista[i.min(lista.len() - 1)];
        m.colored_vertex(pos2(x, r.top()), c);
        m.colored_vertex(pos2(x, r.bottom()), c);
        if i > 0 {
            let k = i as u32 * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(m);
}

/// Uma cor que abre o seletor. Verdadeiro quando ela mudou.
pub fn amostra(ui: &mut Ui, sal: impl Hash + Debug, onde: Rect, nome: &str, cor: &mut Color32, prontas: Prontas) -> bool {
    let c = cores();
    let b = ui.interact(onde, Id::unique(("cor", &sal)), Sense::click());
    b.widget_info(|| WidgetInfo::labeled(Role::ColorWell, true, format!("{nome}, {}", texto_de(*cor))));
    let h = sobre(ui, &b, menu_aberto(&b));
    let p = ui.painter();
    p.rect(onde.expand(h), 9, *cor, Stroke::new(1., misturar(c.linha_forte, c.texto, h * 0.5)), StrokeKind::Inside);
    if foco_do_teclado(&b) {
        anel(p, onde, 9);
    }
    if !(b.clicked() || menu_aberto(&b)) {
        return false;
    }
    let antes = *cor;
    balao_do_botao(&b, vec2(232., 262.), |ui| quadro_de_cor(ui, Id::unique(("quadro de cor", &sal)), cor, prontas));
    *cor != antes
}

fn para_hsv(c: Color32) -> [f32; 3] {
    let [r, g, b] = [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [h / 6., if max > 0. { d / max } else { 0. }, max]
}
pub fn de_hsv([h, s, v]: [f32; 3]) -> Color32 {
    let canal = |n: f32| {
        let k = (n + h * 6.) % 6.;
        ((v - v * s * k.min(4. - k).clamp(0., 1.)) * 255.).round() as u8
    };
    Color32::from_rgb(canal(5.), canal(3.), canal(1.))
}

/// Um retângulo com uma cor em cada canto.
fn quatro_cantos(p: &Painter, r: Rect, [a, b, c, d]: [Color32; 4]) {
    let mut m = Mesh::default();
    for (onde, cor) in [(r.left_top(), a), (r.right_top(), b), (r.left_bottom(), c), (r.right_bottom(), d)] {
        m.vertices.push(Vertex { pos: onde, uv: egui::epaint::WHITE_UV, color: cor });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
}

/// Tom na barra, força e claridade no quadro, o código escrito e as cores de um clique.
fn quadro_de_cor(ui: &mut Ui, id: Id, cor: &mut Color32, prontas: Prontas) {
    let c = cores();
    ui.spacing_mut().item_spacing = vec2(6., 8.);
    // Num cinza o tom se perde: ele fica guardado enquanto a cor for a mesma.
    let guardado: Option<([f32; 3], Color32)> = ui.data(|d| d.get_temp(id));
    let mut hsv = guardado.filter(|(_, q)| q == cor).map_or_else(|| para_hsv(*cor), |g| g.0);
    let antes = hsv;
    let l = ui.available_width();
    let arrastou = |r: &Response, onde: Rect| r.interact_pointer_pos().map(|p| ((p - onde.min) / onde.size()).clamp(vec2(0., 0.), vec2(1., 1.)));

    let (quadro, r) = ui.allocate_exact_size(vec2(l, 128.), Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Força e claridade"));
    if let Some(v) = arrastou(&r, quadro) {
        (hsv[1], hsv[2]) = (v.x, 1. - v.y);
    }
    let p = ui.painter();
    let puro = de_hsv([hsv[0], 1., 1.]);
    quatro_cantos(p, quadro, [Color32::WHITE, puro, Color32::WHITE, puro]);
    quatro_cantos(p, quadro, [Color32::TRANSPARENT, Color32::TRANSPARENT, Color32::BLACK, Color32::BLACK]);
    p.rect_stroke(quadro, 0, Stroke::new(1., c.linha_forte), StrokeKind::Outside);
    let ponto = pos2(quadro.left() + hsv[1] * quadro.width(), quadro.top() + (1. - hsv[2]) * quadro.height());

    let (barra, r) = ui.allocate_exact_size(vec2(l, 18.), Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Tom"));
    if let Some(v) = arrastou(&r, barra) {
        hsv[0] = v.x.min(0.999);
    }
    let p = ui.painter();
    degrade(p, barra.shrink2(vec2(0., 3.)), &(0..=12).map(|i| de_hsv([i as f32 / 12. % 1., 1., 1.])).collect::<Vec<_>>());
    p.circle(ponto, 7., de_hsv(hsv), Stroke::new(2.5, Color32::WHITE));
    p.circle(pos2(barra.left() + 6. + hsv[0] * (barra.width() - 12.), barra.center().y), 8., puro, Stroke::new(2.5, Color32::WHITE));
    if hsv != antes {
        *cor = de_hsv(hsv);
    }

    // O texto em edição mora ao lado, para poder ficar pela metade.
    let campo = id.with("texto");
    let mut texto = ui.data(|d| d.get_temp::<(String, Color32)>(campo)).filter(|t| t.1 == *cor).map_or_else(|| texto_de(*cor), |t| t.0);
    let mudou = Campo::novo(&mut texto, "#ff8800").nome("Código da cor").mono().largura(l).ver(ui).changed();
    if mudou && texto.trim().trim_start_matches('#').len() == 6 && ler_cor(&texto).is_some() {
        *cor = cor_de(&texto);
        hsv = para_hsv(*cor);
    }
    let agora = *cor;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = (l - prontas.len() as f32 * 22.) / (prontas.len().max(2) - 1) as f32;
        for (codigo, nome) in prontas {
            if bolinha(ui, cor_de(codigo), nome, texto_de(agora) == **codigo).clicked() {
                *cor = cor_de(codigo);
                hsv = para_hsv(*cor);
            }
        }
    });
    let fica = *cor;
    ui.data_mut(|d| {
        d.insert_temp(id, (hsv, fica));
        d.insert_temp(campo, (texto, agora));
    });
}

/// Uma cor pronta, redonda.
pub fn bolinha(ui: &mut Ui, cor: Color32, nome: &str, escolhida: bool) -> Response {
    let c = cores();
    let (r, b) = ui.allocate_exact_size(vec2(22., 22.), Sense::click());
    b.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, escolhida, nome));
    let h = sobre(ui, &b, false);
    let p = ui.painter();
    p.circle(r.center(), 9. + h, cor, Stroke::new(1., c.linha_forte));
    if escolhida || foco_do_teclado(&b) {
        p.circle_stroke(r.center(), 12., Stroke::new(1.5, c.destaque));
    }
    dica(b, nome, None)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cor_vai_e_volta() {
        for t in ["#ff456f", "#000000", "#ffffff", "#808080", "#62ffc4", "#0000ff"] {
            let c = cor_de(t);
            assert_eq!(texto_de(c), t);
            assert_eq!(de_hsv(para_hsv(c)), c, "{t}");
        }
        assert_eq!(ler_cor("#f80"), ler_cor("ff8800"));
        assert_eq!(ler_cor("azul"), None);
        assert_eq!(ler_cor("#12345"), None);
    }
}
