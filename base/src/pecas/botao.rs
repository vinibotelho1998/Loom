use super::{anel, cortado, dica, foco_do_teclado, sobre};
use crate::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    tema::{ALTURA, ALTURA_G, ALTURA_P, cores, forte, media, raio_da_peca},
};
use egui::{Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2};
use std::borrow::Cow;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    /// A ação esperada na tela. No máximo uma por vez.
    Principal,
    Comum,
    /// Sem fundo, para barras e listas.
    Leve,
    Perigo,
}

#[must_use = "o botão só aparece com ver"]
pub struct Botao<'a> {
    texto: Cow<'a, str>,
    nome: Cow<'a, str>,
    icone: Option<Icone>,
    depois: Option<Icone>,
    tipo: Tipo,
    altura: f32,
    minimo: f32,
    cheio: bool,
    ligado: bool,
    ativo: bool,
    ocupado: bool,
    contador: Option<String>,
    dica: Cow<'a, str>,
    atalho: Option<&'a str>,
    cor: Option<Color32>,
}

impl<'a> Botao<'a> {
    pub fn novo(texto: impl Into<Cow<'a, str>>) -> Self {
        let texto = texto.into();
        Self {
            nome: texto.clone(),
            texto,
            icone: None,
            depois: None,
            tipo: Tipo::Comum,
            altura: ALTURA,
            minimo: 0.,
            cheio: false,
            ligado: true,
            ativo: false,
            ocupado: false,
            contador: None,
            dica: Cow::Borrowed(""),
            atalho: None,
            cor: None,
        }
    }

    /// O nome para leitor de tela, quando o texto se repete na mesma tela.
    pub fn nome(mut self, nome: impl Into<Cow<'a, str>>) -> Self {
        self.nome = nome.into();
        self
    }

    /// Só o desenho. O nome vira a dica e é o que o leitor de tela fala.
    pub fn so_icone(icone: Icone, nome: impl Into<Cow<'a, str>>) -> Self {
        let nome = nome.into();
        Self { icone: Some(icone), dica: nome.clone(), nome, tipo: Tipo::Leve, ..Self::novo("") }
    }

    pub fn icone(mut self, icone: impl Into<Option<Icone>>) -> Self {
        self.icone = icone.into();
        self
    }
    pub fn depois(mut self, icone: Icone) -> Self {
        self.depois = Some(icone);
        self
    }
    pub fn tipo(mut self, tipo: Tipo) -> Self {
        self.tipo = tipo;
        self
    }
    pub fn principal(self) -> Self {
        self.tipo(Tipo::Principal)
    }
    pub fn leve(self) -> Self {
        self.tipo(Tipo::Leve)
    }
    pub fn perigo(self) -> Self {
        self.tipo(Tipo::Perigo)
    }
    pub fn pequeno(mut self) -> Self {
        self.altura = ALTURA_P;
        self
    }
    pub fn grande(mut self) -> Self {
        self.altura = ALTURA_G;
        self
    }
    pub fn altura(mut self, altura: f32) -> Self {
        self.altura = altura;
        self
    }
    pub fn minimo(mut self, largura: f32) -> Self {
        self.minimo = largura;
        self
    }
    /// Ocupa toda a largura disponível.
    pub fn cheio(mut self) -> Self {
        self.cheio = true;
        self
    }
    pub fn ligado(mut self, ligado: bool) -> Self {
        self.ligado = ligado;
        self
    }
    /// Desliga e explica o motivo na dica.
    pub fn desligado_se(mut self, motivo: Option<impl Into<Cow<'a, str>>>) -> Self {
        if let Some(m) = motivo {
            self.ligado = false;
            self.dica = m.into();
        }
        self
    }
    /// Pressionado, como um filtro em uso ou um menu aberto.
    pub fn ativo(mut self, ativo: bool) -> Self {
        self.ativo = ativo;
        self
    }
    pub fn ocupado(mut self, ocupado: bool) -> Self {
        self.ocupado = ocupado;
        self
    }
    pub fn contador(mut self, valor: Option<usize>) -> Self {
        self.contador = valor.filter(|v| *v > 0).map(|v| if v > 999 { "999+".into() } else { v.to_string() });
        self
    }
    pub fn dica(mut self, texto: impl Into<Cow<'a, str>>) -> Self {
        self.dica = texto.into();
        self
    }
    pub fn atalho(mut self, teclas: &'a str) -> Self {
        self.atalho = Some(teclas);
        self
    }
    /// Cor do desenho e do texto, para botões leves.
    pub fn cor(mut self, cor: Color32) -> Self {
        self.cor = Some(cor);
        self
    }

    pub fn ver(self, ui: &mut Ui) -> Response {
        let c = cores();
        let pequeno = self.altura <= ALTURA_P + 2.;
        let lado = if pequeno { 15. } else { 17. };
        let fonte = media(if pequeno { 12.5 } else if self.altura >= ALTURA_G { 14. } else { 13.5 });
        let margem = if pequeno { 9. } else { 13. };
        let ligado = self.ligado && ui.is_enabled();

        let (fundo, vivo, letra) = match self.tipo {
            Tipo::Principal => (c.destaque, c.destaque_vivo, c.sobre_destaque),
            Tipo::Comum => (c.elevado, c.realce, c.texto),
            Tipo::Leve => (Color32::TRANSPARENT, c.realce, self.cor.unwrap_or(c.suave)),
            Tipo::Perigo => (c.ruim.fundo, misturar(c.ruim.fundo, c.ruim.cor, 0.24), c.ruim.texto),
        };

        let numero = self.contador.as_ref().map(|n| ui.painter().layout_no_wrap(n.clone(), forte(11.), Color32::PLACEHOLDER));
        let extra = self.icone.map_or(0., |_| lado) + self.depois.map_or(0., |_| lado - 1.) + numero.as_ref().map_or(0., |n| n.size().x + 12.);
        let ao_lado = [self.icone.is_some(), numero.is_some(), self.depois.is_some()].iter().filter(|x| **x).count();
        let livre = ui.available_width() - margem * 2. - extra - 7. * ao_lado as f32;
        let texto = (!self.texto.is_empty()).then(|| cortado(ui.painter(), &self.texto, fonte, Color32::PLACEHOLDER, livre.max(24.)));
        let pecas = [self.icone.is_some(), texto.is_some(), numero.is_some(), self.depois.is_some()].iter().filter(|x| **x).count();
        let conteudo = extra + texto.as_ref().map_or(0., |t| t.size().x) + 7. * pecas.saturating_sub(1) as f32;
        let mut largura = if texto.is_none() && pecas == 1 { self.altura } else { conteudo + margem * 2. };
        largura = largura.max(self.minimo);
        if self.cheio {
            largura = largura.max(ui.available_width());
        }

        let sentido = if ligado && !self.ocupado { Sense::click() } else { Sense::hover() };
        let (onde, resp) = ui.allocate_exact_size(vec2(largura, self.altura), sentido);
        resp.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, ligado && !self.ocupado, self.nome.as_ref());
            if self.ativo {
                info.selected = Some(true);
            }
            info
        });

        if ui.is_rect_visible(onde) {
            let raio = if pequeno { raio_da_peca() - 1 } else { raio_da_peca() };
            let t = if ligado { sobre(ui, &resp, self.ativo) } else { 0. };
            let p = ui.painter();
            let mut cheia = if fundo == Color32::TRANSPARENT { com_alfa(vivo, t) } else { misturar(fundo, vivo, t) };
            let mut letra = if self.tipo == Tipo::Leve && self.cor.is_none() { misturar(letra, c.texto, t) } else { letra };
            if ligado && resp.is_pointer_button_down_on() {
                cheia = misturar(cheia, if self.tipo == Tipo::Principal { c.sobre_destaque } else { c.linha_forte }, 0.18);
            }
            let forca = if ligado { 1. } else { 0.42 };
            if !ligado {
                cheia = com_alfa(cheia, forca);
                // Em cima da cor do destaque, a letra apagada demais some.
                letra = com_alfa(letra, if self.tipo == Tipo::Principal { 0.72 } else { forca });
            }
            if self.tipo == Tipo::Comum {
                if !c.escuro && ligado {
                    p.add(c.sombra_baixa().as_shape(onde, CornerRadius::same(raio)));
                }
                p.rect(onde, CornerRadius::same(raio), cheia, Stroke::new(1., com_alfa(misturar(c.linha, c.linha_forte, t), forca)), StrokeKind::Inside);
            } else if cheia != Color32::TRANSPARENT {
                p.rect_filled(onde, CornerRadius::same(raio), cheia);
            }

            let mut x = if self.cheio && self.tipo == Tipo::Leve { onde.left() + margem } else { onde.center().x - conteudo / 2. };
            if texto.is_none() && pecas == 1 {
                x = onde.center().x - conteudo / 2.;
            }
            if let Some(i) = self.icone {
                let caixa = Rect::from_min_size(pos2(x, onde.top()), vec2(lado, onde.height()));
                if self.ocupado {
                    super::estado::pintar_girando(ui, caixa.center(), lado - 2., letra);
                } else {
                    icones::pintar(p, caixa, i, lado, letra);
                }
                x += lado + 7.;
            }
            if let Some(t) = texto {
                let tamanho: Vec2 = t.size();
                p.galley(pos2(x, onde.center().y - tamanho.y / 2.), t, letra);
                x += tamanho.x + 7.;
            }
            if let Some(n) = numero {
                let caixa = Rect::from_center_size(pos2(x + (n.size().x + 12.) / 2., onde.center().y), vec2(n.size().x + 12., 17.));
                let (f, l) = if self.tipo == Tipo::Principal { (com_alfa(c.sobre_destaque, 0.16), c.sobre_destaque) } else { (c.marca.fundo, c.marca.texto) };
                p.rect_filled(caixa, 9, com_alfa(f, forca));
                p.galley(caixa.center() - n.size() / 2., n, com_alfa(l, forca));
                x = caixa.right() + 7.;
            }
            if let Some(i) = self.depois {
                let caixa = Rect::from_min_size(pos2(x - 1., onde.top()), vec2(lado - 1., onde.height()));
                icones::pintar(p, caixa, i, lado - 1., com_alfa(letra, 0.8));
            }
            if foco_do_teclado(&resp) {
                anel(p, onde, raio);
            }
        }
        dica(resp, &self.dica, self.atalho)
    }
}

impl egui::Widget for Botao<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        self.ver(ui)
    }
}
