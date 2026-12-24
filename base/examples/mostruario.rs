//! Todas as peças juntas, para conferir a olho. Sem nada depois, abre a janela. Com uma pasta,
//! grava as fotos nela: `cargo run -p base --example mostruario -- pasta`
use base::{
    codigo::{Estado, Linguagem},
    icones::Icone,
    janela::{self, Abertura, Programa},
    pecas::*,
    prova::Prova,
    sistema::{self, App},
    tema::{self, Escolha, Marca, cores, forte, media, mono, normal, titulo},
};
use egui::{Context, Key, Layout, Modifiers, Rect, Ui, pos2, vec2};

static APP: App = App { id: "br.com.mostruario.Mostruario", nome: "Mostruário", pasta: "mostruario", versao: "1", icone: &[] };
const MARCA: Marca = Marca { matiz: 125., croma: 0.12, luz: (0.78, 0.5), neutro: (75., 0.008) };

#[derive(Default)]
struct Tudo {
    aba: usize,
    busca: String,
    nome: String,
    notas: String,
    liga: bool,
    marca: bool,
    opcao: usize,
    escolha: Escolha,
    selecionada: usize,
    janela: bool,
    recados: Recados,
    paleta: Paleta,
    lado: f32,
    cliques: usize,
}

impl Programa for Tudo {
    fn tema(&self) -> Escolha {
        self.escolha
    }

    fn antes(&mut self, ctx: &Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.paleta.abrir();
        }
    }

    fn tela(&mut self, ui: &mut Ui) {
        let c = cores();
        let mut corte = Corte(ui.max_rect().shrink(10.));
        if self.lado == 0. {
            self.lado = 270.;
        }
        let topo = corte.topo(40., 10.);
        let esquerda = corte.esquerda(self.lado, 8.);
        let vao = Rect::from_min_max(pos2(esquerda.right(), esquerda.top()), pos2(corte.0.left(), esquerda.bottom()));
        divisoria(ui, "lado", vao, &mut self.lado, 200.0..=420., 270., false);

        ui.scope_builder(egui::UiBuilder::new().max_rect(topo).layout(Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.label(egui::RichText::new("Mostruário").font(titulo(18.)).color(c.texto));
            ui.add_space(12.);
            abas(
                ui,
                "topo",
                &mut self.aba,
                &[
                    Aba::nova(0, "Alterações").icone(Icone::Editar).quantos(12),
                    Aba::nova(1, "Histórico").icone(Icone::Historico),
                    Aba::nova(2, "Branches").icone(Icone::Galho).quantos(3),
                    Aba::nova(3, "Atividade").icone(Icone::Pulso),
                ],
                false,
            );
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let r = Botao::so_icone(Icone::Opcoes, "Mais opções").ver(ui);
                menu_do_botao(&r, 200., |m| {
                    m.titulo("Repositório");
                    if m.com(Item::novo(Icone::Pasta, "Abrir pasta").atalho("Ctrl+Shift+F")) {
                        self.cliques += 1;
                    }
                    m.item(Icone::Terminal, "Abrir no terminal");
                    m.com(Item::novo(Icone::Globo, "Ver no GitHub").desligado_se(Some("Sem remoto")));
                    m.sub(Icone::Copiar, "Copiar", |m| {
                        if m.item(None, "Caminho") {
                            self.cliques += 10;
                        }
                        m.item(None, "Nome")
                    });
                    m.separar();
                    m.com(Item::novo(None, "Claro").marcado(self.escolha == Escolha::Claro));
                    m.com(Item::novo(Icone::Lua, "Escuro").marcado(true));
                    m.separar();
                    m.com(Item::novo(Icone::Lixeira, "Excluir").perigo());
                });
                Botao::so_icone(Icone::Ajustes, "Ajustes").atalho("Ctrl+,").ver(ui);
                if Botao::novo("Enviar 3").icone(Icone::FlechaCima).principal().contador(Some(3)).ver(ui).clicked() {
                    self.recados.com_acao(TomDoRecado::Certo, "Enviado para origin/main", Some(("Ver", 7)));
                }
            });
        });

        ilha(ui, esquerda, 10., |ui| {
            Campo::busca(&mut self.busca, "Filtrar repositórios").ver(ui);
            linhas(ui, "lista", 40., 400, None, |ui, i, onde| {
                let r = ui.interact(onde, ui.scope_id().with(i), egui::Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::ListItem, true, i == self.selecionada, format!("repositório {i}")));
                let onde = onde.shrink2(vec2(0., 1.));
                if i == self.selecionada {
                    ui.painter().rect_filled(onde, 9, c.escolhido);
                } else if r.hovered() {
                    ui.painter().rect_filled(onde, 9, c.realce);
                }
                if r.clicked() {
                    self.selecionada = i;
                }
                pintar_avatar(ui.painter(), Rect::from_center_size(pos2(onde.left() + 22., onde.center().y), vec2(24., 24.)), &format!("Pessoa {i} Silva"), None);
                let mut dentro = Rect::from_min_max(pos2(onde.left() + 44., onde.top()), pos2(onde.right() - 10., onde.bottom()));
                let e = pintar_etiqueta(ui.painter(), pos2(dentro.right() - 46., dentro.center().y), Some(Icone::FlechaCima), &format!("{}", i % 7), c.marca, 60.);
                dentro.max.x = e.left() - 6.;
                escrever(ui.painter(), dentro, &format!("repositorio-com-nome-comprido-{i}"), media(13.5), c.texto);
                menu_de_contexto(&r, |m| m.item(Icone::Alfinete, "Fixar"));
            });
        });

        ilha(ui, corte.0, 18., |ui| {
            ui.spacing_mut().item_spacing = vec2(8., 10.);
            ui.horizontal(|ui| {
                Botao::novo("Principal").icone(Icone::Certo).principal().ver(ui);
                if Botao::novo("Comum").icone(Icone::Galho).ver(ui).clicked() {
                    self.cliques += 1;
                }
                Botao::novo("Escolher").depois(Icone::SetaBaixo).ver(ui);
                Botao::novo("Leve").icone(Icone::Filtro).leve().ver(ui);
                Botao::novo("Perigo").icone(Icone::Lixeira).perigo().ver(ui);
                Botao::novo("Desligado").icone(Icone::Nuvem).ligado(false).ver(ui);
                Botao::novo("Ocupado").icone(Icone::Atualizar).ocupado(true).ver(ui);
                Botao::novo("Pequeno").icone(Icone::Mais).pequeno().ver(ui);
                Botao::novo("Ativo").leve().ativo(true).pequeno().ver(ui);
                if Botao::novo("Janela").ver(ui).clicked() {
                    self.janela = true;
                }
            });
            ui.horizontal(|ui| {
                etiqueta(ui, "main", c.marca);
                etiqueta(ui, "Certo", c.bom);
                etiqueta(ui, "Falhou", c.ruim);
                etiqueta(ui, "Atenção", c.aviso);
                etiqueta(ui, "Nota", c.info);
                etiqueta(ui, "Neutro", c.neutro);
                interruptor(ui, &mut self.liga, "Buscar sozinho");
                caixa(ui, Marca3::from(self.marca), "Marcado", "").clicked().then(|| self.marca = !self.marca);
                caixa(ui, base::pecas::Marca::Parcial, "Parcial", "");
                tecla(ui, "Ctrl+Shift+P");
                girando(ui, 20.);
                avatar(ui, "Vinicius Botelho", None, 28.);
            });
            faixa(ui, c.aviso, Icone::Alerta, "Há um rebase parado no meio. Resolva os conflitos e continue, ou cancele para voltar ao que era antes.", |ui| {
                Botao::novo("Cancelar").pequeno().ver(ui);
                Botao::novo("Continuar").pequeno().principal().ver(ui);
            });
            ui.columns(2, |v| {
                let ui = &mut v[0];
                ui.spacing_mut().item_spacing.y = 8.;
                Campo::novo(&mut self.nome, "Nome da branch").icone(Icone::Galho).limpavel().ver(ui);
                Campo::novo(&mut self.notas, "Descrição do commit").linhas(4).ver(ui);
                seletor(ui, "tema", Some(Icone::Sol), self.escolha.nome(), 220., |m| {
                    for e in Escolha::TODAS {
                        if m.com(Item::novo(None, e.nome()).marcado(e == self.escolha)) {
                            self.escolha = e;
                        }
                    }
                });
                progresso(ui, Some(0.62), 260.);
                progresso(ui, None, 260.);
                let ui = &mut v[1];
                ui.spacing_mut().item_spacing.y = 8.;
                if opcao(ui, self.opcao == 0, "Guardar e trocar", "As alterações vão para um stash e ficam nesta branch.").clicked() {
                    self.opcao = 0;
                }
                if opcao(ui, self.opcao == 1, "Levar junto", "As alterações seguem para a outra branch.").clicked() {
                    self.opcao = 1;
                }
                opcao(ui, false, "Só o título", "");
            });
            let l = Linguagem::do_arquivo("a.rs").unwrap();
            let mut e = Estado::default();
            for t in ["// Soma os números que são pares", "pub fn soma_pares(lista: &[u32], teto: usize) -> Option<u64> {", "    let total: u64 = lista.iter().filter(|n| **n % 2 == 0).map(|n| u64::from(*n)).sum();", "    println!(\"{total} em {}\", 'a'); // ação", "    Some(total)", "}"] {
                let mut obra = egui::text::LayoutJob::default();
                for (r, classe) in l.pintar(t, &mut e) {
                    obra.append(&t[r], 0., egui::TextFormat::simple(mono(12.5), classe.cor()));
                }
                ui.spacing_mut().item_spacing.y = 2.;
                ui.label(obra);
            }
            ui.add_space(6.);
            ui.label(egui::RichText::new("Título 20").font(titulo(20.)));
            ui.label(egui::RichText::new("Forte 15, com acentuação: ação, José, maçã, 0123456789").font(forte(15.)));
            paragrafo(ui, "Texto normal 13,5. Uma frase longa o bastante para quebrar em mais de uma linha e mostrar como fica o espaço entre elas quando a janela não é tão larga quanto a pessoa gostaria. Emoji: 🎉 🚀 👩‍💻", normal(13.5), c.suave);
        });

        if self.janela {
            let (fechar, ()) = Janela::nova("nova", "Criar branch").icone(Icone::Galho, c.marca).ver(ui.ctx(), |ui| {
                paragrafo(ui, "A branch nova parte de main, onde você está agora.", normal(13.5), c.suave);
                Campo::novo(&mut self.nome, "Nome da branch").com_foco().ver(ui);
                rodape(ui, |ui| {
                    if Botao::novo("Criar").principal().ver(ui).clicked() {
                        self.cliques += 100;
                    }
                    Botao::novo("Cancelar").ver(ui);
                });
            });
            self.janela = !fechar;
        }
        self.paleta.ver(ui.ctx(), "Buscar comandos e repositórios", |_| {
            vec![
                Entrada { valor: 1, icone: Icone::Galho, nome: "Nova branch".into(), detalhe: "a partir da atual".into(), atalho: "Ctrl+Shift+N".into() },
                Entrada { valor: 2, icone: Icone::FlechaCima, nome: "Enviar commits".into(), detalhe: "push".into(), atalho: "Ctrl+P".into() },
                Entrada { valor: 3, icone: Icone::Repositorio, nome: "arbor".into(), detalhe: "~/Documents/GitHub".into(), atalho: String::new() },
            ]
        });
        if self.recados.ver(ui.ctx()) == Some(7) {
            self.cliques += 1000;
        }
    }
}

use base::pecas::Marca as Marca3;

fn main() -> anyhow::Result<()> {
    sistema::iniciar(&APP);
    let Some(pasta) = std::env::args().nth(1) else {
        return janela::abrir(Abertura { app: &APP, marca: MARCA, tamanho: vec2(1280., 820.), minimo: vec2(800., 500.) }, |_| Tudo::default());
    };
    let _ = tema::cores();
    for escuro in [true, false] {
        let nome = |n: &str| format!("{pasta}/{}-{n}.png", if escuro { "escuro" } else { "claro" });
        let mut app = Tudo::default();
        let mut p = Prova::nova(MARCA, 1280., 860., escuro).com_letras_do_sistema();
        let t = std::time::Instant::now();
        p.foto(&mut app, nome("tudo"));
        eprintln!("primeira foto em {:?}", t.elapsed());
        p.clicar(&mut app, "Mais opções");
        p.clicar(&mut app, "Copiar");
        p.foto(&mut app, nome("menu"));
        p.clicar(&mut app, "Caminho");
        assert_eq!(app.cliques, 10, "o submenu não respondeu");
        p.clicar(&mut app, "Comum");
        assert_eq!(app.cliques, 11);
        p.clicar(&mut app, "Janela");
        p.digitar(&mut app, "minha-branch");
        assert_eq!(app.nome, "minha-branch", "a janela não deu foco ao campo");
        p.foto(&mut app, nome("janela"));
        p.clicar(&mut app, "Criar");
        assert_eq!(app.cliques, 111);
        p.tecla(&mut app, Modifiers::NONE, Key::Escape);
        assert!(!app.janela, "Esc não fechou a janela");
        p.tecla(&mut app, Modifiers::COMMAND, Key::K);
        p.digitar(&mut app, "br");
        p.foto(&mut app, nome("paleta"));
        p.tecla(&mut app, Modifiers::NONE, Key::Escape);
        p.clicar(&mut app, "repositório 3");
        assert_eq!(app.selecionada, 3);
        p.clicar(&mut app, "Histórico");
        p.clicar(&mut app, "Enviar 3");
        for _ in 0..3 {
            p.tecla(&mut app, Modifiers::NONE, Key::Tab);
        }
        p.foto(&mut app, nome("recado"));
        p.clicar(&mut app, "Ver");
        assert_eq!(app.cliques, 1111);
    }
    Ok(())
}
