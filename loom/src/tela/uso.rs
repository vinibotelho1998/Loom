//! Uso e limites: quanto falta de cada conta, quanto o trabalho daqui custaria e onde ele foi.
use super::{
    Loom, Vista,
    olheiro::Periodo,
    painel::{cor_do_uso, modelo_curto},
};
use crate::nucleo::{
    coletor,
    conversas::Programa,
    limite::contagem,
    uso::relatorio::{Agora, Dia, Fatia, Medivel, Soma},
};
use base::{
    cor::com_alfa,
    icones::Icone,
    pecas::{self, Aba as Opcao, Botao, Item, escrever, escrever_fim},
    tema::{RAIO_ITEM, RAIO_PECA, cores, forte, media, medir, normal, titulo},
    texto::{milhar, plural},
};
use chrono::{Datelike, Days, Local, NaiveDate};
use egui::{Align, Color32, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui, WidgetInfo, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Janela {
    Semana,
    #[default]
    Mes,
    Trimestre,
    Tudo,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Conta {
    #[default]
    Custo,
    Tokens,
}

#[derive(Default)]
pub struct Tela {
    /// A chave da conta escolhida. Vazia são todas.
    pub conta: String,
    pub janela: Janela,
    pub medida: Conta,
    /// Cada modelo fica com a cor que ganhou, mesmo mudando o filtro.
    cores: Vec<String>,
    aberto: Option<(bool, String)>,
}

/// Seis cores que se separam também para quem não distingue verde de vermelho, conferidas nos dois
/// temas. O sétimo modelo em diante vai em cinza, com o nome ao lado.
const CLARAS: [u32; 6] = [0x7a5cf0, 0xeda100, 0x1baf7a, 0xeb6834, 0x2a78d6, 0xe87ba4];
const ESCURAS: [u32; 6] = [0x8f78f0, 0xc98500, 0x199e70, 0xd95926, 0x3987e5, 0xd55181];

pub fn dinheiro(v: f64) -> String {
    let t = if v >= 1000. { milhar(v.round() as usize) } else { format!("{v:.2}").replace('.', ",") };
    format!("US$ {t}")
}

pub fn tokens(n: u64) -> String {
    let f = |v: f64, s: &str| format!("{}{s}", if v >= 100. { format!("{v:.0}") } else { format!("{v:.1}") }.replace('.', ","));
    match n {
        n if n >= 1_000_000_000 => f(n as f64 / 1e9, " bi"),
        n if n >= 1_000_000 => f(n as f64 / 1e6, " mi"),
        n if n >= 1_000 => f(n as f64 / 1e3, " mil"),
        n => n.to_string(),
    }
}

/// O topo do eixo e o passo dele, em número redondo.
fn escala(maior: f64) -> (f64, f64) {
    if maior <= 0. {
        return (1., 1.);
    }
    let bruto = maior / 3.;
    let base = 10f64.powf(bruto.log10().floor());
    let passo = [1., 2., 2.5, 5., 10.].into_iter().map(|m| m * base).find(|p| *p >= bruto * 0.999).unwrap_or(base * 10.);
    ((maior / passo).ceil() * passo, passo)
}

fn dia_curto(d: NaiveDate) -> String {
    const MESES: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
    format!("{} {}", d.day(), MESES[d.month0() as usize])
}

impl Tela {
    fn valor(&self, s: &Soma) -> f64 {
        if self.medida == Conta::Custo { s.custo } else { s.tokens as f64 }
    }
    fn escrito(&self, s: &Soma) -> String {
        match self.medida {
            Conta::Custo if s.sem_preco && s.custo == 0. => "sem preço".into(),
            Conta::Custo => format!("{}{}", dinheiro(s.custo), if s.sem_preco { " ou mais" } else { "" }),
            Conta::Tokens => tokens(s.tokens),
        }
    }
    fn cor(&mut self, modelo: &str) -> Color32 {
        let i = self.cores.iter().position(|m| m == modelo).unwrap_or_else(|| {
            self.cores.push(modelo.into());
            self.cores.len() - 1
        });
        let c = cores();
        let v = if c.escuro { ESCURAS } else { CLARAS };
        v.get(i).map_or(c.apagado, |h| Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, *h as u8))
    }
}

impl Loom {
    /// Pede ao medidor o período que a tela mostra, ou nenhum quando ela não está à vista.
    pub fn pedir_periodo(&mut self) {
        if self.vista != Vista::Uso {
            return self.olheiro.periodo(None);
        }
        let hoje = Local::now().date_naive();
        let t = &self.tela_uso;
        let de = match t.janela {
            Janela::Semana => hoje - Days::new(6),
            Janela::Mes => hoje - Days::new(29),
            Janela::Trimestre => hoje - Days::new(89),
            Janela::Tudo => self.uso.primeiro.unwrap_or(hoje),
        };
        let chaves = self.uso.contas.iter().filter(|(m, _)| t.conta.is_empty() || m.fonte.chave() == t.conta).flat_map(|(m, _)| m.chaves.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        self.olheiro.periodo(Some(Periodo { chaves, de, ate: hoje }));
    }

    pub fn ver_uso(&mut self, ui: &mut Ui, r: Rect) {
        pecas::pintar_ilha(ui.painter(), r);
        if !self.uso.pronto {
            return pecas::dentro(ui, r, |ui| pecas::vazio(ui, Icone::Grafico, "Medindo o uso", "Na primeira vez, todas as conversas deste computador são lidas. Pode levar alguns segundos.", |_| {}));
        }
        let mut corte = pecas::Corte(r);
        let topo = corte.topo(54., 0.).shrink2(vec2(18., 10.));
        self.filtros(ui, topo);
        ui.painter().hline(r.x_range(), corte.0.top(), Stroke::new(1., cores().linha));
        pecas::dentro(ui, corte.0.shrink2(vec2(1., 1.)), |ui| {
            egui::ScrollArea::vertical().id_salt("uso").auto_shrink(false).show(ui, |ui| {
                let largura = ui.available_width();
                let margem = ((largura - 1120.) / 2.).max(18.);
                egui::Frame::new().inner_margin(egui::Margin::symmetric(margem as i8, 16)).show(ui, |ui| self.conteudo(ui));
            });
        });
    }

    fn filtros(&mut self, ui: &mut Ui, r: Rect) {
        let c = cores();
        let fim = escrever(ui.painter(), r, "Uso e limites", titulo(17.), c.texto);
        if let Some((a, b)) = self.uso.andando {
            escrever(ui.painter(), r.with_min_x(fim + 14.), &format!("lendo {a} de {b}"), normal(12.5), c.apagado);
        }
        pecas::do_fim(ui, r, |ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            if Botao::so_icone(Icone::Atualizar, "Medir de novo").leve().ver(ui).clicked() {
                self.olheiro.medir_ja();
            }
            let t = &mut self.tela_uso;
            let caixa = |ui: &mut Ui, l: f32, f: &mut dyn FnMut(&mut Ui)| {
                ui.allocate_ui_with_layout(vec2(l, 34.), Layout::left_to_right(Align::Center), |ui| f(ui));
            };
            caixa(ui, 150., &mut |ui| {
                pecas::abas(ui, "medida do uso", &mut t.medida, &[Opcao::nova(Conta::Custo, "Custo"), Opcao::nova(Conta::Tokens, "Tokens")], true);
            });
            caixa(ui, 296., &mut |ui| {
                pecas::abas(ui, "periodo do uso", &mut t.janela, &[Opcao::nova(Janela::Semana, "7 dias"), Opcao::nova(Janela::Mes, "30 dias"), Opcao::nova(Janela::Trimestre, "90 dias"), Opcao::nova(Janela::Tudo, "Tudo")], true);
            });
            let contas = &self.uso.contas;
            let atual = contas.iter().find(|(m, _)| m.fonte.chave() == t.conta).map_or("Todas as contas".to_owned(), |(m, _)| nome_da_conta(m, contas));
            let novo = pecas::seletor(ui, "conta do uso", Some(Icone::Pessoa), &atual, 190., |m| {
                let mut r = None;
                if m.com(Item::novo(None, "Todas as contas").marcado(t.conta.is_empty())) {
                    r = Some(String::new());
                }
                for (x, _) in contas {
                    let k = x.fonte.chave();
                    if m.com(Item::novo(None, x.nome.as_str()).detalhe(x.fonte.programa.nome()).marcado(t.conta == k)) {
                        r = Some(k);
                    }
                }
                r
            });
            if let Some(Some(k)) = novo {
                t.conta = k;
            }
        });
    }

    fn conteudo(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 10.;
        let contas: Vec<(Medivel, Agora)> = self.uso.contas.iter().filter(|(m, _)| self.tela_uso.conta.is_empty() || m.fonte.chave() == self.tela_uso.conta).cloned().collect();
        let vivas: Vec<_> = contas.iter().filter(|(_, a)| !a.janelas.is_empty()).collect();
        if !vivas.is_empty() {
            parte(ui, "Limites agora", "");
            let largura = ui.available_width();
            let colunas = ((largura / 340.) as usize).clamp(1, 3).min(vivas.len());
            let l = (largura - 10. * (colunas - 1) as f32) / colunas as f32;
            for fila in vivas.chunks(colunas) {
                let alto = fila.iter().map(|(_, a)| 46. + a.janelas.len() as f32 * 58.).fold(0., f32::max);
                let (r, _) = ui.allocate_exact_size(vec2(largura, alto), Sense::hover());
                for (i, (m, a)) in fila.iter().enumerate() {
                    self.cartao_de_limite(ui, Rect::from_min_size(r.min + vec2(i as f32 * (l + 10.), 0.), vec2(l, alto)), m, a);
                }
            }
        }
        let Some((periodo, resumo)) = self.uso.resumo.clone() else {
            pecas::girando(ui, 18.);
            return;
        };
        ui.add_space(6.);
        let hoje = contas.iter().fold((0., 0u64), |(c, t), (_, a)| (c + a.hoje.custo, t + a.hoje.tokens));
        if resumo.total.tokens > 0 || resumo.antes.tokens > 0 {
            self.numeros(ui, &periodo, &resumo.total, &resumo.antes, hoje, &contas);
        }
        if resumo.total.tokens == 0 {
            return pecas::vazio(ui, Icone::Grafico, "Nenhum uso neste período", "Conversas do Claude e do Codex feitas neste computador aparecem aqui.", |_| {});
        }
        ui.add_space(6.);
        parte(ui, if self.tela_uso.medida == Conta::Custo { "Custo por dia" } else { "Tokens por dia" }, "");
        self.legenda(ui, &resumo.modelos);
        self.por_dia(ui, &resumo.dias);
        ui.add_space(8.);
        let largura = ui.available_width();
        if largura > 760. {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 28.;
                let l = (largura - 28.) / 2.;
                for projetos in [true, false] {
                    ui.vertical(|ui| {
                        ui.set_width(l);
                        self.fatias(ui, if projetos { &resumo.projetos } else { &resumo.modelos }, projetos, &resumo.total);
                    });
                }
            });
        } else {
            self.fatias(ui, &resumo.projetos, true, &resumo.total);
            self.fatias(ui, &resumo.modelos, false, &resumo.total);
        }
        ui.add_space(8.);
        let mut t = "Preço de API calculado pelos registros locais. Não é a fatura. Só entra o que rodou neste computador; o limite da conta soma todos os aparelhos.".to_owned();
        if resumo.total.estimado {
            t.push_str(" Há modelo novo sem preço na tabela: para ele vale o preço da versão anterior.");
        }
        if resumo.total.sem_preco {
            t.push_str(" Há modelo sem preço conhecido, então o custo é só um piso.");
        }
        pecas::paragrafo(ui, t, normal(12.), cores().apagado);
        ui.add_space(12.);
    }

    fn cartao_de_limite(&self, ui: &mut Ui, r: Rect, m: &Medivel, a: &Agora) {
        let c = cores();
        let agora = coletor::agora();
        let p = &ui.painter().clone();
        p.rect_filled(r, RAIO_PECA + 3, c.elevado);
        let dentro = r.shrink2(vec2(14., 12.));
        let cor = self.contas.conta(&m.fonte.conta).map_or(c.suave, |k| k.cor());
        let topo = dentro.with_max_y(dentro.top() + 20.);
        p.circle_filled(pos2(topo.left() + 4., topo.center().y), 4., cor);
        let plano = if a.plano.is_empty() { m.fonte.programa.nome().to_owned() } else { format!("{} {}", m.fonte.programa.nome(), a.plano) };
        let fim = escrever_fim(p, topo, &plano, normal(12.), c.apagado);
        escrever(p, Rect::from_min_max(pos2(topo.left() + 16., topo.top()), pos2(fim - 8., topo.bottom())), &m.nome, forte(13.5), c.texto);
        // O que o Claude disse há segundos vale mais que a última medição.
        let vivas = self.contas_com_limite();
        let viva = vivas.iter().find(|x| x.nome == m.nome && x.programa == m.fonte.programa);
        for (i, j) in a.janelas.iter().enumerate() {
            let y = dentro.top() + 28. + i as f32 * 58.;
            let q = Rect::from_min_size(pos2(dentro.left(), y), vec2(dentro.width(), 52.));
            let curto = if j.minutos == 300 { "5 h" } else { "7 dias" };
            let usado = viva.and_then(|x| x.faixas.iter().find(|f| f.nome == curto)).map(|f| f.usado).or(j.usado);
            let linha = q.with_max_y(q.top() + 20.);
            let numero = usado.map_or("sem número".to_owned(), |u| format!("{u:.0}%"));
            let x = escrever(p, linha, &j.nome(), media(12.5), c.suave);
            escrever(p, linha.with_min_x(x + 8.), &numero, forte(13.5), c.texto);
            let volta = j.zera.map_or(String::new(), |z| format!("renova em {}", contagem(z - agora)));
            escrever_fim(p, linha, &volta, normal(12.), c.apagado);
            let trilho = Rect::from_min_size(pos2(q.left(), q.top() + 23.), vec2(q.width(), 7.));
            let tom = cor_do_uso(usado.unwrap_or(0.));
            p.rect_filled(trilho, 3.5, com_alfa(tom, 0.18));
            let cheio = trilho.width() * (usado.unwrap_or(0.) as f32 / 100.).clamp(0., 1.);
            if cheio > 0.5 {
                p.rect_filled(trilho.with_max_x(trilho.left() + cheio.max(7.)), 3.5, tom);
            }
            // O risco é quanto do tempo já passou: a barra além dele acaba antes da hora.
            if let Some(f) = j.passou(agora) {
                let x = trilho.left() + trilho.width() * f as f32;
                p.vline(x, trilho.top() - 3.0..=trilho.bottom() + 3., Stroke::new(1.5, c.suave));
            }
            let mut frase = match j.acaba(agora) {
                Some(q) => format!("Neste ritmo, acaba em {}", contagem(q - agora)),
                None if usado.is_some_and(|u| u >= 100.) => "Acabou por agora".into(),
                None if j.passou(agora).is_some_and(|f| f > 0.05) => "Dá até renovar".into(),
                None => String::new(),
            };
            let de_fora = j.de_fora.filter(|f| *f >= 1.).map(|f| format!("Pelo menos {f:.0}% veio de outro aparelho"));
            if frase.is_empty() {
                frase = de_fora.clone().unwrap_or_default();
            }
            let aperta = j.acaba(agora).is_some();
            escrever(p, Rect::from_min_size(pos2(q.left(), q.top() + 34.), vec2(q.width(), 18.)), &frase, normal(12.), if aperta { c.aviso.texto } else { c.apagado });
            let resp = ui.interact(q, Id::unique(("limite", &m.nome, m.fonte.programa.id(), j.minutos)), Sense::hover());
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{} {} {numero}", m.nome, j.nome())));
            let mut dica = vec![format!("{} de {} já passou", j.passou(agora).map_or("0%".into(), |f| format!("{:.0}%", f * 100.)), j.nome())];
            dica.extend(de_fora);
            if !j.anteriores.is_empty() {
                dica.push(format!("Nas anteriores: {}", j.anteriores.iter().map(|x| format!("{x:.0}%")).collect::<Vec<_>>().join(", ")));
            }
            dica.push(format!("Lido {}", base::texto::faz(j.lido as i64)));
            pecas::dica(resp, &dica.join("\n"), None);
        }
    }

    fn numeros(&self, ui: &mut Ui, periodo: &Periodo, total: &Soma, antes: &Soma, hoje: (f64, u64), contas: &[(Medivel, Agora)]) {
        let c = cores();
        let t = &self.tela_uso;
        let dias = (periodo.ate - periodo.de).num_days().max(0) + 1;
        let mut v: Vec<(String, String, String, Option<Color32>)> = Vec::new();
        let (agora, antes_v) = (t.valor(total), t.valor(antes));
        let compara = if antes_v > 0. && t.janela != Janela::Tudo {
            let d = (agora / antes_v - 1.) * 100.;
            let quanto = if d.abs() < 1. { "igual ao".into() } else { format!("{:.0}% {} que o", d.abs(), if d > 0. { "mais" } else { "menos" }) };
            format!("{quanto} período anterior")
        } else {
            plural(dias as usize, "dia", "dias")
        };
        v.push(("No período".into(), t.escrito(total), compara, None));
        v.push(("Hoje".into(), if t.medida == Conta::Custo { dinheiro(hoje.0) } else { tokens(hoje.1) }, format!("média de {} por dia", t.escrito(&Soma { custo: total.custo / dias as f64, tokens: total.tokens / dias as u64, ..Default::default() })), None));
        if t.medida == Conta::Custo {
            v.push(("Tokens".into(), tokens(total.tokens), plural(total.respostas as usize, "resposta", "respostas"), None));
        } else {
            v.push(("Custo".into(), dinheiro(total.custo), plural(total.respostas as usize, "resposta", "respostas"), None));
        }
        // O bloco aberto que mais gasta.
        if let Some(b) = contas.iter().filter_map(|(_, a)| a.bloco.as_ref()).max_by(|a, b| a.soma.custo.total_cmp(&b.soma.custo)) {
            let falta = contagem(b.fim - coletor::agora());
            let frase = b.projecao.map_or(format!("fecha em {falta}"), |p| format!("chega a {} em {falta}", dinheiro(p)));
            v.push(("Bloco de 5 horas".into(), dinheiro(b.soma.custo), frase, Some(c.marca.cor)));
        }
        let largura = ui.available_width();
        let l = (largura - 10. * (v.len() - 1) as f32) / v.len() as f32;
        let (r, _) = ui.allocate_exact_size(vec2(largura, 84.), Sense::hover());
        for (i, (nome, valor, frase, _)) in v.iter().enumerate() {
            let q = Rect::from_min_size(r.min + vec2(i as f32 * (l + 10.), 0.), vec2(l, 84.));
            ui.painter().rect_filled(q, RAIO_PECA + 3, c.elevado);
            let d = q.shrink2(vec2(14., 10.));
            let resp = ui.interact(q, Id::unique(("numero do uso", i)), Sense::hover());
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, format!("{nome}: {valor}, {frase}")));
            escrever(ui.painter(), d.with_max_y(d.top() + 16.), nome, normal(12.5), c.suave);
            escrever(ui.painter(), Rect::from_min_size(pos2(d.left(), d.top() + 18.), vec2(d.width(), 26.)), valor, titulo(20.), c.texto);
            escrever(ui.painter(), Rect::from_min_size(pos2(d.left(), d.top() + 46.), vec2(d.width(), 18.)), frase, normal(12.), c.apagado);
        }
    }

    fn legenda(&mut self, ui: &mut Ui, modelos: &[Fatia]) {
        let c = cores();
        ui.spacing_mut().interact_size.y = 20.;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(16., 4.);
            for m in modelos.iter().take(6) {
                let cor = self.tela_uso.cor(&m.nome);
                let nome = modelo_curto(&m.nome);
                let l = medir(ui, &nome, normal(12.5)).x + 16.;
                let (r, resp) = ui.allocate_exact_size(vec2(l, 20.), Sense::hover());
                resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, nome.as_str()));
                ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 5., r.center().y), vec2(10., 10.)), 3., cor);
                escrever(ui.painter(), r.with_min_x(r.left() + 16.), &nome, normal(12.5), c.suave);
            }
            if modelos.len() > 6 {
                ui.label(egui::RichText::new(format!("e mais {}", modelos.len() - 6)).font(normal(12.5)).color(c.apagado));
            }
        });
    }

    fn por_dia(&mut self, ui: &mut Ui, dias: &[Dia]) {
        let c = cores();
        // Muitos dias viram semanas: uma barra de um ponto não se lê nem se aponta.
        let passo = if dias.len() > 130 { 7 } else { 1 };
        let juntos: Vec<(NaiveDate, NaiveDate, Soma, Vec<(String, Soma)>)> = dias
            .rchunks(passo)
            .rev()
            .map(|g| {
                let mut soma = Soma::default();
                let mut m: Vec<(String, Soma)> = Vec::new();
                for d in g {
                    soma.mais(d.soma);
                    for (n, s) in &d.modelos {
                        match m.iter_mut().find(|x| x.0 == *n) {
                            Some(x) => x.1.mais(*s),
                            None => m.push((n.clone(), *s)),
                        }
                    }
                }
                (g[0].dia, g[g.len() - 1].dia, soma, m)
            })
            .collect();
        let maior = juntos.iter().map(|d| self.tela_uso.valor(&d.2)).fold(0., f64::max);
        let (topo, degrau) = escala(maior);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 230.), Sense::hover());
        let eixo = |v: f64| if self.tela_uso.medida == Conta::Custo { format!("US$ {}", if degrau < 1. { format!("{v:.2}").replace('.', ",") } else { milhar(v as usize) }) } else { tokens(v as u64) };
        let largo = medir(ui, &eixo(topo), normal(11.)).x + 10.;
        let plano = Rect::from_min_max(pos2(r.left() + largo, r.top() + 8.), pos2(r.right(), r.bottom() - 22.));
        let p = &ui.painter().clone();
        let y = |v: f64| plano.bottom() - (v / topo) as f32 * plano.height();
        for i in 0..=(topo / degrau).round() as usize {
            let v = i as f64 * degrau;
            p.hline(plano.x_range(), y(v).round() + 0.5, Stroke::new(1., if i == 0 { c.linha_forte } else { c.linha }));
            escrever_fim(p, Rect::from_center_size(pos2(r.left() + largo / 2. - 4., y(v)), vec2(largo, 14.)), &eixo(v), normal(11.), c.apagado);
        }
        let n = juntos.len().max(1) as f32;
        let vaga = plano.width() / n;
        let grossa = (vaga * 0.72).clamp(1.5, 24.);
        // Só os rótulos que cabem, contados do fim: hoje sempre aparece.
        let salto = ((56. / vaga).ceil() as usize).max(1);
        for (i, (de, ate, soma, modelos)) in juntos.iter().enumerate() {
            let centro = plano.left() + (i as f32 + 0.5) * vaga;
            let alvo = Rect::from_min_max(pos2(centro - vaga / 2., plano.top()), pos2(centro + vaga / 2., plano.bottom()));
            if (juntos.len() - 1 - i) % salto == 0 {
                let g = p.layout_no_wrap(dia_curto(*ate), normal(11.), c.apagado);
                let x = (centro - g.size().x / 2.).clamp(plano.left(), r.right() - g.size().x);
                p.galley(pos2(x, plano.bottom() + 5.), g, c.apagado);
            }
            let resp = ui.interact(alvo, Id::unique(("dia do uso", *de)), Sense::hover());
            let quando = if de == ate { dia_curto(*de) } else { format!("{} a {}", dia_curto(*de), dia_curto(*ate)) };
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, format!("{quando}: {}", self.tela_uso.escrito(soma))));
            if resp.hovered() {
                p.rect_filled(alvo, 4., com_alfa(c.texto, 0.06));
            }
            let mut chao = plano.bottom();
            let com_valor: Vec<_> = modelos.iter().filter(|m| self.tela_uso.valor(&m.1) > 0.).collect();
            for (k, (nome, s)) in com_valor.iter().enumerate() {
                let alta = (self.tela_uso.valor(s) / topo) as f32 * plano.height();
                let cor = self.tela_uso.cor(nome);
                let ultimo = k + 1 == com_valor.len();
                // Dois pontos de fundo separam um pedaço do outro, quando ele aguenta perder isso.
                let vao = if k > 0 && alta > 4. { 2. } else { 0. };
                let q = Rect::from_min_max(pos2(centro - grossa / 2., chao - alta), pos2(centro + grossa / 2., chao - vao));
                let raio = if ultimo { (grossa / 2.).min(4.).min(q.height()) as u8 } else { 0 };
                p.rect_filled(q, CornerRadius { nw: raio, ne: raio, sw: 0, se: 0 }, cor);
                chao -= alta;
            }
            if soma.tokens > 0 {
                let linhas: Vec<(Color32, String, String)> = com_valor.iter().rev().map(|(n, s)| (self.tela_uso.cor(n), modelo_curto(n), self.tela_uso.escrito(s))).collect();
                let total = self.tela_uso.escrito(soma);
                resp.on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(280.);
                    ui.spacing_mut().item_spacing.y = 3.;
                    let l = 220.;
                    let mut linha = |cor: Option<Color32>, a: &str, b: &str, f: egui::FontId| {
                        let (r, _) = ui.allocate_exact_size(vec2(l, 18.), Sense::hover());
                        let x = if let Some(k) = cor {
                            ui.painter().rect_filled(Rect::from_center_size(pos2(r.left() + 5., r.center().y), vec2(10., 10.)), 3., k);
                            16.
                        } else {
                            0.
                        };
                        let fim = escrever_fim(ui.painter(), r, b, f.clone(), c.texto);
                        escrever(ui.painter(), Rect::from_min_max(pos2(r.left() + x, r.top()), pos2(fim - 8., r.bottom())), a, f, if cor.is_some() { c.suave } else { c.texto });
                    };
                    linha(None, &quando, &total, forte(13.));
                    for (k, a, b) in linhas {
                        linha(Some(k), &a, &b, normal(12.5));
                    }
                });
            }
        }
    }

    fn fatias(&mut self, ui: &mut Ui, v: &[Fatia], projetos: bool, total: &Soma) {
        let c = cores();
        parte(ui, if projetos { "Por projeto" } else { "Por modelo" }, &if v.len() > 12 { format!("os 12 maiores de {}", v.len()) } else { String::new() });
        ui.spacing_mut().item_spacing.y = 2.;
        let maior = v.iter().map(|f| self.tela_uso.valor(&f.soma)).fold(0., f64::max).max(1e-9);
        let tudo = self.tela_uso.valor(total).max(1e-9);
        let mut v: Vec<&Fatia> = v.iter().collect();
        v.sort_by(|a, b| self.tela_uso.valor(&b.soma).total_cmp(&self.tela_uso.valor(&a.soma)));
        for f in v.into_iter().take(12) {
            let aberto = self.tela_uso.aberto.as_ref().is_some_and(|a| a.0 == projetos && a.1 == f.nome);
            let nome = if projetos { f.nome.clone() } else { modelo_curto(&f.nome) };
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
            let valor = self.tela_uso.escrito(&f.soma);
            resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, format!("{nome}, {valor}")));
            let cor = if projetos { c.apagado } else { self.tela_uso.cor(&f.nome) };
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(r, RAIO_ITEM, c.realce);
            }
            let d = r.shrink2(vec2(8., 5.));
            let linha = d.with_max_y(d.top() + 18.);
            let parte = self.tela_uso.valor(&f.soma) / tudo * 100.;
            let x = escrever_fim(p, linha, &format!("{parte:.0}%"), normal(12.), c.apagado).min(linha.right() - 34.);
            let x = escrever_fim(p, linha.with_max_x(x - 8.), &valor, media(12.5), c.texto);
            escrever(p, linha.with_max_x(x - 10.), &nome, media(13.), c.texto);
            let trilho = Rect::from_min_size(pos2(d.left(), d.bottom() - 5.), vec2(d.width(), 4.));
            p.rect_filled(trilho, 2., com_alfa(c.texto, 0.07));
            p.rect_filled(trilho.with_max_x(trilho.left() + (trilho.width() * (self.tela_uso.valor(&f.soma) / maior) as f32).max(3.)), 2., cor);
            if resp.clicked() {
                self.tela_uso.aberto = (!aberto).then(|| (projetos, f.nome.clone()));
            }
            if aberto {
                for (n, s) in f.partes.iter().filter(|x| x.1.tokens > 0) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
                    let r = r.shrink2(vec2(20., 0.));
                    let nome = if projetos { modelo_curto(n) } else { format!("esforço {n}") };
                    let x = escrever_fim(ui.painter(), r, &self.tela_uso.escrito(s), normal(12.5), c.suave);
                    escrever(ui.painter(), r.with_max_x(x - 10.), &nome, normal(12.5), c.suave);
                }
                for k in &f.caminhos {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::hover());
                    escrever(ui.painter(), r.shrink2(vec2(20., 0.)), &base::sistema::curto(std::path::Path::new(k)), base::tema::mono(11.5), c.apagado);
                }
                ui.add_space(6.);
            }
        }
    }
}

/// Duas contas com o mesmo nome se distinguem pelo programa.
fn nome_da_conta(m: &Medivel, todas: &[(Medivel, Agora)]) -> String {
    let repete = todas.iter().filter(|(x, _)| x.nome == m.nome).count() > 1;
    let programa: Programa = m.fonte.programa;
    if repete { format!("{} no {}", m.nome, programa.nome()) } else { m.nome.clone() }
}

fn parte(ui: &mut Ui, nome: &str, detalhe: &str) {
    let c = cores();
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
    let x = escrever(ui.painter(), r, nome, forte(14.), c.texto);
    escrever(ui.painter(), r.with_min_x(x + 10.), detalhe, normal(12.), c.apagado);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros_para_ler() {
        assert_eq!((dinheiro(3.456), dinheiro(12345.6)), ("US$ 3,46".into(), "US$ 12.346".into()));
        assert_eq!((tokens(950), tokens(12_340), tokens(3_400_000), tokens(250_000_000)), ("950".into(), "12,3 mil".into(), "3,4 mi".into(), "250 mi".into()));
        assert_eq!((escala(0.), escala(87.), escala(3.1)), ((1., 1.), (100., 50.), (4., 2.)));
    }
}
