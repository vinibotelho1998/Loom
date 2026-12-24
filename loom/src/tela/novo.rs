//! Abrir um terminal: o menu rápido, a janela com tudo e a tela de quando não há nenhum.
use super::{
    Loom, Pedido,
    aba::{Novo, Onde},
};
use crate::nucleo::{
    conversas::projeto,
    shells::{Elevar, elevar},
};
use base::{
    icones::{self, Icone},
    moldura::{ComMoldura, Dialogo, entrou},
    pecas::{self, Botao, Campo, Item, Janela, Menu, escrever, rodape},
    sistema,
    tema::{RAIO_PECA, cores, forte, media, normal, titulo},
};
use egui::{Color32, Context, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use std::path::{Path, PathBuf};

pub fn menu(app: &Loom, m: &mut Menu<'_>) -> Option<Pedido> {
    let mut r = None;
    if !app.contas.lista.is_empty() {
        m.titulo("Com uma conta");
        for c in &app.contas.lista {
            let ferramenta = app.contas.da_conta(c).map_or(String::new(), |f| f.nome.clone());
            let detalhe = if app.contas.logada(c) { ferramenta } else { format!("{ferramenta}, sem login") };
            if m.com(Item::novo(Icone::Pessoa, c.nome.as_str()).detalhe(detalhe)) {
                r = Some(Pedido::NovoNaConta(c.id.clone()));
            }
        }
        m.separar();
    }
    m.titulo("Só o shell");
    for s in &app.shells {
        if m.item(Icone::Terminal, &s.nome) {
            r = Some(Pedido::NovoShell(s.id.clone()));
        }
    }
    let motivo = match elevar() {
        Elevar::Com(_) => None,
        Elevar::Nao(m) => Some(m),
    };
    if m.com(Item::novo(Icone::Cadeado, "Como administrador").desligado_se(motivo)) {
        r = Some(Pedido::NovoElevado);
    }
    if !app.pastas.is_empty() {
        m.separar();
        m.titulo("Pastas recentes");
        for p in app.pastas.iter().take(6) {
            if m.com(Item::novo(Icone::Pasta, projeto(p)).detalhe(sistema::curto(Path::new(p)))) {
                r = Some(Pedido::NovoNaPasta(p.clone()));
            }
        }
    }
    m.separar();
    if m.com(Item::novo(Icone::PastaAberta, "Escolher conta e pasta").atalho(super::atalho(&Pedido::NovoEm))) {
        r = Some(Pedido::NovoEm);
    }
    r
}

/// A janela com conta, pasta e shell.
struct Tela {
    conta: String,
    pasta: String,
    shell: String,
    com_programa: bool,
    lado: bool,
    primeiro: bool,
}

pub fn abrir(app: &mut Loom) {
    let atual = app.aba_atual().and_then(|a| app.nota(a)).cloned();
    let t = Tela {
        conta: atual.as_ref().map_or_else(|| app.ajustes.perfil_padrao.clone(), |n| n.conta.clone()),
        pasta: sistema::curto(&app.pasta_atual()),
        shell: atual.map_or(String::new(), |n| n.shell),
        com_programa: app.ajustes.abrir_cli_da_conta,
        lado: false,
        primeiro: true,
    };
    app.mostrar(t);
}

fn aberta(t: &str) -> PathBuf {
    let t = t.trim();
    match t.strip_prefix('~') {
        Some(r) => sistema::casa().join(r.trim_start_matches(['/', '\\'])),
        None => t.into(),
    }
}

/// Um cartão de conta, para escolher.
fn cartao(ui: &mut Ui, largura: f32, nome: &str, detalhe: &str, cor: Color32, escolhido: bool) -> egui::Response {
    let c = cores();
    let (r, resp) = ui.allocate_exact_size(vec2(largura, 50.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, escolhido, nome));
    let p = ui.painter();
    p.rect_filled(r, RAIO_PECA, if escolhido { c.marca.fundo } else if resp.hovered() { c.realce } else { c.elevado });
    p.rect_stroke(r, RAIO_PECA, Stroke::new(if escolhido { 1.5 } else { 1. }, if escolhido { c.marca.cor } else { c.linha }), StrokeKind::Inside);
    p.circle_filled(pos2(r.left() + 16., r.center().y), 5., cor);
    let t = Rect::from_min_max(pos2(r.left() + 32., r.top() + 7.), pos2(r.right() - 10., r.bottom() - 7.));
    escrever(p, t.with_max_y(t.center().y), nome, media(13.), c.texto);
    escrever(p, t.with_min_y(t.center().y), detalhe, normal(12.), c.apagado);
    resp
}

impl Dialogo<Loom> for Tela {
    fn ver(&mut self, app: &mut Loom, ctx: &Context) -> bool {
        let c = cores();
        let mut abre = false;
        let pasta = aberta(&self.pasta);
        let serve = pasta.is_dir();
        let (fechar, saiu) = Janela::nova("novo", "Novo terminal").icone(Icone::Terminal, c.marca).largura(620.).ver(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            ui.label(egui::RichText::new("Conta").font(media(12.5)).color(c.suave));
            let largura = (ui.available_width() - 16.) / 3.;
            let alto = (ctx.content_rect().height() - 420.).clamp(58., 230.);
            egui::ScrollArea::vertical().max_height(alto).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8., 8.);
                    if cartao(ui, largura, "Sem conta", "o login de sempre", c.apagado, self.conta.is_empty()).clicked() {
                        self.conta.clear();
                    }
                    for k in &app.contas.lista {
                        let f = app.contas.da_conta(k).map_or("", |f| &f.nome);
                        let detalhe = if app.contas.logada(k) { f.to_owned() } else { format!("{f}, sem login") };
                        if cartao(ui, largura, &k.nome, &detalhe, k.cor(), self.conta == k.id).clicked() {
                            self.conta.clone_from(&k.id);
                        }
                    }
                });
            });
            ui.add_space(4.);
            ui.label(egui::RichText::new("Pasta").font(media(12.5)).color(c.suave));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                let l = ui.available_width() - 42.;
                let mut campo = Campo::novo(&mut self.pasta, "Caminho da pasta").icone(Icone::Pasta).mono().largura(l).erro(!serve);
                if std::mem::take(&mut self.primeiro) {
                    campo = campo.com_foco();
                }
                campo.ver(ui);
                if Botao::so_icone(Icone::PastaAberta, "Escolher a pasta").ver(ui).clicked() {
                    let de = if serve { pasta.clone() } else { sistema::casa() };
                    app.tarefas.fazer(move || sistema::escolher::pasta("Pasta do terminal", Some(&de)), |a: &mut Loom, p| if let Some(p) = p { a.pasta_escolhida = Some(p) });
                }
            });
            if let Some(p) = app.pasta_escolhida.take() {
                self.pasta = sistema::curto(&p);
            }
            if !app.pastas.is_empty() {
                ui.spacing_mut().interact_size.y = 26.;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6., 6.);
                    for p in app.pastas.iter().take(8) {
                        if Botao::novo(projeto(p)).pequeno().ativo(Path::new(p) == pasta).dica(sistema::curto(Path::new(p))).ver(ui).clicked() {
                            self.pasta = sistema::curto(Path::new(p));
                        }
                    }
                });
            }
            ui.add_space(4.);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.;
                let atual = app.shell(&self.shell).map(|s| (s.id.clone(), s.nome.clone())).unwrap_or_default();
                if let Some(Some(s)) = pecas::seletor(ui, "shell", Some(Icone::Terminal), &atual.1, 170., |m| {
                    let mut r = None;
                    for s in &app.shells {
                        if m.com(Item::novo(None, s.nome.as_str()).marcado(s.id == atual.0)) {
                            r = Some(s.id.clone());
                        }
                    }
                    r
                }) {
                    self.shell = s;
                }
                if let Some(f) = app.contas.conta(&self.conta).and_then(|k| app.contas.da_conta(k)) {
                    let t = format!("Já abrir o {}", f.nome);
                    if pecas::caixa(ui, self.com_programa, &t, &t).clicked() {
                        self.com_programa = !self.com_programa;
                    }
                }
                if app.aba_atual().is_some() && pecas::caixa(ui, self.lado, "Ao lado do atual", "Ao lado do atual").clicked() {
                    self.lado = !self.lado;
                }
            });
            rodape(ui, |ui| {
                let motivo = (!serve).then_some("Essa pasta não existe.");
                abre = Botao::novo("Abrir").principal().desligado_se(motivo).ver(ui).clicked() || serve && entrou(ui);
                Botao::novo("Cancelar").leve().ver(ui).clicked()
            })
        });
        if abre {
            let n = Novo { shell: self.shell.clone(), conta: Some(self.conta.clone()), pasta, comando: (!self.com_programa).then(String::new), ..Default::default() };
            let onde = match app.aba_atual() {
                Some(a) if self.lado => Onde::Ao(a, crate::nucleo::mosaico::Rumo::Direita),
                _ => Onde::Tela,
            };
            app.abrir(n, onde);
            return false;
        }
        !(fechar || saiu)
    }
}

/// Quando não há nenhum terminal: contas, pastas de ontem e conversas para continuar.
pub fn boas_vindas(app: &mut Loom, ui: &mut Ui) {
    let c = cores();
    let mut pedido: Option<Box<dyn FnOnce(&mut Loom)>> = None;
    let largura = (ui.available_width() - 48.).min(720.);
    let margem = (ui.available_width() - largura) / 2.;
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.add_space((ui.available_height() * 0.1).clamp(20., 90.));
        ui.horizontal(|ui| {
            ui.add_space(margem);
            ui.vertical(|ui| {
                ui.set_width(largura);
                ui.spacing_mut().item_spacing.y = 8.;
                let (r, _) = ui.allocate_exact_size(vec2(largura, 64.), Sense::hover());
                base::moldura::simbolo(ui, Rect::from_min_size(r.min, vec2(60., 60.)));
                escrever(ui.painter(), Rect::from_min_max(r.min + vec2(76., 6.), pos2(r.right(), r.top() + 34.)), "Comece por um terminal", titulo(20.), c.texto);
                escrever(ui.painter(), Rect::from_min_max(r.min + vec2(76., 34.), pos2(r.right(), r.top() + 56.)), "O que você abrir aqui continua vivo mesmo com a janela fechada.", normal(13.5), c.suave);
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if Botao::novo("Novo terminal").principal().icone(Icone::Mais).atalho(super::atalho(&Pedido::Novo)).ver(ui).clicked() {
                        pedido = Some(Box::new(|a| a.pedir(Pedido::Novo)));
                    }
                    if Botao::novo("Escolher conta e pasta").icone(Icone::PastaAberta).ver(ui).clicked() {
                        pedido = Some(Box::new(|a| a.pedir(Pedido::NovoEm)));
                    }
                });
                if !app.contas.lista.is_empty() {
                    parte(ui, "Contas");
                    let l = (largura - 16.) / 3.;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8., 8.);
                        for k in &app.contas.lista {
                            let f = app.contas.da_conta(k).map_or("", |f| &f.nome);
                            let detalhe = if app.contas.logada(k) { f.to_owned() } else { format!("{f}, sem login") };
                            if cartao(ui, l, &k.nome, &detalhe, k.cor(), false).clicked() {
                                let id = k.id.clone();
                                pedido = Some(Box::new(move |a| a.pedir(Pedido::NovoNaConta(id))));
                            }
                        }
                    });
                }
                let conversas: Vec<_> = app.retrato.conversas.iter().filter(|x| x.aba.is_none()).take(6).cloned().collect();
                if !conversas.is_empty() {
                    parte(ui, "Continuar uma conversa");
                    for x in conversas {
                        let nome = if x.titulo.is_empty() { projeto(&x.pasta) } else { x.titulo.clone() };
                        let detalhe = format!("{} · {}", projeto(&x.pasta), base::texto::faz(x.quando as i64));
                        if linha(ui, Icone::Balao, &nome, &detalhe) {
                            pedido = Some(Box::new(move |a| a.retomar(x.programa, &x.conta, &x.id, &x.pasta, &x.titulo)));
                        }
                    }
                }
                if !app.pastas.is_empty() {
                    parte(ui, "Pastas recentes");
                    for p in app.pastas.iter().take(6).cloned() {
                        if linha(ui, Icone::Pasta, &projeto(&p), &sistema::curto(Path::new(&p))) {
                            pedido = Some(Box::new(move |a| a.pedir(Pedido::NovoNaPasta(p))));
                        }
                    }
                }
                ui.add_space(24.);
            });
        });
    });
    if let Some(p) = pedido {
        app.depois.push(p);
    }
}

fn parte(ui: &mut Ui, nome: &str) {
    ui.add_space(14.);
    ui.label(egui::RichText::new(nome).font(forte(13.)).color(cores().suave));
}

fn linha(ui: &mut Ui, icone: Icone, nome: &str, detalhe: &str) -> bool {
    let c = cores();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nome));
    if resp.hovered() {
        ui.painter().rect_filled(r, RAIO_PECA, c.realce);
    }
    let p = ui.painter();
    icones::pintar(p, Rect::from_min_size(r.min + vec2(8., 0.), vec2(18., r.height())), icone, 16., c.apagado);
    let fim = pecas::escrever_fim(p, r.with_max_x(r.right() - 10.).with_min_x(r.center().x), detalhe, normal(12.), c.apagado);
    escrever(p, Rect::from_min_max(pos2(r.left() + 36., r.top()), pos2(fim - 12., r.bottom())), nome, media(13.), c.texto);
    resp.clicked()
}
