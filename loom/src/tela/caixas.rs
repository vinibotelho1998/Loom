//! Linhas de caixa, blocos, braile e as pontas do powerline. Desenhados aqui, e não com a letra,
//! para se tocarem de uma casa para a outra em qualquer tamanho.
use egui::{Color32, Mesh, Pos2, Rect, Vec2, epaint::Vertex, pos2, vec2};

/// Esquerda, direita, cima e baixo de U+2500 a U+257F: 0 nada, 1 fina, 2 grossa, 3 dupla.
const LINHAS: [&str; 8] = [
    "1100 2200 0011 0022 1100 2200 0011 0022 1100 2200 0011 0022 0101 0201 0102 0202",
    "1001 2001 1002 2002 0110 0210 0120 0220 1010 2010 1020 2020 0111 0211 0121 0112",
    "0122 0221 0212 0222 1011 2011 1021 1012 1022 2021 2012 2022 1101 2101 1201 2201",
    "1102 2102 1202 2202 1110 2110 1210 2210 1120 2120 1220 2220 1111 2111 1211 2211",
    "1121 1112 1122 2121 1221 2112 1212 2221 2212 2122 1222 2222 1100 2200 0011 0022",
    "3300 0033 0301 0103 0303 3001 1003 3003 0310 0130 0330 3010 1030 3030 0311 0133",
    "0333 3011 1033 3033 3301 1103 3303 3310 1130 3330 3311 1133 3333 0101 1001 1010",
    "0110 0000 0000 0000 1000 0010 0100 0001 2000 0020 0200 0002 1200 0012 2100 0021",
];

const FUROS: [(u32, f32, f32); 8] = [(1, 0., 0.), (2, 0., 1.), (4, 0., 2.), (8, 1., 0.), (16, 1., 1.), (32, 1., 2.), (64, 0., 3.), (128, 1., 3.)];

pub fn e_nossa(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259F}' | '\u{2800}'..='\u{28FF}' | '\u{E0A0}' | '\u{E0B0}'..='\u{E0BF}' | '\u{1FB00}'..='\u{1FB3B}' | '⏺' | '⎿')
}

struct Tela<'a> {
    m: &'a mut Mesh,
    r: Rect,
    /// Um ponto físico.
    px: f32,
    cor: Color32,
}

impl Tela<'_> {
    /// Um retângulo em pontos físicos a partir do canto da casa.
    fn bloco(&mut self, x0: f32, y0: f32, x1: f32, y1: f32) {
        if x1 > x0 && y1 > y0 {
            let o = self.r.min;
            self.m.add_colored_rect(Rect::from_min_max(o + vec2(x0, y0) * self.px, o + vec2(x1, y1) * self.px), self.cor);
        }
    }

    fn ponto(&mut self, p: Pos2, cor: Color32) -> u32 {
        self.m.vertices.push(Vertex { pos: p, uv: egui::epaint::WHITE_UV, color: cor });
        self.m.vertices.len() as u32 - 1
    }

    /// Um traço com a borda macia.
    fn fita(&mut self, pontos: &[Pos2], largura: f32) {
        let (meia, borda) = (largura / 2., self.px / 2.);
        let cheia = (meia - borda).max(0.);
        let mut antes: Option<[u32; 4]> = None;
        for (i, p) in pontos.iter().enumerate() {
            let de = pontos[i.saturating_sub(1)];
            let ate = pontos[(i + 1).min(pontos.len() - 1)];
            let n = (ate - de).normalized().rot90();
            let agora = [(meia + borda, Color32::TRANSPARENT), (cheia, self.cor), (-cheia, self.cor), (-meia - borda, Color32::TRANSPARENT)].map(|(d, c)| self.ponto(*p + n * d, c));
            if let Some(a) = antes {
                for k in 0..3 {
                    self.m.add_triangle(a[k], a[k + 1], agora[k]);
                    self.m.add_triangle(a[k + 1], agora[k + 1], agora[k]);
                }
            }
            antes = Some(agora);
        }
    }

    /// Uma forma cheia e convexa, no sentido do relógio, com a borda macia nos lados pedidos.
    fn cheia(&mut self, pontos: &[Pos2], macia: impl Fn(usize) -> bool) {
        let base: Vec<u32> = pontos.iter().map(|p| self.ponto(*p, self.cor)).collect();
        for i in 1..base.len() - 1 {
            self.m.add_triangle(base[0], base[i], base[i + 1]);
        }
        let n = pontos.len();
        let lado = |i: usize| macia(i).then(|| (pontos[(i + 1) % n] - pontos[i]).normalized().rot90());
        // Cada canto anda para fora pelo meio dos dois lados, senão sobra um dente entre eles.
        let fora: Vec<Vec2> = (0..n)
            .map(|i| match (lado((i + n - 1) % n), lado(i)) {
                (Some(a), Some(b)) => (a + b) / (1. + a.dot(b)).max(0.4),
                (a, b) => a.or(b).unwrap_or_default(),
            })
            .collect();
        for i in 0..n {
            if macia(i) {
                let j = (i + 1) % n;
                let (c, d) = (self.ponto(pontos[i] + fora[i] * self.px, Color32::TRANSPARENT), self.ponto(pontos[j] + fora[j] * self.px, Color32::TRANSPARENT));
                self.m.add_triangle(base[i], base[j], c);
                self.m.add_triangle(base[j], d, c);
            }
        }
    }
}

/// Desenha a letra dentro da casa. Falso quando ela não é daqui.
pub fn desenhar(m: &mut Mesh, c: char, r: Rect, ppp: f32, cor: Color32) -> bool {
    let px = 1. / ppp;
    let (l, a) = ((r.width() * ppp).round(), (r.height() * ppp).round());
    let mut t = Tela { m, r, px, cor };
    let fina = (l / 8.).round().max(1.);
    let n = c as u32;
    match n {
        0x2571..=0x2573 => {
            let [ne, no, se, so] = [r.right_top(), r.left_top(), r.right_bottom(), r.left_bottom()];
            if n != 0x2572 {
                t.fita(&[so, ne], fina * px);
            }
            if n != 0x2571 {
                t.fita(&[no, se], fina * px);
            }
        }
        0x256D..=0x2570 => curva(&mut t, n, l, a, fina),
        0x2504..=0x250B | 0x254C..=0x254F => {
            let quantos = match n {
                0x2504..=0x2507 => 3.,
                0x2508..=0x250B => 4.,
                _ => 2.,
            };
            let em_pe = matches!(n, 0x2506 | 0x2507 | 0x250A | 0x250B | 0x254E | 0x254F);
            let g = if n % 2 == 1 { fina * 2. } else { fina };
            let todo = if em_pe { a } else { l };
            let vao = (todo / quantos / 3.).round().max(1.);
            for i in 0..quantos as i32 {
                let (de, ate) = ((todo * i as f32 / quantos).round(), (todo * (i + 1) as f32 / quantos).round() - vao);
                let (de, ate) = (de + (vao / 2.).floor(), ate + (vao / 2.).floor());
                if em_pe {
                    let x = ((l - g) / 2.).floor();
                    t.bloco(x, de, x + g, ate);
                } else {
                    let y = ((a - g) / 2.).floor();
                    t.bloco(de, y, ate, y + g);
                }
            }
        }
        0x2500..=0x257F => {
            let i = (n - 0x2500) as usize;
            let v = LINHAS[i / 16].as_bytes();
            let k = i % 16 * 5;
            cruz(&mut t, [v[k] - b'0', v[k + 1] - b'0', v[k + 2] - b'0', v[k + 3] - b'0'], l, a, fina);
        }
        0x2580 => t.bloco(0., 0., l, (a / 2.).round()),
        0x2581..=0x2588 => t.bloco(0., a - (a * (n - 0x2580) as f32 / 8.).round().max(1.), l, a),
        0x2589..=0x258F => t.bloco(0., 0., (l * (0x2590 - n) as f32 / 8.).round().max(1.), a),
        0x2590 => t.bloco((l / 2.).round(), 0., l, a),
        0x2591..=0x2593 => {
            t.cor = cor.gamma_multiply([0.25, 0.5, 0.75][(n - 0x2591) as usize]);
            t.bloco(0., 0., l, a);
        }
        0x2594 => t.bloco(0., 0., l, (a / 8.).round().max(1.)),
        0x2595 => t.bloco(l - (l / 8.).round().max(1.), 0., l, a),
        0x2596..=0x259F => {
            // Bits: 1 alto à esquerda, 2 alto à direita, 4 baixo à esquerda, 8 baixo à direita.
            let b = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14][(n - 0x2596) as usize];
            let (x, y) = ((l / 2.).round(), (a / 2.).round());
            for (bit, x0, y0, x1, y1) in [(1, 0., 0., x, y), (2, x, 0., l, y), (4, 0., y, x, a), (8, x, y, l, a)] {
                if b & bit != 0 {
                    t.bloco(x0, y0, x1, y1);
                }
            }
        }
        0x2800..=0x28FF => {
            let lado = (l * 0.26).round().max(1.);
            for (bit, x, y) in FUROS {
                if (n - 0x2800) & bit != 0 {
                    let (cx, cy) = (((x + 0.5) * l / 2. - lado / 2.).round(), ((y + 0.5) * a / 4. - lado / 2.).round());
                    t.bloco(cx, cy, cx + lado, cy + lado);
                }
            }
        }
        0x1FB00..=0x1FB3B => {
            // Os dois que faltam na conta são as metades, que já existiam em outro lugar.
            let mut b = n - 0x1FB00 + 1;
            b += (b >= 21) as u32;
            b += (b >= 42) as u32;
            for i in 0..6 {
                if b >> i & 1 == 1 {
                    let (x, y) = ((i % 2) as f32, (i / 2) as f32);
                    t.bloco((x * l / 2.).round(), (y * a / 3.).round(), ((x + 1.) * l / 2.).round(), ((y + 1.) * a / 3.).round());
                }
            }
        }
        0xE0B0..=0xE0BF => ponta(&mut t, n, fina),
        0xE0A0 => {
            // O galho do Git: um tronco e o ramo que sai dele.
            let g = (fina * 1.15).max(1.) * t.px;
            let (l, a) = (r.width(), r.height());
            let em = |x: f32, y: f32| r.min + vec2(x * l, y * a);
            t.fita(&[em(0.27, 0.2), em(0.27, 0.8)], g);
            let (de, meio, ate) = (em(0.27, 0.66), em(0.76, 0.6), em(0.76, 0.36));
            let ramo: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let k = i as f32 / 12.;
                    (de.to_vec2() * (1. - k).powi(2) + meio.to_vec2() * 2. * k * (1. - k) + ate.to_vec2() * k * k).to_pos2()
                })
                .collect();
            t.fita(&ramo, g);
            for (x, y) in [(0.27, 0.2), (0.27, 0.8), (0.76, 0.34)] {
                let volta: Vec<Pos2> = (0..16).map(|i| em(x, y) + Vec2::angled(i as f32 / 16. * std::f32::consts::TAU) * l * 0.17).collect();
                t.cheia(&volta, |_| true);
            }
        }
        0x23FA => {
            let raio = (r.width() * 0.46).min(r.height() * 0.3);
            let centro = r.center();
            let volta: Vec<Pos2> = (0..28).map(|i| centro + Vec2::angled(i as f32 / 28. * std::f32::consts::TAU) * raio).collect();
            t.cheia(&volta, |_| true);
        }
        0x23BF => {
            let x = ((l - fina) / 2.).floor();
            let y = ((a - fina) / 2.).floor();
            t.bloco(x, 0., x + fina, y + fina);
            t.bloco(x, y, l, y + fina);
        }
        _ => return false,
    }
    true
}

fn curva(t: &mut Tela, n: u32, l: f32, a: f32, fina: f32) {
    // A curva acaba nos mesmos pontos das linhas retas, então as emendas somem.
    let (x, y) = (((l - fina) / 2.).floor() + fina / 2., ((a - fina) / 2.).floor() + fina / 2.);
    let raio = x.min(y).min(l - x).min(a - y);
    let (dx, dy) = match n {
        0x256D => (1., 1.),
        0x256E => (-1., 1.),
        0x256F => (-1., -1.),
        _ => (1., -1.),
    };
    let o = t.r.min.to_vec2();
    let em = |x: f32, y: f32, px: f32| (o + vec2(x, y) * px).to_pos2();
    let centro = (x + dx * raio, y + dy * raio);
    let pontos: Vec<Pos2> = (0..=10)
        .map(|i| {
            let g = i as f32 / 10. * std::f32::consts::FRAC_PI_2;
            em(centro.0 - dx * raio * g.cos(), centro.1 - dy * raio * g.sin(), t.px)
        })
        .collect();
    t.fita(&pontos, fina * t.px);
    let m = fina / 2.;
    // O que sobra até a borda da casa, reto.
    let (y0, y1) = if dy > 0. { (y + raio, a) } else { (0., y - raio) };
    t.bloco(x - m, y0, x + m, y1);
    let (x0, x1) = if dx > 0. { (x + raio, l) } else { (0., x - raio) };
    t.bloco(x0, y - m, x1, y + m);
}

/// Os quatro braços, cada um parando onde o outro começa.
fn cruz(t: &mut Tela, [esq, dir, cima, baixo]: [u8; 4], l: f32, a: f32, f: f32) {
    const DUPLA: u8 = 3;
    let faixa = |todo: f32, g: f32| {
        let de = ((todo - g) / 2.).floor();
        (de, de + g)
    };
    let (hy0, hy1) = faixa(a, f);
    let (vx0, vx1) = faixa(l, f);
    let (gy0, gy1) = faixa(a, f * 2.);
    let (gx0, gx1) = faixa(l, f * 2.);
    let (dy0, dy1) = (hy0 - f, hy1 + f);
    let (dx0, dx1) = (vx0 - f, vx1 + f);
    let fim = |um: u8, outro: u8, eu: u8, oposto: u8, grossa: f32, dupla: f32, fina: f32, contra: f32| {
        if um == 2 || outro == 2 {
            grossa
        } else if um != outro || eu == oposto {
            if um == DUPLA || outro == DUPLA { dupla } else { fina }
        } else if um == 0 {
            fina
        } else {
            contra
        }
    };
    let cima_ate = fim(esq, dir, cima, baixo, gy1, dy1, hy1, hy0);
    let baixo_de = fim(esq, dir, baixo, cima, gy0, dy0, hy0, hy1);
    let esq_ate = fim(cima, baixo, esq, dir, gx1, dx1, vx1, vx0);
    let dir_de = fim(cima, baixo, dir, esq, gx0, dx0, vx0, vx1);
    match cima {
        1 => t.bloco(vx0, 0., vx1, cima_ate),
        2 => t.bloco(gx0, 0., gx1, cima_ate),
        3 => {
            t.bloco(dx0, 0., vx0, if esq == DUPLA { hy0 } else { cima_ate });
            t.bloco(vx1, 0., dx1, if dir == DUPLA { hy0 } else { cima_ate });
        }
        _ => {}
    }
    match baixo {
        1 => t.bloco(vx0, baixo_de, vx1, a),
        2 => t.bloco(gx0, baixo_de, gx1, a),
        3 => {
            t.bloco(dx0, if esq == DUPLA { hy1 } else { baixo_de }, vx0, a);
            t.bloco(vx1, if dir == DUPLA { hy1 } else { baixo_de }, dx1, a);
        }
        _ => {}
    }
    match esq {
        1 => t.bloco(0., hy0, esq_ate, hy1),
        2 => t.bloco(0., gy0, esq_ate, gy1),
        3 => {
            t.bloco(0., dy0, if cima == DUPLA { vx0 } else { esq_ate }, hy0);
            t.bloco(0., hy1, if baixo == DUPLA { vx0 } else { esq_ate }, dy1);
        }
        _ => {}
    }
    match dir {
        1 => t.bloco(dir_de, hy0, l, hy1),
        2 => t.bloco(dir_de, gy0, l, gy1),
        3 => {
            t.bloco(if cima == DUPLA { vx1 } else { dir_de }, dy0, l, hy0);
            t.bloco(if baixo == DUPLA { vx1 } else { dir_de }, hy1, l, dy1);
        }
        _ => {}
    }
}

fn ponta(t: &mut Tela, n: u32, fina: f32) {
    let r = t.r;
    let [ne, no, se, so] = [r.right_top(), r.left_top(), r.right_bottom(), r.left_bottom()];
    let (e, d) = (r.left_center(), r.right_center());
    let g = fina * t.px;
    let meia_lua = |para_a_direita: bool| -> Vec<Pos2> {
        (0..=16)
            .map(|i| {
                let g = (i as f32 / 16. - 0.5) * std::f32::consts::PI;
                let x = g.cos() * r.width();
                pos2(if para_a_direita { r.left() + x } else { r.right() - x }, r.center().y + g.sin() * r.height() / 2.)
            })
            .collect()
    };
    match n {
        0xE0B0 => t.cheia(&[no, d, so], |i| i < 2),
        0xE0B1 => t.fita(&[no, d, so], g),
        0xE0B2 => t.cheia(&[ne, se, e], |i| i > 0),
        0xE0B3 => t.fita(&[ne, e, se], g),
        0xE0B4 => t.cheia(&meia_lua(true), |i| i < 16),
        0xE0B5 => t.fita(&meia_lua(true), g),
        0xE0B6 => {
            let mut v = meia_lua(false);
            v.reverse();
            t.cheia(&v, |i| i < 16);
        }
        0xE0B7 => t.fita(&meia_lua(false), g),
        0xE0B8 => t.cheia(&[no, se, so], |i| i == 0),
        0xE0BA => t.cheia(&[ne, se, so], |i| i == 2),
        0xE0BC => t.cheia(&[no, ne, so], |i| i == 1),
        0xE0BE => t.cheia(&[no, ne, se], |i| i == 2),
        0xE0B9 | 0xE0BF => t.fita(&[no, se], g),
        _ => t.fita(&[ne, so], g),
    }
}
