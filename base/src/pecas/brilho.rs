//! Luz e vidro: degradês em cantos redondos, brilhos que somem na borda e arcos de medidor.
use crate::cor::{com_alfa, misturar};
use egui::{Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, epaint::PathStroke, pos2, vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

fn no_circulo(centro: Pos2, raio: f32, angulo: f32) -> Pos2 {
    let (s, c) = angulo.sin_cos();
    centro + vec2(c, s) * raio
}

/// Um retângulo de cantos redondos que vai de uma cor a outra, de cima para baixo ou, deitado,
/// da esquerda para a direita.
pub fn degrade_redondo(p: &Painter, onde: Rect, raio: f32, de: Color32, para: Color32, deitado: bool) {
    if onde.width() < 1. || onde.height() < 1. {
        return;
    }
    let raio = raio.min(onde.width() / 2.).min(onde.height() / 2.);
    // A cor muda em linha reta, então basta um leque do meio até a borda.
    let cor = |q: Pos2| {
        let t = if deitado { (q.x - onde.left()) / onde.width() } else { (q.y - onde.top()) / onde.height() };
        misturar(de, para, t.clamp(0., 1.))
    };
    // Por baixo, a cor do meio com a borda suave que o leque não tem. Com transparência, as duas
    // camadas somariam.
    let opaco = de.is_opaque() && para.is_opaque();
    if opaco {
        p.rect_filled(onde, CornerRadius::same(raio.round() as u8), misturar(de, para, 0.5));
    }
    let dentro = onde.shrink(if opaco { 0.5 } else { 0. });
    let mut m = Mesh::default();
    m.colored_vertex(dentro.center(), cor(dentro.center()));
    let r = (raio - if opaco { 0.5 } else { 0. }).max(0.);
    let cantos = [
        (pos2(dentro.right() - r, dentro.bottom() - r), 0.),
        (pos2(dentro.left() + r, dentro.bottom() - r), FRAC_PI_2),
        (pos2(dentro.left() + r, dentro.top() + r), PI),
        (pos2(dentro.right() - r, dentro.top() + r), PI + FRAC_PI_2),
    ];
    let passos = if r < 1. { 0 } else { 6 };
    for (centro, inicio) in cantos {
        for i in 0..=passos {
            let q = no_circulo(centro, r, inicio + FRAC_PI_2 * i as f32 / passos.max(1) as f32);
            m.colored_vertex(q, cor(q));
        }
    }
    let n = m.vertices.len() as u32;
    for i in 1..n {
        m.add_triangle(0, i, if i + 1 == n { 1 } else { i + 1 });
    }
    p.add(m);
}

/// Um brilho redondo, forte no meio e sumindo na borda.
pub fn luz(p: &Painter, centro: Pos2, raio: f32, cor: Color32, forca: f32) {
    const VOLTAS: u32 = 5;
    const FATIAS: u32 = 40;
    let mut m = Mesh::default();
    m.colored_vertex(centro, com_alfa(cor, forca));
    for v in 1..=VOLTAS {
        let t = v as f32 / VOLTAS as f32;
        // Cai depressa no começo e devagar no fim, sem um degrau na borda.
        let queda = (1. - t) * (1. - t);
        for f in 0..FATIAS {
            m.colored_vertex(no_circulo(centro, raio * t, TAU * f as f32 / FATIAS as f32), com_alfa(cor, forca * queda));
        }
    }
    let ponto = |v: u32, f: u32| 1 + (v - 1) * FATIAS + f % FATIAS;
    for f in 0..FATIAS {
        m.add_triangle(0, ponto(1, f), ponto(1, f + 1));
        for v in 1..VOLTAS {
            m.add_triangle(ponto(v, f), ponto(v + 1, f), ponto(v + 1, f + 1));
            m.add_triangle(ponto(v, f), ponto(v + 1, f + 1), ponto(v, f + 1));
        }
    }
    p.add(m);
}

/// Onde um arco fica: o meio, a distância até o centro do traço e a grossura dele.
#[derive(Clone, Copy)]
pub struct Arco {
    pub centro: Pos2,
    pub raio: f32,
    pub grossura: f32,
}

impl Arco {
    /// O traço, com pontas redondas, indo de uma cor a outra pelo caminho. Os ângulos são em
    /// radianos, com zero à direita e crescendo no sentido do relógio.
    pub fn pintar(self, p: &Painter, de: f32, ate: f32, cores: (Color32, Color32)) {
        let Self { centro, raio, grossura } = self;
        if ate - de <= 0.001 {
            return;
        }
        let passos = ((ate - de) * raio / 3.).ceil().clamp(2., 160.) as usize;
        let pontos: Vec<Pos2> = (0..=passos).map(|i| no_circulo(centro, raio, de + (ate - de) * i as f32 / passos as f32)).collect();
        let cor = move |q: Pos2| {
            let mut a = (q.y - centro.y).atan2(q.x - centro.x);
            while a < de - 0.05 {
                a += TAU;
            }
            misturar(cores.0, cores.1, ((a - de) / (ate - de)).clamp(0., 1.))
        };
        let pontas = [(pontos[0], cores.0), (pontos[passos], cores.1)];
        for (q, c) in pontas {
            p.circle_filled(q, grossura / 2., c);
        }
        p.add(Shape::line(pontos, PathStroke::new_uv(grossura, move |_, q| cor(q))));
    }

    /// A luz em volta do traço, sem as pontas secas.
    pub fn brilhar(self, p: &Painter, de: f32, ate: f32, cor: Color32, alcance: f32, forca: f32) {
        let Self { centro, raio, grossura } = self;
        if ate - de <= 0.001 {
            return;
        }
        let meio = grossura / 2.;
        // De dentro para fora: some, meia força, força inteira nos dois lados do traço, e volta.
        let faixas = [(-meio - alcance, 0.), (-meio - alcance * 0.45, 0.3), (-meio, 1.), (meio, 1.), (meio + alcance * 0.45, 0.3), (meio + alcance, 0.)];
        let n = faixas.len() as u32;
        let mut m = Mesh::default();
        let mut fileira = |angulo: f32, peso: f32, desvio: f32| {
            for (d, a) in faixas {
                let q = no_circulo(centro, raio + d, angulo) + vec2(-angulo.sin(), angulo.cos()) * desvio;
                m.colored_vertex(q, com_alfa(cor, forca * a * peso));
            }
        };
        // Uma fileira a mais em cada ponta leva a luz a zero aos poucos.
        fileira(de, 0., -alcance);
        let passos = ((ate - de) * raio / 5.).ceil().clamp(2., 90.) as u32;
        for i in 0..=passos {
            fileira(de + (ate - de) * i as f32 / passos as f32, 1., 0.);
        }
        fileira(ate, 0., alcance);
        for i in 0..passos + 2 {
            for k in 0..n - 1 {
                let a = i * n + k;
                m.add_triangle(a, a + 1, a + n);
                m.add_triangle(a + 1, a + n, a + n + 1);
            }
        }
        p.add(m);
    }
}

/// Uma ilha com cara de vidro: mais clara em cima, com um fio de luz na borda. No tema claro é
/// a ilha comum. Com cor, o vidro ganha um tom dela.
pub fn pintar_vidro(p: &Painter, onde: Rect, tom: Option<Color32>) {
    let c = crate::tema::cores();
    let raio = crate::tema::raio_da_ilha();
    if !c.escuro {
        super::pintar_ilha(p, onde);
        if let Some(t) = tom {
            p.rect(onde, CornerRadius::same(raio), com_alfa(t, 0.05), Stroke::new(1., com_alfa(t, 0.28)), StrokeKind::Inside);
        }
        return;
    }
    let (alto, baixo, borda) = match tom {
        Some(t) => (misturar(c.painel, t, 0.14), misturar(c.painel, t, 0.035), misturar(c.linha, t, 0.34)),
        None => (misturar(c.painel, c.elevado, 0.42), c.painel, c.linha),
    };
    degrade_redondo(p, onde, f32::from(raio), alto, baixo, false);
    p.rect_stroke(onde, CornerRadius::same(raio), Stroke::new(1., com_alfa(borda, 0.85)), StrokeKind::Inside);
}

/// Uma curva macia que passa por todos os pontos e nunca sobe acima nem desce abaixo deles.
pub fn curva(pontos: &[Pos2], passo: f32) -> Vec<Pos2> {
    let n = pontos.len();
    if n < 3 {
        return pontos.to_vec();
    }
    let inclina: Vec<f32> = pontos.windows(2).map(|w| if w[1].x > w[0].x { (w[1].y - w[0].y) / (w[1].x - w[0].x) } else { 0. }).collect();
    let mut m = vec![0f32; n];
    (m[0], m[n - 1]) = (inclina[0], inclina[n - 2]);
    for i in 1..n - 1 {
        // Num pico ou num vale a curva fica reta: é isso que impede ela de inventar valores.
        let (a, b) = (inclina[i - 1], inclina[i]);
        m[i] = if a * b <= 0. { 0. } else { 2. * a * b / (a + b) };
    }
    let mut v = Vec::with_capacity(n * 4);
    for (i, w) in pontos.windows(2).enumerate() {
        let l = w[1].x - w[0].x;
        let k = (l / passo).ceil().max(1.) as usize;
        for j in 0..k {
            let t = j as f32 / k as f32;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2. * t3 - 3. * t2 + 1.) * w[0].y + (t3 - 2. * t2 + t) * l * m[i] + (3. * t2 - 2. * t3) * w[1].y + (t3 - t2) * l * m[i + 1];
            v.push(pos2(w[0].x + l * t, y));
        }
    }
    v.push(pontos[n - 1]);
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_curva_passa_pelos_pontos_e_nao_inventa_picos() {
        let y = [5., 1., 1., 9., 9., 2., 7.];
        let pontos: Vec<Pos2> = y.iter().enumerate().map(|(i, y)| pos2(i as f32 * 10., *y)).collect();
        let v = curva(&pontos, 1.);
        for p in &pontos {
            assert!(v.iter().any(|q| (*q - *p).length() < 1e-3), "{p:?}");
        }
        assert!(v.iter().all(|q| (1. - 1e-3..=9. + 1e-3).contains(&q.y)));
        // Entre dois pontos iguais a linha é reta.
        assert!(v.iter().filter(|q| (10. ..=20.).contains(&q.x)).all(|q| (q.y - 1.).abs() < 1e-3));
        assert_eq!(curva(&pontos[..2], 1.), pontos[..2]);
    }
}
