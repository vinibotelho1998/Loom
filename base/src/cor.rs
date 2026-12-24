//! Cores calculadas em OKLCH. Nesse espaço, duas cores com a mesma luz parecem de fato
//! igualmente claras, então o tema claro e o escuro saem da mesma conta.
use egui::Color32;

fn para_linear(luz: f32, a: f32, b: f32) -> [f32; 3] {
    let l = (luz + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (luz - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (luz - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn para_tela(v: f32) -> u8 {
    let v = v.clamp(0., 1.);
    let g = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 };
    (g * 255.).round() as u8
}

fn da_tela(v: u8) -> f32 {
    let v = f32::from(v) / 255.;
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// Luz de 0 a 1, croma de 0 a cerca de 0,3 e matiz em graus. Cor que não existe na tela
/// perde croma até existir, sem mudar de luz nem de matiz.
pub fn oklch(luz: f32, croma: f32, matiz: f32) -> Color32 {
    let (sen, cos) = matiz.to_radians().sin_cos();
    let conta = |c: f32| para_linear(luz, c * cos, c * sen);
    let cabe = |rgb: &[f32; 3]| rgb.iter().all(|v| (-0.0005..=1.0005).contains(v));
    let mut rgb = conta(croma);
    if !cabe(&rgb) {
        let (mut menor, mut maior) = (0., croma);
        for _ in 0..18 {
            let meio = (menor + maior) / 2.;
            if cabe(&conta(meio)) { menor = meio } else { maior = meio }
        }
        rgb = conta(menor);
    }
    Color32::from_rgb(para_tela(rgb[0]), para_tela(rgb[1]), para_tela(rgb[2]))
}

/// Luz, a e b de uma cor opaca.
fn para_oklab(c: Color32) -> [f32; 3] {
    let (r, g, b) = (da_tela(c.r()), da_tela(c.g()), da_tela(c.b()));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

/// Luz, croma e matiz em graus de uma cor opaca, o caminho de volta de `oklch`.
pub fn partes(c: Color32) -> [f32; 3] {
    let [l, a, b] = para_oklab(c);
    [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.)]
}

/// O avesso de uma cor: o branco fica com a luz `branco`, o preto com a luz `preto`, e o matiz é o mesmo.
pub fn virar(c: Color32, branco: f32, preto: f32) -> Color32 {
    let [l, a, b] = para_oklab(c);
    let croma = a.hypot(b);
    oklch(preto + (branco - preto) * l.clamp(0., 1.), if croma < 0.004 { 0. } else { croma * 0.92 }, b.atan2(a).to_degrees())
}

/// Mistura duas cores opacas. Com t em 0 sai a primeira, com t em 1 a segunda.
pub fn misturar(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0., 1.);
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// A mesma cor com transparência.
pub fn com_alfa(cor: Color32, alfa: f32) -> Color32 {
    cor.gamma_multiply(alfa.clamp(0., 1.))
}

fn brilho(cor: Color32) -> f32 {
    0.2126 * da_tela(cor.r()) + 0.7152 * da_tela(cor.g()) + 0.0722 * da_tela(cor.b())
}

/// Contraste entre duas cores opacas, de 1 a 21. Texto comum pede 4,5.
pub fn contraste(a: Color32, b: Color32) -> f32 {
    let (a, b) = (brilho(a), brilho(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn extremos_sao_preto_e_branco() {
        assert_eq!(oklch(0., 0., 0.), Color32::from_rgb(0, 0, 0));
        assert_eq!(oklch(1., 0., 0.), Color32::from_rgb(255, 255, 255));
    }

    #[test]
    fn vermelho_conhecido() {
        // oklch(0.628 0.2577 29.23) é o vermelho puro da tela.
        let c = oklch(0.628, 0.2577, 29.23);
        assert!(c.r() >= 253 && c.g() <= 6 && c.b() <= 6, "{c:?}");
    }

    #[test]
    fn cor_impossivel_perde_croma_e_guarda_a_luz() {
        let forte = oklch(0.8, 0.4, 145.);
        let cinza = oklch(0.8, 0., 145.);
        assert!((brilho(forte) - brilho(cinza)).abs() < 0.09);
    }

    #[test]
    fn o_avesso_troca_a_luz_e_guarda_o_matiz() {
        assert_eq!(virar(Color32::WHITE, 0.2, 0.93), oklch(0.2, 0., 0.));
        assert_eq!(virar(Color32::BLACK, 0.2, 0.93), oklch(0.93, 0., 0.));
        let azul = virar(oklch(0.4, 0.12, 255.), 0.2, 0.93);
        let [l, a, b] = para_oklab(azul);
        assert!(l > 0.6 && (b.atan2(a).to_degrees().rem_euclid(360.) - 255.).abs() < 3., "{l}");
    }

    #[test]
    fn contraste_conhecido() {
        assert!((contraste(Color32::BLACK, Color32::WHITE) - 21.).abs() < 0.01);
    }
}
