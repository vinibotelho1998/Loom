//! Um terminal na tela: mostra, rola, seleciona, procura e transforma tecla e rato no que o
//! programa espera. Não sabe nada do resto do app: devolve o que a pessoa fez.
use super::pintura::{Folha, Pintor, cheio};
use crate::{
    nucleo::cliente::{Vista, olhar},
    terminal::{
        FormatoDoCursor, Rato, Sinal, Terminal,
        selecao::{Elo, Passo, Ponto, Selecao},
        teclas::{self, Acao, Botao as Dedo, Lugar, Toque},
    },
};
use base::{
    cor::com_alfa,
    icones::Icone,
    pecas::{Botao, Campo, em_fila, escrever, escrever_fim},
    tema::{cores, media, normal},
};
use egui::{
    ColorImage, CursorIcon, Event, EventFilter, Id, ImeEvent, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2,
    vec2,
};
use regex::Regex;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const MARGEM: egui::Vec2 = vec2(12., 8.);
/// Quanto a barra de rolagem ocupa à direita.
const BARRA: f32 = 10.;

/// O que a pessoa fez, para o app cumprir.
#[derive(Debug, Clone, PartialEq)]
pub enum Feito {
    Escrever(Vec<u8>),
    Colar(String),
    Imagem(Arc<ColorImage>),
    Abrir(Elo),
    Copiar(String),
    /// Só marcou: vai para a seleção do botão do meio.
    Marcou(String),
    Focar,
    Medida(u16, u16),
}

pub struct Jeitos {
    /// Este terminal recebe o teclado.
    pub foco: bool,
    /// Nenhuma janela por cima.
    pub livre: bool,
    pub cursor: FormatoDoCursor,
    pub pisca: bool,
    pub copiar_ao_selecionar: bool,
    pub nome: String,
}

#[derive(Default)]
pub struct Busca {
    pub texto: String,
    achados: Vec<Selecao>,
    atual: usize,
    vista: Option<(String, u64, Instant)>,
    ir: bool,
    focar: bool,
}

#[derive(Default)]
pub struct Visor {
    folha: Folha,
    pediu: (u16, u16),
    pediu_em: Option<Instant>,
    /// A linha de cima, com fração. Nada quando segue o fim.
    topo: Option<f64>,
    pub selecao: Option<Selecao>,
    ancora: Option<(Ponto, Passo)>,
    cliques: (u8, f64, Pos2),
    apertado: Option<Dedo>,
    ultima_casa: Option<(usize, usize)>,
    elo: Option<Elo>,
    elo_de: Option<(Ponto, u64)>,
    pub busca: Option<Busca>,
    composicao: String,
    tinha_foco: bool,
    mexeu: Option<Instant>,
    /// Quantas linhas havia quando a pessoa subiu.
    fim_visto: u64,
    arrasta_barra: Option<f32>,
    roda: f32,
    /// Onde o botão direito pediu o menu, e o que havia ali para abrir.
    pub menu: Option<(Pos2, Option<Elo>)>,
}

pub fn id_do(aba: u32) -> Id {
    Id::unique(("terminal", aba))
}

impl Visor {
    pub fn ir_ao_fim(&mut self) {
        self.topo = None;
    }

    pub fn abrir_busca(&mut self) {
        let b = self.busca.get_or_insert_default();
        b.focar = true;
    }

    pub fn soltar(&mut self) {
        self.selecao = None;
        self.ancora = None;
    }

    /// Vai para o prompt anterior ou o seguinte.
    pub fn ir_ao_prompt(&mut self, t: &Terminal, para_cima: bool) {
        let topo = self.topo.map_or(t.topo_da_tela(), |x| x.round() as u64);
        let e = |n: &u64| t.sinal(*n) != Sinal::Nenhum;
        let achado = if para_cima { (t.primeira()..topo).rev().find(e) } else { (topo + 1..t.topo_da_tela()).find(e) };
        self.topo = achado.map(|n| n as f64).or(if para_cima { self.topo } else { None });
    }

    fn casa(&self, r: Rect, pintor: &Pintor, topo: f64, p: Pos2, cols: usize) -> (i64, usize, f32) {
        let m = pintor.medidas;
        let y = ((p.y - r.top()) / m.alta) as f64 + topo;
        let x = (p.x - r.left()) / m.larga;
        (y.floor() as i64, (x.max(0.) as usize).min(cols.saturating_sub(1)), x)
    }

    pub fn ver(&mut self, ui: &mut Ui, onde: Rect, aba: u32, vista: &Vista, pintor: &mut Pintor, j: &Jeitos) -> Vec<Feito> {
        let mut feitos = Vec::new();
        let id = id_do(aba);
        let resp = ui.interact(onde, id, Sense::click_and_drag());
        resp.widget_info(|| WidgetInfo::labeled(Role::Terminal, true, j.nome.as_str()));
        let m = pintor.medidas;
        let px = 1. / m.ppp;
        let redondo = |v: f32| (v / px).round() * px;
        let dentro = Rect::from_min_max(onde.min + MARGEM, onde.max - vec2(BARRA, 4.));
        let r = Rect::from_min_max(pos2(redondo(dentro.left()), redondo(dentro.top())), dentro.max);
        let cols = ((r.width() / m.larga + 0.01) as u16).max(2);
        let rows = ((r.height() / m.alta + 0.01) as u16).max(1);
        self.pedir_medida(ui, cols, rows, &mut feitos);

        let mut tela = olhar(vista);
        let t = &mut tela.terminal;
        // Um programa que pediu para não ser mostrado pela metade. Sem fechar o pedido, vale por pouco.
        let segura = t.segurando().map(|q| q.elapsed()).filter(|d| *d < Duration::from_millis(150));
        if let Some(d) = segura {
            ui.ctx().request_repaint_after(Duration::from_millis(151).saturating_sub(d));
        }
        if let Some(x) = self.topo {
            let x = x.max(t.primeira() as f64);
            self.topo = (x < t.topo_da_tela() as f64 - 0.01).then_some(x);
        }
        if self.topo.is_none() {
            self.fim_visto = t.fim();
        }

        let foco = ui.memory(|m| m.has_focus(id));
        if j.foco && j.livre && !foco && ui.memory(|m| m.focused().is_none()) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if foco {
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
        }
        let com_foco = foco && ui.input(|i| i.focused);
        if com_foco != self.tinha_foco {
            self.tinha_foco = com_foco;
            self.mexeu = Some(Instant::now());
            if t.modos().avisa_foco {
                feitos.push(Feito::Escrever(if com_foco { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() }));
            }
        }

        self.rato(ui, &resp, r, t, pintor, j, &mut feitos);
        self.barra(ui, onde, t);
        if foco && j.livre {
            self.teclado(ui, t, &mut feitos);
        }
        if let Some(b) = &mut self.busca {
            b.procurar(ui, t);
            if std::mem::take(&mut b.ir)
                && let Some(s) = b.achados.get(b.atual)
            {
                let meio = s.de.lin as f64 - (t.rows() / 2) as f64;
                self.topo = Some(meio.max(t.primeira() as f64)).filter(|x| *x < t.topo_da_tela() as f64);
            }
        }

        // ---- pintar ----
        let topo = self.topo.unwrap_or(t.topo_da_tela() as f64);
        let (cheia, fracao) = (topo.floor() as u64, topo.fract() as f32);
        let quantas = t.rows() + (fracao > 0.) as usize;
        if segura.is_none() {
            pintor.montar(ui, t, &mut self.folha, cheia, quantas);
        }
        let canto = pos2(r.left(), redondo(r.top() - fracao * m.alta));
        let p = ui.painter().with_clip_rect(onde.intersect(ui.clip_rect()));
        let p = if fracao > 0. { p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(pos2(onde.left(), r.top()), onde.max))) } else { p };
        pintor.pintar_fundos(&p, &self.folha, canto);
        let c = cores();
        let faixa = |lin: u64, de: usize, ate: usize| {
            let y = canto.y + (lin - cheia) as f32 * m.alta;
            Rect::from_min_max(pos2(canto.x + de as f32 * m.larga, y), pos2(canto.x + ate as f32 * m.larga, y + m.alta))
        };
        let a_vista = |lin: u64| (cheia..cheia + quantas as u64).contains(&lin);
        if let Some(b) = &self.busca {
            for (i, s) in b.achados.iter().enumerate().filter(|(_, s)| s.ate.lin >= cheia && s.de.lin < cheia + quantas as u64) {
                for lin in (s.de.lin..=s.ate.lin).filter(|l| a_vista(*l)) {
                    if let Some(x) = s.na_linha(lin, t.cols()) {
                        p.add(cheio(faixa(lin, x.start, x.end), com_alfa(c.aviso.cor, if i == b.atual { 0.75 } else { 0.3 })));
                    }
                }
            }
        }
        if let Some(s) = &self.selecao {
            let cor = if c.escuro { c.selecao } else { com_alfa(c.destaque, 0.24) };
            for lin in cheia..cheia + quantas as u64 {
                if let Some(x) = s.na_linha(lin, t.cols()) {
                    p.add(cheio(faixa(lin, x.start, x.end), cor));
                }
            }
        }
        pintor.pintar_letras(&p, &self.folha, canto);
        if let Some(e) = &self.elo {
            for lin in (e.de.lin..=e.ate.lin).filter(|l| a_vista(*l)) {
                let de = if lin == e.de.lin { e.de.col } else { 0 };
                let ate = if lin == e.ate.lin { e.ate.col } else { t.cols() };
                let f = faixa(lin, de, ate);
                p.add(cheio(Rect::from_min_max(pos2(f.left(), f.bottom() - 2. * px), pos2(f.right(), f.bottom() - px)), c.marca.texto));
            }
        }
        self.cursor(ui, &p, t, pintor, canto, cheia, com_foco && j.livre, j);
        drop(tela);
        self.avisos_por_cima(ui, onde);
        feitos
    }

    fn pedir_medida(&mut self, ui: &Ui, cols: u16, rows: u16, feitos: &mut Vec<Feito>) {
        if self.pediu == (cols, rows) {
            return;
        }
        // Arrastando uma divisória, o programa se redesenha a cada passo: vai de pouco em pouco.
        let espera = Duration::from_millis(70);
        match self.pediu_em.map(|q| q.elapsed()) {
            Some(d) if d < espera => ui.ctx().request_repaint_after(espera - d),
            _ => {
                self.pediu = (cols, rows);
                self.pediu_em = Some(Instant::now());
                feitos.push(Feito::Medida(cols, rows));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn cursor(&mut self, ui: &mut Ui, p: &egui::Painter, t: &mut Terminal, pintor: &mut Pintor, canto: Pos2, cheia: u64, foco: bool, j: &Jeitos) {
        let c = *t.cursor();
        let lin = t.topo_da_tela() + c.lin as u64;
        if lin < cheia {
            return;
        }
        let m = pintor.medidas;
        let onde = canto + vec2(c.col.min(t.cols() - 1) as f32 * m.larga, (lin - cheia) as f32 * m.alta);
        if foco {
            let caixa = Rect::from_min_size(onde, vec2(1., m.alta));
            ui.output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Terminal, rect: caixa, cursor_rect: caixa, should_interrupt_composition: false }));
        }
        if !self.composicao.is_empty() {
            let g = p.layout_no_wrap(self.composicao.clone(), super::letra::cara(false, false, m.tamanho), cores().texto);
            let r = Rect::from_min_size(onde, vec2(g.size().x, m.alta));
            p.add(cheio(r, cores().elevado));
            p.galley(onde, g, cores().texto);
            p.add(cheio(Rect::from_min_max(pos2(r.left(), r.bottom() - 1.), r.max), cores().destaque));
            return;
        }
        if !t.modos().cursor_visivel {
            return;
        }
        let formato = if t.modos().cursor == FormatoDoCursor::DaPessoa { j.cursor } else { t.modos().cursor };
        let pisca = t.modos().cursor_pisca.unwrap_or(j.pisca);
        if foco && pisca {
            // Parado há um tempo, o cursor fica aceso e a janela descansa.
            let parado = self.mexeu.map_or(Duration::MAX, |q| q.elapsed());
            if parado < Duration::from_secs(15) {
                let passo = parado.as_millis() / 530;
                ui.ctx().request_repaint_after(Duration::from_millis(530 * (passo as u64 + 1) - parado.as_millis() as u64 + 1));
                if passo % 2 == 1 {
                    return;
                }
            }
        }
        pintor.pintar_cursor(ui, p, t, onde, formato, foco);
    }

    // ---- rato ----

    #[allow(clippy::too_many_arguments)]
    fn rato(&mut self, ui: &mut Ui, resp: &Response, r: Rect, t: &mut Terminal, pintor: &Pintor, j: &Jeitos, feitos: &mut Vec<Feito>) {
        let m = pintor.medidas;
        let topo = self.topo.unwrap_or(t.topo_da_tela() as f64);
        let (mods, agora, ponteiro) = ui.input(|i| (i.modifiers, i.time, i.pointer.latest_pos()));
        let em_cima = resp.contains_pointer() && j.livre;
        let do_programa = t.modos().rato != Rato::Nada && !mods.shift;
        let (cols, rows) = (t.cols(), t.rows());
        let lugar = move |p: Pos2| Lugar {
            col: (((p.x - r.left()) / m.larga).max(0.) as usize).min(cols - 1),
            lin: (((p.y - r.top()) / m.alta).max(0.) as usize).min(rows - 1),
            x: ((p.x - r.left()).max(0.) * m.ppp) as u32,
            y: ((p.y - r.top()).max(0.) * m.ppp) as u32,
        };
        let eventos: Vec<Event> = ui.input(|i| i.events.iter().filter(|e| matches!(e, Event::PointerButton { .. } | Event::PointerMoved(_) | Event::MouseWheel { .. })).cloned().collect());
        let pontos = |t: &Terminal, casa: (i64, usize, f32), avanca: bool| Ponto {
            lin: (casa.0.max(t.primeira() as i64) as u64).min(t.fim() - 1),
            // Passou da metade da letra, ela entra.
            col: if avanca && casa.2.max(0.).fract() > 0.5 { (casa.1 + 1).min(t.cols()) } else { casa.1 },
        };
        for e in eventos {
            match e {
                Event::PointerButton { pos, button, pressed: true, modifiers } if em_cima && resp.rect.contains(pos) && self.arrasta_barra.is_none() => {
                    feitos.push(Feito::Focar);
                    ui.memory_mut(|m| m.request_focus(resp.id));
                    let dedo = match button {
                        PointerButton::Primary => Dedo::Esquerdo,
                        PointerButton::Middle => Dedo::Meio,
                        PointerButton::Secondary => Dedo::Direito,
                        _ => continue,
                    };
                    if pos.x > resp.rect.right() - BARRA {
                        continue;
                    }
                    if modifiers.command
                        && dedo == Dedo::Esquerdo
                        && let Some(e) = self.elo.clone()
                    {
                        feitos.push(Feito::Abrir(e));
                        continue;
                    }
                    if do_programa {
                        if let Some(b) = teclas::do_rato(Acao::Aperta, dedo, lugar(pos), modifiers, t.modos()) {
                            feitos.push(Feito::Escrever(b));
                        }
                        self.apertado = Some(dedo);
                        self.soltar();
                        continue;
                    }
                    if dedo != Dedo::Esquerdo {
                        continue;
                    }
                    let (n, quando, onde) = self.cliques;
                    let n = if agora - quando < 0.4 && onde.distance(pos) < 5. { n % 3 + 1 } else { 1 };
                    self.cliques = (n, agora, pos);
                    let casa = self.casa(r, pintor, topo, pos, t.cols());
                    if modifiers.shift
                        && n == 1
                        && let Some(s) = &self.selecao
                    {
                        // Com Shift, estende a partir da ponta mais longe.
                        let p = pontos(t, casa, true);
                        let longe = if p <= s.de { s.ate } else { s.de };
                        self.ancora = Some((longe, Passo::Letra));
                        self.selecao = Some(t.selecionar(longe, p, Passo::Letra));
                        continue;
                    }
                    let passo = match n {
                        2 => Passo::Palavra,
                        3 => Passo::Linha,
                        _ if modifiers.alt => Passo::Bloco,
                        _ => Passo::Letra,
                    };
                    let p = pontos(t, casa, n == 1);
                    self.ancora = Some((p, passo));
                    self.selecao = (n > 1).then(|| t.selecionar(p, p, passo));
                }
                Event::PointerButton { pos, button, pressed: false, modifiers } => {
                    if button == PointerButton::Secondary && em_cima && !do_programa && resp.rect.contains(pos) {
                        let p = pontos(t, self.casa(r, pintor, topo, pos, t.cols()), false);
                        self.menu = Some((pos, t.elo_em(p)));
                        ui.ctx().request_repaint();
                        continue;
                    }
                    if let Some(d) = self.apertado.take() {
                        if let Some(b) = teclas::do_rato(Acao::Solta, d, lugar(pos), modifiers, t.modos()) {
                            feitos.push(Feito::Escrever(b));
                        }
                    } else if button == PointerButton::Primary && self.ancora.take().is_some() {
                        if self.selecao.as_ref().is_some_and(Selecao::vazia) {
                            self.selecao = None;
                        }
                        if let Some(s) = &self.selecao {
                            let texto = t.texto_de(s);
                            if !texto.is_empty() {
                                feitos.push(if j.copiar_ao_selecionar { Feito::Copiar(texto) } else { Feito::Marcou(texto) });
                            }
                        }
                    }
                }
                Event::PointerMoved(pos) if do_programa || self.apertado.is_some() => {
                    let l = lugar(pos);
                    if (em_cima || self.apertado.is_some()) && self.ultima_casa != Some((l.col, l.lin)) {
                        self.ultima_casa = Some((l.col, l.lin));
                        if let Some(b) = teclas::do_rato(Acao::Anda, self.apertado.unwrap_or(Dedo::Nenhum), l, mods, t.modos()) {
                            feitos.push(Feito::Escrever(b));
                        }
                    }
                }
                Event::MouseWheel { unit, delta, modifiers, .. } if em_cima && !modifiers.command => self.rodar(ui, unit, delta, modifiers, t, m.alta, do_programa, ponteiro.map(lugar), feitos),
                _ => {}
            }
        }
        // Arrastando a seleção, inclusive para fora do terminal, que rola sozinho.
        if let (Some((ancora, passo)), Some(p)) = (self.ancora, ponteiro) {
            if self.cliques.0 > 1 || self.cliques.2.distance(p) > 3. || self.selecao.is_some() {
                let fora = if p.y < r.top() { p.y - r.top() } else { (p.y - r.bottom()).max(0.) };
                if fora != 0. && !t.na_outra_tela() {
                    let passo = (fora / m.alta).clamp(-6., 6.) as f64 * ui.input(|i| i.stable_dt.min(0.05)) as f64 * 14.;
                    self.topo = Some((topo + passo).clamp(t.primeira() as f64, t.topo_da_tela() as f64)).filter(|x| *x < t.topo_da_tela() as f64);
                    ui.ctx().request_repaint();
                }
                let topo = self.topo.unwrap_or(t.topo_da_tela() as f64);
                let q = pontos(t, self.casa(r, pintor, topo, p, t.cols()), matches!(passo, Passo::Letra | Passo::Bloco));
                self.selecao = Some(t.selecionar(ancora, q, passo));
            }
        } else if let Some(s) = &self.selecao
            && s.ate.lin < t.primeira()
        {
            self.selecao = None;
        }
        // O que está debaixo do ponteiro, só com o Ctrl apertado.
        let alvo = ponteiro.filter(|p| em_cima && mods.command && r.contains(*p)).map(|p| pontos(t, self.casa(r, pintor, topo, p, t.cols()), false));
        match alvo {
            Some(p) => {
                if self.elo_de != Some((p, t.geracao())) {
                    self.elo_de = Some((p, t.geracao()));
                    self.elo = t.elo_em(p);
                }
            }
            None => (self.elo, self.elo_de) = (None, None),
        }
        if em_cima && ponteiro.is_some_and(|p| p.x < resp.rect.right() - BARRA) {
            ui.ctx().set_cursor_icon(if self.elo.is_some() {
                CursorIcon::PointingHand
            } else if do_programa {
                CursorIcon::Default
            } else {
                CursorIcon::Text
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn rodar(&mut self, ui: &Ui, unit: MouseWheelUnit, delta: egui::Vec2, mods: Modifiers, t: &Terminal, alta: f32, do_programa: bool, lugar: Option<Lugar>, feitos: &mut Vec<Feito>) {
        // No Shift, o egui já trocou o sentido da roda para o lado.
        let d = if mods.shift && delta.y == 0. { delta.x } else { delta.y };
        let linhas = match unit {
            MouseWheelUnit::Line => d * 3.,
            MouseWheelUnit::Page => d * t.rows() as f32,
            MouseWheelUnit::Point => d / alta,
        };
        if do_programa || t.na_outra_tela() {
            self.roda += linhas;
            let inteiras = self.roda.trunc();
            self.roda -= inteiras;
            let n = inteiras.abs() as usize;
            let cima = inteiras > 0.;
            if do_programa {
                // Um toque por dente da roda, como todo terminal faz.
                let toques = if unit == MouseWheelUnit::Line { n.div_ceil(3) } else { n };
                let dedo = if cima { Dedo::RodaCima } else { Dedo::RodaBaixo };
                if let Some(b) = lugar.and_then(|l| teclas::do_rato(Acao::Aperta, dedo, l, mods, t.modos())) {
                    feitos.push(Feito::Escrever(b.repeat(toques.min(40))));
                }
            } else if t.modos().rolagem_vira_seta && n > 0 {
                let k = Toque { tecla: Some(if cima { Key::ArrowUp } else { Key::ArrowDown }), ..Default::default() };
                feitos.push(Feito::Escrever(teclas::da_tecla(&k, t.modos(), t.kitty()).repeat(n.min(60))));
            }
            return;
        }
        let topo = self.topo.unwrap_or(t.topo_da_tela() as f64) - linhas as f64;
        self.topo = Some(topo.max(t.primeira() as f64)).filter(|x| *x < t.topo_da_tela() as f64);
        ui.ctx().request_repaint();
    }

    /// A barra de rolagem, fina e por cima do canto direito.
    fn barra(&mut self, ui: &mut Ui, onde: Rect, t: &Terminal) {
        let acima = t.acima();
        if acima == 0 {
            self.arrasta_barra = None;
            return;
        }
        let trilho = Rect::from_min_max(pos2(onde.right() - BARRA, onde.top() + 4.), pos2(onde.right() - 2., onde.bottom() - 4.));
        let todas = (acima + t.rows()) as f32;
        let alta = (trilho.height() * t.rows() as f32 / todas).max(26.).min(trilho.height());
        let livre = (trilho.height() - alta).max(1.);
        let topo = self.topo.map_or(acima as f32, |x| (x - t.primeira() as f64) as f32);
        let y = trilho.top() + livre * (topo / acima as f32).clamp(0., 1.);
        let resp = ui.interact(trilho, ui.make_persistent_id(("barra", onde.left() as i32, onde.top() as i32)), Sense::click_and_drag());
        let alca = Rect::from_min_size(pos2(trilho.left(), y), vec2(trilho.width(), alta));
        if let Some(p) = resp.interact_pointer_pos() {
            if resp.drag_started() || resp.clicked() {
                self.arrasta_barra = Some(if alca.contains(p) { p.y - alca.top() } else { alta / 2. });
            }
            if let Some(pego) = self.arrasta_barra {
                let f = ((p.y - pego - trilho.top()) / livre).clamp(0., 1.) as f64;
                self.topo = Some(t.primeira() as f64 + f * acima as f64).filter(|_| f < 0.999);
            }
        }
        if !resp.is_pointer_button_down_on() {
            self.arrasta_barra = None;
        }
        let c = cores();
        let perto = resp.hovered() || resp.dragged() || self.arrasta_barra.is_some();
        if perto || self.topo.is_some() {
            let largura = if perto { 6. } else { 4. };
            let a = Rect::from_min_max(pos2(trilho.right() - largura, y), pos2(trilho.right(), y + alta));
            ui.painter().rect_filled(a, largura / 2., com_alfa(c.texto, if perto { 0.42 } else { 0.24 }));
        }
    }

    // ---- teclado ----

    fn teclado(&mut self, ui: &mut Ui, t: &mut Terminal, feitos: &mut Vec<Feito>) {
        let eventos: Vec<Event> = ui.input(|i| i.events.clone());
        let mods_agora = ui.input(|i| i.modifiers);
        let mut fila = eventos.into_iter().peekable();
        let mut escrito: Vec<u8> = Vec::new();
        let manda = |t: &Terminal, k: Toque| teclas::da_tecla(&k, t.modos(), t.kitty());
        let controle = |k: Key| Toque { tecla: Some(k), mods: Modifiers { ctrl: true, command: true, ..Default::default() }, ..Default::default() };
        while let Some(e) = fila.next() {
            match e {
                Event::Key { key, pressed, repeat, mut modifiers, .. } => {
                    let mut texto = String::new();
                    if pressed && let Some(Event::Text(x)) = fila.peek() {
                        texto.clone_from(x);
                        fila.next();
                    }
                    // Alt da direita: o sistema já entregou a letra pronta.
                    if modifiers.ctrl && modifiers.alt && !texto.is_empty() {
                        (modifiers.ctrl, modifiers.alt, modifiers.command) = (false, false, false);
                    }
                    if pressed && modifiers.shift && !modifiers.ctrl && !modifiers.alt && self.rolar_por_tecla(key, t) {
                        continue;
                    }
                    // Com Shift, o costume dos terminais: copiar e colar sem mandar nada ao programa.
                    if modifiers.ctrl && modifiers.shift && !modifiers.alt && matches!(key, Key::C | Key::V) {
                        if !pressed || repeat {
                        } else if key == Key::V {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        } else if let Some(s) = &self.selecao {
                            feitos.push(Feito::Copiar(t.texto_de(s)));
                        }
                        continue;
                    }
                    if key == Key::Escape && pressed && self.selecao.is_some() {
                        self.soltar();
                        continue;
                    }
                    escrito.extend(manda(t, Toque { tecla: Some(key), texto, mods: modifiers, solta: !pressed, repete: repeat }));
                }
                Event::Text(x) => escrito.extend(x.as_bytes()),
                Event::Copy => match &self.selecao {
                    Some(s) => {
                        let texto = t.texto_de(s);
                        feitos.push(Feito::Copiar(texto));
                        self.soltar();
                    }
                    None => escrito.extend(manda(t, controle(Key::C))),
                },
                Event::Cut => escrito.extend(manda(t, controle(Key::X))),
                Event::Paste(x) => feitos.push(Feito::Colar(x)),
                Event::MiddleClickPaste { text, .. } if t.modos().rato == Rato::Nada || mods_agora.shift => feitos.push(Feito::Colar(text)),
                Event::PasteImage(i) => feitos.push(Feito::Imagem(i)),
                Event::Ime(ImeEvent::Preedit { text, .. }) => self.composicao = text,
                Event::Ime(ImeEvent::Commit(x)) => {
                    self.composicao.clear();
                    escrito.extend(x.as_bytes());
                }
                _ => {}
            }
        }
        if !escrito.is_empty() {
            self.mexeu = Some(Instant::now());
            self.topo = None;
            self.selecao = None;
            feitos.push(Feito::Escrever(escrito));
        }
    }

    fn rolar_por_tecla(&mut self, k: Key, t: &Terminal) -> bool {
        if t.na_outra_tela() {
            return false;
        }
        let pagina = t.rows().saturating_sub(1) as f64;
        let topo = self.topo.unwrap_or(t.topo_da_tela() as f64);
        let novo = match k {
            Key::PageUp => topo - pagina,
            Key::PageDown => topo + pagina,
            Key::Home => t.primeira() as f64,
            Key::End => f64::MAX,
            _ => return false,
        };
        self.topo = Some(novo.max(t.primeira() as f64)).filter(|x| *x < t.topo_da_tela() as f64);
        true
    }

    // ---- por cima ----

    fn avisos_por_cima(&mut self, ui: &mut Ui, onde: Rect) {
        let c = cores();
        if self.topo.is_some() {
            let texto = "Voltar ao fim";
            let l = base::tema::medir(ui, texto, media(12.5)).x + 40.;
            let r = Rect::from_min_size(pos2(onde.center().x - l / 2., onde.bottom() - 40.), vec2(l, 28.));
            let resp = ui.interact(r, ui.make_persistent_id(("fim", onde.left() as i32, onde.top() as i32)), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, texto));
            ui.painter().add(c.sombra_alta().as_shape(r, 14));
            ui.painter().rect_filled(r, 14., if resp.hovered() { c.realce } else { c.flutuante });
            base::icones::pintar(ui.painter(), Rect::from_min_size(r.min + vec2(8., 0.), vec2(16., 28.)), Icone::FlechaBaixo, 14., c.marca.cor);
            escrever(ui.painter(), Rect::from_min_max(r.min + vec2(28., 0.), r.max), texto, media(12.5), c.texto);
            if resp.clicked() {
                self.topo = None;
            }
        }
        if self.busca.is_some() {
            self.ver_busca(ui, onde);
        }
    }

    fn ver_busca(&mut self, ui: &mut Ui, onde: Rect) {
        let c = cores();
        let l = (onde.width() - 24.).min(380.);
        let r = Rect::from_min_size(pos2(onde.right() - l - 14., onde.top() + 8.), vec2(l, 40.));
        // Uma área por baixo segura os cliques que iriam para o terminal.
        ui.interact(r, ui.make_persistent_id(("busca", onde.left() as i32, onde.top() as i32)), Sense::click_and_drag());
        ui.painter().add(c.sombra_alta().as_shape(r, 12));
        ui.painter().rect_filled(r, 12., c.flutuante);
        let Some(b) = &mut self.busca else { return };
        let (mut anda, mut fecha) = (0i32, false);
        em_fila(ui, r.shrink2(vec2(6., 4.)), |ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            let mut campo = Campo::busca(&mut b.texto, "Procurar neste terminal").esc_fecha().altura(32.).largura(l - 158.);
            if std::mem::take(&mut b.focar) {
                campo = campo.com_foco();
            }
            let resp = campo.ver(ui);
            if resp.lost_focus() || resp.has_focus() {
                let (enter, shift, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift, i.key_pressed(Key::Escape)));
                if enter {
                    anda = if shift { -1 } else { 1 };
                    resp.request_focus();
                }
                fecha |= esc;
            }
            let (conta, resp) = ui.allocate_exact_size(vec2(52., 32.), Sense::hover());
            let texto = if b.texto.is_empty() { String::new() } else { format!("{}/{}", if b.achados.is_empty() { 0 } else { b.atual + 1 }, b.achados.len()) };
            resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, if b.achados.is_empty() { "Nenhum achado".to_owned() } else { format!("{} de {}", b.atual + 1, b.achados.len()) }));
            escrever_fim(ui.painter(), conta.shrink2(vec2(6., 0.)), &texto, normal(12.), if b.achados.is_empty() { c.apagado } else { c.suave });
            let tem = !b.achados.is_empty();
            if Botao::so_icone(Icone::SetaCima, "Achado anterior").leve().pequeno().ligado(tem).ver(ui).clicked() {
                anda = -1;
            }
            if Botao::so_icone(Icone::SetaBaixo, "Próximo achado").leve().pequeno().ligado(tem).ver(ui).clicked() {
                anda = 1;
            }
            fecha |= Botao::so_icone(Icone::Fechar, "Fechar a busca").leve().pequeno().ver(ui).clicked();
        });
        b.andar(anda);
        if fecha {
            self.busca = None;
        }
    }
}

impl Busca {
    pub fn andar(&mut self, quanto: i32) {
        if quanto != 0 && !self.achados.is_empty() {
            self.atual = (self.atual as i32 + quanto).rem_euclid(self.achados.len() as i32) as usize;
            self.ir = true;
        }
    }

    fn procurar(&mut self, ui: &Ui, t: &mut Terminal) {
        let mudou_o_texto = self.vista.as_ref().is_none_or(|v| v.0 != self.texto);
        if !mudou_o_texto {
            let Some((_, geracao, quando)) = &self.vista else { return };
            if *geracao == t.geracao() {
                return;
            }
            // Com o programa escrevendo sem parar, procura de tempos em tempos.
            if quando.elapsed() < Duration::from_millis(400) {
                return ui.ctx().request_repaint_after(Duration::from_millis(400));
            }
        }
        let onde = self.achados.get(self.atual).map(|s| s.de);
        self.achados = if self.texto.is_empty() {
            vec![]
        } else {
            // Só diferencia maiúscula quem escreveu uma.
            let padrao = format!("{}{}", if self.texto.chars().any(char::is_uppercase) { "" } else { "(?i)" }, regex::escape(&self.texto));
            Regex::new(&padrao).map(|r| t.procurar(&r, 5000)).unwrap_or_default()
        };
        self.vista = Some((self.texto.clone(), t.geracao(), Instant::now()));
        if mudou_o_texto {
            // Começa pelo mais novo, que é o que costuma interessar.
            self.atual = self.achados.len().saturating_sub(1);
            self.ir = !self.achados.is_empty();
        } else {
            self.atual = onde.and_then(|p| self.achados.iter().position(|s| s.de == p)).unwrap_or(self.achados.len().saturating_sub(1));
        }
    }
}
