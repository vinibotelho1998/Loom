//! A lateral: cada terminal é um fio, com a cor da conta. Em cima quem espera a pessoa, embaixo os
//! limites das contas e o gasto da máquina.
use super::{
    Loom, Pedido, Vista,
    mosaico::Arrasta,
    painel::{anel, botao_de_novo, cor_do_uso},
};
use crate::nucleo::{
    ajustes::Agrupar,
    coletor,
    conversas::{Fase, Motivo, Programa, projeto},
    limite::contagem,
};
use base::{
    cor::{com_alfa, misturar},
    icones::{self, Icone},
    moldura::ComMoldura,
    pecas::{self, Botao, Corte, dica, do_fim, escrever, escrever_fim, menu_de_contexto},
    tema::{RAIO_ITEM, cores, forte, media, normal},
};
use egui::{Align2, Color32, Id, PointerButton, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};
use std::collections::HashSet;

pub const TRILHO: f32 = 56.;
const CARTAO: f32 = 54.;
const TITULO: f32 = 28.;

#[derive(Default)]
pub struct Lateral {
    /// O que esperava os terminais ficarem prontos.
    pub ao_ligar: Vec<Box<dyn FnOnce(&mut Loom)>>,
    /// Onde está cada painel neste quadro.
    pub paineis: Vec<(u32, Rect)>,
    fechados: HashSet<String>,
    ultima: Option<u32>,
}

/// Uma faixa de limite de uma conta, já pronta para mostrar.
#[derive(Clone, PartialEq, Debug)]
pub struct Faixa {
    pub nome: String,
    pub usado: f64,
    pub zera: Option<f64>,
}

pub struct ContaComLimite {
    pub nome: String,
    pub programa: Programa,
    pub cor: Color32,
    pub faixas: Vec<Faixa>,
}

pub fn frase_do_aviso(m: Motivo) -> &'static str {
    match m {
        Motivo::Terminou => "Terminou e está esperando você",
        Motivo::Pergunta => "Tem uma pergunta esperando você",
        Motivo::Permissao => "Parou pra pedir sua permissão",
    }
}

fn faz_pouco(quando: f64) -> String {
    let s = (coletor::agora() - quando).max(0.);
    match s {
        s if s < 60. => "agora".into(),
        s if s < 3600. => format!("{:.0} min", (s / 60.).floor()),
        s if s < 86400. => format!("{:.0} h", (s / 3600.).floor()),
        s => format!("{:.0} d", (s / 86400.).floor()),
    }
}

impl Loom {
    /// A frase curta de um terminal e a cor do estado dele.
    pub fn o_que_faz(&self, aba: u32) -> (String, Color32) {
        let c = cores();
        let Some(v) = self.vivas.get(&aba) else { return (String::new(), c.apagado) };
        if !v.erro.is_empty() {
            return ("Não abriu".into(), c.ruim.cor);
        }
        if let Some(n) = v.saiu {
            return if n == 0 { ("Terminou".into(), c.apagado) } else { (format!("Terminou com o código {n}"), c.aviso.cor) };
        }
        if v.abrindo {
            return ("Abrindo".into(), c.apagado);
        }
        if let Some(x) = &v.conversa {
            return match x.fase {
                Fase::Espera(Motivo::Terminou) => ("Esperando você".into(), c.aviso.cor),
                Fase::Espera(Motivo::Pergunta) => ("Fez uma pergunta".into(), c.aviso.cor),
                Fase::Espera(Motivo::Permissao) => ("Pede sua permissão".into(), c.aviso.cor),
                Fase::Pensando => ("Pensando".into(), c.marca.cor),
                Fase::Rodando if x.ferramenta.is_empty() => ("Trabalhando".into(), c.marca.cor),
                Fase::Rodando if x.alvo.is_empty() => (x.ferramenta.clone(), c.marca.cor),
                Fase::Rodando => (format!("{} {}", x.ferramenta, x.alvo), c.marca.cor),
                Fase::Parada => (format!("{} parado", x.programa.nome()), c.apagado),
            };
        }
        let shell = self.nota(aba).map_or(String::new(), |n| self.nome_do_shell(&n.shell));
        if v.frente.livre || v.frente.programa.is_empty() {
            (format!("{shell} no prompt"), c.apagado)
        } else {
            ("Rodando".into(), c.bom.cor)
        }
    }

    fn espera(&self, aba: u32) -> bool {
        self.vivas.get(&aba).and_then(|v| v.conversa.as_ref()).is_some_and(|c| matches!(c.fase, Fase::Espera(_)))
    }

    /// Quem está esperando a pessoa, na ordem da lateral.
    pub fn quem_espera(&self) -> Vec<u32> {
        self.ordem_da_lateral().into_iter().filter(|a| self.espera(*a)).collect()
    }

    /// Os terminais na ordem em que aparecem, em grupos.
    pub fn grupos(&self) -> Vec<(String, Vec<u32>)> {
        let todas = self.abas.telas.iter().flat_map(|t| t.abas()).filter(|a| self.abas.notas.contains_key(a));
        let mut grupos: Vec<(String, Vec<u32>)> = match self.ajustes.agrupar {
            Agrupar::Estado => ["Esperando você", "Trabalhando", "Parados"].iter().map(|n| ((*n).to_owned(), Vec::new())).collect(),
            _ => Vec::new(),
        };
        for a in todas {
            let nome = match self.ajustes.agrupar {
                Agrupar::Nenhum => String::new(),
                Agrupar::Estado if self.espera(a) => "Esperando você".into(),
                Agrupar::Estado if self.trabalha(a) => "Trabalhando".into(),
                Agrupar::Estado => "Parados".into(),
                Agrupar::Projeto => projeto(&self.pasta_da_aba(a).to_string_lossy()),
            };
            match grupos.iter_mut().find(|g| g.0 == nome) {
                Some(g) => g.1.push(a),
                None => grupos.push((nome, vec![a])),
            }
        }
        grupos.retain(|g| !g.1.is_empty());
        for g in &mut grupos {
            // Fixado sobe, sem perder a ordem entre os iguais.
            g.1.sort_by_key(|a| !self.abas.notas.get(a).is_some_and(|n| n.fixada));
        }
        grupos
    }

    pub fn ordem_da_lateral(&self) -> Vec<u32> {
        self.grupos().into_iter().flat_map(|g| g.1).collect()
    }

    /// Os limites de cada conta. O que o Claude acabou de dizer vale mais que a última medição.
    pub fn contas_com_limite(&self) -> Vec<ContaComLimite> {
        let agora = coletor::agora();
        let nome_da_faixa = |m: u32| match m {
            300 => "5 h".to_owned(),
            10080 => "7 dias".into(),
            m if m % 1440 == 0 => format!("{} dias", m / 1440),
            m => format!("{} h", m / 60),
        };
        self.uso
            .contas
            .iter()
            .map(|(m, a)| {
                let conta = &m.fonte.conta;
                let mut faixas: Vec<Faixa> = a.janelas.iter().filter_map(|j| Some(Faixa { nome: nome_da_faixa(j.minutos), usado: j.usado?, zera: j.zera })).collect();
                if m.fonte.programa == Programa::Claude
                    && let Some(l) = self.retrato.limites.get(if conta.is_empty() { "__padrao__" } else { conta })
                {
                    for (min, f) in [(300, l.cinco_horas), (10080, l.sete_dias)] {
                        let Some(f) = f else { continue };
                        let nome = nome_da_faixa(min);
                        faixas.retain(|x| x.nome != nome);
                        faixas.push(Faixa { nome, usado: f.usado, zera: Some(f.zera).filter(|z| *z > 0.) });
                    }
                    faixas.sort_by_key(|f| f.nome != "5 h");
                }
                faixas.retain(|f| f.zera.is_none_or(|z| z > agora));
                ContaComLimite { nome: m.nome.clone(), programa: m.fonte.programa, cor: self.contas.conta(conta).map_or(cores().suave, |c| c.cor()), faixas }
            })
            .filter(|c| !c.faixas.is_empty())
            .collect()
    }

    pub fn ver_lateral(&mut self, ui: &mut Ui, r: Rect) {
        pecas::pintar_ilha(ui.painter(), r);
        if self.ajustes.lateral_fechada {
            return self.ver_trilho(ui, r);
        }
        let mut corte = Corte(r.shrink(8.));
        let topo = corte.topo(34., 8.);
        self.botoes_do_topo(ui, topo);
        let rodape = corte.base(34., 6.);
        self.navegacao(ui, rodape, false);
        if self.ajustes.mostrar_recursos && self.gastos.maquina.is_some() {
            let m = corte.base(22., 4.);
            self.ver_maquina(ui, m);
        }
        let contas = self.contas_com_limite();
        if !contas.is_empty() {
            // Em janela baixa, os terminais vêm antes.
            let cabem = (((corte.0.height() - 180.) / 38.).max(1.) as usize).min(contas.len());
            let onde = corte.base(cabem as f32 * 38. + 4., 6.);
            ui.painter().hline(onde.x_range(), onde.top() - 3., Stroke::new(1., cores().linha));
            for (i, x) in contas.iter().take(cabem).enumerate() {
                self.ver_limite(ui, Rect::from_min_size(onde.min + vec2(0., 4. + i as f32 * 38.), vec2(onde.width(), 36.)), x);
            }
        }
        let esperam = self.quem_espera();
        // Na aba que a pessoa já está olhando, o aviso não diz nada de novo.
        let fora: Vec<u32> = esperam.iter().copied().filter(|a| !(self.a_vista(*a) && self.aba_atual() == Some(*a))).collect();
        if !fora.is_empty() {
            let onde = corte.topo(34., 8.);
            self.faixa_de_espera(ui, onde, fora.len());
        }
        self.lista(ui, corte.0);
    }

    fn botoes_do_topo(&mut self, ui: &mut Ui, r: Rect) {
        pecas::em_fila(ui, r, |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            let largura = r.width() - 38.;
            if Botao::novo("Novo terminal").icone(Icone::Mais).altura(34.).minimo(largura).atalho(super::atalho(&Pedido::Novo)).ver(ui).clicked() {
                self.pedir(Pedido::Novo);
            }
            botao_de_novo(self, ui, 300.);
        });
    }

    fn faixa_de_espera(&mut self, ui: &mut Ui, r: Rect, quantos: usize) {
        let c = cores();
        let t = format!("{} esperando você", quantos);
        let resp = ui.interact(r, ui.make_persistent_id("esperando"), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, t.as_str()));
        ui.painter().rect_filled(r, RAIO_ITEM, if resp.hovered() { misturar(c.aviso.fundo, c.aviso.cor, 0.14) } else { c.aviso.fundo });
        icones::pintar(ui.painter(), Rect::from_min_size(r.min + vec2(10., 0.), vec2(18., r.height())), Icone::Sino, 16., c.aviso.texto);
        escrever(ui.painter(), r.with_min_x(r.left() + 36.), &t, media(13.), c.aviso.texto);
        icones::pintar(ui.painter(), Rect::from_min_size(pos2(r.right() - 26., r.top()), vec2(18., r.height())), Icone::FlechaDireita, 15., c.aviso.texto);
        if dica(resp, "Ir para o próximo", Some(super::atalho(&Pedido::ProximaEsperando))).clicked() {
            self.pedir(Pedido::ProximaEsperando);
        }
    }

    // ---- os fios ----

    fn lista(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        if self.abas.notas.is_empty() {
            let t = if self.ligando { "Abrindo os terminais" } else { "Nenhum terminal aberto" };
            ui.painter().text(r.center_top() + vec2(0., 40.), Align2::CENTER_CENTER, t, normal(13.), c.apagado);
            return;
        }
        enum Linha {
            Grupo(String, usize, bool),
            Aba(u32, bool, bool),
        }
        let mut linhas = Vec::new();
        for (nome, abas) in self.grupos() {
            let fechado = self.lateral.fechados.contains(&nome);
            if !nome.is_empty() {
                linhas.push(Linha::Grupo(nome, abas.len(), fechado));
            }
            if !fechado {
                let n = abas.len();
                linhas.extend(abas.into_iter().enumerate().map(|(i, a)| Linha::Aba(a, i == 0, i + 1 == n)));
            }
        }
        let alturas: Vec<f32> = linhas.iter().map(|l| if matches!(l, Linha::Grupo(..)) { TITULO } else { CARTAO }).collect();
        let atual = self.aba_atual();
        let alvo = if self.lateral.ultima != atual { linhas.iter().position(|l| matches!(l, Linha::Aba(a, ..) if Some(*a) == atual)) } else { None };
        self.lateral.ultima = atual;
        let mut pedido: Option<Box<dyn FnOnce(&mut Self)>> = None;
        pecas::dentro(ui, r, |ui| {
            pecas::linhas_de(ui, "fios", &alturas, alvo, |ui, i, onde| match &linhas[i] {
                Linha::Grupo(nome, n, fechado) => {
                    let resp = ui.interact(onde, ui.make_persistent_id(("grupo", nome)), Sense::click());
                    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Grupo {nome}")));
                    let cor = if resp.hovered() { c.suave } else { c.apagado };
                    icones::pintar(ui.painter(), Rect::from_min_size(onde.min + vec2(2., 2.), vec2(14., onde.height())), if *fechado { Icone::SetaDireita } else { Icone::SetaBaixo }, 13., cor);
                    let fim = escrever_fim(ui.painter(), onde.with_max_x(onde.right() - 8.).translate(vec2(0., 2.)), &n.to_string(), normal(11.5), c.apagado);
                    escrever(ui.painter(), Rect::from_min_max(onde.min + vec2(20., 2.), pos2(fim - 6., onde.bottom() + 2.)), nome, media(12.), cor);
                    if resp.clicked() {
                        let nome = nome.clone();
                        pedido = Some(Box::new(move |a| {
                            if !a.lateral.fechados.remove(&nome) {
                                a.lateral.fechados.insert(nome);
                            }
                        }));
                    }
                }
                Linha::Aba(a, primeiro, ultimo) => {
                    if let Some(p) = self.cartao(ui, onde, *a, *primeiro, *ultimo) {
                        pedido = Some(p);
                    }
                }
            });
        });
        if let Some(p) = pedido {
            p(self);
        }
        // Soltar no espaço vazio leva para o fim, em tela própria.
        let fim = alturas.iter().sum::<f32>();
        let livre = r.with_min_y((r.top() + fim).min(r.bottom()));
        if livre.height() > 20.
            && let Some(Arrasta(a)) = egui::DragAndDrop::payload::<Arrasta>(ui.ctx()).map(|a| *a)
            && ui.input(|i| i.pointer.latest_pos().is_some_and(|p| livre.contains(p)))
        {
            ui.painter().hline(livre.x_range(), livre.top() + 2., Stroke::new(2., c.marca.cor));
            if ui.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                self.reordenar(a, None);
            }
        }
    }

    #[allow(clippy::type_complexity)]
    fn cartao(&self, ui: &mut Ui, onde: Rect, aba: u32, primeiro: bool, ultimo: bool) -> Option<Box<dyn FnOnce(&mut Self)>> {
        let c = cores();
        let v = self.vivas.get(&aba)?;
        let nota = self.nota(aba)?;
        let mut r: Option<Box<dyn FnOnce(&mut Self)>> = None;
        let resp = ui.interact(onde, Id::unique(("cartao", aba)), Sense::click_and_drag());
        let nome = self.nome_da_aba(aba);
        let (frase, cor) = self.o_que_faz(aba);
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("{nome}, {frase}")));
        resp.dnd_set_drag_payload(Arrasta(aba));
        let atual = self.aba_atual() == Some(aba) && self.nos_terminais();
        let a_vista = !atual && self.a_vista(aba);
        let caixa = onde.shrink2(vec2(0., 1.5));
        let p = ui.painter();
        if atual {
            p.rect_filled(caixa, RAIO_ITEM, c.escolhido);
        } else if resp.hovered() || resp.context_menu_opened() {
            p.rect_filled(caixa, RAIO_ITEM, c.realce);
        } else if a_vista {
            p.rect_filled(caixa, RAIO_ITEM, com_alfa(c.escolhido, 0.45));
        }
        // O fio: passa por todos do grupo, na cor da conta de cada um, com um nó no estado.
        let x = onde.left() + 12.;
        let fio = self.contas.conta(&nota.conta).map_or(c.linha_forte, |k| k.cor());
        let no = onde.top() + 19.;
        let (de, ate) = (if primeiro { no } else { onde.top() }, if ultimo { no } else { onde.bottom() });
        if ate > de {
            p.vline(x, de..=ate, Stroke::new(1.5, com_alfa(fio, 0.55)));
        }
        let atras = if atual { c.escolhido } else { c.painel };
        p.circle_filled(pos2(x, no), 7., atras);
        let trabalha = v.conversa.as_ref().is_some_and(|k| k.fase.trabalha());
        if trabalha && self.com_foco {
            girar(ui, pos2(x, no), 5., cor);
        } else {
            p.circle_filled(pos2(x, no), if v.novidade || self.espera(aba) { 5. } else { 4. }, cor);
        }
        if fio != c.linha_forte {
            p.circle_stroke(pos2(x, no), 7., Stroke::new(1., com_alfa(fio, 0.5)));
        }
        // À direita, o contexto da conversa, ou quando foi a última fala.
        let mut direita = caixa.right() - 10.;
        let mais_perto = resp.hovered() || ui.rect_contains_pointer(onde);
        if mais_perto {
            let q = Rect::from_center_size(pos2(direita - 8., caixa.center().y), vec2(26., 26.));
            let fecha = ui.interact(q, Id::unique(("fechar cartao", aba)), Sense::click());
            fecha.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("Fechar {nome}")));
            if fecha.hovered() {
                ui.painter().rect_filled(q, 7., c.elevado);
            }
            icones::pintar(ui.painter(), q, Icone::Fechar, 14., if fecha.hovered() { c.texto } else { c.apagado });
            if fecha.clicked() {
                r = Some(Box::new(move |a| a.fechar_aba(aba)));
            }
            direita -= 30.;
        } else if let Some(k) = &v.conversa {
            if let Some(ctx) = k.contexto {
                anel(ui.painter(), pos2(direita - 7., no), 6., ctx / 100., cor_do_uso(ctx));
            }
            if k.quando > 0. && !trabalha {
                escrever_fim(ui.painter(), Rect::from_min_max(pos2(direita - 60., caixa.top() + 27.), pos2(direita, caixa.bottom() - 6.)), &faz_pouco(k.quando), normal(11.), c.apagado);
            }
            direita -= if k.contexto.is_some() { 22. } else { 4. };
        } else if v.novidade {
            ui.painter().circle_filled(pos2(direita - 4., no), 3.5, c.marca.cor);
            direita -= 16.;
        }
        let p = ui.painter();
        let esquerda = onde.left() + 28.;
        let mut largura = direita - 4.;
        if nota.fixada {
            icones::pintar(p, Rect::from_center_size(pos2(largura - 6., no), vec2(13., 13.)), Icone::Alfinete, 12., c.apagado);
            largura -= 18.;
        }
        let destaque = atual || v.novidade || self.espera(aba);
        escrever(p, Rect::from_min_max(pos2(esquerda, caixa.top() + 7.), pos2(largura, caixa.top() + 27.)), &nome, if destaque { forte(13.) } else { media(13.) }, if atual || destaque { c.texto } else { c.suave });
        let baixo = Rect::from_min_max(pos2(esquerda, caixa.top() + 27.), pos2(if mais_perto { direita } else { caixa.right() - 50. }, caixa.bottom() - 6.));
        let cor_da_frase = if self.espera(aba) { c.aviso.texto } else { c.apagado };
        let gasto = self.gastos.abas.get(&aba).filter(|g| g.nucleos >= 0.8 && !trabalha);
        let frase = gasto.map_or(frase.clone(), |g| format!("{frase} · {} núcleos", format!("{:.1}", g.nucleos).replace('.', ",")));
        escrever(p, baixo, &frase, normal(12.), cor_da_frase);
        if let Some((n, erro)) = v.progresso {
            let t = Rect::from_min_max(pos2(esquerda, caixa.bottom() - 4.), pos2(caixa.right() - 10., caixa.bottom() - 2.));
            p.rect_filled(t, 1., com_alfa(c.texto, 0.1));
            p.rect_filled(t.with_max_x(t.left() + t.width() * n.min(100) as f32 / 100.), 1., if erro { c.ruim.cor } else { c.marca.cor });
        }
        // Soltar outro cartão aqui: ele entra antes deste.
        if let Some(q) = resp.dnd_hover_payload::<Arrasta>()
            && q.0 != aba
        {
            ui.painter().hline(caixa.x_range(), onde.top(), Stroke::new(2., c.marca.cor));
        }
        if let Some(q) = resp.dnd_release_payload::<Arrasta>()
            && q.0 != aba
        {
            r = Some(Box::new(move |a| a.reordenar(q.0, Some(aba))));
        }
        if resp.double_clicked() {
            r = Some(Box::new(move |a| a.renomear(aba)));
        } else if resp.clicked() {
            r = Some(Box::new(move |a| a.ir_para_a_aba(aba)));
        } else if resp.clicked_by(PointerButton::Middle) {
            r = Some(Box::new(move |a| a.fechar_aba(aba)));
        }
        let fixada = nota.fixada;
        menu_de_contexto(&resp, |m| {
            if let Some(q) = self.menu_da_aba(m, aba) {
                r = Some(Box::new(move |a| {
                    if q != Pedido::Fechar {
                        a.ir_para_a_aba(aba);
                        a.pedir(q);
                    } else {
                        a.fechar_aba(aba);
                    }
                }));
            }
            m.separar();
            if m.item(Icone::Alfinete, if fixada { "Soltar do alto" } else { "Fixar no alto" }) {
                r = Some(Box::new(move |a| {
                    if let Some(n) = a.abas.notas.get_mut(&aba) {
                        n.fixada = !fixada;
                    }
                    a.guardar_abas();
                }));
            }
        });
        r
    }

    // ---- embaixo ----

    fn ver_limite(&mut self, ui: &mut Ui, r: Rect, x: &ContaComLimite) {
        let c = cores();
        let resp = ui.interact(r, ui.make_persistent_id(("limite", x.programa.id(), &x.nome)), Sense::click());
        let agora = coletor::agora();
        let frases: Vec<String> = x.faixas.iter().map(|f| format!("{} em {:.0}%{}", f.nome, f.usado, f.zera.map_or(String::new(), |z| format!(", renova em {}", contagem(z - agora))))).collect();
        let texto = format!("{} no {}\n{}", x.nome, x.programa.nome(), frases.join("\n"));
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, texto.replace('\n', ", ")));
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(r, RAIO_ITEM, c.realce);
        }
        let r = r.shrink2(vec2(6., 3.));
        let topo = r.with_max_y(r.top() + 16.);
        p.circle_filled(pos2(r.left() + 6., topo.center().y), 3.5, x.cor);
        // A que mais aperta diz quando volta.
        let pior = x.faixas.iter().max_by(|a, b| a.usado.total_cmp(&b.usado));
        let volta = pior.filter(|f| f.usado >= 60.).and_then(|f| f.zera).map_or(String::new(), |z| contagem(z - agora));
        let fim = escrever_fim(p, topo, &volta, normal(11.), c.aviso.texto);
        escrever(p, Rect::from_min_max(pos2(r.left() + 18., topo.top()), pos2(fim - 6., topo.bottom())), &x.nome, media(12.), c.suave);
        let n = x.faixas.len().min(3) as f32;
        let largura = (r.width() - 18. - 10. * (n - 1.)) / n;
        for (i, f) in x.faixas.iter().take(3).enumerate() {
            let x0 = r.left() + 18. + i as f32 * (largura + 10.);
            let y = r.bottom() - 6.;
            let numero = p.layout_no_wrap(format!("{:.0}%", f.usado), normal(10.5), if f.usado >= 60. { cor_do_uso(f.usado) } else { c.apagado });
            let trilho = Rect::from_min_max(pos2(x0, y - 2.), pos2(x0 + largura - 28., y + 2.));
            p.rect_filled(trilho, 2., com_alfa(c.texto, 0.1));
            let cheio = trilho.width() * (f.usado as f32 / 100.).clamp(0., 1.);
            if cheio > 0.5 {
                p.rect_filled(trilho.with_max_x(trilho.left() + cheio.max(4.)), 2., cor_do_uso(f.usado));
            }
            p.galley(pos2(x0 + largura - 24., y - numero.size().y / 2.), numero, c.apagado);
        }
        if dica(resp, &texto, None).clicked() {
            self.vista = Vista::Uso;
        }
    }

    fn ver_maquina(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        let Some(m) = self.gastos.maquina else { return };
        let gb = |b: u64| format!("{:.1} GB", b as f64 / (1u64 << 30) as f64).replace('.', ",");
        let mut v = Vec::new();
        let mut tudo = Vec::new();
        if let Some(x) = m.cpu {
            v.push(format!("CPU {x:.0}%"));
            tudo.push(format!("Processador em {x:.0}%{}", m.cpu_graus.map_or(String::new(), |g| format!(", {g:.0} °C"))));
        }
        if let Some((u, t)) = m.ram {
            v.push(gb(u));
            tudo.push(format!("Memória em {} de {}", gb(u), gb(t)));
        }
        if let Some(x) = m.placa {
            v.push(format!("GPU {x:.0}%"));
            tudo.push(format!("Placa de vídeo em {x:.0}%{}", m.placa_graus.map_or(String::new(), |g| format!(", {g:.0} °C"))));
        } else if m.placa_dorme {
            tudo.push("Placa de vídeo descansando".into());
        }
        if let Some((u, t)) = m.vram {
            tudo.push(format!("Memória da placa em {} de {}", gb(u), gb(t)));
        }
        // Os terminais que mais pesam agora.
        let mut pesados: Vec<_> = self.gastos.abas.iter().filter(|(_, g)| g.nucleos >= 0.2 || g.ram > 1 << 30).collect();
        pesados.sort_by(|a, b| b.1.nucleos.total_cmp(&a.1.nucleos).then(b.1.ram.cmp(&a.1.ram)));
        for (a, g) in pesados.into_iter().take(5) {
            tudo.push(format!("{}: {} núcleos, {}", self.nome_da_aba(*a), format!("{:.1}", g.nucleos).replace('.', ","), gb(g.ram)));
        }
        let resp = ui.interact(r, ui.make_persistent_id("maquina"), Sense::hover());
        let quente = m.cpu.is_some_and(|x| x >= 90.) || m.ram.is_some_and(|(u, t)| u as f64 > t as f64 * 0.92);
        icones::pintar(ui.painter(), Rect::from_min_size(r.min + vec2(5., 0.), vec2(14., r.height())), Icone::Pulso, 13., if quente { c.aviso.cor } else { c.apagado });
        escrever(ui.painter(), r.with_min_x(r.left() + 24.), &v.join("  ·  "), normal(11.5), if quente { c.aviso.texto } else { c.apagado });
        dica(resp, &tudo.join("\n"), None);
    }

    fn navegacao(&mut self, ui: &mut Ui, r: Rect, em_pe: bool) {
        let v = [(Icone::Terminal, "Terminais", Pedido::Terminais, self.vista == Vista::Terminais && !self.grade), (Icone::Grade, "Ver todos em grade", Pedido::Grade, self.grade && self.nos_terminais()), (Icone::Historico, "Conversas", Pedido::Conversas, self.vista == Vista::Conversas), (Icone::Grafico, "Uso e limites", Pedido::Uso, self.vista == Vista::Uso), (Icone::Ajustes, "Ajustes", Pedido::Ajustes, false)];
        let mut pedido = None;
        let botoes = |ui: &mut Ui| {
            for (icone, nome, p, ativo) in v {
                let mut b = Botao::so_icone(icone, nome).leve().altura(32.).ativo(ativo);
                let t = super::atalho(&p);
                if !t.is_empty() {
                    b = b.atalho(t);
                }
                if b.ver(ui).clicked() {
                    pedido = Some(p);
                }
            }
        };
        if em_pe {
            pecas::dentro(ui, r, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    botoes(ui);
                });
            });
        } else {
            pecas::em_fila(ui, r, |ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                botoes(ui);
            });
            do_fim(ui, r, |ui| {
                if Botao::so_icone(Icone::PainelLado, "Recolher a lateral").leve().altura(32.).atalho(super::atalho(&Pedido::Lateral)).ver(ui).clicked() {
                    pedido = Some(Pedido::Lateral);
                }
            });
        }
        if let Some(p) = pedido {
            self.pedir(p);
        }
    }

    // ---- recolhida ----

    fn ver_trilho(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        let mut corte = Corte(r.shrink(8.));
        let topo = corte.topo(34., 8.);
        pecas::em_fila(ui, topo.with_min_x(topo.center().x - 17.), |ui| {
            if Botao::so_icone(Icone::Mais, "Novo terminal").altura(34.).atalho(super::atalho(&Pedido::Novo)).ver(ui).clicked() {
                self.pedir(Pedido::Novo);
            }
        });
        let abrir = corte.base(32., 4.);
        pecas::em_fila(ui, abrir.with_min_x(abrir.center().x - 16.), |ui| {
            if Botao::so_icone(Icone::PainelLado, "Mostrar a lateral").leve().altura(32.).atalho(super::atalho(&Pedido::Lateral)).ver(ui).clicked() {
                self.pedir(Pedido::Lateral);
            }
        });
        let nav = corte.base(5. * 36., 6.);
        self.navegacao(ui, nav, true);
        let mut ir = None;
        let ordem = self.ordem_da_lateral();
        pecas::dentro(ui, corte.0, |ui| {
            pecas::linhas(ui, "trilho", 44., ordem.len(), None, |ui, i, onde| {
                let aba = ordem[i];
                let q = Rect::from_center_size(onde.center(), vec2(38., 38.));
                let resp = ui.interact(q, Id::unique(("trilho", aba)), Sense::click_and_drag());
                let nome = self.nome_da_aba(aba);
                let (frase, cor) = self.o_que_faz(aba);
                resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("{nome}, {frase}")));
                resp.dnd_set_drag_payload(Arrasta(aba));
                let atual = self.aba_atual() == Some(aba) && self.nos_terminais();
                let p = ui.painter();
                p.rect_filled(q, 11., if atual { c.escolhido } else if resp.hovered() { c.realce } else { com_alfa(c.realce, 0.5) });
                let fio = self.conta_da_aba(aba).map_or(c.suave, |k| k.cor());
                p.text(q.center(), Align2::CENTER_CENTER, iniciais(&nome), forte(12.5), if atual { c.texto } else { misturar(c.suave, fio, 0.35) });
                p.circle_filled(q.right_bottom() - vec2(4., 4.), 6., c.painel);
                p.circle_filled(q.right_bottom() - vec2(4., 4.), 4., cor);
                if resp.clicked() {
                    ir = Some(aba);
                }
                dica(resp, &format!("{nome}\n{frase}"), None);
            });
        });
        if let Some(a) = ir {
            self.ir_para_a_aba(a);
        }
    }
}

fn iniciais(nome: &str) -> String {
    let mut p = nome.split(|c: char| !c.is_alphanumeric()).filter_map(|p| p.chars().next());
    let v: String = p.by_ref().take(2).flat_map(char::to_uppercase).collect();
    if v.is_empty() { "•".into() } else { v }
}

/// Um arco que anda devagar: dá para ver que trabalha sem gastar a máquina à toa.
fn girar(ui: &Ui, centro: egui::Pos2, raio: f32, cor: Color32) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(90));
    let volta = (ui.input(|i| i.time) * 0.8).fract() as f32 * std::f32::consts::TAU;
    let p = ui.painter();
    p.circle_stroke(centro, raio, Stroke::new(2., com_alfa(cor, 0.25)));
    let arco: Vec<egui::Pos2> = (0..=14).map(|i| centro + egui::emath::Rot2::from_angle(volta + i as f32 / 14. * 2.6) * vec2(raio, 0.)).collect();
    p.add(egui::Shape::line(arco, egui::epaint::PathStroke::new(2., cor)));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn letras_do_trilho() {
        assert_eq!((iniciais("refazer o login"), iniciais("loja"), iniciais("~")), ("RO".into(), "L".into(), "•".into()));
        assert_eq!(faz_pouco(coletor::agora() - 7300.), "2 h");
    }
}
