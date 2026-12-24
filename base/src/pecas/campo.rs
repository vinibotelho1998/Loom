use crate::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    tema::{ALTURA, cores, mono, normal, raio_da_peca},
};
use egui::{
    Align, CornerRadius, CursorIcon, Frame, Id, Key, Layout, Modifiers, Rect, Response, RichText, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, pos2,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use std::borrow::Cow;

/// Uma caixa de texto, de uma linha ou de várias.
#[must_use = "o campo só aparece com ver"]
pub struct Campo<'a> {
    nome: Option<Cow<'a, str>>,
    texto: &'a mut String,
    vazio: Cow<'a, str>,
    icone: Option<Icone>,
    altura: f32,
    largura: Option<f32>,
    linhas: usize,
    mono: bool,
    senha: bool,
    limpar: bool,
    esc_limpa: bool,
    erro: bool,
    aceso: bool,
    ligado: bool,
    foco: bool,
    agora: bool,
    id: Option<Id>,
    enter: Option<egui::KeyboardShortcut>,
    folga_direita: f32,
}

impl<'a> Campo<'a> {
    pub fn novo(texto: &'a mut String, vazio: impl Into<Cow<'a, str>>) -> Self {
        Self {
            nome: None,
            texto,
            vazio: vazio.into(),
            icone: None,
            altura: ALTURA,
            largura: None,
            linhas: 1,
            mono: false,
            senha: false,
            limpar: false,
            esc_limpa: true,
            erro: false,
            aceso: false,
            ligado: true,
            foco: false,
            agora: false,
            id: None,
            enter: None,
            folga_direita: 0.,
        }
    }

    /// Com a lupa e o botão de limpar.
    pub fn busca(texto: &'a mut String, vazio: impl Into<Cow<'a, str>>) -> Self {
        Self { icone: Some(Icone::Busca), limpar: true, ..Self::novo(texto, vazio) }
    }

    pub fn icone(mut self, icone: Icone) -> Self {
        self.icone = Some(icone);
        self
    }
    pub fn altura(mut self, altura: f32) -> Self {
        self.altura = altura;
        self
    }
    pub fn largura(mut self, largura: f32) -> Self {
        self.largura = Some(largura);
        self
    }
    /// Várias linhas, com rolagem quando o texto passa da altura.
    pub fn linhas(mut self, linhas: usize) -> Self {
        self.linhas = linhas.max(2);
        self
    }
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    pub fn senha(mut self, senha: bool) -> Self {
        self.senha = senha;
        self
    }
    /// O Esc não limpa: quem está em volta fecha de uma vez.
    pub fn esc_fecha(mut self) -> Self {
        self.esc_limpa = false;
        self
    }
    pub fn limpavel(mut self) -> Self {
        self.limpar = true;
        self
    }
    pub fn erro(mut self, erro: bool) -> Self {
        self.erro = erro;
        self
    }
    /// Moldura acesa, para um filtro em uso.
    pub fn aceso(mut self, aceso: bool) -> Self {
        self.aceso = aceso;
        self
    }
    pub fn ligado(mut self, ligado: bool) -> Self {
        self.ligado = ligado;
        self
    }
    /// O nome para leitor de tela, quando o texto de exemplo não diz o que é o campo.
    pub fn nome(mut self, nome: impl Into<Cow<'a, str>>) -> Self {
        self.nome = Some(nome.into());
        self
    }
    /// Pede o teclado na primeira vez que aparece.
    pub fn com_foco(mut self) -> Self {
        self.foco = true;
        self
    }
    /// Pede o teclado neste quadro, com o que já está escrito escolhido para ser trocado.
    pub fn focar(mut self, agora: bool) -> Self {
        self.agora = agora;
        self
    }
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    /// Num campo de várias linhas, a tecla que quebra a linha. Sem isto é o Enter.
    pub fn quebra(mut self, atalho: egui::KeyboardShortcut) -> Self {
        self.enter = Some(atalho);
        self
    }
    /// Espaço livre à direita, para quem vai pôr um botão por cima.
    pub fn folga(mut self, largura: f32) -> Self {
        self.folga_direita = largura;
        self
    }

    pub fn ver(self, ui: &mut Ui) -> Response {
        let c = cores();
        let varias = self.linhas > 1;
        let fonte = if self.mono { mono(12.5) } else { normal(13.5) };
        let largura = self.largura.unwrap_or_else(|| ui.available_width()).min(ui.available_width()).max(40.);
        let id = self.id.unwrap_or_else(|| ui.next_auto_id().with("campo"));
        let altura = if varias { self.linhas as f32 * 19. + 16. } else { self.altura };
        let (onde, _) = ui.allocate_exact_size(vec2(largura, altura), Sense::hover());
        let moldura = ui.interact(onde, id.with("moldura"), if self.ligado { Sense::click() } else { Sense::hover() });
        if moldura.clicked() {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let moldura = moldura.on_hover_cursor(if self.ligado { CursorIcon::Text } else { CursorIcon::Default });
        // No quadro em que a janela só se mede, as peças ainda não aceitam o teclado.
        if (self.foco || self.agora) && ui.is_enabled() && ui.is_visible() && !ui.is_sizing_pass() {
            let vez = ui.ctx().cumulative_pass_nr();
            let antes: Option<u64> = ui.data(|d| d.get_temp(id.with("visto")));
            ui.data_mut(|d| d.insert_temp(id.with("visto"), vez));
            if self.agora || antes.is_none_or(|v| v + 1 < vez) {
                ui.memory_mut(|m| m.request_focus(id));
                // Numa linha só, o que já veio escrito fica escolhido para ser trocado. Em várias, o
                // cursor vai para o fim.
                if !self.texto.is_empty() {
                    let fim = CCursor::new(self.texto.chars().count());
                    let mut e = TextEditState::load(ui.ctx(), id).unwrap_or_default();
                    e.cursor.set_char_range(Some(CCursorRange::two(if varias { fim } else { CCursor::new(0) }, fim)));
                    e.store(ui.ctx(), id);
                }
            }
        }

        let com_foco = ui.memory(|m| m.has_focus(id));
        let t = ui.ctx().animate_bool_with_time(id.with("foco"), com_foco, 0.1);
        let h = ui.ctx().animate_bool_with_time(id.with("sobre"), moldura.hovered(), 0.09);
        let cor_da_linha = if self.erro {
            c.ruim.cor
        } else if self.aceso {
            misturar(c.destaque, c.destaque_vivo, t)
        } else {
            misturar(misturar(c.linha, c.linha_forte, h), c.destaque, t)
        };
        let forca = if self.ligado { 1. } else { 0.5 };
        ui.painter().rect(
            onde,
            CornerRadius::same(raio_da_peca()),
            com_alfa(if c.escuro { misturar(c.painel, c.elevado, 0.55) } else { c.elevado }, forca),
            Stroke::new(1. + 0.5 * t, com_alfa(cor_da_linha, forca)),
            StrokeKind::Inside,
        );

        let mut dentro = onde.shrink2(vec2(10., if varias { 8. } else { 0. }));
        if let Some(i) = self.icone {
            let caixa = Rect::from_min_size(dentro.min, vec2(16., if varias { 19. } else { dentro.height() }));
            icones::pintar(ui.painter(), caixa, i, 16., misturar(c.apagado, c.suave, t));
            dentro.min.x += 23.;
        }
        let com_limpar = self.limpar && !self.texto.is_empty();
        dentro.max.x -= self.folga_direita + if com_limpar { 20. } else { 0. };

        let mut filho = ui.new_child(UiBuilder::new().max_rect(dentro).layout(Layout::left_to_right(if varias { Align::Min } else { Align::Center })));
        if !self.ligado {
            filho.disable();
        }
        let dica = RichText::new(self.vazio.as_ref()).font(fonte.clone()).color(c.apagado);
        let mut resp = if varias {
            ScrollArea::vertical()
                .id_salt(id.with("rolagem"))
                .max_height(dentro.height())
                .min_scrolled_height(dentro.height())
                .auto_shrink(false)
                .show(&mut filho, |ui| {
                    let mut caixa = TextEdit::multiline(self.texto)
                        .id(id)
                        .frame(Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .font(fonte)
                        .text_color(c.texto)
                        .hint_text(dica)
                        .desired_width(dentro.width())
                        .desired_rows(self.linhas);
                    if let Some(e) = self.enter {
                        caixa = caixa.return_key(e);
                    }
                    ui.add(caixa)
                })
                .inner
        } else {
            filho.add(
                TextEdit::singleline(self.texto)
                    .id(id)
                    .frame(Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .font(fonte)
                    .text_color(c.texto)
                    .hint_text(dica)
                    .password(self.senha)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(dentro.width()),
            )
        };

        // O nome do campo para o leitor de tela é o próprio texto de dica.
        if let Some(nome) = self.nome.as_ref().or(Some(&self.vazio)).filter(|n| !n.is_empty()) {
            ui.ctx().accesskit_node_builder(id, |n| n.set_label(nome.as_ref()));
        }
        if com_limpar {
            let caixa = Rect::from_center_size(pos2(onde.right() - self.folga_direita - 16., onde.center().y), vec2(20., 20.));
            let x = ui.interact(caixa, id.with("limpar"), Sense::click());
            x.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, crate::texto::t("Limpar", "Clear")));
            icones::pintar(ui.painter(), caixa, Icone::Fechar, 13., if x.hovered() { c.texto } else { c.apagado });
            // Esc num campo de busca limpa antes de fechar o que estiver em volta. O egui já tirou o
            // teclado dele quando este quadro começou, por isso vale quem o tinha no quadro de antes.
            let esc = self.esc_limpa && resp.lost_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            if x.clicked() || esc {
                self.texto.clear();
                resp.mark_changed();
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
        if self.erro && c.escuro {
            ui.painter().rect_stroke(onde.expand(1.), CornerRadius::same(raio_da_peca() + 1), Stroke::new(2., com_alfa(c.ruim.cor, 0.25)), StrokeKind::Outside);
        }
        resp
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::janela::Programa;
    use crate::prova::Prova;
    use crate::tema::Marca;

    #[derive(Default)]
    struct Tela {
        texto: String,
        fecha: bool,
        saiu: usize,
    }

    impl Programa for Tela {
        fn tela(&mut self, ui: &mut Ui) {
            let campo = Campo::busca(&mut self.texto, "Procurar").com_foco();
            let campo = if self.fecha { campo.esc_fecha() } else { campo };
            campo.ver(ui);
            // Quem está em volta fecha com o Esc que sobrar.
            self.saiu += usize::from(ui.input(|i| i.key_pressed(Key::Escape)));
        }
    }

    fn prova() -> Prova {
        Prova::nova(Marca { matiz: 150., croma: 0.15, luz: (0.8, 0.5), neutro: (150., 0.01) }, 400., 200., false)
    }

    #[test]
    fn o_esc_limpa_a_busca_e_so_depois_fecha() {
        let (mut p, mut t) = (prova(), Tela::default());
        p.assentar(&mut t);
        p.digitar(&mut t, "ab");
        p.tecla(&mut t, Modifiers::NONE, Key::Escape);
        assert_eq!((t.texto.as_str(), t.saiu), ("", 0));
        // O teclado continua no campo.
        p.digitar(&mut t, "cd");
        assert_eq!(t.texto, "cd");
        p.tecla(&mut t, Modifiers::NONE, Key::Escape);
        p.tecla(&mut t, Modifiers::NONE, Key::Escape);
        assert_eq!((t.texto.as_str(), t.saiu), ("", 1));
    }

    #[test]
    fn esc_fecha_de_uma_vez_e_guarda_o_texto() {
        let (mut p, mut t) = (prova(), Tela { fecha: true, ..Default::default() });
        p.assentar(&mut t);
        p.digitar(&mut t, "ab");
        p.tecla(&mut t, Modifiers::NONE, Key::Escape);
        assert_eq!((t.texto.as_str(), t.saiu), ("ab", 1));
    }
}
