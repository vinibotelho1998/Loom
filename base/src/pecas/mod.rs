//! As peças da tela. Todas são pintadas aqui, sem o visual pronto do egui, e todas avisam o
//! leitor de tela e aceitam o teclado.
mod amostra;
mod avatar;
mod botao;
mod brilho;
mod campo;
mod escolha;
mod estado;
mod janela;
mod lista;
mod menu;
mod paleta;
mod recado;
mod valor;

pub use amostra::{Prontas, amostra, bolinha, cor_de, de_hsv, degrade, ler_cor, texto_de};
pub use avatar::{avatar, cor_do_nome, letra_do_nome, pintar_avatar};
pub use botao::{Botao, Tipo};
pub use brilho::{Arco, curva, degrade_redondo, luz, pintar_vidro};
pub use campo::Campo;
pub use escolha::{Aba, Marca, abas, caixa, chave, deslizante, interruptor, nome_e_valor, opcao, pintar_caixa, regua, seletor};
pub use estado::{etiqueta, faixa, girando, largura_da_etiqueta, pintar_etiqueta, pintar_girando, progresso, tecla, vazio};
pub use janela::{Janela, rodape};
pub use lista::{Corte, dentro, divisoria, do_fim, em_fila, ilha, linhas, linhas_de, pintar_ilha};
pub use menu::{Item, Menu, balao_do_botao, balao_em, menu_aberto, menu_de_contexto, menu_do_botao, menu_em};
pub use paleta::{Entrada, Paleta, parecido};
pub use recado::{Recados, TomDoRecado};
pub use valor::Valor;

use crate::{cor::com_alfa, tema::cores};
use egui::{
    Color32, CornerRadius, FocusDirection, FontId, Galley, Label, Painter, Rect, Response, RichText, Stroke, StrokeKind, TextWrapMode, Ui,
    epaint::text::{LayoutJob, TextFormat, TextWrapping},
};
use std::sync::Arc;

/// O foco chegou pelo teclado, então vale mostrar o anel.
pub fn foco_do_teclado(resp: &Response) -> bool {
    resp.has_focus() && resp.focused_via().is_some_and(|d| d != FocusDirection::None)
}

/// O anel de quem anda pelo teclado.
pub fn anel(p: &Painter, onde: Rect, raio: u8) {
    p.rect_stroke(onde.expand(1.), CornerRadius::same(raio.saturating_add(1)), Stroke::new(2., com_alfa(cores().destaque, 0.7)), StrokeKind::Outside);
}

/// De 0 a 1 conforme o ponteiro chega e sai.
pub fn sobre(ui: &Ui, resp: &Response, preso: bool) -> f32 {
    ui.ctx().animate_bool_with_time(resp.id.with("sobre"), preso || resp.hovered(), 0.09)
}

/// Um texto numa linha só, com reticências se não couber.
pub fn cortado(p: &Painter, texto: &str, fonte: FontId, cor: Color32, largura: f32) -> Arc<Galley> {
    let mut obra = LayoutJob::single_section(texto.to_owned(), TextFormat::simple(fonte, cor));
    obra.wrap = TextWrapping::truncate_at_width(largura.max(1.));
    obra.break_on_newline = false;
    p.layout_job(obra)
}

/// Pinta um texto cortado, centrado na altura da linha, e devolve onde ele terminou.
pub fn escrever(p: &Painter, onde: Rect, texto: &str, fonte: FontId, cor: Color32) -> f32 {
    if onde.width() < 4. {
        return onde.left();
    }
    let g = cortado(p, texto, fonte, cor, onde.width());
    let fim = onde.left() + g.size().x;
    p.galley(egui::pos2(onde.left(), onde.center().y - g.size().y / 2.), g, cor);
    fim
}

/// O mesmo, encostado na direita. Devolve onde ele começou.
pub fn escrever_fim(p: &Painter, onde: Rect, texto: &str, fonte: FontId, cor: Color32) -> f32 {
    let g = cortado(p, texto, fonte, cor, onde.width());
    let inicio = onde.right() - g.size().x;
    p.galley(egui::pos2(inicio, onde.center().y - g.size().y / 2.), g, cor);
    inicio
}

/// Um parágrafo, que quebra onde precisar.
pub fn paragrafo(ui: &mut Ui, texto: impl Into<String>, fonte: FontId, cor: Color32) -> Response {
    ui.add(Label::new(RichText::new(texto).font(fonte).color(cor)).wrap())
}

/// Um parágrafo que a pessoa pode marcar e copiar.
pub fn paragrafo_copiavel(ui: &mut Ui, texto: impl Into<String>, fonte: FontId, cor: Color32) -> Response {
    ui.add(Label::new(RichText::new(texto).font(fonte).color(cor)).wrap().selectable(true))
}

/// Uma linha, com reticências e o texto inteiro na dica quando não cabe.
pub fn linha(ui: &mut Ui, texto: impl Into<String>, fonte: FontId, cor: Color32) -> Response {
    ui.add(Label::new(RichText::new(texto).font(fonte).color(cor)).wrap_mode(TextWrapMode::Truncate))
}

/// Dica com o atalho do lado.
pub fn dica(resp: Response, texto: &str, atalho: Option<&str>) -> Response {
    if texto.is_empty() && atalho.is_none() {
        return resp;
    }
    resp.on_hover_ui(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            ui.add(Label::new(RichText::new(texto).font(crate::tema::normal(12.5)).color(cores().texto)).wrap_mode(TextWrapMode::Extend));
            if let Some(a) = atalho {
                tecla(ui, a);
            }
        });
    })
}
