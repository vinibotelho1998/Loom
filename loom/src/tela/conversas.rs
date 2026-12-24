//! As conversas dos últimos tempos: achar, espiar o fim e continuar de onde parou.
use super::Loom;
use crate::nucleo::{
    conversas::{
        Fase, Programa,
        historia::{Antiga, Fala, Historia, previa},
        projeto,
    },
    contas::Contas,
};
use base::{
    cor::com_alfa,
    icones::{self, Icone},
    marcacao::{self, Marcado},
    moldura::ComMoldura,
    pecas::{self, Botao, Campo, Corte, Item, escrever, escrever_fim, menu_de_contexto},
    sistema,
    tarefas::Vez,
    tema::{RAIO_ITEM, cores, media, mono, normal, titulo},
    texto::{dia, hora, sem_acento, tamanho},
};
use egui::{Key, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use std::{
    collections::HashSet,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

const ALTA: f32 = 58.;

#[derive(Default)]
pub struct Tela {
    pub busca: String,
    /// Quantos dias para trás.
    dias: Dias,
    so: Option<Programa>,
    lista: Vec<Antiga>,
    lido: Option<Instant>,
    lendo: bool,
    historia: Arc<Mutex<Historia>>,
    pub escolhida: Option<PathBuf>,
    mostrar: bool,
    previa: Option<(PathBuf, Vec<(Fala, Marcado)>)>,
    vez: Vez,
    /// Quem tem o texto procurado dentro dela.
    dentro: Option<(String, HashSet<PathBuf>)>,
    procurando: bool,
    vez_da_busca: Vez,
    ao_fim: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Dias {
    Semana,
    #[default]
    Mes,
    Trimestre,
    Ano,
}

impl Dias {
    const TODOS: [(Self, f64, &'static str); 4] = [(Self::Semana, 7., "Últimos 7 dias"), (Self::Mes, 30., "Últimos 30 dias"), (Self::Trimestre, 90., "Últimos 90 dias"), (Self::Ano, 365., "Último ano")];
    fn dados(self) -> (f64, &'static str) {
        Self::TODOS.iter().find(|d| d.0 == self).map_or((30., ""), |d| (d.1, d.2))
    }
}

enum Linha {
    Dia(String),
    Conversa(usize),
}

fn nome(x: &Antiga) -> String {
    if x.titulo.is_empty() { projeto(&x.pasta) } else { x.titulo.clone() }
}

/// O texto está no arquivo, sem ligar para maiúsculas. Lê aos pedaços e para no meio se mandarem.
fn tem_dentro(p: &Path, procura: &regex::bytes::Regex, sobra: usize, vale: &dyn Fn() -> bool) -> bool {
    let Ok(mut f) = std::fs::File::open(p) else { return false };
    let mut b = vec![0; 1 << 20];
    let mut guardado = 0;
    loop {
        if !vale() {
            return false;
        }
        let Ok(n) = f.read(&mut b[guardado..]) else { return false };
        if n == 0 {
            return false;
        }
        let cheio = guardado + n;
        if procura.is_match(&b[..cheio]) {
            return true;
        }
        // O fim de um pedaço segue para o próximo: o texto pode cair na emenda.
        guardado = sobra.min(cheio);
        b.copy_within(cheio - guardado..cheio, 0);
    }
}

impl Loom {
    pub fn ler_conversas(&mut self) {
        let t = &mut self.tela_conversas;
        if t.lendo {
            return;
        }
        t.lendo = true;
        let (h, contas, dias): (_, Arc<Contas>, f64) = (t.historia.clone(), self.contas.clone(), t.dias.dados().0);
        self.tarefas.fazer(
            move || h.lock().unwrap_or_else(std::sync::PoisonError::into_inner).listar(&contas, dias),
            |a: &mut Self, v| {
                let t = &mut a.tela_conversas;
                (t.lista, t.lendo, t.lido) = (v, false, Some(Instant::now()));
                // Quem estava aberta pode ter crescido.
                if let Some((p, _)) = &t.previa
                    && t.lista.iter().any(|x| x.arquivo == *p)
                {
                    let p = p.clone();
                    a.espiar(p);
                }
            },
        );
    }

    fn espiar(&mut self, p: PathBuf) {
        let t = &mut self.tela_conversas;
        let Some(x) = t.lista.iter().find(|x| x.arquivo == p) else { return };
        let (programa, senha) = (x.programa, t.vez.nova());
        t.ao_fim = t.previa.as_ref().is_none_or(|v| v.0 != p);
        t.escolhida = Some(p.clone());
        self.tarefas.fazer(
            move || {
                let v = previa(programa, &p).into_iter().map(|f| (Marcado::ler(&f.texto), f)).map(|(m, f)| (f, m)).collect();
                (p, v)
            },
            move |a: &mut Self, r| {
                if senha.vale() {
                    a.tela_conversas.previa = Some(r);
                }
            },
        );
    }

    fn procurar_dentro(&mut self) {
        let t = &mut self.tela_conversas;
        let q = t.busca.trim().to_owned();
        let Ok(r) = regex::bytes::RegexBuilder::new(&regex::escape(&q)).case_insensitive(true).build() else { return };
        t.procurando = true;
        let senha = t.vez_da_busca.nova();
        let s = senha.clone();
        let arquivos: Vec<PathBuf> = t.lista.iter().map(|x| x.arquivo.clone()).collect();
        let sobra = q.len() * 4;
        self.tarefas.fazer(
            move || {
                let vez = std::sync::atomic::AtomicUsize::new(0);
                let achados = Mutex::new(HashSet::new());
                std::thread::scope(|x| {
                    for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8)) {
                        x.spawn(|| {
                            while let Some(p) = arquivos.get(vez.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                                if tem_dentro(p, &r, sobra, &|| s.vale()) {
                                    achados.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(p.clone());
                                }
                            }
                        });
                    }
                });
                (q, achados.into_inner().unwrap_or_default())
            },
            move |a: &mut Self, r| {
                if senha.vale() {
                    a.tela_conversas.procurando = false;
                    a.tela_conversas.dentro = Some(r);
                }
            },
        );
    }

    fn filtradas(&self) -> Vec<Linha> {
        let t = &self.tela_conversas;
        let q = sem_acento(t.busca.trim());
        let palavras: Vec<&str> = q.split_whitespace().collect();
        let dentro = t.dentro.as_ref().filter(|d| d.0 == t.busca.trim()).map(|d| &d.1);
        let mut v = Vec::new();
        let mut ultimo = String::new();
        for (i, x) in t.lista.iter().enumerate() {
            if t.so.is_some_and(|p| p != x.programa) {
                continue;
            }
            let conta = self.contas.conta(&x.conta).map_or("", |c| c.nome.as_str());
            let tudo = sem_acento(&format!("{} {} {conta} {}", x.titulo, x.pasta, x.programa.nome()));
            if !palavras.iter().all(|p| tudo.contains(p)) && !dentro.is_some_and(|d| d.contains(&x.arquivo)) {
                continue;
            }
            let d = dia(x.quando as i64);
            if d != ultimo {
                v.push(Linha::Dia(d.clone()));
                ultimo = d;
            }
            v.push(Linha::Conversa(i));
        }
        v
    }

    pub fn ver_conversas(&mut self, ui: &mut Ui, r: Rect) {
        let velha = self.tela_conversas.lido.is_none_or(|q| q.elapsed().as_secs() > 20);
        if velha && !self.tela_conversas.lendo && self.guardar {
            self.ler_conversas();
        }
        let mut corte = Corte(r);
        let largura = (r.width() * 0.42).clamp(280., 460.);
        let lista = corte.esquerda(largura, 8.);
        pecas::pintar_ilha(ui.painter(), lista);
        pecas::pintar_ilha(ui.painter(), corte.0);
        self.lista_de_conversas(ui, lista);
        self.previa_da_conversa(ui, corte.0);
    }

    fn lista_de_conversas(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        let mut corte = Corte(r.shrink(10.));
        let topo = corte.topo(34., 8.);
        let mut procurar = false;
        pecas::do_fim(ui, topo, |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let b = Botao::so_icone(Icone::Filtro, "Período e programa").leve().altura(34.).ativo(self.tela_conversas.so.is_some()).ver(ui);
            let mut mudou = false;
            pecas::menu_do_botao(&b, 230., |m| {
                let t = &mut self.tela_conversas;
                m.titulo("Período");
                for (d, _, n) in Dias::TODOS {
                    if m.com(Item::novo(None, n).marcado(t.dias == d)) {
                        t.dias = d;
                        mudou = true;
                    }
                }
                m.separar();
                m.titulo("Programa");
                for (p, n) in [(None, "Todos"), (Some(Programa::Claude), "Claude"), (Some(Programa::Codex), "Codex")] {
                    if m.com(Item::novo(None, n).marcado(t.so == p)) {
                        t.so = p;
                    }
                }
            });
            if mudou {
                self.ler_conversas();
            }
            let l = ui.available_width();
            let t = &mut self.tela_conversas;
            let resp = Campo::busca(&mut t.busca, "Procurar por título, projeto ou conta").limpavel().altura(34.).largura(l).ver(ui);
            if resp.changed() {
                t.vez_da_busca.cancelar();
                t.procurando = false;
            }
            procurar = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
        let q = self.tela_conversas.busca.trim().to_owned();
        if q.chars().count() >= 3 {
            let feita = self.tela_conversas.dentro.as_ref().filter(|d| d.0 == q).map(|d| d.1.len());
            pecas::em_fila(ui, corte.topo(28., 6.), |ui| {
                if self.tela_conversas.procurando {
                    pecas::girando(ui, 14.);
                    pecas::linha(ui, "Procurando dentro das conversas", normal(12.5), c.suave);
                } else if let Some(n) = feita {
                    pecas::linha(ui, format!("{} com esse texto dentro", base::texto::plural(n, "conversa", "conversas")), normal(12.5), c.suave);
                } else {
                    procurar |= Botao::novo("Procurar também dentro delas").pequeno().icone(Icone::Busca).ver(ui).clicked();
                }
            });
        }
        if procurar && q.chars().count() >= 3 {
            self.procurar_dentro();
        }
        let linhas = self.filtradas();
        if linhas.is_empty() {
            return pecas::dentro(ui, corte.0, |ui| {
                if self.tela_conversas.lendo && self.tela_conversas.lista.is_empty() {
                    pecas::vazio(ui, Icone::Historico, "Lendo as conversas", "", |_| {});
                } else if q.is_empty() {
                    pecas::vazio(ui, Icone::Historico, "Nenhuma conversa neste período", "Conversas do Claude e do Codex deste computador aparecem aqui.", |_| {});
                } else {
                    pecas::vazio(ui, Icone::Busca, "Nada com esse nome", "Dá para procurar também dentro das conversas.", |_| {});
                }
            });
        }
        let alturas: Vec<f32> = linhas.iter().map(|l| if matches!(l, Linha::Dia(_)) { 28. } else { ALTA }).collect();
        // Setas andam pela lista, com o campo de busca aceso ou não.
        let ordem: Vec<usize> = linhas.iter().filter_map(|l| if let Linha::Conversa(i) = l { Some(*i) } else { None }).collect();
        let atual = self.tela_conversas.escolhida.as_ref().and_then(|p| ordem.iter().position(|i| self.tela_conversas.lista[*i].arquivo == *p));
        let mut abrir = None;
        if self.livre() {
            let (sobe, desce, enter) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter)));
            let novo = match atual {
                _ if !sobe && !desce => None,
                None => Some(0),
                Some(i) if desce => Some((i + 1).min(ordem.len() - 1)),
                Some(i) => Some(i.saturating_sub(1)),
            };
            if let Some(i) = novo.filter(|i| Some(*i) != atual) {
                abrir = Some(ordem[i]);
                self.tela_conversas.mostrar = true;
            }
            if enter && !procurar && let Some(i) = atual {
                let x = self.tela_conversas.lista[ordem[i]].clone();
                self.depois.push(Box::new(move |a| a.retomar(x.programa, &x.conta, &x.id, &x.pasta, &x.titulo)));
            }
        }
        let alvo = if std::mem::take(&mut self.tela_conversas.mostrar) { abrir.and_then(|i| linhas.iter().position(|l| matches!(l, Linha::Conversa(x) if *x == i))) } else { None };
        let mut pedido: Option<Box<dyn FnOnce(&mut Self)>> = None;
        pecas::dentro(ui, corte.0, |ui| {
            pecas::linhas_de(ui, "conversas", &alturas, alvo, |ui, i, onde| match &linhas[i] {
                Linha::Dia(d) => {
                    escrever(ui.painter(), onde.with_min_x(onde.left() + 8.).translate(vec2(0., 2.)), d, media(12.), c.apagado);
                }
                Linha::Conversa(i) => {
                    let x = &self.tela_conversas.lista[*i];
                    let resp = ui.interact(onde, egui::Id::unique(("conversa", &x.arquivo)), Sense::click());
                    let nome = nome(x);
                    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, nome.as_str()));
                    let escolhida = self.tela_conversas.escolhida.as_ref() == Some(&x.arquivo);
                    let caixa = onde.shrink2(vec2(0., 1.));
                    let p = ui.painter();
                    if escolhida || resp.hovered() {
                        p.rect_filled(caixa, RAIO_ITEM, if escolhida { c.escolhido } else { c.realce });
                    }
                    let d = caixa.shrink2(vec2(10., 9.));
                    let conta = self.contas.conta(&x.conta);
                    let cor = conta.map_or(c.apagado, |k| k.cor());
                    p.circle_filled(pos2(d.left() + 4., d.top() + 9.), 4., cor);
                    let viva = self.retrato.conversas.iter().find(|v| v.id == x.id && v.programa == x.programa && v.fase != Fase::Parada);
                    let quando = if let Some(v) = viva { if v.fase.trabalha() { "trabalhando".to_owned() } else { "esperando você".into() } } else { hora(x.quando as i64) };
                    let fim = escrever_fim(p, d.with_max_y(d.top() + 18.), &quando, normal(12.), if viva.is_some() { c.marca.texto } else { c.apagado });
                    escrever(p, Rect::from_min_max(pos2(d.left() + 16., d.top()), pos2(fim - 8., d.top() + 18.)), &nome, media(13.), c.texto);
                    let detalhe = [projeto(&x.pasta), conta.map_or(String::new(), |k| k.nome.clone()), x.programa.nome().to_owned()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
                    escrever(p, Rect::from_min_max(pos2(d.left() + 16., d.bottom() - 18.), d.max), &detalhe, normal(12.), c.apagado);
                    if resp.double_clicked() {
                        let x = x.clone();
                        pedido = Some(Box::new(move |a| a.retomar(x.programa, &x.conta, &x.id, &x.pasta, &x.titulo)));
                    } else if resp.clicked() {
                        abrir = Some(*i);
                    }
                    let x = x.clone();
                    menu_de_contexto(&resp, |m| {
                        if m.item(Icone::Tocar, "Continuar a conversa") {
                            let x = x.clone();
                            pedido = Some(Box::new(move |a| a.retomar(x.programa, &x.conta, &x.id, &x.pasta, &x.titulo)));
                        }
                        if m.item(Icone::Terminal, "Novo terminal nesta pasta") {
                            let p = x.pasta.clone();
                            pedido = Some(Box::new(move |a| a.pedir(super::Pedido::NovoNaPasta(p))));
                        }
                        m.separar();
                        if m.item(Icone::PastaAberta, "Abrir a pasta") {
                            sistema::abrir_caminho(Path::new(&x.pasta));
                        }
                        if m.item(Icone::Copiar, "Copiar o comando que retoma") {
                            let x = x.clone();
                            pedido = Some(Box::new(move |a| {
                                let t = a.contas.ferramenta(x.programa.id()).map_or(String::new(), |f| f.linha(&x.id));
                                a.copiar(&t, "Comando copiado.");
                            }));
                        }
                    });
                }
            });
        });
        if let Some(i) = abrir {
            let p = self.tela_conversas.lista[i].arquivo.clone();
            self.espiar(p);
        }
        if let Some(p) = pedido {
            p(self);
        }
    }

    fn previa_da_conversa(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        let Some(x) = self.tela_conversas.escolhida.as_ref().and_then(|p| self.tela_conversas.lista.iter().find(|x| x.arquivo == *p)).cloned() else {
            return pecas::dentro(ui, r, |ui| pecas::vazio(ui, Icone::Balao, "Escolha uma conversa", "O fim dela aparece aqui, sem abrir nada. Dois cliques continuam de onde parou.", |_| {}));
        };
        let mut corte = Corte(r.shrink2(vec2(18., 14.)));
        let topo = corte.topo(48., 10.);
        let mut continuar = false;
        let fim = pecas::do_fim(ui, topo, |ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            continuar = Botao::novo("Continuar").principal().icone(Icone::Tocar).ver(ui).clicked();
            if Botao::so_icone(Icone::PastaAberta, "Abrir a pasta").leve().ver(ui).clicked() {
                sistema::abrir_caminho(Path::new(&x.pasta));
            }
            ui.min_rect().left()
        });
        let p = ui.painter().clone();
        let t = Rect::from_min_max(topo.min, pos2(fim - 12., topo.bottom()));
        escrever(&p, t.with_max_y(t.top() + 26.), &nome(&x), titulo(16.), c.texto);
        let detalhe = format!("{}  ·  {} às {}  ·  {}", sistema::curto(Path::new(&x.pasta)), dia(x.quando as i64), hora(x.quando as i64), tamanho(x.tamanho));
        escrever(&p, t.with_min_y(t.top() + 28.), &detalhe, normal(12.5), c.apagado);
        p.hline(r.x_range(), corte.0.top() - 1., Stroke::new(1., c.linha));
        let ao_fim = std::mem::take(&mut self.tela_conversas.ao_fim);
        match &self.tela_conversas.previa {
            Some((q, v)) if *q == x.arquivo => pecas::dentro(ui, corte.0, |ui| {
                if v.is_empty() {
                    return pecas::vazio(ui, Icone::Balao, "Sem texto para mostrar", "Esta conversa só tem uso de ferramentas no fim.", |_| {});
                }
                let mut rola = egui::ScrollArea::vertical().id_salt(("previa", q)).auto_shrink(false).stick_to_bottom(true);
                if ao_fim {
                    rola = rola.vertical_scroll_offset(f32::MAX / 4.);
                }
                rola.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.;
                    ui.set_max_width(ui.available_width().min(820.));
                    for (f, m) in v {
                        ui.add_space(8.);
                        if f.da_pessoa {
                            egui::Frame::new().fill(com_alfa(c.marca.cor, 0.12)).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                pecas::paragrafo_copiavel(ui, f.texto.as_str(), normal(13.5), c.texto);
                            });
                            continue;
                        }
                        if f.ferramentas > 0 {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.;
                                icones::mostrar(ui, Icone::Raio, 13., c.apagado);
                                pecas::linha(ui, format!("usou ferramentas {}", if f.ferramentas == 1 { "uma vez".into() } else { format!("{} vezes", f.ferramentas) }), mono(11.5), c.apagado);
                            });
                        }
                        if !f.texto.is_empty() {
                            marcacao::ver(ui, m, 13.5);
                        }
                    }
                    ui.add_space(16.);
                });
            }),
            _ => {
                p.text(corte.0.center_top() + vec2(0., 40.), egui::Align2::CENTER_CENTER, "Lendo o fim da conversa", normal(13.), c.apagado);
            }
        }
        if continuar {
            self.retomar(x.programa, &x.conta, &x.id, &x.pasta, &x.titulo);
        }
    }

    /// Só para os testes de tela: a lista já pronta.
    pub fn por_conversas(&mut self, v: Vec<Antiga>, falas: Vec<Fala>) {
        let t = &mut self.tela_conversas;
        t.previa = v.first().map(|x| (x.arquivo.clone(), falas.into_iter().map(|f| (Marcado::ler(&f.texto), f)).map(|(m, f)| (f, m)).collect()));
        t.escolhida = v.first().map(|x| x.arquivo.clone());
        (t.lista, t.lido) = (v, Some(Instant::now()));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_o_texto_na_emenda() {
        let p = std::env::temp_dir().join(format!("loom-dentro-{}", std::process::id()));
        let mut t = vec![b'x'; (1 << 20) - 4];
        t.extend(b"Frete Errado e mais");
        std::fs::write(&p, &t).unwrap();
        let r = |q: &str| regex::bytes::RegexBuilder::new(&regex::escape(q)).case_insensitive(true).build().unwrap();
        assert!(tem_dentro(&p, &r("frete errado"), 48, &|| true));
        assert!(!tem_dentro(&p, &r("frete certo"), 48, &|| true));
        assert!(!tem_dentro(&p, &r("frete errado"), 48, &|| false));
        std::fs::remove_file(&p).unwrap();
    }
}
