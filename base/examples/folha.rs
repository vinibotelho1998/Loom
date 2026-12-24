//! Junta todos os ícones numa imagem só, para conferir os desenhos: `cargo run --example folha -- saida.png`.
use base::{cor::misturar, icones::Icone};
use egui::Color32;

fn main() {
    let saida = std::env::args().nth(1).expect("diga o arquivo de saída");
    let (coluna, linha, colunas) = (150usize, 92usize, 12usize);
    let linhas = Icone::TODOS.len().div_ceil(colunas);
    let (largura, altura) = (coluna * colunas, linha * linhas);
    let (fundo, cor) = (Color32::from_rgb(33, 30, 26), Color32::from_rgb(232, 228, 220));
    let mut img = image::RgbImage::from_pixel(largura as u32, altura as u32, image::Rgb([fundo.r(), fundo.g(), fundo.b()]));
    for (i, icone) in Icone::TODOS.iter().enumerate() {
        let (x0, y0) = (i % colunas * coluna, i / colunas * linha);
        let mut x = x0 + 8;
        for lado in [64usize, 24, 18, 16] {
            let c = icone.cobertura(lado as u16);
            for y in 0..lado {
                for dx in 0..lado {
                    let p = misturar(fundo, cor, f32::from(c[(dx, y)].a()) / 255.);
                    img.put_pixel((x + dx) as u32, (y0 + 14 + (64 - lado) / 2 + y) as u32, image::Rgb([p.r(), p.g(), p.b()]));
                }
            }
            x += lado + 5;
        }
    }
    img.save(saida).expect("não consegui salvar");
}
