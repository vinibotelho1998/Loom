//! Os ajustes, com as contas dentro.
use super::{Loom, cores as paletas, letra};
use crate::nucleo::{
    abrir::editores,
    ajustes::{Agrupar, Ajustes, AoFechar, Cursor},
    coletor::{self, Principal},
    contas::{CORES, Identidade},
};
use base::{
    icones::{self, Icone},
    moldura::{ComMoldura, Dialogo, Pedir, Pergunta, entrou},
    pecas::{self, Aba as Opcao, Botao, Campo, Item, Janela, TomDoRecado, escrever, rodape},
    sistema,
    tema::{Escolha, RAIO_ITEM, RAIO_PECA, cores, forte, media, normal},
};
use egui::{Color32, Context, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Secao {
    Aparencia,
    Terminal,
    Contas,
    Avisos,
    Sistema,
}

const SECOES: [(Secao, Icone, &str); 5] = [
    (Secao::Aparencia, Icone::Olho, "Aparência"),
    (Secao::Terminal, Icone::Terminal, "Terminal"),
    (Secao::Contas, Icone::Pessoas, "Contas"),
    (Secao::Avisos, Icone::Sino, "Conversas e avisos"),
    (Secao::Sistema, Icone::Computador, "Sistema"),
];

/// O que demora a saber, guardado enquanto o app está aberto.
#[derive(Default)]
pub struct Sabido {
    pub letras: Option<Vec<String>>,
    pub quem: HashMap<String, Identidade>,
    pub editores: Option<Vec<(&'static str, &'static str)>>,
    principal: Option<Principal>,
    com_o_sistema: bool,
}

struct Tela {
    secao: Secao,
    procura: String,
}

pub fn abrir(app: &mut Loom, secao: Secao) {
    app.sabido.com_o_sistema = sistema::abre_com_o_sistema();
    app.sabido.principal = Some(coletor::principal());
    if app.sabido.letras.is_none() {
        app.tarefas.fazer(|| (letra::instaladas(), editores()), |a: &mut Loom, (l, e)| (a.sabido.letras, a.sabido.editores) = (Some(l), Some(e)));
    }
    app.perguntar_quem_sao();
    app.mostrar(Tela { secao, procura: String::new() });
}

fn rotulo(ui: &mut Ui, t: &str) {
    ui.add_space(8.);
    ui.label(egui::RichText::new(t).font(media(12.5)).color(cores().suave));
}

/// Uma chave com o nome e o que ela faz.
fn chave(ui: &mut Ui, valor: &mut bool, nome: &str, texto: &str) -> bool {
    let c = cores();
    let antes = *valor;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        let l = ui.available_width() - 54.;
        ui.vertical(|ui| {
            ui.set_width(l);
            ui.spacing_mut().item_spacing.y = 2.;
            pecas::linha(ui, nome, media(13.5), c.texto);
            if !texto.is_empty() {
                pecas::paragrafo(ui, texto, normal(12.5), c.apagado);
            }
        });
        pecas::interruptor(ui, valor, nome);
    });
    ui.add_space(8.);
    antes != *valor
}

/// Um valor com menos e mais.
fn degraus(ui: &mut Ui, nome: &str, valor: &mut f32, passo: f32, faixa: std::ops::RangeInclusive<f32>, casas: usize) {
    let c = cores();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let l = ui.available_width() - 116.;
        let (r, _) = ui.allocate_exact_size(vec2(l, 30.), Sense::hover());
        escrever(ui.painter(), r, nome, normal(13.5), c.texto);
        if Botao::so_icone(Icone::Menos, format!("Menos {nome}")).pequeno().ligado(*valor > *faixa.start()).ver(ui).clicked() {
            *valor = (*valor - passo).max(*faixa.start());
        }
        let (r, _) = ui.allocate_exact_size(vec2(48., 30.), Sense::hover());
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, format!("{valor:.casas$}").replace('.', ","), media(13.), c.texto);
        if Botao::so_icone(Icone::Mais, format!("Mais {nome}")).pequeno().ligado(*valor < *faixa.end()).ver(ui).clicked() {
            *valor = (*valor + passo).min(*faixa.end());
        }
    });
}

impl Dialogo<Loom> for Tela {
    fn ver(&mut self, app: &mut Loom, ctx: &Context) -> bool {
        let c = cores();
        let alto = (ctx.content_rect().height() - 150.).clamp(260., 600.);
        let (fechar, ()) = Janela::nova("ajustes", "Ajustes").icone(Icone::Ajustes, c.marca).largura(820.).ver(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
            let mut corte = pecas::Corte(r);
            let menu = corte.esquerda(190., 22.);
            for (i, (s, icone, nome)) in SECOES.into_iter().enumerate() {
                let q = Rect::from_min_size(menu.min + vec2(0., i as f32 * 38.), vec2(menu.width(), 34.));
                let resp = ui.interact(q, egui::Id::unique(("secao", nome)), Sense::click());
                let e = self.secao == s;
                resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, true, e, nome));
                if e || resp.hovered() {
                    ui.painter().rect_filled(q, RAIO_ITEM, if e { c.escolhido } else { c.realce });
                }
                icones::pintar(ui.painter(), Rect::from_min_size(q.min + vec2(10., 0.), vec2(18., 34.)), icone, 16., if e { c.marca.texto } else { c.suave });
                escrever(ui.painter(), q.with_min_x(q.left() + 38.), nome, if e { forte(13.5) } else { media(13.5) }, if e { c.texto } else { c.suave });
                if resp.clicked() {
                    self.secao = s;
                }
            }
            pecas::dentro(ui, corte.0, |ui| {
                egui::ScrollArea::vertical().id_salt(("ajustes", self.secao as u8)).auto_shrink(false).show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 12.);
                    ui.spacing_mut().item_spacing.y = 6.;
                    match self.secao {
                        Secao::Aparencia => self.aparencia(app, ui),
                        Secao::Terminal => terminal(app, ui),
                        Secao::Contas => contas(app, ui),
                        Secao::Avisos => avisos(app, ui),
                        Secao::Sistema => do_sistema(app, ui),
                    }
                    ui.add_space(12.);
                });
            });
        });
        !fechar
    }
}

impl Tela {
    fn aparencia(&mut self, app: &mut Loom, ui: &mut Ui) {
        let c = cores();
        let a = &mut app.ajustes;
        rotulo(ui, "Tema");
        pecas::abas(ui, "tema", &mut a.tema, &[Opcao::nova(Escolha::Sistema, "Do sistema").icone(Icone::Computador), Opcao::nova(Escolha::Claro, "Claro").icone(Icone::Sol), Opcao::nova(Escolha::Escuro, "Escuro").icone(Icone::Lua)], true);
        rotulo(ui, "Cores do terminal");
        let l = (ui.available_width() - 24.) / 4.;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 78.), Sense::hover());
        for (i, (nome, mostrar)) in paletas::PALETAS.into_iter().enumerate() {
            let q = Rect::from_min_size(r.min + vec2(i as f32 * (l + 8.), 0.), vec2(l, 78.));
            let resp = ui.interact(q, egui::Id::unique(("paleta", nome)), Sense::click());
            let e = a.cores == nome;
            resp.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, e, mostrar));
            let t = paletas::paleta(nome, c.escuro);
            let p = ui.painter();
            p.rect_filled(q, RAIO_PECA, paletas::cor(t.fundo));
            p.rect_stroke(q, RAIO_PECA, Stroke::new(if e { 2. } else { 1. }, if e { c.marca.cor } else { c.linha_forte }), StrokeKind::Inside);
            escrever(p, Rect::from_min_size(q.min + vec2(12., 10.), vec2(l - 20., 20.)), mostrar, media(13.), paletas::cor(t.frente));
            for k in 0..6 {
                p.circle_filled(q.left_top() + vec2(17. + k as f32 * 15., 54.), 5., paletas::cor(t.basicas[k + 1]));
            }
            if resp.clicked() {
                a.cores = nome.into();
            }
        }
        rotulo(ui, "Letra do terminal");
        let atual = if a.fonte.is_empty() { letra::NOSSA.to_owned() } else { a.fonte.clone() };
        let procura = &mut self.procura;
        let letras = &app.sabido.letras;
        let l = ui.available_width();
        let nova = pecas::seletor(ui, "letra", Some(Icone::Teclado), &atual, l, |m| {
            let mut r = None;
            if m.com(Item::novo(None, letra::NOSSA).detalhe("a que vem com o Loom").marcado(a.fonte.is_empty())) {
                r = Some(String::new());
            }
            m.separar();
            match letras {
                None => m.titulo("Procurando as letras instaladas"),
                Some(v) if v.is_empty() => m.titulo("Nenhuma letra de largura fixa instalada"),
                Some(v) => {
                    for n in v.iter().filter(|n| procura.is_empty() || base::texto::sem_acento(n).contains(&base::texto::sem_acento(procura))).take(40) {
                        if m.com(Item::novo(None, n.as_str()).marcado(a.fonte == *n)) {
                            r = Some(n.clone());
                        }
                    }
                }
            }
            r
        });
        if let Some(Some(n)) = nova {
            a.fonte = n;
        }
        ui.add_space(4.);
        // A letra escolhida, como ela vai aparecer.
        let t = paletas::paleta(&a.cores, c.escuro);
        egui::Frame::new().fill(paletas::cor(t.fundo)).stroke(Stroke::new(1., c.linha)).corner_radius(10).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            let linha = |ui: &mut Ui, v: &[(&str, bool, bool, Color32)]| {
                let mut job = egui::text::LayoutJob::default();
                for (x, n, i, cor) in v {
                    job.append(x, 0., egui::text::TextFormat { font_id: letra::cara(*n, *i, a.tamanho_fonte), color: *cor, line_height: Some(a.tamanho_fonte * a.entrelinha * 1.08), extra_letter_spacing: a.espaco_letra, ..Default::default() });
                }
                ui.add(egui::Label::new(job).truncate());
            };
            let (f, v, z, y) = (paletas::cor(t.frente), paletas::cor(t.basicas[2]), paletas::cor(t.basicas[4]), paletas::cor(t.basicas[3]));
            linha(ui, &[("❯ ", true, false, v), ("git commit ", false, false, f), ("-m ", false, false, z), ("\"Ação já concluída\"", false, false, y)]);
            linha(ui, &[("0O 1lI| {}[]() => != ", false, false, f), ("negrito ", true, false, f), ("itálico", false, true, f)]);
        });
        ui.add_space(6.);
        degraus(ui, "Tamanho da letra", &mut a.tamanho_fonte, 1., 9.0..=28., 0);
        degraus(ui, "Altura da linha", &mut a.entrelinha, 0.05, 1.0..=2., 2);
        degraus(ui, "Espaço entre as letras", &mut a.espaco_letra, 0.5, -1.0..=4., 1);
        rotulo(ui, "Cursor");
        pecas::abas(ui, "cursor", &mut a.cursor, &[Opcao::nova(Cursor::Bar, "Barra"), Opcao::nova(Cursor::Block, "Bloco"), Opcao::nova(Cursor::Underline, "Sublinhado")], true);
        ui.add_space(8.);
        chave(ui, &mut a.cursor_pisca, "Cursor piscando", "");
        rotulo(ui, "Tamanho da janela toda");
        degraus(ui, "Ampliação", &mut a.zoom, 0.1, 0.8..=1.6, 1);
    }
}

fn terminal(app: &mut Loom, ui: &mut Ui) {
    let l = ui.available_width();
    rotulo(ui, "Shell de um terminal novo");
    let atual = app.shell("").map(|s| s.nome.clone()).unwrap_or_default();
    let novo = pecas::seletor(ui, "shell padrao", Some(Icone::Terminal), &atual, l, |m| {
        let mut r = None;
        for s in &app.shells {
            if m.com(Item::novo(None, s.nome.as_str()).detalhe(s.caminho.to_string_lossy().into_owned()).marcado(s.nome == atual)) {
                r = Some(s.id.clone());
            }
        }
        r
    });
    if let Some(Some(s)) = novo {
        app.ajustes.shell_padrao = s;
    }
    rotulo(ui, "Conta de um terminal novo");
    let atual = app.contas.conta(&app.ajustes.perfil_padrao).map_or("Sem conta".to_owned(), |c| c.nome.clone());
    let nova = pecas::seletor(ui, "conta padrao", Some(Icone::Pessoa), &atual, l, |m| {
        let mut r = None;
        if m.com(Item::novo(None, "Sem conta").detalhe("o login de sempre").marcado(app.contas.conta(&app.ajustes.perfil_padrao).is_none())) {
            r = Some(String::new());
        }
        for k in &app.contas.lista {
            if m.com(Item::novo(None, k.nome.as_str()).marcado(app.ajustes.perfil_padrao == k.id)) {
                r = Some(k.id.clone());
            }
        }
        r
    });
    if let Some(Some(k)) = nova {
        app.ajustes.perfil_padrao = k;
    }
    rotulo(ui, "Editor que abre os arquivos clicados");
    let atual = app.sabido.editores.iter().flatten().find(|e| e.0 == app.ajustes.editor).map_or_else(|| app.ajustes.editor.clone(), |e| e.1.to_owned());
    let novo = pecas::seletor(ui, "editor", Some(Icone::ArquivoCodigo), &atual, l, |m| {
        let mut r = None;
        for (comando, nome) in app.sabido.editores.iter().flatten() {
            if m.com(Item::novo(None, *nome).detalhe(*comando).marcado(app.ajustes.editor == *comando)) {
                r = Some((*comando).to_owned());
            }
        }
        r
    });
    if let Some(Some(e)) = novo {
        app.ajustes.editor = e;
    }
    ui.add_space(12.);
    let a = &mut app.ajustes;
    chave(ui, &mut a.abrir_cli_da_conta, "Já abrir o programa da conta", "Um terminal com conta começa no Claude ou no Codex. Ao sair do programa, sobra o shell.");
    chave(ui, &mut a.copiar_ao_selecionar, "Copiar ao selecionar", "Sem precisar de Ctrl+C. O botão do meio cola a seleção de qualquer jeito.");
    chave(ui, &mut a.fechar_ao_sair, "Fechar sozinho quando o shell termina", "Só quando ele sai sem erro.");
    chave(ui, &mut a.confirmar_fechar, "Perguntar antes de fechar algo que está rodando", "");
    rotulo(ui, "Linhas guardadas de cada terminal");
    let mut n = a.historico;
    pecas::abas(ui, "linhas", &mut n, &[Opcao::nova(5_000, "5 mil"), Opcao::nova(20_000, "20 mil"), Opcao::nova(50_000, "50 mil"), Opcao::nova(200_000, "200 mil")], true);
    a.historico = n;
}

fn avisos(app: &mut Loom, ui: &mut Ui) {
    let a = &mut app.ajustes;
    ui.add_space(8.);
    chave(ui, &mut a.avisar_quando_pronta, "Avisar quando uma conversa precisar de você", "Terminou, fez uma pergunta ou pediu permissão. Só com a janela atrás de outra.");
    chave(ui, &mut a.aviso_de_limite, "Avisar perto do limite", "Uma vez em 85% e outra em 95% de cada janela.");
    chave(ui, &mut a.confiar_pastas, "Confiar nas pastas que você abre", "O Claude das contas do Loom não pergunta de novo se pode trabalhar na pasta.");
    chave(ui, &mut a.esconder_status_line, "Esconder a linha de estado do Claude", "O cabeçalho do terminal já mostra modelo, contexto e conta.");
    rotulo(ui, "Ordem dos terminais na lateral");
    pecas::abas(ui, "agrupar", &mut a.agrupar, &[Opcao::nova(Agrupar::Projeto, "Por projeto"), Opcao::nova(Agrupar::Estado, "Por estado"), Opcao::nova(Agrupar::Nenhum, "A minha")], true);
    ui.add_space(8.);
    chave(ui, &mut a.mostrar_recursos, "Mostrar o gasto da máquina", "Processador, memória e placa, embaixo da lateral.");
}

fn do_sistema(app: &mut Loom, ui: &mut Ui) {
    let c = cores();
    ui.add_space(8.);
    let mut liga = app.sabido.com_o_sistema;
    if chave(ui, &mut liga, "Abrir junto com o sistema", "") {
        match sistema::abrir_com_o_sistema(liga, "") {
            Ok(()) => app.sabido.com_o_sistema = liga,
            Err(e) => app.dizer_erro("Não consegui mudar", &format!("{e:#}")),
        }
    }
    let a: &mut Ajustes = &mut app.ajustes;
    rotulo(ui, "Ao fechar a janela com algo rodando");
    pecas::abas(ui, "ao fechar", &mut a.ao_fechar, &[Opcao::nova(AoFechar::Perguntar, "Perguntar"), Opcao::nova(AoFechar::Manter, "Deixar rodando"), Opcao::nova(AoFechar::Encerrar, "Encerrar tudo")], true);
    ui.add_space(8.);
    chave(ui, &mut a.restaurar_abas, "Trazer de volta os terminais ao abrir", "Na mesma pasta, conta e lugar.");
    chave(ui, &mut a.guardar_historico, "Guardar o que apareceu na tela", "O texto de cada terminal fica no disco deste computador, só para você.");
    chave(ui, &mut a.retomar_conversas, "Voltar já dentro da conversa", "O Claude e o Codex reabrem onde pararam. Desligado, o terminal volta no prompt.");
    #[cfg(target_os = "linux")]
    chave(ui, &mut a.vigilia, "Atender o Vigília", "Deixa o celular ver estas conversas e mandar mensagens para elas.");
    rotulo(ui, "Do Loom de antes");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        if Botao::novo("Trazer os terminais").icone(Icone::Baixar).dica("Abre aqui, com o texto guardado, as abas que o Loom antigo tinha. Nada muda lá.").ver(ui).clicked() {
            app.trazer_do_antigo();
        }
        if Botao::novo("Abrir a pasta de dados").icone(Icone::PastaAberta).ver(ui).clicked() {
            sistema::abrir_caminho(&crate::nucleo::raiz::raiz());
        }
    });
    ui.add_space(6.);
    pecas::paragrafo(ui, format!("Loom {}. Tudo o que ele sabe fica em {}.", env!("CARGO_PKG_VERSION"), sistema::curto(&crate::nucleo::raiz::raiz())), normal(12.5), c.apagado);
}

// ---- contas ----

fn contas(app: &mut Loom, ui: &mut Ui) {
    let c = cores();
    ui.add_space(6.);
    pecas::paragrafo(ui, "Cada conta tem o login dela. Dá para usar várias ao mesmo tempo, uma em cada terminal.", normal(13.), c.suave);
    ui.add_space(4.);
    let mut pedido: Option<Box<dyn FnOnce(&mut Loom)>> = None;
    for k in &app.contas.lista {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(r, RAIO_PECA + 2, c.elevado);
        let logada = app.contas.logada(k);
        let quem = app.sabido.quem.get(&k.id).cloned().or_else(|| app.contas.identidade(k).0).unwrap_or_default();
        let ferramenta = app.contas.da_conta(k).map_or(String::new(), |f| f.nome.clone());
        p.circle_filled(pos2(r.left() + 22., r.center().y), 7., k.cor());
        let fim = pecas::do_fim(ui, r.shrink2(vec2(10., 8.)), |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let b = Botao::so_icone(Icone::OpcoesEmPe, format!("Opções de {}", k.nome)).leve().ver(ui);
            pecas::menu_do_botao(&b, 230., |m| {
                let id = k.id.clone();
                if m.item(Icone::Editar, "Mudar o nome") {
                    let (id, nome) = (id.clone(), k.nome.clone());
                    pedido = Some(Box::new(move |a| {
                        a.mostrar(Pedir::novo("Mudar o nome", "Nome da conta", "Guardar").icone(Icone::Editar).valor(nome).pronto(move |a: &mut Loom, t, _| {
                            a.mudar_contas(|x| {
                                if let Some(k) = x.lista.iter_mut().find(|k| k.id == id) {
                                    k.nome = t.trim().into();
                                }
                                x.gravar()
                            });
                        }));
                    }));
                }
                m.sub(Icone::Ponto, "Cor", |m| {
                    const NOMES: [&str; 8] = ["Violeta", "Verde água", "Laranja", "Azul", "Rosa", "Verde", "Amarelo", "Vermelho"];
                    for (cor, nome) in CORES.iter().zip(NOMES) {
                        if m.com(Item::novo(None, nome).marcado(k.cor.eq_ignore_ascii_case(cor))) {
                            let id = id.clone();
                            pedido = Some(Box::new(move |a| {
                                a.mudar_contas(|x| {
                                    if let Some(k) = x.lista.iter_mut().find(|k| k.id == id) {
                                        k.cor = (*cor).into();
                                    }
                                    x.gravar()
                                });
                            }));
                        }
                    }
                });
                if logada && m.item(Icone::Trocar, "Entrar com outro login") {
                    let id = id.clone();
                    pedido = Some(Box::new(move |a| a.entrar_na_conta(&id)));
                }
                if m.item(Icone::PastaAberta, "Abrir a pasta dela") {
                    sistema::abrir_caminho(&k.casa());
                }
                m.separar();
                if m.com(Item::novo(Icone::Lixeira, "Tirar a conta").perigo()) {
                    let (id, nome, nossa) = (id.clone(), k.nome.clone(), k.pasta.is_empty());
                    pedido = Some(Box::new(move |a| {
                        let texto = if nossa { "Ela sai da lista. O login e as conversas dela ficam na pasta, a não ser que você marque abaixo." } else { "Ela sai da lista. A pasta já existia antes do Loom e não é tocada." };
                        let mut q = Pergunta::nova(format!("Tirar {nome}?"), texto, "Tirar").perigo();
                        if nossa {
                            q = q.caixa("Mandar também o login e as conversas para a lixeira", false);
                        }
                        a.mostrar(q.sim(move |a: &mut Loom, apagar| {
                            a.mudar_contas(|x| x.tirar(&id, apagar && nossa));
                        }));
                    }));
                }
            });
            if !logada && Botao::novo("Entrar").pequeno().altura(32.).ver(ui).clicked() {
                let id = k.id.clone();
                pedido = Some(Box::new(move |a| a.entrar_na_conta(&id)));
            }
            ui.min_rect().left()
        });
        let t = Rect::from_min_max(pos2(r.left() + 44., r.top() + 12.), pos2(fim - 10., r.bottom() - 11.));
        escrever(&p, t.with_max_y(t.center().y), &k.nome, forte(13.5), c.texto);
        let estado = if !logada { "sem login".to_owned() } else if quem.email.is_empty() { "com login".into() } else { quem.email.clone() };
        let detalhe = [ferramenta, quem.plano.clone(), estado].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        escrever(&p, t.with_min_y(t.center().y), &detalhe, normal(12.5), if logada { c.suave } else { c.aviso.texto });
    }
    ui.add_space(4.);
    if Botao::novo("Nova conta").icone(Icone::Mais).ver(ui).clicked() {
        pedido = Some(Box::new(|a| a.mostrar(NovaConta { nome: String::new(), ferramenta: "claude".into(), pasta: String::new(), propria: true, primeiro: true })));
    }
    rotulo(ui, "Login de sempre do Claude");
    let sabe = app.sabido.principal.unwrap_or(Principal::SemClaude);
    match sabe {
        Principal::SemClaude => drop(pecas::paragrafo(ui, "Não há uma pasta do Claude neste computador.", normal(12.5), c.apagado)),
        Principal::Ilegivel => drop(pecas::paragrafo(ui, "O settings.json dele está fora do formato, então o Loom não mexe.", normal(12.5), c.aviso.texto)),
        _ => {
            let mut liga = sabe == Principal::Ligada;
            if chave(ui, &mut liga, "Ler os limites dessa conta", "Põe uma linha de estado no settings.json do Claude. A que você já tinha continua valendo, e desligar devolve tudo como estava.") {
                let r = if liga { coletor::ligar_principal() } else { coletor::desligar_principal() };
                app.sabido.principal = Some(coletor::principal());
                if let Err(e) = r {
                    app.dizer_erro("Não mudei", &format!("{e:#}"));
                }
            }
        }
    }
    if let Some(p) = pedido {
        app.depois.push(p);
    }
}

struct NovaConta {
    nome: String,
    ferramenta: String,
    pasta: String,
    propria: bool,
    primeiro: bool,
}

impl Dialogo<Loom> for NovaConta {
    fn ver(&mut self, app: &mut Loom, ctx: &Context) -> bool {
        let c = cores();
        let mut cria = false;
        let (fechar, saiu) = Janela::nova("nova conta", "Nova conta").icone(Icone::Pessoa, c.marca).largura(520.).ver(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            rotulo(ui, "Nome");
            let mut campo = Campo::novo(&mut self.nome, "Pessoal, Trabalho, Cliente");
            if std::mem::take(&mut self.primeiro) {
                campo = campo.com_foco();
            }
            campo.ver(ui);
            rotulo(ui, "Programa");
            let v: Vec<_> = app.contas.ferramentas.iter().map(|f| Opcao::nova(f.id.as_str(), f.nome.as_str())).collect();
            let mut atual = self.ferramenta.as_str();
            if pecas::abas(ui, "ferramenta", &mut atual, &v, true) {
                self.ferramenta = atual.to_owned();
            }
            ui.add_space(6.);
            if pecas::opcao(ui, self.propria, "Fazer um login novo", "O Loom cria uma pasta só para ela e abre o programa para você entrar.").clicked() {
                self.propria = true;
            }
            if pecas::opcao(ui, !self.propria, "Usar uma pasta que já existe", "Para um login que já está neste computador. O Loom não muda nada nela.").clicked() {
                self.propria = false;
            }
            if !self.propria {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    let l = ui.available_width() - 42.;
                    Campo::novo(&mut self.pasta, "Pasta do login").icone(Icone::Pasta).mono().largura(l).ver(ui);
                    if Botao::so_icone(Icone::PastaAberta, "Escolher a pasta do login").ver(ui).clicked() {
                        app.tarefas.fazer(|| sistema::escolher::pasta("Pasta do login", Some(&sistema::casa())), |a: &mut Loom, p| a.pasta_escolhida = p);
                    }
                });
                if let Some(p) = app.pasta_escolhida.take() {
                    self.pasta = p.to_string_lossy().into_owned();
                }
            }
            let motivo = if self.nome.trim().is_empty() { Some("Dê um nome para ela.") } else if !self.propria && !PathBuf::from(self.pasta.trim()).is_dir() { Some("Essa pasta não existe.") } else { None };
            rodape(ui, |ui| {
                cria = Botao::novo("Criar").principal().desligado_se(motivo).ver(ui).clicked() || motivo.is_none() && entrou(ui);
                Botao::novo("Cancelar").leve().ver(ui).clicked()
            })
        });
        if cria {
            let mut id = String::new();
            let pasta = (!self.propria).then(|| PathBuf::from(self.pasta.trim()));
            let foi = app.mudar_contas(|x| {
                id = x.criar(&self.nome, &self.ferramenta, pasta.as_deref())?.id;
                Ok(())
            });
            if foi {
                let logada = app.contas.conta(&id).is_some_and(|k| app.contas.logada(k));
                if logada {
                    app.dizer(TomDoRecado::Certo, format!("{} já tem login e está pronta.", self.nome.trim()));
                } else {
                    // No quadro seguinte, quando as janelas abertas já voltaram para a lista.
                    app.depois.push(Box::new(move |a| a.entrar_na_conta(&id)));
                }
            }
            return false;
        }
        !(fechar || saiu)
    }
}

impl Loom {
    /// Pergunta de quem é cada login que ainda não se sabe, sem travar a tela.
    pub fn perguntar_quem_sao(&mut self) {
        if !self.guardar {
            return;
        }
        for k in self.contas.lista.clone() {
            if !self.contas.identidade(&k).1 {
                continue;
            }
            let contas = self.contas.clone();
            self.tarefas.fazer(
                move || (k.id.clone(), contas.perguntar_identidade(&k)),
                |a: &mut Self, (id, q)| {
                    if let Some(q) = q {
                        a.sabido.quem.insert(id, q);
                    }
                },
            );
        }
    }

    /// Abre um terminal já no login da conta.
    pub fn entrar_na_conta(&mut self, id: &str) {
        let Some(f) = self.contas.conta(id).and_then(|k| self.contas.da_conta(k)) else { return };
        let (comando, digitar) = f.entrar();
        if sistema::achar(f.comando.split_whitespace().next().unwrap_or("")).is_none() {
            let nome = f.nome.clone();
            return self.dizer(TomDoRecado::Aviso, format!("O {nome} não está instalado neste computador."));
        }
        self.moldura().dialogos.clear();
        self.abrir(super::aba::Novo { conta: Some(id.into()), pasta: sistema::casa(), comando: Some(comando), digitar, ..Default::default() }, super::aba::Onde::Tela);
    }

    /// Abre aqui as abas do Loom antigo. A conversa que já está viva em algum lugar não é retomada.
    pub fn trazer_do_antigo(&mut self) {
        let v = crate::nucleo::abas::do_antigo();
        if v.is_empty() {
            return self.dizer(TomDoRecado::Info, "O Loom antigo não deixou nenhuma aba guardada.");
        }
        let mut quantas = 0;
        for (n, _) in &v {
            if !n.conversa.is_empty() && self.abas.notas.values().any(|x| x.conversa == n.conversa) {
                continue;
            }
            // Não disputa com o antigo aberto: a conversa em uso volta só na pasta.
            let em_uso = self.retrato.conversas.iter().any(|c| c.id == n.conversa && c.fase != crate::nucleo::conversas::Fase::Parada);
            let conversa = if em_uso { String::new() } else { n.conversa.clone() };
            let comando = conversa.is_empty().then(String::new);
            let novo = super::aba::Novo { shell: n.shell.clone(), conta: Some(n.conta.clone()), pasta: n.pasta.clone().into(), conversa, programa: n.do_programa(), titulo: n.titulo.clone(), comando, ..Default::default() };
            if let Some(a) = self.abrir(novo, super::aba::Onde::Atras) {
                quantas += 1;
                if let Some(x) = self.abas.notas.get_mut(&a) {
                    x.apelido.clone_from(&n.apelido);
                }
            }
        }
        self.dizer(TomDoRecado::Certo, format!("{} do Loom antigo.", base::texto::plural(quantas, "terminal veio", "terminais vieram")));
    }
}
