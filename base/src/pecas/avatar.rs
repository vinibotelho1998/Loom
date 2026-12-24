use crate::{cor::oklch, tema::{cores, forte}};
use egui::{Align2, Color32, Painter, Rect, Response, Sense, TextureId, Ui, pos2, vec2};

/// Uma cor sempre igual para o mesmo nome.
pub fn cor_do_nome(nome: &str) -> Color32 {
    let conta = nome.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    let matiz = (conta % 360) as f32;
    if cores().escuro { oklch(0.46, 0.085, matiz) } else { oklch(0.84, 0.075, matiz) }
}

fn iniciais(nome: &str) -> String {
    let limpo: Vec<&str> = nome.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let primeira = |p: &str| p.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    match limpo[..] {
        [] => "?".into(),
        [um] => primeira(um),
        [um, .., ultimo] => primeira(um) + &primeira(ultimo),
    }
}

/// O retrato redondo de uma pessoa: a foto, se houver, ou as iniciais.
pub fn pintar_avatar(p: &Painter, onde: Rect, nome: &str, foto: Option<TextureId>) {
    let raio = onde.width() / 2.;
    if let Some(t) = foto {
        let mut img = egui::epaint::RectShape::filled(onde, egui::CornerRadius::same(raio.min(255.) as u8), Color32::WHITE);
        img = img.with_texture(t, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)));
        p.add(img);
        return;
    }
    p.circle_filled(onde.center(), raio, cor_do_nome(nome));
    p.text(onde.center(), Align2::CENTER_CENTER, iniciais(nome), forte((onde.width() * 0.4).max(8.)), letra_do_nome());
}

/// A cor de letra que se lê em cima de `cor_do_nome`.
pub fn letra_do_nome() -> Color32 {
    if cores().escuro { Color32::from_white_alpha(225) } else { Color32::from_black_alpha(190) }
}

pub fn avatar(ui: &mut Ui, nome: &str, foto: Option<TextureId>, lado: f32) -> Response {
    let (onde, resp) = ui.allocate_exact_size(vec2(lado, lado), Sense::hover());
    pintar_avatar(ui.painter(), onde, nome, foto);
    resp
}

#[cfg(test)]
mod testes {
    use super::iniciais;

    #[test]
    fn iniciais_de_nomes_variados() {
        assert_eq!(iniciais("Vinicius Botelho"), "VB");
        assert_eq!(iniciais("ana maria de souza"), "AS");
        assert_eq!(iniciais("dependabot[bot]"), "DB");
        assert_eq!(iniciais("érica"), "É");
        assert_eq!(iniciais(""), "?");
    }
}
