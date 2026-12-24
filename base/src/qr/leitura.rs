//! Do que a câmera vê ao texto do código QR.
use super::{Qr, bits_do_formato, capacidade, lugar_do_formato, mascara, partes, vezes};

type Ponto = [f32; 2];

fn distancia(a: Ponto, b: Ponto) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// A imagem só em preto e branco.
struct Folha {
    l: usize,
    a: usize,
    preto: Vec<bool>,
}

/// O meio de um dos três cantos marcados.
#[derive(Clone, Copy, Debug)]
struct Olho {
    onde: Ponto,
    modulo: f32,
    vezes: f32,
}

/// Procura um código numa imagem em tons de cinza e devolve o texto dele.
pub fn ler(largura: usize, altura: usize, cinza: &[u8]) -> Option<String> {
    if largura < 21 || altura < 21 || cinza.len() < largura * altura {
        return None;
    }
    let menor = largura.min(altura);
    // A janela maior vê bem um código que enche a imagem. A menor, um código pequeno na sombra.
    [menor / 5, menor / 14].into_iter().find_map(|j| Folha::nova(largura, altura, cinza, j.max(9)).ler())
}

impl Folha {
    /// Cada ponto é comparado com o brilho em volta dele: sombra e reflexo não atrapalham.
    fn nova(l: usize, a: usize, cinza: &[u8], janela: usize) -> Self {
        let mut soma = vec![0u64; (l + 1) * (a + 1)];
        for y in 0..a {
            let mut linha = 0;
            for x in 0..l {
                linha += u64::from(cinza[y * l + x]);
                soma[(y + 1) * (l + 1) + x + 1] = soma[y * (l + 1) + x + 1] + linha;
            }
        }
        let r = janela / 2;
        let mut preto = Vec::with_capacity(l * a);
        for y in 0..a {
            let (cima, baixo) = (y.saturating_sub(r) * (l + 1), (y + r + 1).min(a) * (l + 1));
            for x in 0..l {
                let (e, d) = (x.saturating_sub(r), (x + r + 1).min(l));
                let s = soma[baixo + d] + soma[cima + e] - soma[cima + d] - soma[baixo + e];
                let n = ((baixo - cima) / (l + 1) * (d - e)) as u64;
                preto.push(u64::from(cinza[y * l + x]) * n * 100 < s * 88);
            }
        }
        Self { l, a, preto }
    }

    fn em(&self, x: i32, y: i32) -> Option<bool> {
        let dentro = (0..self.l as i32).contains(&x) && (0..self.a as i32).contains(&y);
        dentro.then(|| self.preto[y as usize * self.l + x as usize])
    }

    fn no(&self, p: Ponto) -> bool {
        self.em(p[0].floor() as i32, p[1].floor() as i32) == Some(true)
    }

    fn ler(&self) -> Option<String> {
        let olhos = self.olhos();
        trios(&olhos).into_iter().take(12).find_map(|t| self.decifrar(t))
    }

    // ---- os olhos ----

    fn olhos(&self) -> Vec<Olho> {
        let mut v: Vec<Olho> = Vec::new();
        for y in (0..self.a).step_by(2) {
            let linha = &self.preto[y * self.l..(y + 1) * self.l];
            // As cinco últimas faixas de uma cor só.
            let (mut f, mut comeco) = ([0usize; 5], 0);
            for x in 1..=self.l {
                if x < self.l && linha[x] == linha[x - 1] {
                    continue;
                }
                f.rotate_left(1);
                f[4] = x - comeco;
                comeco = x;
                if linha[x - 1] && proporcao(&f).is_some() {
                    self.conferir((x - f[4] - f[3]) as i32 - (f[2] / 2) as i32 - 1, y as i32, &mut v);
                }
            }
        }
        v.sort_by(|a, b| b.vezes.total_cmp(&a.vezes));
        v.truncate(14);
        v
    }

    /// O que parece um olho deitado tem de parecer também em pé, e de novo deitado pelo meio certo.
    fn conferir(&self, x: i32, y: i32, v: &mut Vec<Olho>) {
        let medir = |x: i32, y: i32, dx: i32, dy: i32| self.atravessar(x, y, dx, dy).and_then(|(f, meio)| Some((proporcao(&f)?, meio)));
        let Some((em_pe, dy)) = medir(x, y, 0, 1) else { return };
        let cy = y as f32 + dy;
        let Some((deitado, dx)) = medir(x, cy as i32, 1, 0) else { return };
        let (onde, modulo) = ([x as f32 + dx, cy], (em_pe + deitado) / 2.);
        if em_pe.max(deitado) > em_pe.min(deitado) * 1.7 {
            return;
        }
        match v.iter_mut().find(|o| distancia(o.onde, onde) < o.modulo * 2. && (o.modulo / modulo).ln().abs() < 0.5) {
            Some(o) => {
                let n = o.vezes + 1.;
                let media = |a: f32, b: f32| (a * o.vezes + b) / n;
                *o = Olho { onde: [media(o.onde[0], onde[0]), media(o.onde[1], onde[1])], modulo: media(o.modulo, modulo), vezes: n };
            }
            None => v.push(Olho { onde, modulo, vezes: 1. }),
        }
    }

    /// As cinco faixas em volta de um ponto do meio, e a quanto dele está o meio de verdade.
    fn atravessar(&self, x: i32, y: i32, dx: i32, dy: i32) -> Option<([usize; 5], f32)> {
        let mut f = [0; 5];
        let mut fim = 0;
        for (sentido, ordem, de) in [(-1, [2, 1, 0], 0), (1, [2, 3, 4], 1)] {
            let mut i = de;
            for (k, qual) in ordem.into_iter().enumerate() {
                let antes = i;
                while self.em(x + dx * sentido * i, y + dy * sentido * i) == Some(k != 1) {
                    i += 1;
                }
                f[qual] += (i - antes) as usize;
            }
            fim = i;
        }
        Some((f, fim as f32 - (f[4] + f[3]) as f32 - f[2] as f32 / 2.)).filter(|(f, _)| !f.contains(&0))
    }

    // ---- as medidas ----

    /// O tamanho de um módulo, medido num olho na direção de outro: do meio até fora são três e meio.
    fn modulo(&self, de: Ponto, para: Ponto) -> Option<f32> {
        let d = distancia(de, para);
        let passo = [(para[0] - de[0]) / d, (para[1] - de[1]) / d];
        let lado = |s: f32| {
            let (mut n, mut cor) = (0, true);
            for i in 1..(d * 2.) as i32 {
                let t = i as f32 / 4. * s;
                let p = [de[0] + passo[0] * t, de[1] + passo[1] * t];
                let agora = self.em(p[0].floor() as i32, p[1].floor() as i32)?;
                if agora != cor {
                    (cor, n) = (agora, n + 1);
                    if n == 3 {
                        return Some(t.abs() / 3.5);
                    }
                }
            }
            None
        };
        match (lado(1.), lado(-1.)) {
            (Some(a), Some(b)) => Some((a + b) / 2.),
            (a, b) => a.or(b),
        }
    }

    /// O alvo pequeno, perto do quarto canto. Com ele a perspectiva fica certa.
    fn alvo(&self, perto: Ponto, u: Ponto, v: Ponto) -> Option<Ponto> {
        let ponto = |c: Ponto, i: f32, j: f32| [c[0] + u[0] * i + v[0] * j, c[1] + u[1] * i + v[1] * j];
        let nota = |c: Ponto| {
            (-2..=2).flat_map(|i: i32| (-2..=2).map(move |j: i32| (i, j))).filter(|(i, j)| self.no(ponto(c, *i as f32, *j as f32)) == (i.abs().max(j.abs()) != 1)).count()
        };
        let mut melhores: (usize, Vec<Ponto>) = (22, Vec::new());
        for i in -18..=18 {
            for j in -18..=18 {
                let c = ponto(perto, i as f32 / 3., j as f32 / 3.);
                let n = nota(c);
                if n > melhores.0 {
                    melhores = (n, Vec::new());
                }
                if n == melhores.0 {
                    melhores.1.push(c);
                }
            }
        }
        // Entre os que servem, os que estão juntos do mais perto do esperado.
        let mais_perto = *melhores.1.iter().min_by(|a, b| distancia(**a, perto).total_cmp(&distancia(**b, perto)))?;
        let modulo = u[0].hypot(u[1]);
        let juntos: Vec<_> = melhores.1.iter().filter(|p| distancia(**p, mais_perto) < modulo * 1.2).collect();
        let n = juntos.len() as f32;
        Some([juntos.iter().map(|p| p[0]).sum::<f32>() / n, juntos.iter().map(|p| p[1]).sum::<f32>() / n])
    }

    fn decifrar(&self, [canto, direita, baixo]: [Ponto; 3]) -> Option<String> {
        // Num plano visto de lado, os módulos encolhem de um olho até o outro. A média geométrica dos
        // dois diz quantos cabem no meio, e a razão, quanto o plano foge.
        let lado = |p: Ponto| {
            let (perto, longe) = (self.modulo(canto, p)?, self.modulo(p, canto)?);
            Some((distancia(canto, p) / (perto * longe).sqrt(), (perto / longe).sqrt() - 1.))
        };
        let ((a, foge_x), (b, foge_y)) = (lado(direita)?, lado(baixo)?);
        let versao = (((a + b) / 2. - 10.) / 4.).round() as i32;
        [0, 1, -1, 2, -2].into_iter().map(|d| versao + d).filter(|v| (1..=40).contains(v)).find_map(|v| self.com_versao(v as usize, [canto, direita, baixo], [foge_x, foge_y]))
    }

    fn com_versao(&self, v: usize, [canto, direita, baixo]: [Ponto; 3], foge: [f32; 2]) -> Option<String> {
        let molde = Qr::vazio(v);
        let l = molde.lado as f32;
        let vao = l - 7.;
        let eixo = |p: Ponto, foge: f32| [0, 1].map(|i| p[i] * (1. + foge) - canto[i]);
        let (x, y) = (eixo(direita, foge[0]), eixo(baixo, foge[1]));
        // Onde deve estar um ponto da diagonal, e quanto anda um módulo ali para cada lado.
        let diagonal = |n: f32| {
            let t = n / vao;
            let w = (1. + (foge[0] + foge[1]) * t).max(0.2);
            let p = [0, 1].map(|i| (canto[i] + (x[i] + y[i]) * t) / w);
            (p, [0, 1].map(|i| (x[i] - foge[0] * p[i]) / w / vao), [0, 1].map(|i| (y[i] - foge[1] * p[i]) / w / vao))
        };
        let (perto, u, d) = diagonal(vao - 3.);
        let alvo = if v > 1 { self.alvo(perto, u, d) } else { None };
        let (de, para) = alvo.map_or((l - 3.5, diagonal(vao).0), |a| (l - 6.5, a));
        let plano = Plano::novo([([3.5, 3.5], canto), ([l - 3.5, 3.5], direita), ([3.5, l - 3.5], baixo), ([de, de], para)])?;
        let mut q = molde.clone();
        for y in 0..q.lado {
            for x in 0..q.lado {
                let votos = [(0., 0.), (0.22, 0.), (-0.22, 0.), (0., 0.22), (0., -0.22)].into_iter().filter(|(i, j)| self.no(plano.em([x as f32 + 0.5 + i, y as f32 + 0.5 + j]))).count();
                q.preto[y * q.lado + x] = votos > 2;
            }
        }
        texto(&mut q)
    }
}

/// O tamanho de um módulo, quando as faixas estão na proporção de um olho: 1, 1, 3, 1 e 1.
fn proporcao(f: &[usize; 5]) -> Option<f32> {
    let m = f.iter().sum::<usize>() as f32 / 7.;
    let certo = f.iter().zip([1., 1., 3., 1., 1.]).all(|(n, q)| *n > 0 && (*n as f32 - q * m).abs() < q * m * 0.55 + 0.6);
    (m >= 1. && certo).then_some(m)
}

/// Os grupos de três olhos que podem ser os cantos de um código, dos mais parecidos aos menos. Vêm na
/// ordem: o canto, o da direita e o de baixo.
fn trios(v: &[Olho]) -> Vec<[Ponto; 3]> {
    let mut t = Vec::new();
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            for k in j + 1..v.len() {
                let tres = [v[i], v[j], v[k]];
                let (menor, maior) = tres.iter().fold((f32::MAX, 0f32), |(a, b), o| (a.min(o.modulo), b.max(o.modulo)));
                // O canto fica em frente ao lado maior.
                let frente = |n: usize| distancia(tres[(n + 1) % 3].onde, tres[(n + 2) % 3].onde);
                let c = (0..3).max_by(|a, b| frente(*a).total_cmp(&frente(*b))).unwrap();
                let (canto, a, b) = (tres[c].onde, tres[(c + 1) % 3].onde, tres[(c + 2) % 3].onde);
                let (la, lb, lc) = (distancia(canto, a), distancia(canto, b), frente(c));
                let torto = (la - lb).abs() / la.max(lb) + (lc * lc - la * la - lb * lb).abs() / (lc * lc);
                if maior > menor * 1.8 || la.min(lb) < maior * 9. || torto > 0.9 {
                    continue;
                }
                let gira = (a[0] - canto[0]) * (b[1] - canto[1]) - (a[1] - canto[1]) * (b[0] - canto[0]);
                let nota = torto + (maior / menor - 1.) - tres.iter().map(|o| o.vezes).sum::<f32>().min(60.) / 200.;
                t.push((nota, if gira > 0. { [canto, a, b] } else { [canto, b, a] }));
            }
        }
    }
    t.sort_by(|a, b| a.0.total_cmp(&b.0));
    t.into_iter().map(|(_, t)| t).collect()
}

/// Leva um ponto do desenho plano para onde ele aparece na foto.
struct Plano([f64; 8]);

impl Plano {
    fn novo(pares: [(Ponto, Ponto); 4]) -> Option<Self> {
        let mut m = [[0f64; 9]; 8];
        for (i, ([x, y], [u, v])) in pares.into_iter().enumerate() {
            let [x, y, u, v] = [x, y, u, v].map(f64::from);
            m[i * 2] = [x, y, 1., 0., 0., 0., -u * x, -u * y, u];
            m[i * 2 + 1] = [0., 0., 0., x, y, 1., -v * x, -v * y, v];
        }
        for c in 0..8 {
            let p = (c..8).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
            m.swap(c, p);
            if m[c][c].abs() < 1e-9 {
                return None;
            }
            let base = m[c];
            for (i, linha) in m.iter_mut().enumerate() {
                let f = if i == c { 0. } else { linha[c] / base[c] };
                linha.iter_mut().zip(base).for_each(|(a, b)| *a -= f * b);
            }
        }
        Some(Self(std::array::from_fn(|i| m[i][8] / m[i][i])))
    }

    fn em(&self, [x, y]: Ponto) -> Ponto {
        let (x, y, h) = (f64::from(x), f64::from(y), &self.0);
        let w = h[6] * x + h[7] * y + 1.;
        [((h[0] * x + h[1] * y + h[2]) / w) as f32, ((h[3] * x + h[4] * y + h[5]) / w) as f32]
    }
}

// ---- do desenho ao texto ----

/// Lê um código já alinhado, mesmo com alguns pontos errados.
fn texto(q: &mut Qr) -> Option<String> {
    let v = (q.lado - 17) / 4;
    let (d, _) = (0..2)
        .flat_map(|copia| {
            let visto = (0..15).fold(0, |b, i| {
                let (x, y) = lugar_do_formato(q.lado, i)[copia];
                b | usize::from(q.preto(x, y)) << i
            });
            (0..32).map(move |d| (d, (bits_do_formato(d) ^ visto).count_ones()))
        })
        .filter(|(_, erros)| *erros <= 3)
        .min_by_key(|(_, erros)| *erros)?;
    let (correcao, m) = (d >> 3, d & 7);
    let ordem = q.ordem();
    let mut bytes = vec![0u8; capacidade(v)];
    for (n, i) in ordem.into_iter().take(bytes.len() * 8).enumerate() {
        let bit = q.preto[i] ^ mascara(m, i % q.lado, i / q.lado);
        bytes[n / 8] |= u8::from(bit) << (7 - n % 8);
    }
    abrir(v, &separar(v, correcao, &bytes)?)
}

/// Desfaz a mistura dos blocos e conserta cada um.
fn separar(v: usize, correcao: usize, bytes: &[u8]) -> Option<Vec<u8>> {
    let (c, blocos) = partes(correcao, v);
    let curtos = blocos - bytes.len() % blocos;
    let curto = bytes.len() / blocos - c;
    let mut b: Vec<Vec<u8>> = vec![Vec::with_capacity(curto + 1 + c); blocos];
    let mut vem = bytes.iter();
    for i in 0..=curto {
        let de = if i == curto { curtos } else { 0 };
        b[de..].iter_mut().for_each(|x| x.extend(vem.next()));
    }
    for _ in 0..c {
        b.iter_mut().for_each(|x| x.extend(vem.next()));
    }
    let mut s = Vec::with_capacity(bytes.len());
    for mut x in b {
        consertar(&mut x, c)?;
        s.extend_from_slice(&x[..x.len() - c]);
    }
    Some(s)
}

const POTENCIAS: [u8; 255] = {
    let (mut t, mut n, mut i) = ([0u8; 255], 1u8, 0);
    while i < 255 {
        t[i] = n;
        n = (n << 1) ^ ((n >> 7) * 0x1d);
        i += 1;
    }
    t
};

fn potencia(n: usize) -> u8 {
    POTENCIAS[n % 255]
}
fn inverso(n: u8) -> u8 {
    potencia(255 - POTENCIAS.iter().position(|p| *p == n).unwrap_or(0))
}
/// O valor de um polinômio, com o termo de menor grau na frente.
fn valor(p: &[u8], x: u8) -> u8 {
    p.iter().rev().fold(0, |a, b| vezes(a, x) ^ b)
}

/// Reed Solomon: acha os bytes errados de um bloco e os conserta. Nulo quando são demais.
fn consertar(b: &mut [u8], c: usize) -> Option<()> {
    let sintomas: Vec<u8> = (0..c).map(|i| b.iter().fold(0, |a, x| vezes(a, potencia(i)) ^ x)).collect();
    if sintomas.iter().all(|s| *s == 0) {
        return Some(());
    }
    // Berlekamp e Massey: o polinômio que diz onde estão os erros.
    let (mut lugar, mut antes) = (vec![1u8], vec![1u8]);
    let (mut erros, mut atraso, mut velho) = (0, 1, 1u8);
    for i in 0..c {
        let d = (1..=erros.min(lugar.len() - 1)).fold(sintomas[i], |a, j| a ^ vezes(lugar[j], sintomas[i - j]));
        if d == 0 {
            atraso += 1;
            continue;
        }
        let copia = lugar.clone();
        let f = vezes(d, inverso(velho));
        lugar.resize(lugar.len().max(antes.len() + atraso), 0);
        antes.iter().enumerate().for_each(|(j, x)| lugar[j + atraso] ^= vezes(f, *x));
        if 2 * erros <= i {
            (erros, antes, velho, atraso) = (i + 1 - erros, copia, d, 1);
        } else {
            atraso += 1;
        }
    }
    while lugar.last() == Some(&0) {
        lugar.pop();
    }
    if lugar.len() != erros + 1 || erros * 2 > c {
        return None;
    }
    // Forney: quanto vale cada erro.
    let quanto: Vec<u8> = (0..c).map(|i| (0..=i.min(erros)).fold(0, |a, j| a ^ vezes(lugar[j], sintomas[i - j]))).collect();
    let muda: Vec<u8> = (1..lugar.len()).map(|i| if i % 2 == 1 { lugar[i] } else { 0 }).collect();
    let n = b.len();
    let mut achados = 0;
    for i in 0..n {
        let (x, volta) = (potencia(n - 1 - i), potencia(255 - (n - 1 - i) % 255));
        if valor(&lugar, volta) != 0 {
            continue;
        }
        achados += 1;
        b[i] ^= vezes(x, vezes(valor(&quanto, volta), inverso(valor(&muda, volta))));
    }
    (achados == erros).then_some(())
}

struct Bits<'a>(&'a [u8], usize);

impl Bits<'_> {
    fn tomar(&mut self, n: usize) -> Option<usize> {
        if self.1 + n > self.0.len() * 8 {
            return None;
        }
        let v = (self.1..self.1 + n).fold(0, |a, i| a << 1 | usize::from(self.0[i / 8] >> (7 - i % 8) & 1));
        self.1 += n;
        Some(v)
    }
}

/// Junta os pedaços de texto, cada um escrito do seu jeito.
fn abrir(v: usize, bytes: &[u8]) -> Option<String> {
    const LETRAS: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    let conta = |t: [usize; 3]| t[usize::from(v > 9) + usize::from(v > 26)];
    let mut b = Bits(bytes, 0);
    let mut s = Vec::new();
    while let Some(modo) = b.tomar(4) {
        match modo {
            0 => break,
            1 => {
                let mut n = b.tomar(conta([10, 12, 14]))?;
                while n > 0 {
                    let q = n.min(3);
                    let x = b.tomar(q * 3 + 1)?;
                    s.extend(format!("{x:0q$}").bytes());
                    n -= q;
                }
            }
            2 => {
                let mut n = b.tomar(conta([9, 11, 13]))?;
                while n > 0 {
                    let par = n > 1;
                    let x = b.tomar(if par { 11 } else { 6 })?;
                    if par {
                        s.push(*LETRAS.get(x / 45)?);
                    }
                    s.push(LETRAS[x % 45]);
                    n -= 1 + usize::from(par);
                }
            }
            // Um código partido em vários, e a marca de quem o escreveu: nada disso muda o texto.
            3 => _ = b.tomar(16)?,
            4 => {
                for _ in 0..b.tomar(conta([8, 16, 16]))? {
                    s.push(b.tomar(8)? as u8);
                }
            }
            5 => {}
            7 => {
                let n = b.tomar(8)?;
                _ = b.tomar(if n < 128 { 0 } else if n < 192 { 8 } else { 16 })?;
            }
            9 => _ = b.tomar(8)?,
            _ => return None,
        }
    }
    // Quem não escreve em UTF-8 costuma escrever em Latin 1.
    Some(String::from_utf8(s).unwrap_or_else(|e| e.as_bytes().iter().map(|b| char::from(*b)).collect())).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod testes {
    use super::*;

    const LINK: &str = "vigilia://parear?v=1&url=https%3A%2F%2Ffarol.exemplo.ts.net%3A8443&code=aB_3-x9QmZr7Lw2VtYc5Nd8KpHs4";

    /// Números sempre iguais, para uma foto ruim ser ruim do mesmo jeito.
    struct Sorte(u32);
    impl Sorte {
        fn um(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) as f32 / 16_777_216.
        }
    }

    /// A foto de um código com os cantos nestes lugares, desfocada, com sombra de um lado e chuvisco.
    fn foto(q: &Qr, l: usize, a: usize, cantos: [Ponto; 4], chuvisco: f32) -> Vec<u8> {
        let n = q.lado as f32;
        let volta = Plano::novo([(cantos[0], [-4., -4.]), (cantos[1], [n + 4., -4.]), (cantos[2], [-4., n + 4.]), (cantos[3], [n + 4., n + 4.])]).unwrap();
        let mut s = Sorte(7);
        let mut v = Vec::with_capacity(l * a);
        for y in 0..a {
            for x in 0..l {
                // Nove amostras dentro e em volta do ponto fazem o desfoque.
                let mut luz = 0.;
                for i in 0..9 {
                    let p = volta.em([x as f32 + (i % 3) as f32 * 0.7 - 0.2, y as f32 + (i / 3) as f32 * 0.7 - 0.2]);
                    let fora = p.iter().any(|c| *c < -4. || *c >= n + 4.);
                    let preto = p.iter().all(|c| *c >= 0. && *c < n) && q.preto(p[0] as usize, p[1] as usize);
                    luz += if fora { 0.35 } else if preto { 0.12 } else { 0.92 };
                }
                let sombra = 0.45 + 0.55 * x as f32 / l as f32;
                v.push(((luz / 9. * sombra + (s.um() - 0.5) * chuvisco) * 255.).clamp(0., 255.) as u8);
            }
        }
        v
    }

    #[test]
    fn le_o_que_a_camera_ve() {
        let q = Qr::novo(LINK).unwrap();
        for (nome, cantos, chuvisco) in [
            ("de frente", [[340., 180.], [940., 180.], [340., 780.], [940., 780.]], 0.05),
            ("pequeno", [[500., 300.], [760., 300.], [500., 560.], [760., 560.]], 0.05),
            ("girado", [[640., 90.], [1010., 460.], [270., 460.], [640., 830.]], 0.05),
            ("de cabeça para baixo", [[940., 780.], [340., 780.], [940., 180.], [340., 180.]], 0.05),
            ("de lado", [[360., 200.], [900., 270.], [330., 800.], [880., 690.]], 0.05),
            ("com muito chuvisco", [[300., 150.], [960., 190.], [320., 820.], [930., 800.]], 0.3),
            ("enchendo a foto", [[160., 0.], [1120., 0.], [160., 960.], [1120., 960.]], 0.05),
        ] {
            assert_eq!(ler(1280, 960, &foto(&q, 1280, 960, cantos, chuvisco)).as_deref(), Some(LINK), "{nome}");
        }
    }

    #[test]
    fn le_do_menor_ao_maior() {
        for n in [1, 20, 60, 150, 400, 900] {
            let t: String = (' '..='z').cycle().skip(n).take(n).chain("ção".chars()).collect();
            let q = Qr::novo(&t).unwrap();
            let l = (q.lado + 8) * 5;
            let c = l as f32;
            let f = foto(&q, l + 40, l + 40, [[20., 20.], [c + 20., 22.], [18., c + 20.], [c + 20., c + 17.]], 0.04);
            assert_eq!(ler(l + 40, l + 40, &f), Some(t), "{n}");
        }
    }

    #[test]
    fn conserta_o_que_estiver_coberto() {
        let q = Qr::novo(LINK).unwrap();
        let mut f = foto(&q, 800, 800, [[60., 60.], [740., 60.], [60., 740.], [740., 740.]], 0.04);
        // Um dedo por cima de um pedaço do meio.
        for y in 400..490 {
            f[y * 800 + 400..y * 800 + 500].fill(90);
        }
        assert_eq!(ler(800, 800, &f).as_deref(), Some(LINK));
    }

    #[test]
    fn nada_onde_nao_ha_codigo() {
        let mut s = Sorte(3);
        let f: Vec<u8> = (0..640 * 480).map(|i| if (i / 640 / 9 + i % 640 / 13) % 2 == 0 { 40 } else { (s.um() * 255.) as u8 }).collect();
        assert_eq!(ler(640, 480, &f), None);
        assert_eq!(ler(640, 480, &[0; 640 * 480]), None);
        assert_eq!(ler(640, 480, &[0; 10]), None);
    }

    #[test]
    fn conserta_ate_a_metade_da_correcao() {
        let dados: Vec<u8> = (0..60).map(|i| (i * 7 + 3) as u8).collect();
        let mut bloco = dados.clone();
        bloco.extend(super::super::resto(&dados, &super::super::divisor(20)));
        for erros in 0..=10 {
            let mut b = bloco.clone();
            (0..erros).for_each(|i| b[i * 7 + 1] ^= (i * 31 + 5) as u8);
            assert!(consertar(&mut b, 20).is_some());
            assert_eq!(b, bloco, "{erros} erros");
        }
        let mut b = bloco.clone();
        (0..14).for_each(|i| b[i * 5] ^= 0x5a);
        assert!(consertar(&mut b, 20).is_none() || b != bloco);
    }

    /// Só roda onde há outro gerador instalado: as quatro correções e os textos que não são bytes.
    #[test]
    fn le_o_que_os_outros_escrevem() {
        for nivel in ["L", "M", "Q", "H"] {
            for t in [LINK, "0123456789012345678901234567890123456789", "SO MAIUSCULAS E NUMEROS 123 $%", "ação e coração, três vezes"] {
                let Ok(o) = std::process::Command::new("qrencode").args(["-l", nivel, "-s", "4", "-m", "4", "-t", "PNG", "-o", "-", t]).output() else {
                    eprintln!("sem qrencode");
                    return;
                };
                let i = image::load_from_memory(&o.stdout).unwrap().to_luma8();
                assert_eq!(ler(i.width() as usize, i.height() as usize, &i).as_deref(), Some(t), "{nivel}");
            }
        }
    }
}
