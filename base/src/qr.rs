//! Código QR. Do texto ao desenho, só o que um celular lê bem: dados em bytes e correção média.
//! Da imagem ao texto, qualquer um: fica em `leitura`.
use egui::{Color32, CornerRadius, Mesh, Rect, Sense, Shape, Ui, Vec2, pos2, vec2};

mod leitura;
pub use leitura::ler;

/// Bytes de correção em cada bloco e quantidade de blocos, por versão. As correções estão na ordem
/// dos números que elas têm no desenho: média, baixa, máxima e alta.
const CORRECAO: [[u8; 40]; 4] = [
    [10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28],
    [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
    [13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30],
];
const BLOCOS: [[u8; 40]; 4] = [
    [1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49],
    [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25],
    [1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81],
    [1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68],
];
const MEDIA: usize = 0;

/// Os bytes de correção de cada bloco e quantos blocos são.
fn partes(correcao: usize, v: usize) -> (usize, usize) {
    (CORRECAO[correcao][v - 1].into(), BLOCOS[correcao][v - 1].into())
}

/// Quantos bytes de texto e de comando cabem na correção média.
fn uteis(v: usize) -> usize {
    let (c, b) = partes(MEDIA, v);
    capacidade(v) - c * b
}

#[derive(Clone, Debug, PartialEq)]
pub struct Qr {
    pub lado: usize,
    preto: Vec<bool>,
    /// Os pontos que não levam dados.
    fixo: Vec<bool>,
}

fn vezes(a: u8, b: u8) -> u8 {
    let mut z = 0u8;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x1d);
        z ^= ((b >> i) & 1) * a;
    }
    z
}

/// Reed Solomon: o divisor para um grau e o resto da divisão dos dados por ele.
fn divisor(grau: usize) -> Vec<u8> {
    let mut d = vec![0; grau];
    d[grau - 1] = 1;
    let mut raiz = 1;
    for _ in 0..grau {
        for j in 0..grau {
            d[j] = vezes(d[j], raiz);
            if j + 1 < grau {
                d[j] ^= d[j + 1];
            }
        }
        raiz = vezes(raiz, 2);
    }
    d
}
fn resto(dados: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut r = vec![0; divisor.len()];
    for b in dados {
        let f = b ^ r[0];
        r.rotate_left(1);
        *r.last_mut().unwrap() = 0;
        r.iter_mut().zip(divisor).for_each(|(x, d)| *x ^= vezes(*d, f));
    }
    r
}

/// Quantos bytes cabem no desenho, entre dados e correção.
fn capacidade(v: usize) -> usize {
    let mut n = (16 * v + 128) * v + 64;
    if v >= 2 {
        let a = v / 7 + 2;
        n -= (25 * a - 10) * a - 55;
        if v >= 7 {
            n -= 36;
        }
    }
    n / 8
}

fn alinhamentos(v: usize) -> Vec<usize> {
    if v == 1 {
        return Vec::new();
    }
    let n = v / 7 + 2;
    let passo = if v == 32 { 26 } else { (v * 4 + n * 2 + 1) / (n * 2 - 2) * 2 };
    let mut p: Vec<usize> = (0..n - 1).map(|i| v * 4 + 10 - i * passo).collect();
    p.push(6);
    p.reverse();
    p
}

/// Os 15 bits que dizem a correção e a máscara, com a proteção deles.
fn bits_do_formato(d: usize) -> usize {
    let mut r = d;
    for _ in 0..10 {
        r = r << 1 ^ (r >> 9) * 0x537;
    }
    (d << 10 | r) ^ 0x5412
}

/// Os dois lugares em que cada um desses bits aparece.
fn lugar_do_formato(l: usize, i: usize) -> [(usize, usize); 2] {
    let perto = match i {
        0..6 => (8, i),
        6 => (8, 7),
        7 => (8, 8),
        8 => (7, 8),
        _ => (14 - i, 8),
    };
    [perto, if i < 8 { (l - 1 - i, 8) } else { (8, l - 15 + i) }]
}

fn mascara(m: usize, x: usize, y: usize) -> bool {
    match m {
        0 => (x + y) % 2 == 0,
        1 => y % 2 == 0,
        2 => x % 3 == 0,
        3 => (x + y) % 3 == 0,
        4 => (x / 3 + y / 2) % 2 == 0,
        5 => x * y % 2 + x * y % 3 == 0,
        6 => (x * y % 2 + x * y % 3) % 2 == 0,
        _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
    }
}

impl Qr {
    /// Nulo quando o texto passa de uns 2.300 bytes, o máximo que um código comporta.
    pub fn novo(texto: &str) -> Option<Self> {
        let b = texto.as_bytes();
        let (v, conta) = (1..=40).map(|v| (v, if v < 10 { 8 } else { 16 })).find(|(v, conta)| {
            4 + conta + b.len() * 8 <= uteis(*v) * 8
        })?;
        let dados = uteis(v);
        let mut bits: Vec<bool> = Vec::with_capacity(dados * 8);
        let mut por = |n: usize, q: usize| bits.extend((0..q).rev().map(|i| n >> i & 1 == 1));
        por(4, 4);
        por(b.len(), conta);
        b.iter().for_each(|x| por(usize::from(*x), 8));
        let fim = (dados * 8 - bits.len()).min(4);
        bits.resize(bits.len() + fim, false);
        bits.resize(bits.len().next_multiple_of(8), false);
        let mut bytes: Vec<u8> = bits.chunks(8).map(|c| c.iter().fold(0, |a, x| a << 1 | u8::from(*x))).collect();
        bytes.extend([0xec, 0x11].iter().cycle().take(dados - bytes.len()));

        let mut q = Self::vazio(v);
        q.escrever(&intercalar(v, &bytes));
        let melhor = (0..8)
            .min_by_key(|m| {
                let mut t = q.clone();
                t.aplicar(*m);
                t.formato(*m);
                t.nota()
            })
            .unwrap();
        q.aplicar(melhor);
        q.formato(melhor);
        Some(q)
    }

    pub fn preto(&self, x: usize, y: usize) -> bool {
        self.preto[y * self.lado + x]
    }
    fn fixar(&mut self, x: usize, y: usize, preto: bool) {
        self.preto[y * self.lado + x] = preto;
        self.fixo[y * self.lado + x] = true;
    }

    fn vazio(v: usize) -> Self {
        let lado = v * 4 + 17;
        let mut q = Self { lado, preto: vec![false; lado * lado], fixo: vec![false; lado * lado] };
        for i in 0..lado {
            q.fixar(6, i, i % 2 == 0);
            q.fixar(i, 6, i % 2 == 0);
        }
        // Os três olhos, com a margem branca deles.
        for (cx, cy) in [(3, 3), (lado as i32 - 4, 3), (3, lado as i32 - 4)] {
            for dy in -4..=4i32 {
                for dx in -4..=4i32 {
                    let (x, y) = (cx + dx, cy + dy);
                    if (0..lado as i32).contains(&x) && (0..lado as i32).contains(&y) {
                        let d = dx.abs().max(dy.abs());
                        q.fixar(x as usize, y as usize, d != 2 && d != 4);
                    }
                }
            }
        }
        let a = alinhamentos(v);
        for (i, y) in a.iter().enumerate() {
            for (j, x) in a.iter().enumerate() {
                let n = a.len() - 1;
                if matches!((i, j), (0, 0)) || (i == 0 && j == n) || (i == n && j == 0) {
                    continue;
                }
                for dy in 0..5usize {
                    for dx in 0..5usize {
                        q.fixar(x + dx - 2, y + dy - 2, dx.abs_diff(2).max(dy.abs_diff(2)) != 1);
                    }
                }
            }
        }
        q.formato(0);
        if v >= 7 {
            let mut r = v;
            for _ in 0..12 {
                r = r << 1 ^ (r >> 11) * 0x1f25;
            }
            let bits = v << 12 | r;
            for i in 0..18 {
                let (a, b, preto) = (lado - 11 + i % 3, i / 3, bits >> i & 1 == 1);
                q.fixar(a, b, preto);
                q.fixar(b, a, preto);
            }
        }
        q
    }

    fn formato(&mut self, m: usize) {
        let bits = bits_do_formato(MEDIA << 3 | m);
        for i in 0..15 {
            for (x, y) in lugar_do_formato(self.lado, i) {
                self.fixar(x, y, bits >> i & 1 == 1);
            }
        }
        self.fixar(8, self.lado - 8, true);
    }

    /// Onde vai cada bit dos dados: sobem e descem em pares de colunas, da direita para a esquerda.
    fn ordem(&self) -> Vec<usize> {
        let mut o = Vec::with_capacity(self.lado * self.lado);
        let mut direita = self.lado as i32 - 1;
        while direita >= 1 {
            if direita == 6 {
                direita = 5;
            }
            for v in 0..self.lado {
                for j in 0..2 {
                    let x = (direita - j) as usize;
                    let y = if (direita + 1) & 2 == 0 { self.lado - 1 - v } else { v };
                    let i = y * self.lado + x;
                    if !self.fixo[i] {
                        o.push(i);
                    }
                }
            }
            direita -= 2;
        }
        o
    }

    fn escrever(&mut self, bytes: &[u8]) {
        let bits = bytes.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1));
        for (i, b) in self.ordem().into_iter().zip(bits) {
            self.preto[i] = b;
        }
    }

    fn aplicar(&mut self, m: usize) {
        for y in 0..self.lado {
            for x in 0..self.lado {
                let i = y * self.lado + x;
                self.preto[i] ^= !self.fixo[i] && mascara(m, x, y);
            }
        }
    }

    /// Quanto menor, mais fácil de ler: evita faixas, blocos e desenhos parecidos com os olhos.
    fn nota(&self) -> usize {
        let l = self.lado;
        let mut n = 0;
        for deitado in [false, true] {
            let cor = |a: usize, b: usize| if deitado { self.preto(b, a) } else { self.preto(a, b) };
            for a in 0..l {
                let mut seguidos = 1;
                for b in 1..=l {
                    if b < l && cor(a, b) == cor(a, b - 1) {
                        seguidos += 1;
                        continue;
                    }
                    if seguidos >= 5 {
                        n += seguidos - 2;
                    }
                    seguidos = 1;
                }
                for b in 0..l.saturating_sub(10) {
                    let olho = [true, false, true, true, true, false, true];
                    let em = |d: usize| (0..7).all(|i| cor(a, b + d + i) == olho[i]);
                    let limpo = |d: usize| (0..4).all(|i| !cor(a, b + d + i));
                    n += 40 * (usize::from(em(0) && limpo(7)) + usize::from(limpo(0) && em(4)));
                }
            }
        }
        for y in 0..l - 1 {
            for x in 0..l - 1 {
                let c = self.preto(x, y);
                if c == self.preto(x + 1, y) && c == self.preto(x, y + 1) && c == self.preto(x + 1, y + 1) {
                    n += 3;
                }
            }
        }
        let pretos = self.preto.iter().filter(|p| **p).count();
        n + (pretos * 20).abs_diff(l * l * 10) / (l * l) * 10
    }

    /// Desenha com a margem branca que o leitor precisa. Sempre preto no branco, em qualquer tema.
    pub fn ver(&self, ui: &mut Ui, tamanho: f32, nome: &str) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(tamanho), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, nome));
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(crate::tema::raio_da_peca()), Color32::WHITE);
        // Pontos inteiros de tela, para nenhuma linha clara aparecer entre eles.
        let ppp = ui.ctx().pixels_per_point();
        let modulos = self.lado as f32 + 6.;
        let cada = ((tamanho * ppp / modulos).floor() / ppp).max(1. / ppp);
        let canto = rect.center() - Vec2::splat(cada * self.lado as f32 / 2.);
        let canto = pos2((canto.x * ppp).round() / ppp, (canto.y * ppp).round() / ppp);
        let mut malha = Mesh::default();
        for y in 0..self.lado {
            let mut x = 0;
            while x < self.lado {
                let comeco = x;
                while x < self.lado && self.preto(x, y) {
                    x += 1;
                }
                if x > comeco {
                    let r = Rect::from_min_size(canto + vec2(comeco as f32, y as f32) * cada, vec2((x - comeco) as f32, 1.) * cada);
                    malha.add_colored_rect(r, Color32::BLACK);
                }
                x += 1;
            }
        }
        p.add(Shape::mesh(malha));
        resp
    }
}

fn intercalar(v: usize, dados: &[u8]) -> Vec<u8> {
    let ((correcao, blocos), total) = (partes(MEDIA, v), capacidade(v));
    let curtos = blocos - total % blocos;
    let curto = total / blocos - correcao;
    let d = divisor(correcao);
    let mut partes = Vec::new();
    let mut i = 0;
    for b in 0..blocos {
        let n = curto + usize::from(b >= curtos);
        let p = &dados[i..i + n];
        i += n;
        partes.push((p, resto(p, &d)));
    }
    let mut s = Vec::with_capacity(total);
    for i in 0..=curto {
        s.extend(partes.iter().filter_map(|(p, _)| p.get(i)));
    }
    for i in 0..correcao {
        s.extend(partes.iter().map(|(_, c)| c[i]));
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contas_da_norma() {
        assert_eq!((capacidade(1), capacidade(7), capacidade(40)), (26, 196, 3706));
        assert_eq!(alinhamentos(2), [6, 18]);
        assert_eq!(alinhamentos(7), [6, 22, 38]);
        assert_eq!(alinhamentos(32), [6, 34, 60, 86, 112, 138]);
        assert_eq!(alinhamentos(40), [6, 30, 58, 86, 114, 142, 170]);
        assert_eq!(resto(&[0x20, 0x5b, 0x0b, 0x78, 0xd1, 0x72, 0xdc, 0x4d, 0x43, 0x40, 0xec, 0x11, 0xec, 0x11, 0xec, 0x11], &divisor(10)), [0xc4, 0x23, 0x27, 0x77, 0xeb, 0xd7, 0xe7, 0xe2, 0x5d, 0x17]);
        assert!(Qr::novo(&"x".repeat(2331)).is_some_and(|q| q.lado == 177));
        assert!(Qr::novo(&"x".repeat(2332)).is_none());
    }

    /// Só roda onde há um leitor de verdade instalado.
    #[test]
    fn leitores_de_verdade_leem() {
        let pasta = std::env::temp_dir().join(format!("base-qr-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        for (i, n) in [1, 14, 15, 60, 120, 213, 214, 400, 900, 1500, 2331].into_iter().enumerate() {
            let t: String = ('0'..='z').cycle().skip(i).filter(|c| c.is_ascii_alphanumeric()).take(n).collect();
            let q = Qr::novo(&t).unwrap();
            let f = pasta.join(format!("{n}.png"));
            let l = q.lado as u32 + 8;
            image::GrayImage::from_fn(l * 4, l * 4, |x, y| {
                let (x, y) = ((x / 4) as usize, (y / 4) as usize);
                let dentro = (4..q.lado + 4).contains(&x) && (4..q.lado + 4).contains(&y);
                image::Luma([if dentro && q.preto(x - 4, y - 4) { 0 } else { 255 }])
            })
            .save(&f)
            .unwrap();
            for (leitor, args) in [("zbarimg", &["-q", "--raw", "-Sdisable", "-Sqrcode.enable"][..]), ("ZXingReader", &["-bytes", "-format", "QRCode"][..])] {
                match std::process::Command::new(leitor).args(args).arg(&f).output() {
                    Ok(o) => assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), t, "{leitor} com {n}"),
                    Err(_) => eprintln!("sem {leitor}"),
                }
            }
        }
        std::fs::remove_dir_all(pasta).unwrap();
    }
}
