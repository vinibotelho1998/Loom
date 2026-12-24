//! As cores do terminal, no claro e no escuro.
use crate::terminal::{CoresDoTema, cor_das_256};
use egui::Color32;

pub const PALETAS: [(&str, &str); 4] = [("loom", "Loom"), ("grafite", "Grafite"), ("solar", "Solar"), ("contraste", "Alto contraste")];

type Rgb = (u8, u8, u8);

const fn h(n: u32) -> Rgb {
    ((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

const fn todas(v: [u32; 16]) -> [Rgb; 16] {
    let mut r = [(0, 0, 0); 16];
    let mut i = 0;
    while i < 16 {
        r[i] = h(v[i]);
        i += 1;
    }
    r
}

pub fn paleta(nome: &str, escuro: bool) -> CoresDoTema {
    let (frente, fundo, cursor, basicas) = match (nome, escuro) {
        ("grafite", true) => (
            0xDADCE0, 0x17181A, 0xF2F3F5,
            [0x33363B, 0xE8776E, 0x8CC07A, 0xDDB45F, 0x7AA6E8, 0xC291DD, 0x69BFC4, 0xC3C7CD, 0x757B84, 0xF6948B, 0xA6D694, 0xF0CC7E, 0x99BFF7, 0xD8ACF0, 0x88D8DC, 0xF4F5F7],
        ),
        ("grafite", false) => (
            0x25282C, 0xFBFBFB, 0x25282C,
            [0x25282C, 0xB93A32, 0x38762B, 0x8A6100, 0x2A62B5, 0x8740A8, 0x10737B, 0x71767E, 0x5A6068, 0xD04A41, 0x458A36, 0xA17306, 0x3A75CC, 0x9A54BB, 0x1D868F, 0xA2A7AF],
        ),
        ("solar", true) => (
            0xA7B6B7, 0x002B36, 0xEEE8D5,
            [0x0B3B47, 0xE4554F, 0x96A616, 0xC5980F, 0x3E9BDD, 0xDD5493, 0x36AFA6, 0xD9D3C0, 0x6C858C, 0xEE7A6B, 0xB3C33A, 0xDEB43A, 0x6BB7EE, 0xEC7DB0, 0x5FC9C1, 0xFDF6E3],
        ),
        ("solar", false) => (
            0x4B626A, 0xFDF6E3, 0x073642,
            [0x073642, 0xC72F2C, 0x687600, 0x946F00, 0x1F74B0, 0xBC2E76, 0x1D7E77, 0x6D7979, 0x5C717A, 0xD5483F, 0x6C7B00, 0x987200, 0x267DBA, 0xCB4487, 0x1F857E, 0xA9B0AC],
        ),
        ("contraste", true) => (
            0xFFFFFF, 0x000000, 0xFFFFFF,
            [0x2B2B2B, 0xFF6B63, 0x5DE36A, 0xFFD54A, 0x73B0FF, 0xEB92FF, 0x4FE6E6, 0xDEDEDE, 0x9A9A9A, 0xFF9089, 0x8CF296, 0xFFE27D, 0x9CC8FF, 0xF3B4FF, 0x8CF3F3, 0xFFFFFF],
        ),
        ("contraste", false) => (
            0x000000, 0xFFFFFF, 0x000000,
            [0x000000, 0xA3130B, 0x0B5E12, 0x6B4A00, 0x0A43A8, 0x72148F, 0x005C63, 0x545454, 0x3D3D3D, 0xBF1E15, 0x14731C, 0x7E5800, 0x1557CC, 0x8A25AB, 0x0A6F77, 0x808080],
        ),
        (_, true) => (
            0xE4E0EF, 0x15131C, 0xB79CFF,
            [0x3A3548, 0xF0737A, 0x7FCB8C, 0xE6B765, 0x82A6F8, 0xC495F7, 0x67C7CF, 0xCBC5DA, 0x807A93, 0xFB959A, 0x9FE0A8, 0xF4CE8A, 0xA2BEFF, 0xDAB6FF, 0x8CDDE3, 0xF6F3FC],
        ),
        (_, false) => (
            0x2B2538, 0xFDFCFF, 0x6B45D8,
            [0x2B2538, 0xBE3343, 0x2C7740, 0x8C6000, 0x3659C4, 0x8138C4, 0x0D7580, 0x77708A, 0x5F5872, 0xD54655, 0x398B4E, 0xA3730A, 0x486EDC, 0x9650D8, 0x1B8894, 0xA8A2B8],
        ),
    };
    CoresDoTema { frente: h(frente), fundo: h(fundo), cursor: h(cursor), basicas: todas(basicas), escuro }
}

pub fn cor((r, g, b): Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// As 256 cores de uma paleta, prontas para pintar.
pub fn as_256(t: &CoresDoTema) -> [Color32; 256] {
    std::array::from_fn(|i| cor(cor_das_256(i as u8, &t.basicas)))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tudo_se_le_sobre_o_fundo() {
        for (nome, _) in PALETAS {
            for escuro in [true, false] {
                let p = paleta(nome, escuro);
                let fundo = cor(p.fundo);
                assert!(base::cor::contraste(cor(p.frente), fundo) > 5.5, "{nome} {escuro}");
                for (i, c) in p.basicas.iter().enumerate() {
                    // Preto no escuro e branco no claro são usados como fundo.
                    let menor = if escuro && i == 0 || !escuro && i == 15 { 1. } else if i == 8 { 3.5 } else { 3.8 };
                    let k = base::cor::contraste(cor(*c), fundo);
                    assert!(k > menor, "{nome} {escuro} {i}: {k:.2}");
                }
            }
        }
    }
}
