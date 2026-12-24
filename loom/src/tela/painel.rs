//! Um terminal com o cabeçalho dele, e o que fazer com cada coisa que a pessoa faz ali.
use super::{
    Loom, Pedido, atalho,
    mosaico::Arrasta,
    novo,
    visor::{Feito, Jeitos, id_do},
};
use crate::{
    nucleo::{
        abrir,
        cliente::olhar,
        colagem,
        conversas::Programa,
        mosaico::Rumo,
        protocolo::Ida,
        uso::precos::normalizar,
    },
    terminal::teclas,
};
use base::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    moldura::{ComMoldura, Dialogo},
    pecas::{self, Botao, Corte, Item, Janela, Menu, escrever, menu_de_contexto, menu_do_botao, rodape},
    sistema,
    tema::{RAIO_ILHA, cores, forte, media, mono, normal},
};
use egui::{Align2, Color32, Context, PointerButton, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, epaint::PathStroke, pos2, vec2};
use std::path::PathBuf;

const CABECA: f32 = 34.;

/// `claude-opus-5-6-20261101` vira `Opus 5.6`.
pub fn modelo_curto(m: &str) -> String {
    let n = normalizar(m);
    let n = n.strip_prefix("claude-").unwrap_or(&n);
    let mut v: Vec<String> = Vec::new();
    for p in n.split(['-', ' ', '_']).filter(|p| !p.is_empty()) {
        let numero = p.chars().all(|c| c.is_ascii_digit());
        match v.last_mut() {
            Some(u) if numero && u.chars().last().is_some_and(|c| c.is_ascii_digit()) => {
                u.push('.');
                u.push_str(p);
            }
            _ if p.eq_ignore_ascii_case("gpt") => v.push("GPT".into()),
            _ => {
                let mut c = p.chars();
                v.push(c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect()));
            }
        }
    }
    v.join(" ")
}

/// Quanto do contexto já foi, em volta de um miolo vazio.
pub fn anel(p: &egui::Painter, centro: Pos2, raio: f32, parte: f64, cor: Color32) {
    let c = cores();
    p.circle_stroke(centro, raio, Stroke::new(2.2, com_alfa(c.texto, 0.13)));
    let parte = parte.clamp(0., 1.) as f32;
    if parte > 0.005 {
        let n = (parte * 40.).ceil().max(2.) as usize;
        let arco: Vec<Pos2> = (0..=n).map(|i| centro + egui::emath::Rot2::from_angle(-std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * parte * std::f32::consts::TAU) * vec2(raio, 0.)).collect();
        p.add(Shape::line(arco, PathStroke::new(2.2, cor)));
    }
}

/// A cor de um uso: calma, atenção e crítica.
pub fn cor_do_uso(por_cento: f64) -> Color32 {
    let c = cores();
    match por_cento {
        x if x >= 85. => c.ruim.cor,
        x if x >= 60. => c.aviso.cor,
        _ => c.marca.cor,
    }
}

impl Loom {
    pub fn ver_painel(&mut self, ui: &mut Ui, r: Rect, aba: u32, em_grade: bool) {
        let c = cores();
        self.lateral.paineis.push((aba, r));
        let foco = self.aba_atual() == Some(aba);
        let quantos = self.abas.tela().map_or(1, |t| t.abas().len());
        let fundo = self.vivas.get(&aba).and_then(|v| v.vista.as_ref()).map_or_else(|| super::cores::cor(self.pintor.tema().fundo), |v| self.pintor.fundo(&olhar(v).terminal));
        let p = ui.painter().clone();
        p.rect_filled(r, RAIO_ILHA, fundo);
        let mut corte = Corte(r);
        let cabeca = corte.topo(CABECA, 0.);
        self.cabecalho(ui, cabeca, aba, foco, em_grade);
        let livre = self.livre() && !egui::Popup::is_any_open(ui.ctx());
        if foco && livre && std::mem::take(&mut self.focar_terminal) {
            ui.memory_mut(|m| m.request_focus(id_do(aba)));
        }
        let j = Jeitos { foco, livre, cursor: self.cursor(), pisca: self.ajustes.cursor_pisca, copiar_ao_selecionar: self.ajustes.copiar_ao_selecionar, nome: format!("Terminal {}", self.nome_da_aba(aba)) };
        let corpo = Rect::from_min_max(corte.0.min, corte.0.max - vec2(2., 4.));
        let v = self.vivas.get_mut(&aba);
        let mut feitos = Vec::new();
        if let Some(v) = v {
            if let Some(t) = v.vista.clone() {
                feitos = v.visor.ver(ui, corpo, aba, &t, &mut self.pintor, &j);
            } else if v.erro.is_empty() {
                p.text(corpo.center(), Align2::CENTER_CENTER, "Abrindo o terminal", normal(13.), c.apagado);
            }
        }
        self.pe(ui, corpo, aba, foco && livre);
        if foco && (quantos > 1 || em_grade) {
            p.rect_stroke(r, RAIO_ILHA, Stroke::new(1.5, c.marca.cor), StrokeKind::Inside);
        } else {
            p.rect_stroke(r, RAIO_ILHA, Stroke::new(1., c.linha), StrokeKind::Inside);
        }
        for f in feitos {
            self.cumprir(aba, f);
        }
        self.menu_do_terminal(ui, aba);
    }

    /// O menu do botão direito sobre o texto.
    fn menu_do_terminal(&mut self, ui: &mut Ui, aba: u32) {
        let Some(v) = self.vivas.get(&aba) else { return };
        let Some((ponto, elo)) = v.visor.menu.clone() else { return };
        let marcado = v.visor.selecao.is_some();
        let mut aberto = true;
        let mut pedido = None;
        let mut feito = None;
        let (mut colar, mut tudo) = (false, false);
        pecas::menu_em(ui, egui::Id::unique(("menu do terminal", aba)), ponto, &mut aberto, |m| {
            let copiar = Item::novo(Icone::Copiar, "Copiar").atalho("Ctrl+Shift+C").desligado_se((!marcado).then_some("Selecione um texto antes."));
            if m.com(copiar)
                && let Some(v) = self.vivas.get(&aba)
                && let (Some(s), Some(t)) = (&v.visor.selecao, &v.vista)
            {
                feito = Some(Feito::Copiar(olhar(t).terminal.texto_de(s)));
            }
            colar = m.com(Item::novo(Icone::Colar, "Colar").atalho("Ctrl+Shift+V"));
            tudo = m.item(Icone::Lista, "Selecionar tudo");
            if let Some(e) = &elo {
                if m.item(Icone::Externo, if e.arquivo { "Abrir o arquivo" } else { "Abrir o endereço" }) {
                    feito = Some(Feito::Abrir(e.clone()));
                }
                if m.item(Icone::Elo, if e.arquivo { "Copiar o caminho do arquivo" } else { "Copiar o endereço" }) {
                    feito = Some(Feito::Copiar(e.alvo.clone()));
                }
            }
            m.separar();
            pedido = self.menu_da_aba(m, aba);
        });
        if colar {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if let Some(v) = self.vivas.get_mut(&aba) {
            if tudo && let Some(t) = &v.vista {
                v.visor.selecao = olhar(t).terminal.tudo();
            }
            if !aberto || colar || tudo || feito.is_some() || pedido.is_some() {
                v.visor.menu = None;
                self.focar_terminal = true;
            }
        }
        if let Some(f) = feito {
            self.cumprir(aba, f);
        }
        if let Some(p) = pedido {
            self.ir_para_a_aba(aba);
            self.pedir(p);
        }
    }

    fn cabecalho(&mut self, ui: &mut Ui, r: Rect, aba: u32, foco: bool, em_grade: bool) {
        let c = cores();
        let resp = ui.interact(r, ui.make_persistent_id(("cabeca", aba)), Sense::click_and_drag());
        let nome = self.nome_da_aba(aba);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Cabeçalho de {nome}")));
        resp.dnd_set_drag_payload(Arrasta(aba));
        if resp.clicked() || resp.drag_started() {
            self.ir_para_a_aba(aba);
        }
        if resp.double_clicked() {
            self.renomear(aba);
        }
        if resp.clicked_by(PointerButton::Middle) {
            self.depois.push(Box::new(move |a| a.fechar_aba(aba)));
        }
        let mut pedido = None;
        menu_de_contexto(&resp, |m| pedido = self.menu_da_aba(m, aba));
        let dentro = r.shrink2(vec2(12., 0.));
        let ampliado = self.abas.tela().is_some_and(|t| t.ampliado == Some(aba));
        let com_ferramentas = ui.rect_contains_pointer(r) || ampliado || resp.context_menu_opened();
        let mut direita = dentro.right();
        if com_ferramentas {
            let mut b = |ui: &mut Ui, icone, nome: &str, dica: Option<&Pedido>, p: Pedido| {
                let mut botao = Botao::so_icone(icone, nome.to_owned()).leve().pequeno();
                if let Some(t) = dica.map(atalho).filter(|t| !t.is_empty()) {
                    botao = botao.atalho(t);
                }
                if botao.ver(ui).clicked() {
                    pedido = Some(p);
                }
            };
            let faixa = Rect::from_min_max(pos2(dentro.right() - 130., r.top()), pos2(dentro.right() + 5., r.bottom()));
            direita = pecas::do_fim(ui, faixa, |ui| {
                ui.spacing_mut().item_spacing.x = 1.;
                b(ui, Icone::Fechar, "Fechar", Some(&Pedido::Fechar), Pedido::Fechar);
                if !em_grade && (ampliado || self.abas.tela().is_some_and(|t| t.abas().len() > 1)) {
                    b(ui, Icone::TelaCheia, if ampliado { "Voltar ao tamanho" } else { "Ampliar" }, Some(&Pedido::Ampliar), Pedido::Ampliar);
                }
                if !em_grade {
                    b(ui, Icone::Linhas, "Dividir para baixo", Some(&Pedido::Dividir(Rumo::Baixo)), Pedido::Dividir(Rumo::Baixo));
                    b(ui, Icone::Colunas, "Dividir para o lado", Some(&Pedido::Dividir(Rumo::Direita)), Pedido::Dividir(Rumo::Direita));
                }
                ui.min_rect().left() - 6.
            });
        }
        let p = &ui.painter().with_clip_rect(r);
        let Some(v) = self.vivas.get(&aba) else { return };
        let meio = r.center().y;
        // À direita, do mais importante para o menos: some primeiro o que menos importa.
        let folga = r.left() + 170.;
        let mut escreve = |texto: &str, cor: Color32, bola: Option<Color32>| {
            let g = pecas::cortado(p, texto, normal(12.), cor, 180.);
            let l = g.size().x + if bola.is_some() { 13. } else { 0. };
            if texto.is_empty() || direita - l < folga {
                return;
            }
            direita -= l;
            if let Some(b) = bola {
                p.circle_filled(pos2(direita + 4., meio), 3.5, b);
            }
            p.galley(pos2(direita + l - g.size().x, meio - g.size().y / 2.), g, cor);
            direita -= 12.;
        };
        if let Some(conta) = self.conta_da_aba(aba) {
            escreve(&conta.nome, c.suave, Some(conta.cor()));
        }
        if let Some(x) = &v.conversa {
            let esforco = if x.esforco.is_empty() { String::new() } else { format!(" {}", x.esforco) };
            escreve(&format!("{}{esforco}", modelo_curto(&x.modelo)), c.suave, None);
            if let Some(ctx) = x.contexto {
                escreve(&format!("{ctx:.0}%"), if ctx >= 60. { cor_do_uso(ctx) } else { c.suave }, None);
                if direita - 10. > folga {
                    anel(p, pos2(direita + 1., meio), 5.5, ctx / 100., cor_do_uso(ctx));
                    direita -= 18.;
                }
            }
        }
        // À esquerda, o estado, o nome, a pasta e o galho.
        let (_, cor) = self.o_que_faz(aba);
        p.circle_filled(pos2(dentro.left() + 4., meio), 4., cor);
        let livre = Rect::from_min_max(pos2(dentro.left() + 16., r.top()), pos2(direita, r.bottom()));
        let mut x = escrever(p, livre, &nome, if foco { forte(13.) } else { media(13.) }, if foco { c.texto } else { c.suave });
        let pasta = self.pasta_da_aba(aba);
        let galho = self.retrato.galhos.get(&pasta).cloned();
        let curta = sistema::curto(&pasta);
        for (icone, texto) in [(Icone::Pasta, Some(curta)), (Icone::Galho, galho)] {
            let Some(texto) = texto else { continue };
            if direita - x < 90. {
                break;
            }
            let onde = Rect::from_min_max(pos2(x + 14., r.top()), pos2(direita, r.bottom()));
            icones::pintar(p, Rect::from_min_size(onde.min, vec2(14., onde.height())), icone, 13., c.apagado);
            x = escrever(p, Rect::from_min_max(pos2(onde.left() + 18., r.top()), onde.max), &texto, mono(11.5), c.apagado);
        }
        if let Some((n, erro)) = v.progresso {
            let trilho = Rect::from_min_max(pos2(r.left() + 12., r.bottom() - 2.), pos2(r.right() - 12., r.bottom()));
            p.rect_filled(trilho, 1., com_alfa(c.texto, 0.08));
            p.rect_filled(trilho.with_max_x(trilho.left() + trilho.width() * n.min(100) as f32 / 100.), 1., if erro { c.ruim.cor } else { c.marca.cor });
        }
        if let Some(q) = pedido {
            // O pedido vale para este terminal, mesmo que o foco esteja em outro.
            self.depois.push(Box::new(move |a| {
                a.ir_para_a_aba(aba);
                a.pedir(q);
            }));
        }
    }

    /// O menu de um terminal, no cabeçalho e na lateral.
    pub fn menu_da_aba(&self, m: &mut Menu<'_>, aba: u32) -> Option<Pedido> {
        let mut r = None;
        let mut i = |m: &mut Menu<'_>, icone: Icone, texto: &str, p: Pedido| {
            if m.com(Item::novo(icone, texto.to_owned()).atalho(atalho(&p))) {
                r = Some(p);
            }
        };
        i(m, Icone::Editar, "Dar um nome", Pedido::Renomear);
        i(m, Icone::Busca, "Procurar", Pedido::Buscar);
        m.separar();
        i(m, Icone::Colunas, "Dividir para o lado", Pedido::Dividir(Rumo::Direita));
        i(m, Icone::Linhas, "Dividir para baixo", Pedido::Dividir(Rumo::Baixo));
        let varios = self.abas.tela_de(aba).is_some_and(|t| self.abas.telas[t].abas().len() > 1);
        if varios {
            i(m, Icone::TelaCheia, "Ampliar ou voltar", Pedido::Ampliar);
            i(m, Icone::Janela, "Separar em uma tela própria", Pedido::Separar);
            i(m, Icone::Grade, "Igualar os tamanhos", Pedido::Igualar);
        }
        m.separar();
        i(m, Icone::PastaAberta, "Abrir a pasta", Pedido::AbrirPasta);
        i(m, Icone::ArquivoCodigo, "Abrir no editor", Pedido::AbrirNoEditor);
        i(m, Icone::Copiar, "Copiar o caminho", Pedido::CopiarCaminho);
        m.separar();
        i(m, Icone::Lixeira, "Limpar o que já passou", Pedido::Limpar);
        if m.com(Item::novo(Icone::Fechar, "Fechar").atalho(atalho(&Pedido::Fechar)).perigo()) {
            r = Some(Pedido::Fechar);
        }
        r
    }

    /// O que aparece por cima do fim do terminal quando ele acabou ou não abriu.
    fn pe(&mut self, ui: &mut Ui, corpo: Rect, aba: u32, com_teclas: bool) {
        let c = cores();
        let Some(v) = self.vivas.get(&aba) else { return };
        let Some(codigo) = v.saiu else { return };
        let (tom, texto) = match (&v.erro, codigo) {
            (e, _) if !e.is_empty() => (c.ruim, format!("Não abriu. {e}")),
            (_, 0) => (c.neutro, "A sessão terminou.".to_owned()),
            (_, n) => (c.aviso, format!("A sessão terminou com o código {n}.")),
        };
        let r = Rect::from_min_max(pos2(corpo.left() + 12., corpo.bottom() - 48.), pos2(corpo.right() - 12., corpo.bottom() - 8.));
        ui.interact(r, ui.make_persistent_id(("pe", aba)), Sense::click());
        ui.painter().add(c.sombra_alta().as_shape(r, 12));
        ui.painter().rect_filled(r, 12., c.flutuante);
        let (mut outra, mut fecha) = (com_teclas && ui.input(|i| i.key_pressed(egui::Key::Enter)), false);
        let fim = pecas::do_fim(ui, r.shrink2(vec2(6., 4.)), |ui| {
            outra |= Botao::novo("Abrir outra").depois(Icone::Refazer).pequeno().altura(30.).atalho("Enter").ver(ui).clicked();
            fecha = Botao::novo("Fechar").leve().pequeno().altura(30.).ver(ui).clicked();
            ui.min_rect().left()
        });
        icones::pintar(ui.painter(), Rect::from_min_size(r.min + vec2(10., 0.), vec2(18., r.height())), if codigo == 0 { Icone::Info } else { Icone::Alerta }, 16., tom.cor);
        escrever(ui.painter(), Rect::from_min_max(r.min + vec2(36., 0.), pos2(fim - 8., r.bottom())), &texto, normal(13.), c.texto);
        if outra {
            self.depois.push(Box::new(move |a| a.abrir_de_novo(aba)));
        } else if fecha {
            self.depois.push(Box::new(move |a| a.fechar_ja(aba)));
        }
    }

    fn cumprir(&mut self, aba: u32, f: Feito) {
        match f {
            Feito::Escrever(b) => {
                if self.vivas.get(&aba).is_some_and(|v| v.saiu.is_none()) {
                    self.escrever(aba, &b);
                }
            }
            Feito::Colar(t) => self.colar(aba, t),
            Feito::Imagem(i) => {
                let (l, a) = (i.width() as u32, i.height() as u32);
                self.tarefas.fazer(
                    move || colagem::imagem(l, a, i.as_raw().to_vec()),
                    move |app: &mut Self, r| match r {
                        Ok(p) => app.colar_caminhos(aba, &[p]),
                        Err(e) => app.dizer_erro("Não consegui guardar a imagem", &format!("{e:#}")),
                    },
                );
            }
            Feito::Abrir(e) => {
                let (pasta, editor) = (self.pasta_da_aba(aba), self.ajustes.editor.clone());
                self.tarefas.fazer(
                    move || abrir::abrir(&e.alvo, e.arquivo, &pasta, &editor),
                    |a: &mut Self, r| {
                        if let Err(e) = r {
                            a.dizer(pecas::TomDoRecado::Erro, e);
                        }
                    },
                );
            }
            Feito::Copiar(t) => self.ctx.copy_text(t),
            Feito::Marcou(t) => self.tarefas.fazer(move || drop(sistema::copiar_selecao(&t)), |_, ()| {}),
            Feito::Focar => {
                if self.aba_atual() != Some(aba) {
                    self.ir_para_a_aba(aba);
                }
                if let Some(v) = self.vivas.get_mut(&aba) {
                    v.novidade = false;
                }
            }
            Feito::Medida(cols, rows) => {
                self.medida = (cols, rows);
                if let Some(c) = &self.cliente {
                    c.mandar(&Ida::Medida { aba, cols, rows });
                }
            }
        }
    }

    fn marca_a_colagem(&self, aba: u32) -> Option<bool> {
        Some(olhar(self.vivas.get(&aba)?.vista.as_ref()?).terminal.modos().cola_marcada)
    }

    pub fn colar(&mut self, aba: u32, texto: String) {
        let Some(marcada) = self.marca_a_colagem(aba) else { return };
        let livre = self.vivas.get(&aba).is_some_and(|v| v.frente.livre);
        let quantas = colagem::linhas_que_rodam(&texto);
        if !marcada && livre && quantas > 0 {
            return self.mostrar(Colando { aba, texto, quantas });
        }
        self.colar_ja(aba, &texto);
    }

    fn colar_ja(&mut self, aba: u32, texto: &str) {
        let Some(marcada) = self.marca_a_colagem(aba) else { return };
        self.escrever(aba, &teclas::da_colagem(texto, marcada));
        if let Some(v) = self.vivas.get_mut(&aba) {
            v.visor.ir_ao_fim();
        }
    }

    /// Escreve os caminhos já citados para o shell da aba.
    pub fn colar_caminhos(&mut self, aba: u32, caminhos: &[PathBuf]) {
        let shell = self.nota(aba).map(|n| n.shell.clone()).unwrap_or_default();
        // O Claude e o Codex leem o caminho cru, e aspas no meio atrapalham a imagem.
        let programa = self.vivas.get(&aba).and_then(|v| v.conversa.as_ref()).map(|c| c.programa);
        let citados: Option<Vec<String>> = caminhos
            .iter()
            .map(|p| match programa {
                Some(Programa::Claude | Programa::Codex) if !p.to_string_lossy().contains([' ', '\n']) => Some(p.to_string_lossy().into_owned()),
                _ => self.shell(&shell)?.citar(p),
            })
            .collect();
        match citados {
            Some(v) => self.colar_ja(aba, &format!("{} ", v.join(" "))),
            None => self.dizer(pecas::TomDoRecado::Aviso, "O nome desse arquivo tem caracteres que o shell executaria. Renomeie antes."),
        }
        self.ir_para_a_aba(aba);
    }

    /// Sem núcleo ou sem nenhum terminal, o centro mostra o que dá para fazer.
    pub fn ver_sem_terminal(&mut self, ui: &mut Ui, r: Rect) {
        pecas::pintar_ilha(ui.painter(), r);
        pecas::dentro(ui, r, |ui| {
            if let Some(e) = self.sem_nucleo.clone() {
                pecas::vazio(ui, Icone::Alerta, "Os terminais não abriram", &e, |ui| {
                    if Botao::novo("Tentar de novo").principal().icone(Icone::Atualizar).ver(ui).clicked() {
                        self.ligar();
                    }
                });
            } else if self.ligando {
                pecas::vazio(ui, Icone::Terminal, "Abrindo os terminais", "Um instante.", |_| {});
            } else {
                novo::boas_vindas(self, ui);
            }
        });
    }
}

/// Várias linhas num shell que rodaria uma por uma.
struct Colando {
    aba: u32,
    texto: String,
    quantas: usize,
}

impl Dialogo<Loom> for Colando {
    fn ver(&mut self, app: &mut Loom, ctx: &Context) -> bool {
        let c = cores();
        let mut escolha = None;
        let (fechar, saiu) = Janela::nova("colando", "Colar e rodar?").icone(Icone::Colar, c.aviso).largura(560.).ver(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 10.;
            pecas::paragrafo(ui, format!("Este shell roda cada linha assim que ela chega. {} neste texto.", base::texto::plural(self.quantas, "linha rodaria", "linhas rodariam")), normal(13.5), c.suave);
            egui::Frame::new().fill(misturar(c.painel, c.fundo, 0.6)).corner_radius(10).inner_margin(12).show(ui, |ui| {
                egui::ScrollArea::both().max_height(220.).show(ui, |ui| {
                    let t: String = self.texto.lines().take(200).map(|l| l.to_owned() + "\n").collect();
                    ui.add(egui::Label::new(egui::RichText::new(t.trim_end()).font(mono(12.5)).color(c.texto)).extend());
                });
            });
            rodape(ui, |ui| {
                if Botao::novo("Colar e rodar").principal().ver(ui).clicked() || base::moldura::entrou(ui) {
                    escolha = Some(false);
                }
                if Botao::novo("Colar numa linha só").ver(ui).clicked() {
                    escolha = Some(true);
                }
                Botao::novo("Cancelar").leve().ver(ui).clicked()
            })
        });
        if let Some(numa) = escolha {
            let t = if numa { colagem::numa_linha(&self.texto) } else { std::mem::take(&mut self.texto) };
            app.colar_ja(self.aba, &t);
            app.focar_terminal = true;
            return false;
        }
        !(fechar || saiu)
    }
}

/// O botão que divide a tela de um terminal novo, com contas, shells e pastas.
pub fn botao_de_novo(app: &mut Loom, ui: &mut Ui, largura: f32) {
    let r = Botao::so_icone(Icone::SetaBaixo, "Escolher conta, shell ou pasta").altura(34.).ver(ui);
    if let Some(Some(p)) = menu_do_botao(&r, largura, |m| novo::menu(app, m)) {
        app.pedir(p);
    }
}

#[cfg(test)]
mod testes {
    use super::modelo_curto;

    #[test]
    fn nome_do_modelo_para_ler() {
        assert_eq!(modelo_curto("claude-opus-5-6-20261101"), "Opus 5.6");
        assert_eq!(modelo_curto("Opus 5.6"), "Opus 5.6");
        assert_eq!(modelo_curto("gpt-5.6-codex"), "GPT 5.6 Codex");
        assert_eq!(modelo_curto(""), "");
    }
}
