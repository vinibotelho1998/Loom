//! Paleta, letras e estilo geral. Cada app dá a sua marca, e daí saem as cores do tema
//! claro e do escuro.
use crate::cor::{com_alfa, contraste, oklch};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, Style, TextStyle, Theme, Vec2, Visuals,
    epaint::text::{FontTweak, VariationCoords},
    style::{ScrollStyle, Selection, WidgetVisuals, Widgets},
    vec2,
};
use std::{
    ptr,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicPtr, AtomicU8, Ordering},
    },
};

/// O que muda de um app para o outro.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marca {
    /// Matiz e croma da cor de destaque.
    pub matiz: f32,
    pub croma: f32,
    /// Luz do destaque no tema escuro e no claro.
    pub luz: (f32, f32),
    /// Matiz e croma dos tons neutros, que nunca são cinza puro.
    pub neutro: (f32, f32),
}

/// Fundo suave, cor cheia e cor de texto de um mesmo recado.
#[derive(Clone, Copy, Debug)]
pub struct Tom {
    pub fundo: Color32,
    pub cor: Color32,
    pub texto: Color32,
}

#[derive(Clone, Copy, Debug)]
pub struct Cores {
    pub escuro: bool,
    /// Atrás de tudo.
    pub fundo: Color32,
    /// As ilhas onde fica o conteúdo.
    pub painel: Color32,
    /// Peças em cima do painel: botões, campos, cartões.
    pub elevado: Color32,
    /// Menus e janelas.
    pub flutuante: Color32,
    /// Ponteiro em cima.
    pub realce: Color32,
    /// Item escolhido.
    pub escolhido: Color32,
    pub linha: Color32,
    pub linha_forte: Color32,
    pub texto: Color32,
    pub suave: Color32,
    pub apagado: Color32,
    pub destaque: Color32,
    pub destaque_vivo: Color32,
    /// Letra em cima do destaque.
    pub sobre_destaque: Color32,
    pub marca: Tom,
    pub bom: Tom,
    pub ruim: Tom,
    pub aviso: Tom,
    pub info: Tom,
    pub neutro: Tom,
    pub selecao: Color32,
    pub sombra: Color32,
    pub cortina: Color32,
}

impl Cores {
    pub fn novas(marca: &Marca, escuro: bool) -> Self {
        let (nm, nc) = marca.neutro;
        let n = |luz: f32| oklch(luz, nc, nm);
        let d = |luz: f32, croma: f32| oklch(luz, croma, marca.matiz);
        let tom = |matiz: f32, croma: f32| {
            if escuro {
                Tom { fundo: oklch(0.29, croma * 0.36, matiz), cor: oklch(0.72, croma, matiz), texto: oklch(0.82, croma * 0.78, matiz) }
            } else {
                Tom { fundo: oklch(0.945, croma * 0.26, matiz), cor: oklch(0.6, croma, matiz), texto: oklch(0.44, croma * 0.85, matiz) }
            }
        };
        let (bom, ruim, aviso, info) = (tom(150., 0.145), tom(25., 0.17), tom(72., 0.135), tom(245., 0.115));
        if escuro {
            let luz = marca.luz.0;
            // Em cima de um destaque fechado, como o azul dos botões, a letra clara se lê melhor.
            let (clara, escura) = (d(0.99, marca.croma * 0.05), d(0.21, marca.croma * 0.35));
            let fechada = contraste(clara, d(luz, marca.croma)) > contraste(escura, d(luz, marca.croma));
            Self {
                escuro,
                fundo: n(0.168),
                painel: n(0.21),
                elevado: n(0.256),
                flutuante: n(0.238),
                realce: n(0.272),
                escolhido: oklch(0.305, marca.croma * 0.3, marca.matiz),
                linha: n(0.288),
                linha_forte: n(0.36),
                texto: n(0.935),
                suave: n(0.775),
                apagado: n(0.64),
                destaque: d(luz, marca.croma),
                destaque_vivo: d(luz + if fechada { 0.03 } else { 0.05 }, marca.croma),
                sobre_destaque: if fechada { clara } else { escura },
                marca: Tom { fundo: d(0.295, marca.croma * 0.36), cor: d(luz, marca.croma), texto: d(0.84, marca.croma * 0.8) },
                bom,
                ruim,
                aviso,
                info,
                neutro: Tom { fundo: n(0.28), cor: n(0.6), texto: n(0.8) },
                selecao: d(0.4, marca.croma * 0.62),
                sombra: Color32::from_black_alpha(110),
                cortina: com_alfa(n(0.1), 0.66),
            }
        } else {
            let luz = marca.luz.1;
            // Num destaque claro, como o amarelo, a letra branca some.
            let fechada = luz <= 0.64;
            Self {
                escuro,
                fundo: n(0.938),
                painel: n(0.99),
                elevado: n(1.),
                flutuante: n(1.),
                realce: n(0.952),
                escolhido: oklch(0.925, marca.croma * 0.36, marca.matiz),
                linha: n(0.9),
                linha_forte: n(0.82),
                texto: n(0.26),
                suave: n(0.43),
                apagado: n(0.545),
                destaque: d(luz, marca.croma),
                destaque_vivo: d(if fechada { luz - 0.05 } else { luz + 0.04 }, marca.croma),
                sobre_destaque: if fechada { d(0.99, marca.croma * 0.05) } else { d(0.22, marca.croma * 0.35) },
                marca: Tom { fundo: d(0.94, marca.croma * 0.32), cor: d(luz, marca.croma), texto: d(0.42, marca.croma * 0.9) },
                bom,
                ruim,
                aviso,
                info,
                neutro: Tom { fundo: n(0.94), cor: n(0.62), texto: n(0.42) },
                selecao: d(0.87, marca.croma * 0.7),
                sombra: Color32::from_black_alpha(34),
                cortina: com_alfa(n(0.3), 0.38),
            }
        }
    }

    /// Sombra curta de menus, janelas e recados.
    pub fn sombra_alta(&self) -> Shadow {
        Shadow { offset: [0, 10], blur: 32, spread: 0, color: self.sombra }
    }

    pub fn sombra_baixa(&self) -> Shadow {
        Shadow { offset: [0, 1], blur: 3, spread: 0, color: self.sombra.gamma_multiply(if self.escuro { 0.5 } else { 0.45 }) }
    }
}

static ATUAIS: AtomicPtr<Cores> = AtomicPtr::new(ptr::null_mut());

/// As cores em uso. Vale para o app inteiro.
pub fn cores() -> &'static Cores {
    let p = ATUAIS.load(Ordering::Acquire);
    if p.is_null() {
        static RESERVA: OnceLock<Cores> = OnceLock::new();
        return RESERVA.get_or_init(|| Cores::novas(&Marca { matiz: 125., croma: 0.12, luz: (0.78, 0.5), neutro: (75., 0.008) }, true));
    }
    // SAFETY: só `usar` escreve aqui, e sempre com uma paleta que nunca é liberada.
    unsafe { &*p }
}

fn usar(c: Cores) {
    // Uma paleta tem menos de 300 bytes e só muda quando a pessoa troca o tema.
    ATUAIS.store(Box::leak(Box::new(c)), Ordering::Release);
}

// ---- letras ----

const GEIST: &[u8] = include_bytes!("../recursos/fontes/Geist.ttf");
const GEIST_ITALICO: &[u8] = include_bytes!("../recursos/fontes/Geist-Italico.ttf");
const MONO: &[u8] = include_bytes!("../recursos/fontes/GeistMono.ttf");
const MONO_ITALICO: &[u8] = include_bytes!("../recursos/fontes/GeistMono-Italico.ttf");

fn familia(nome: &'static str) -> FontFamily {
    static NOMES: OnceLock<[(&str, FontFamily); 6]> = OnceLock::new();
    let nomes = NOMES.get_or_init(|| ["media", "forte", "italica", "mono-forte", "mono-italica", "titulo"].map(|n| (n, FontFamily::Name(n.into()))));
    nomes.iter().find(|(n, _)| *n == nome).map_or(FontFamily::Proportional, |(_, f)| f.clone())
}

pub fn normal(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Proportional)
}
/// Peso 500, para nomes e botões.
pub fn media(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("media"))
}
/// Peso 600, para títulos pequenos e números.
pub fn forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("forte"))
}
/// Peso 650, para títulos grandes.
pub fn titulo(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("titulo"))
}
pub fn italica(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("italica"))
}
pub fn mono(tamanho: f32) -> FontId {
    FontId::new(tamanho, FontFamily::Monospace)
}
pub fn mono_forte(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("mono-forte"))
}
pub fn mono_italica(tamanho: f32) -> FontId {
    FontId::new(tamanho, familia("mono-italica"))
}

fn letras() -> FontDefinitions {
    let mut f = FontDefinitions::empty();
    let mut por = |nome: &str, dados: &'static [u8], peso: f32, escala: f32, familias: &[FontFamily]| {
        let ajuste = FontTweak { coords: VariationCoords::new([(b"wght", peso)]), scale: escala, ..Default::default() };
        f.font_data.insert(nome.into(), Arc::new(FontData::from_static(dados).tweak(ajuste)));
        for x in familias {
            f.families.entry(x.clone()).or_default().push(nome.into());
        }
    };
    por("geist", GEIST, 400., 1., &[FontFamily::Proportional]);
    por("geist-500", GEIST, 500., 1., &[familia("media")]);
    por("geist-600", GEIST, 600., 1., &[familia("forte")]);
    por("geist-650", GEIST, 650., 1., &[familia("titulo")]);
    por("geist-italico", GEIST_ITALICO, 400., 1., &[familia("italica")]);
    por("mono", MONO, 400., 1., &[FontFamily::Monospace]);
    por("mono-600", MONO, 600., 1., &[familia("mono-forte")]);
    por("mono-italico", MONO_ITALICO, 400., 1., &[familia("mono-italica")]);
    f
}

// ---- estilo ----

/// Raio das ilhas, das peças e dos detalhes.
pub const RAIO_ILHA: u8 = 14;
pub const RAIO_PECA: u8 = 9;
pub const RAIO_ITEM: u8 = 8;

static CANTO: AtomicU8 = AtomicU8::new(RAIO_PECA);

/// Um app que prefere cantos mais retos diz aqui o raio das peças, e o resto acompanha.
/// Chamar antes de a janela aparecer.
pub fn cantos(peca: u8) {
    CANTO.store(peca, Ordering::Relaxed);
}
pub fn raio_da_peca() -> u8 {
    CANTO.load(Ordering::Relaxed)
}
pub fn raio_do_item() -> u8 {
    raio_da_peca().saturating_sub(RAIO_PECA - RAIO_ITEM)
}
/// Menus, balões e janelas.
pub fn raio_do_menu() -> u8 {
    (u16::from(raio_da_peca()) * 4 / 3) as u8
}
pub fn raio_da_ilha() -> u8 {
    (u16::from(raio_da_peca()) * u16::from(RAIO_ILHA) / u16::from(RAIO_PECA)) as u8
}
/// Espaço entre as ilhas.
pub const VAO: f32 = 8.;
/// Altura das peças: comum, pequena e grande.
pub const ALTURA: f32 = 32.;
pub const ALTURA_P: f32 = 26.;
pub const ALTURA_G: f32 = 38.;

fn estilo(c: &Cores) -> Style {
    let raio = CornerRadius::same(raio_da_peca());
    let peca = |fundo: Color32, letra: Color32| WidgetVisuals {
        bg_fill: fundo,
        weak_bg_fill: fundo,
        bg_stroke: Stroke::NONE,
        corner_radius: raio,
        fg_stroke: Stroke::new(1.2, letra),
        expansion: 0.,
    };
    let mut v = if c.escuro { Visuals::dark() } else { Visuals::light() };
    v.widgets = Widgets {
        noninteractive: WidgetVisuals { bg_stroke: Stroke::new(1., c.linha), ..peca(c.painel, c.texto) },
        inactive: peca(c.elevado, c.texto),
        hovered: peca(c.realce, c.texto),
        active: peca(c.realce, c.texto),
        open: peca(c.realce, c.texto),
    };
    v.selection = Selection { bg_fill: c.selecao, stroke: Stroke::new(1., c.texto) };
    v.hyperlink_color = c.marca.texto;
    v.faint_bg_color = c.realce;
    v.extreme_bg_color = c.elevado;
    v.warn_fg_color = c.aviso.texto;
    v.error_fg_color = c.ruim.texto;
    v.weak_text_color = Some(c.apagado);
    v.window_corner_radius = CornerRadius::same(raio_da_ilha());
    v.menu_corner_radius = CornerRadius::same(raio_do_menu());
    v.window_fill = c.flutuante;
    v.panel_fill = c.fundo;
    v.window_stroke = Stroke::new(1., c.linha);
    v.window_shadow = c.sombra_alta();
    v.popup_shadow = c.sombra_alta();
    v.text_cursor.stroke = Stroke::new(1.6, c.destaque);
    v.disabled_alpha = 0.45;

    let mut e = Style { visuals: v, animation_time: 0.1, ..Default::default() };
    e.text_styles = [
        (TextStyle::Small, normal(12.)),
        (TextStyle::Body, normal(13.5)),
        (TextStyle::Button, media(13.5)),
        (TextStyle::Heading, titulo(19.)),
        (TextStyle::Monospace, mono(12.5)),
    ]
    .into();
    e.spacing.item_spacing = vec2(8., 6.);
    e.spacing.button_padding = vec2(12., 6.);
    e.spacing.interact_size = vec2(32., ALTURA);
    e.spacing.menu_margin = Margin::same(6);
    e.spacing.window_margin = Margin::same(20);
    e.spacing.tooltip_width = 380.;
    e.spacing.scroll = ScrollStyle {
        bar_width: 9.,
        floating_width: 4.,
        bar_inner_margin: 3.,
        bar_outer_margin: 2.,
        handle_min_length: 28.,
        foreground_color: true,
        dormant_background_opacity: 0.,
        active_background_opacity: 0.,
        interact_background_opacity: 0.12,
        dormant_handle_opacity: 0.,
        active_handle_opacity: 0.28,
        interact_handle_opacity: 0.55,
        // O esmaecido usa a cor do fundo da janela, e sobre uma ilha vira mancha.
        fade: egui::style::ScrollFadeStyle { strength: 0., ..Default::default() },
        ..ScrollStyle::floating()
    };
    e.interaction.selectable_labels = false;
    e.interaction.tooltip_delay = 0.45;
    e.interaction.show_tooltips_only_when_still = true;
    e.url_in_tooltip = false;
    e
}

/// Claro, escuro ou o que o sistema estiver usando.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Escolha {
    #[default]
    #[serde(rename = "system")]
    Sistema,
    #[serde(rename = "light")]
    Claro,
    #[serde(rename = "dark")]
    Escuro,
}

impl Escolha {
    pub const TODAS: [Self; 3] = [Self::Sistema, Self::Claro, Self::Escuro];

    pub fn nome(self) -> &'static str {
        match self {
            Self::Sistema => crate::texto::t("Igual ao sistema", "Match the system"),
            Self::Claro => crate::texto::t("Claro", "Light"),
            Self::Escuro => crate::texto::t("Escuro", "Dark"),
        }
    }
}

/// Prepara as letras. Uma vez só, quando a janela abre.
pub fn preparar(ctx: &egui::Context) {
    preparar_com(ctx, |_| {});
}

/// O mesmo, com outras letras além das nossas. Serve também para trocar de letra depois.
pub fn preparar_com(ctx: &egui::Context, mudar: impl FnOnce(&mut FontDefinitions)) {
    let mut f = letras();
    mudar(&mut f);
    ctx.set_fonts(f);
    crate::icones::registrar(ctx);
}

/// Aplica a marca com o tema escolhido. O segundo valor é o que o sistema usa agora.
pub fn aplicar(ctx: &egui::Context, marca: &Marca, escolha: Escolha, sistema_escuro: bool) {
    let escuro = match escolha {
        Escolha::Sistema => sistema_escuro,
        Escolha::Claro => false,
        Escolha::Escuro => true,
    };
    let c = Cores::novas(marca, escuro);
    usar(c);
    let tema = if escuro { Theme::Dark } else { Theme::Light };
    ctx.set_theme(tema);
    ctx.set_style_of(tema, estilo(&c));
}

/// Tamanho de um texto numa linha só.
pub fn medir(ui: &egui::Ui, texto: &str, fonte: FontId) -> Vec2 {
    ui.painter().layout_no_wrap(texto.to_owned(), fonte, Color32::PLACEHOLDER).size()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cor::contraste;

    #[test]
    fn cantos_acompanham_a_peca() {
        // Os de fábrica são os das constantes.
        assert_eq!((raio_da_peca(), raio_do_item(), raio_do_menu(), raio_da_ilha()), (RAIO_PECA, RAIO_ITEM, 12, RAIO_ILHA));
    }

    #[test]
    fn a_letra_do_destaque_segue_o_contraste() {
        let letra = |matiz: f32, luz: f32| {
            let c = Cores::novas(&Marca { matiz, croma: 0.16, luz: (luz, 0.52), neutro: (255., 0.012) }, true);
            assert!(contraste(c.sobre_destaque, c.destaque) > 4.2, "{matiz} {luz} {}", contraste(c.sobre_destaque, c.destaque));
            assert!(contraste(c.sobre_destaque, c.destaque_vivo) > 4., "vivo {matiz} {luz} {}", contraste(c.sobre_destaque, c.destaque_vivo));
            c.sobre_destaque.r()
        };
        for matiz in [25., 150., 257., 300.] {
            assert!(letra(matiz, 0.52) > 200, "clara no escuro {matiz}");
            assert!(letra(matiz, 0.72) < 90, "escura no claro {matiz}");
            letra(matiz, 0.6);
        }
        let ouro = Cores::novas(&Marca { matiz: 86., croma: 0.155, luz: (0.85, 0.74), neutro: (85., 0.005) }, false);
        assert!(ouro.sobre_destaque.r() < 90 && contraste(ouro.sobre_destaque, ouro.destaque) > 6.);
    }

    #[test]
    fn todo_texto_se_le() {
        // Doze matizes, para qualquer app que venha depois já nascer legível.
        for passo in 0..12 {
            let matiz = passo as f32 * 30.;
            let marca = Marca { matiz, croma: 0.13, luz: (0.78, 0.52), neutro: (matiz, 0.01) };
            for escuro in [true, false] {
                let c = Cores::novas(&marca, escuro);
                for fundo in [c.fundo, c.painel, c.elevado, c.flutuante] {
                    assert!(contraste(c.texto, fundo) > 10., "texto {matiz} {escuro}");
                    assert!(contraste(c.suave, fundo) > 6., "suave {matiz} {escuro} {}", contraste(c.suave, fundo));
                    assert!(contraste(c.apagado, fundo) > 4., "apagado {matiz} {escuro} {}", contraste(c.apagado, fundo));
                }
                assert!(contraste(c.sobre_destaque, c.destaque) > 4.5, "destaque {matiz} {escuro} {}", contraste(c.sobre_destaque, c.destaque));
                for t in [c.marca, c.bom, c.ruim, c.aviso, c.info, c.neutro] {
                    assert!(contraste(t.texto, t.fundo) > 5., "tom {matiz} {escuro} {}", contraste(t.texto, t.fundo));
                    assert!(contraste(t.texto, c.painel) > 5., "tom no painel {matiz} {escuro}");
                }
            }
        }
    }
}
