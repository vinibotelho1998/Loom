use super::{Menu, anel, foco_do_teclado, menu_do_botao, sobre};
use crate::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    tema::{ALTURA, cores, forte, media, normal, raio_da_peca},
};
use egui::{
    Color32, CornerRadius, Id, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, WidgetInfo, accesskit::Role, lerp, pos2, vec2,
};
use std::hash::Hash;

/// Estado de uma caixa de marcar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Marca {
    #[default]
    Vazia,
    Parcial,
    Cheia,
}

impl From<bool> for Marca {
    fn from(v: bool) -> Self {
        if v { Self::Cheia } else { Self::Vazia }
    }
}

/// Liga e desliga.
pub fn interruptor(ui: &mut Ui, valor: &mut bool, nome: &str) -> Response {
    let c = cores();
    let (onde, mut resp) = ui.allocate_exact_size(vec2(36., 21.), Sense::click());
    if resp.clicked() {
        *valor = !*valor;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), *valor, nome));
    let t = ui.ctx().animate_bool_with_time(resp.id.with("valor"), *valor, 0.13);
    let h = sobre(ui, &resp, false);
    let desligado = misturar(c.linha_forte, c.apagado, 0.12 + h * 0.2);
    let p = ui.painter();
    p.rect_filled(onde, 11, misturar(desligado, misturar(c.destaque, c.destaque_vivo, h), t));
    let x = lerp((onde.left() + 10.5)..=(onde.right() - 10.5), t);
    p.circle_filled(pos2(x, onde.center().y), 7.5, if c.escuro { misturar(c.texto, c.sobre_destaque, t) } else { Color32::WHITE });
    if foco_do_teclado(&resp) {
        anel(p, onde, 11);
    }
    resp
}

/// Só o desenho de uma caixa de marcar, para a linha de uma lista que se marca clicando em qualquer lugar dela.
pub fn pintar_caixa(p: &Painter, centro: Pos2, valor: Marca, sobre: f32) {
    quadradinho(p, Rect::from_center_size(centro, vec2(17., 17.)), valor, if valor == Marca::Vazia { 0. } else { 1. }, sobre);
}
fn quadradinho(p: &Painter, onde: Rect, valor: Marca, cheia: f32, h: f32) {
    let c = cores();
    p.rect(
        onde,
        CornerRadius::same(5),
        misturar(if c.escuro { c.elevado } else { c.painel }, misturar(c.destaque, c.destaque_vivo, h), cheia),
        Stroke::new(1.5, misturar(misturar(c.linha_forte, c.apagado, h), c.destaque, cheia)),
        StrokeKind::Inside,
    );
    if cheia > 0.01 {
        icones::pintar(p, onde, if valor == Marca::Parcial { Icone::Menos } else { Icone::Certo }, 13., com_alfa(c.sobre_destaque, cheia));
    }
}

/// Caixa de marcar, com texto opcional. O clique alterna entre cheia e vazia.
pub fn caixa(ui: &mut Ui, valor: impl Into<Marca>, texto: &str, nome: &str) -> Response {
    let c = cores();
    let valor = valor.into();
    let letra = (!texto.is_empty()).then(|| ui.painter().layout_no_wrap(texto.to_owned(), normal(13.5), Color32::PLACEHOLDER));
    let largura = 17. + letra.as_ref().map_or(0., |g| g.size().x + 8.);
    let (tudo, resp) = ui.allocate_exact_size(vec2(largura, 22.), Sense::click());
    let onde = Rect::from_center_size(pos2(tudo.left() + 8.5, tudo.center().y), vec2(17., 17.));
    resp.widget_info(|| {
        let mut i = WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), valor == Marca::Cheia, if nome.is_empty() { texto } else { nome });
        if valor == Marca::Parcial {
            i.selected = None;
        }
        i
    });
    let t = ui.ctx().animate_bool_with_time(resp.id.with("valor"), valor != Marca::Vazia, 0.09);
    let h = sobre(ui, &resp, false);
    let p = ui.painter();
    quadradinho(p, onde, valor, t, h);
    if let Some(g) = letra {
        p.galley(pos2(onde.right() + 8., tudo.center().y - g.size().y / 2.), g, if ui.is_enabled() { c.texto } else { c.apagado });
    }
    if foco_do_teclado(&resp) {
        anel(p, onde, 5);
    }
    resp
}

/// Um número que se escolhe arrastando, clicando na linha ou com as setas do teclado.
pub fn deslizante(ui: &mut Ui, valor: &mut f32, faixa: std::ops::RangeInclusive<f32>, passo: f32, largura: f32, nome: &str) -> Response {
    let c = cores();
    let (de, ate) = (*faixa.start(), *faixa.end());
    let (onde, mut resp) = ui.allocate_exact_size(vec2(largura, 24.), Sense::click_and_drag());
    let linha = onde.shrink2(vec2(8., 0.));
    // Um valor que não cai num passo certo fica como está até a pessoa mexer.
    let antes = *valor;
    let mut novo = None;
    if let Some(p) = resp.interact_pointer_pos() {
        novo = Some(de + (ate - de) * ((p.x - linha.left()) / linha.width()).clamp(0., 1.));
        resp.request_focus();
    }
    if resp.has_focus() {
        let setas = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, setas));
        let andar = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        if andar != 0. {
            novo = Some(antes + andar * passo);
        }
    }
    if let Some(n) = novo {
        *valor = (de + ((n - de) / passo).round() * passo).clamp(de, ate);
    }
    if *valor != antes {
        resp.mark_changed();
    }
    let v = valor.clamp(de, ate);
    resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(v), nome));
    let h = sobre(ui, &resp, false);
    let p = ui.painter();
    let x = linha.left() + linha.width() * ((v - de) / (ate - de).max(f32::EPSILON));
    let trilho = |a: f32, b: f32| egui::Rect::from_min_max(pos2(a, onde.center().y - 2.), pos2(b, onde.center().y + 2.));
    p.rect_filled(trilho(linha.left(), linha.right()), 2, c.linha_forte);
    p.rect_filled(trilho(linha.left(), x), 2, c.destaque);
    let centro = pos2(x, onde.center().y);
    if h > 0. {
        p.circle_filled(centro, 7. + 4. * h, com_alfa(c.destaque, 0.2));
    }
    p.circle(centro, 7., if c.escuro { c.texto } else { c.painel }, Stroke::new(1.5, c.destaque));
    if foco_do_teclado(&resp) {
        p.circle_stroke(centro, 11., Stroke::new(2., com_alfa(c.destaque, 0.6)));
    }
    resp
}

/// Uma opção entre várias, com título e explicação.
pub fn opcao(ui: &mut Ui, escolhida: bool, titulo: &str, texto: &str) -> Response {
    let c = cores();
    let largura = ui.available_width();
    let explica = (!texto.is_empty()).then(|| ui.painter().layout(texto.to_owned(), normal(12.5), Color32::PLACEHOLDER, largura - 46.));
    let altura = 36. + explica.as_ref().map_or(0., |g| g.size().y + 3.);
    let (onde, resp) = ui.allocate_exact_size(vec2(largura, altura), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), escolhida, titulo));
    let h = sobre(ui, &resp, false);
    let t = ui.ctx().animate_bool_with_time(resp.id.with("valor"), escolhida, 0.1);
    let p = ui.painter();
    p.rect(
        onde,
        CornerRadius::same(raio_da_peca() + 1),
        misturar(com_alfa(c.realce, h * 0.7), c.escolhido, t),
        Stroke::new(1., misturar(c.linha, com_alfa(c.destaque, 0.7), t)),
        StrokeKind::Inside,
    );
    let centro = pos2(onde.left() + 21., onde.top() + 18.);
    p.circle(centro, 7.5, Color32::TRANSPARENT, Stroke::new(1.5, misturar(misturar(c.linha_forte, c.apagado, h), c.destaque, t)));
    if t > 0. {
        p.circle_filled(centro, 4. * t, c.destaque);
    }
    let cor = if ui.is_enabled() { c.texto } else { c.apagado };
    let g = p.layout_no_wrap(titulo.to_owned(), media(13.5), cor);
    p.galley(pos2(onde.left() + 38., centro.y - g.size().y / 2.), g, cor);
    if let Some(g) = explica {
        p.galley(pos2(onde.left() + 38., onde.top() + 30.), g, c.suave);
    }
    if foco_do_teclado(&resp) {
        anel(p, onde, raio_da_peca() + 1);
    }
    resp
}

/// Uma aba: valor, nome, desenho e quantidade.
pub struct Aba<'a, T> {
    pub valor: T,
    pub nome: &'a str,
    pub icone: Option<Icone>,
    pub quantos: usize,
}

impl<'a, T> Aba<'a, T> {
    pub fn nova(valor: T, nome: &'a str) -> Self {
        Self { valor, nome, icone: None, quantos: 0 }
    }
    pub fn icone(mut self, icone: Icone) -> Self {
        self.icone = Some(icone);
        self
    }
    pub fn quantos(mut self, quantos: usize) -> Self {
        self.quantos = quantos;
        self
    }
}

/// Uma fileira de abas com a escolhida em destaque, que desliza de uma para outra.
/// Devolve verdade quando a pessoa trocou.
pub fn abas<T: PartialEq + Copy>(ui: &mut Ui, sal: impl Hash + std::fmt::Debug, valor: &mut T, lista: &[Aba<'_, T>], cheia: bool) -> bool {
    let c = cores();
    let id = ui.scope_id().with(("abas", sal));
    let altura = ALTURA + 2.;
    struct Medida {
        letra: std::sync::Arc<egui::Galley>,
        numero: Option<std::sync::Arc<egui::Galley>>,
        largura: f32,
    }
    let mut medidas: Vec<Medida> = lista
        .iter()
        .map(|a| {
            let letra = ui.painter().layout_no_wrap(a.nome.to_owned(), media(13.), Color32::PLACEHOLDER);
            let numero = (a.quantos > 0).then(|| {
                let t = if a.quantos > 999 { "999+".into() } else { a.quantos.to_string() };
                ui.painter().layout_no_wrap(t, forte(11.), Color32::PLACEHOLDER)
            });
            let largura = 24. + a.icone.map_or(0., |_| 22.) + letra.size().x + numero.as_ref().map_or(0., |n| n.size().x + 17.);
            Medida { letra, numero, largura }
        })
        .collect();
    let mut soma: f32 = medidas.iter().map(|m| m.largura).sum::<f32>() + 6.;
    let livre = ui.available_width();
    // Sem espaço para tudo, os desenhos ficam e os nomes das outras abas saem.
    let aperto = soma > livre && lista.iter().all(|a| a.icone.is_some());
    if aperto {
        for (m, a) in medidas.iter_mut().zip(lista) {
            if a.valor != *valor {
                m.largura -= m.letra.size().x + 5.;
            }
        }
        soma = medidas.iter().map(|m| m.largura).sum::<f32>() + 6.;
    }
    if cheia && soma < livre {
        let sobra = (livre - soma) / medidas.len() as f32;
        medidas.iter_mut().for_each(|m| m.largura += sobra);
        soma = livre;
    }
    let (onde, _) = ui.allocate_exact_size(vec2(soma, altura), Sense::hover());
    ui.painter().rect_filled(onde, raio_da_peca() + 2, if c.escuro { misturar(c.fundo, c.painel, 0.35) } else { misturar(c.fundo, c.linha, 0.15) });

    let mut x = onde.left() + 3.;
    let mut alvos = Vec::with_capacity(lista.len());
    for m in &medidas {
        alvos.push(Rect::from_min_size(pos2(x, onde.top() + 3.), vec2(m.largura, altura - 6.)));
        x += m.largura;
    }
    let mut mudou = false;
    let respostas: Vec<Response> = lista
        .iter()
        .zip(&alvos)
        .enumerate()
        .map(|(i, (a, r))| {
            let resp = ui.interact(*r, id.with(i), Sense::click());
            resp.widget_info(|| WidgetInfo::selected(Role::Tab, ui.is_enabled(), a.valor == *valor, a.nome));
            if resp.clicked() && a.valor != *valor {
                *valor = a.valor;
                mudou = true;
            }
            resp
        })
        .collect();
    if let Some(i) = lista.iter().position(|a| a.valor == *valor) {
        // Guarda a posição relativa: a fileira pode mudar de lugar sem a aba deslizar.
        let esquerda = ui.ctx().animate_value_with_time(id.with("x"), alvos[i].left() - onde.left(), 0.13);
        let largura = ui.ctx().animate_value_with_time(id.with("largura"), alvos[i].width(), 0.13);
        let r = Rect::from_min_size(pos2(onde.left() + esquerda, alvos[i].top()), vec2(largura, alvos[i].height()));
        let p = ui.painter();
        p.add(c.sombra_baixa().as_shape(r, CornerRadius::same(raio_da_peca())));
        p.rect_filled(r, raio_da_peca(), if c.escuro { c.elevado } else { c.painel });
    }
    for ((a, m), (r, resp)) in lista.iter().zip(&medidas).zip(alvos.iter().zip(&respostas)) {
        let escolhida = a.valor == *valor;
        let h = sobre(ui, resp, escolhida);
        let cor = if escolhida { c.texto } else { misturar(c.suave, c.texto, h * 0.7) };
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        let com_nome = !aperto || escolhida;
        let conteudo = a.icone.map_or(0., |_| if com_nome { 22. } else { 16. }) + if com_nome { m.letra.size().x } else { 0. } + m.numero.as_ref().map_or(0., |n| n.size().x + 17.);
        let mut x = r.center().x - conteudo / 2.;
        if let Some(i) = a.icone {
            let cor = if escolhida { c.marca.texto } else { cor };
            icones::pintar(&p, Rect::from_min_size(pos2(x, r.top()), vec2(16., r.height())), i, 16., cor);
            x += if com_nome { 22. } else { 16. };
        }
        if com_nome {
            p.galley(pos2(x, r.center().y - m.letra.size().y / 2.), m.letra.clone(), cor);
            x += m.letra.size().x;
        }
        if let Some(n) = &m.numero {
            let caixa = Rect::from_min_size(pos2(x + 6., r.center().y - 8.5), vec2(n.size().x + 11., 17.));
            let (f, l) = if escolhida { (c.marca.fundo, c.marca.texto) } else { (c.neutro.fundo, c.neutro.texto) };
            p.rect_filled(caixa, 9, f);
            p.galley(caixa.center() - n.size() / 2., n.clone(), l);
        }
        if foco_do_teclado(resp) {
            anel(ui.painter(), *r, raio_da_peca());
        }
        if !com_nome {
            resp.clone().on_hover_text(a.nome);
        }
    }
    // Setas andam entre as abas quando uma delas tem o teclado.
    if let Some(i) = respostas.iter().position(Response::has_focus) {
        let passo = ui.input(|e| i32::from(e.key_pressed(egui::Key::ArrowRight)) - i32::from(e.key_pressed(egui::Key::ArrowLeft)));
        let novo = (i as i32 + passo).clamp(0, lista.len() as i32 - 1) as usize;
        if passo != 0 && novo != i {
            *valor = lista[novo].valor;
            respostas[novo].request_focus();
            mudou = true;
        }
    }
    mudou
}

/// Botão que abre uma lista de escolhas. Quem chama preenche o menu.
pub fn seletor<R>(ui: &mut Ui, sal: impl Hash + std::fmt::Debug, icone: Option<Icone>, atual: &str, largura: f32, itens: impl FnOnce(&mut Menu<'_>) -> R) -> Option<R> {
    let c = cores();
    let id = ui.make_persistent_id(("seletor", sal));
    let largura = largura.min(ui.available_width()).max(60.);
    let (onde, _) = ui.allocate_exact_size(vec2(largura, ALTURA), Sense::hover());
    let resp = ui.interact(onde, id, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::ComboBox, ui.is_enabled(), atual));
    let aberto = egui::Popup::is_id_open(ui.ctx(), Id::unique(("menu", id)));
    let h = sobre(ui, &resp, aberto);
    let p = ui.painter();
    p.rect(
        onde,
        CornerRadius::same(raio_da_peca()),
        misturar(c.elevado, c.realce, h * 0.6),
        Stroke::new(1., if aberto { c.destaque } else { misturar(c.linha, c.linha_forte, h) }),
        StrokeKind::Inside,
    );
    let mut dentro = onde.shrink2(vec2(11., 0.));
    if let Some(i) = icone {
        icones::pintar(p, Rect::from_min_size(dentro.min, vec2(16., dentro.height())), i, 16., c.suave);
        dentro.min.x += 23.;
    }
    icones::pintar(p, Rect::from_min_max(pos2(dentro.right() - 14., dentro.top()), dentro.max), Icone::Setas, 15., c.apagado);
    dentro.max.x -= 20.;
    super::escrever(p, dentro, atual, normal(13.5), if ui.is_enabled() { c.texto } else { c.apagado });
    if foco_do_teclado(&resp) {
        anel(p, onde, raio_da_peca());
    }
    menu_do_botao(&resp, largura, itens)
}

/// O nome de um lado e o valor do outro, numa linha baixa.
pub fn nome_e_valor(ui: &mut Ui, nome: &str, valor: &str) {
    let c = cores();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.), Sense::hover());
    let p = ui.painter();
    let x = super::escrever_fim(p, r, valor, crate::tema::media(13.), c.texto);
    super::escrever(p, r.with_max_x(x - 8.), nome, crate::tema::normal(13.), c.suave);
}

/// Uma régua com o nome e o valor em cima dela.
pub fn regua(ui: &mut Ui, nome: &str, v: &mut f32, faixa: std::ops::RangeInclusive<f32>, passo: f32, mostra: impl Fn(f32) -> String) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 1.;
        nome_e_valor(ui, nome, &mostra(*v));
        let l = ui.available_width();
        deslizante(ui, v, faixa, passo, l, nome).changed()
    })
    .inner
}

/// Um interruptor com nome e explicação.
pub fn chave(ui: &mut Ui, valor: &mut bool, nome: &str, texto: &str) -> bool {
    let c = cores();
    ui.horizontal_top(|ui| {
        let mudou = interruptor(ui, valor, nome).changed();
        ui.add_space(4.);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            super::linha(ui, nome, crate::tema::media(13.5), c.texto);
            if !texto.is_empty() {
                super::paragrafo(ui, texto, crate::tema::normal(12.5), c.suave);
            }
        });
        mudou
    })
    .inner
}
