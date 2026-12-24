use crate::{
    icones::{self, Icone},
    tema::{cores, media, normal, raio_da_ilha, raio_do_item},
};
use egui::{Align2, Area, Context, CornerRadius, Frame, Id, Key, Margin, Modal, Modifiers, Order, Rect, Sense, Stroke, UiKind, WidgetInfo, accesskit::Role, pos2, vec2};

/// Um destino ou uma ação que a paleta encontra.
#[derive(Clone, Debug)]
pub struct Entrada<T> {
    pub valor: T,
    pub icone: Icone,
    pub nome: String,
    /// Onde fica ou o que faz, em letra apagada.
    pub detalhe: String,
    pub atalho: String,
}

/// Quanto um texto combina com o que foi digitado. Maior é melhor, e nada quer dizer que não
/// combina. As letras precisam aparecer na ordem, de preferência juntas e no começo de palavra.
pub fn parecido(procura: &str, texto: &str) -> Option<i32> {
    if procura.is_empty() {
        return Some(0);
    }
    let alvo: Vec<char> = crate::texto::sem_acento(texto).chars().collect();
    let pedido: Vec<char> = crate::texto::sem_acento(procura).chars().filter(|c| !c.is_whitespace()).collect();
    let mut pontos = 0;
    let mut i = 0;
    let mut anterior: Option<usize> = None;
    for letra in &pedido {
        let achou = (i..alvo.len()).find(|j| alvo[*j] == *letra).map(|primeiro| {
            // Prefere o começo de uma palavra, se houver um mais adiante.
            let inicio = (primeiro..alvo.len()).find(|j| alvo[*j] == *letra && (*j == 0 || !alvo[*j - 1].is_alphanumeric()));
            match (anterior, inicio) {
                (Some(a), _) if primeiro == a + 1 => primeiro,
                (_, Some(c)) if c - primeiro < 24 => c,
                _ => primeiro,
            }
        })?;
        pontos += 10;
        if anterior == Some(achou.wrapping_sub(1)) {
            pontos += 14;
        }
        if achou == 0 || !alvo[achou - 1].is_alphanumeric() {
            pontos += 12;
        }
        pontos -= (achou - i).min(12) as i32;
        anterior = Some(achou);
        i = achou + 1;
    }
    Some(pontos * 4 - alvo.len().min(120) as i32)
}

/// Busca de comandos e lugares, aberta pelo teclado.
#[derive(Default)]
pub struct Paleta {
    pub aberta: bool,
    pub texto: String,
    escolhida: usize,
    nova: bool,
}

impl Paleta {
    pub fn abrir(&mut self) {
        *self = Self { aberta: true, nova: true, ..Default::default() };
    }

    /// Mostra e devolve o que a pessoa escolheu.
    pub fn ver<T: Clone>(&mut self, ctx: &Context, vazio: &str, entradas: impl Fn(&str) -> Vec<Entrada<T>>) -> Option<T> {
        if !self.aberta {
            return None;
        }
        let c = cores();
        let mut achadas: Vec<(i32, Entrada<T>)> = entradas(&self.texto)
            .into_iter()
            .filter_map(|e| {
                let nome = parecido(&self.texto, &e.nome);
                let detalhe = parecido(&self.texto, &format!("{} {}", e.nome, e.detalhe)).map(|p| p - 60);
                nome.max(detalhe).map(|p| (p, e))
            })
            .collect();
        if !self.texto.is_empty() {
            achadas.sort_by_key(|(p, _)| -p);
        }
        achadas.truncate(60);

        let (sobe, desce, entra) = ctx.input_mut(|i| {
            (
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp),
                i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        let andou = sobe + desce > 0;
        self.escolhida = (self.escolhida + desce).saturating_sub(sobe).min(achadas.len().saturating_sub(1));

        let tela = ctx.content_rect();
        let id = Id::unique("paleta");
        let area = Area::new(id).kind(UiKind::Modal).sense(Sense::hover()).anchor(Align2::CENTER_TOP, vec2(0., tela.height() * 0.13)).order(Order::Foreground);
        let moldura = Frame::new()
            .fill(c.flutuante)
            .stroke(Stroke::new(1., c.linha_forte))
            .corner_radius(CornerRadius::same(raio_da_ilha() + 2))
            .shadow(c.sombra_alta())
            .inner_margin(Margin::same(8));
        let mut saida = None;
        let r = Modal::new(id).area(area).backdrop_color(c.cortina).frame(moldura).show(ctx, |ui| {
            ui.set_width((tela.width() - 60.).min(600.));
            let campo = super::Campo::busca(&mut self.texto, vazio).esc_fecha().altura(40.).id(id.with("texto"));
            let campo = if self.nova { campo.com_foco() } else { campo };
            if campo.ver(ui).changed() {
                self.escolhida = 0;
            }
            if self.nova || !ui.memory(|m| m.has_focus(id.with("texto"))) {
                ui.memory_mut(|m| m.request_focus(id.with("texto")));
            }
            ui.add_space(4.);
            if achadas.is_empty() {
                ui.allocate_ui(vec2(ui.available_width(), 64.), |ui| {
                    ui.centered_and_justified(|ui| ui.label(egui::RichText::new(crate::texto::t("Nada com esse nome.", "Nothing by that name.")).font(normal(13.5)).color(c.apagado)));
                });
                return;
            }
            ui.spacing_mut().item_spacing.y = 1.;
            egui::ScrollArea::vertical().max_height((tela.height() * 0.55).min(420.)).auto_shrink([false, true]).show(ui, |ui| {
                for (i, (_, e)) in achadas.iter().enumerate() {
                    let (onde, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
                    resp.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, i == self.escolhida, &e.nome));
                    if resp.hovered() && ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                        self.escolhida = i;
                    }
                    let acesa = i == self.escolhida;
                    if acesa && andou {
                        resp.scroll_to_me(None);
                    }
                    let p = ui.painter();
                    if acesa {
                        p.rect_filled(onde, raio_do_item() + 1, c.escolhido);
                    }
                    icones::pintar(p, Rect::from_min_size(onde.min + vec2(11., 0.), vec2(18., 38.)), e.icone, 18., if acesa { c.marca.texto } else { c.suave });
                    let mut dentro = Rect::from_min_max(pos2(onde.left() + 40., onde.top()), pos2(onde.right() - 12., onde.bottom()));
                    if !e.atalho.is_empty() {
                        dentro.max.x = super::escrever_fim(p, dentro, &e.atalho, normal(12.), c.apagado) - 12.;
                    }
                    let fim = super::escrever(p, dentro, &e.nome, media(13.5), c.texto);
                    dentro.min.x = fim + 10.;
                    super::escrever(p, dentro, &e.detalhe, normal(12.5), c.apagado);
                    if resp.clicked() || (acesa && entra) {
                        saida = Some(e.valor.clone());
                    }
                }
            });
        });
        self.nova = false;
        if saida.is_some() || r.should_close() {
            self.aberta = false;
        }
        saida
    }
}

#[cfg(test)]
mod testes {
    use super::parecido;

    #[test]
    fn letras_na_ordem() {
        assert!(parecido("rab", "arbor").is_none());
        assert!(parecido("arb", "arbor").is_some());
        assert!(parecido("nova branch", "Nova branch").is_some());
        assert!(parecido("hist", "Histórico").is_some());
        assert!(parecido("historico", "Histórico").is_some());
    }

    #[test]
    fn comeco_de_palavra_ganha() {
        let bom = parecido("pr", "Pull requests").unwrap();
        let ruim = parecido("pr", "comprar").unwrap();
        assert!(bom > ruim, "{bom} {ruim}");
        assert!(parecido("arb", "arbor").unwrap() > parecido("arb", "canal-da-rua-b").unwrap());
    }
}
