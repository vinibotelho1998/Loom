//! Lê e desenha markdown: o que vem do GitHub, das conversas com IA e das anotações.
use crate::{
    codigo::{Estado, Linguagem},
    icones::Icone,
    pecas::{self, Botao},
    tema::{cores, forte, italica, media, mono, normal, titulo},
};
use egui::{
    Color32, CornerRadius, FontId, Frame, Label, Margin, Rect, ScrollArea, Sense, Stroke, Ui, pos2,
    text::{LayoutJob, TextFormat},
    text_selection::LabelSelectionState,
    vec2,
};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Jeito {
    pub forte: bool,
    pub italico: bool,
    pub codigo: bool,
    pub riscado: bool,
}

/// Um pedaço de linha com o mesmo jeito.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Trecho {
    pub texto: String,
    pub jeito: Jeito,
    pub elo: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Bloco {
    Titulo(u8, Vec<Trecho>),
    Paragrafo(Vec<Trecho>),
    /// Recuo, marca e conteúdo. A marca é o número, o ponto ou a caixa.
    Item(u8, Marca, Vec<Trecho>),
    Codigo(String, String),
    Citacao(Vec<Bloco>),
    Tabela(Vec<Vec<Vec<Trecho>>>),
    Linha,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Marca {
    Ponto,
    Numero(String),
    Caixa(bool),
}

/// O texto pronto para desenhar. Ler de novo a cada quadro seria desperdício.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Marcado(pub Vec<Bloco>);

impl Marcado {
    pub fn ler(texto: &str) -> Self {
        let sem_comentarios = tirar_comentarios(texto);
        let linhas: Vec<&str> = sem_comentarios.lines().map(str::trim_end).collect();
        Self(blocos(&linhas, 0))
    }
}

fn tirar_comentarios(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    let mut resto = t;
    // Dentro de bloco de código o comentário é conteúdo.
    while let Some(i) = resto.find("<!--") {
        if resto[..i].matches("```").count() % 2 == 1 {
            let fim = resto[i..].find("```").map_or(resto.len(), |f| i + f + 3);
            s.push_str(&resto[..fim]);
            resto = &resto[fim..];
            continue;
        }
        s.push_str(&resto[..i]);
        resto = resto[i..].find("-->").map_or("", |f| &resto[i + f + 3..]);
    }
    s + resto
}

fn e_regua(l: &str) -> bool {
    let l: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    l.len() >= 3 && ["-", "*", "_"].iter().any(|m| l.replace(m, "").is_empty())
}

/// O começo de um item de lista: recuo, marca e o que sobra.
fn item(l: &str) -> Option<(usize, Marca, &str)> {
    let recuo = l.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
    let t = l.trim_start();
    if let Some(r) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) {
        let r = r.trim_start();
        for (m, v) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
            if let Some(r) = r.strip_prefix(m) {
                return Some((recuo, Marca::Caixa(v), r));
            }
        }
        return Some((recuo, Marca::Ponto, r));
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    let r = t.get(n..)?.strip_prefix(". ").or_else(|| t.get(n..)?.strip_prefix(") "))?;
    (1..=9).contains(&n).then(|| (recuo, Marca::Numero(format!("{}.", &t[..n])), r.trim_start()))
}

fn cerca(l: &str) -> Option<(&str, &str)> {
    let t = l.trim_start();
    ["```", "~~~"].iter().find(|m| t.starts_with(**m)).map(|m| (*m, t.trim_start_matches(m.chars().next().unwrap_or('`')).trim()))
}

fn titulo_de(l: &str) -> Option<(u8, &str)> {
    let t = l.trim_start();
    let n = t.bytes().take_while(|b| *b == b'#').count();
    let r = t.get(n..)?;
    ((1..=6).contains(&n) && (r.is_empty() || r.starts_with(' '))).then(|| (n as u8, r.trim().trim_end_matches('#').trim_end()))
}

fn celulas(l: &str) -> Vec<Vec<Trecho>> {
    let t = l.trim().trim_start_matches('|');
    let t = t.strip_suffix('|').unwrap_or(t);
    t.replace("\\|", "\u{1}").split('|').map(|c| trechos(&c.trim().replace('\u{1}', "|"))).collect()
}

fn divide_tabela(l: &str) -> bool {
    l.contains('-') && l.contains('|') && l.chars().all(|c| "|-: \t".contains(c))
}

fn blocos(linhas: &[&str], fundo: u8) -> Vec<Bloco> {
    let mut v = Vec::new();
    let mut solto: Vec<&str> = Vec::new();
    let mut recuos: Vec<usize> = Vec::new();
    let mut i = 0;
    let fechar = |solto: &mut Vec<&str>, v: &mut Vec<Bloco>| {
        if !solto.is_empty() {
            v.push(Bloco::Paragrafo(trechos(&juntar(solto))));
            solto.clear();
        }
    };
    while i < linhas.len() {
        let l = linhas[i];
        i += 1;
        if let Some((m, nome)) = cerca(l) {
            fechar(&mut solto, &mut v);
            let recuo = l.len() - l.trim_start().len();
            let mut codigo = Vec::new();
            while i < linhas.len() && !linhas[i].trim_start().starts_with(m) {
                let corte = linhas[i].bytes().take(recuo).take_while(u8::is_ascii_whitespace).count();
                codigo.push(&linhas[i][corte..]);
                i += 1;
            }
            i += 1;
            v.push(Bloco::Codigo(nome.split_whitespace().next().unwrap_or_default().to_owned(), codigo.join("\n")));
            continue;
        }
        if l.trim().is_empty() {
            fechar(&mut solto, &mut v);
            continue;
        }
        if let Some((n, t)) = titulo_de(l) {
            fechar(&mut solto, &mut v);
            v.push(Bloco::Titulo(n, trechos(t)));
            continue;
        }
        if e_regua(l) {
            // Uma régua logo abaixo de um texto faz dele um título.
            if l.trim().starts_with("--") && !solto.is_empty() {
                v.push(Bloco::Titulo(2, trechos(&juntar(&solto))));
                solto.clear();
            } else {
                fechar(&mut solto, &mut v);
                v.push(Bloco::Linha);
            }
            continue;
        }
        if l.trim_start().starts_with('>') && fundo < 4 {
            fechar(&mut solto, &mut v);
            let mut dentro = Vec::new();
            i -= 1;
            while let Some(r) = linhas.get(i).and_then(|l| l.trim_start().strip_prefix('>')) {
                dentro.push(r.strip_prefix(' ').unwrap_or(r));
                i += 1;
            }
            v.push(Bloco::Citacao(blocos(&dentro, fundo + 1)));
            continue;
        }
        if l.contains('|') && solto.is_empty() && linhas.get(i).is_some_and(|d| divide_tabela(d)) {
            let mut t = vec![celulas(l)];
            i += 1;
            while let Some(l) = linhas.get(i).filter(|l| l.contains('|')) {
                t.push(celulas(l));
                i += 1;
            }
            v.push(Bloco::Tabela(t));
            continue;
        }
        if let Some((recuo, marca, t)) = item(l) {
            fechar(&mut solto, &mut v);
            if !matches!(v.last(), Some(Bloco::Item(..) | Bloco::Codigo(..))) {
                recuos.clear();
            }
            while recuos.last().is_some_and(|r| *r > recuo) {
                recuos.pop();
            }
            if recuos.last() != Some(&recuo) {
                recuos.push(recuo);
            }
            let mut texto = vec![t];
            // As linhas seguintes sem marca continuam o item.
            while let Some(l) = linhas.get(i).filter(|l| !l.trim().is_empty() && item(l).is_none() && cerca(l).is_none() && titulo_de(l).is_none() && !l.trim_start().starts_with('>')) {
                texto.push(l.trim_start());
                i += 1;
            }
            v.push(Bloco::Item((recuos.len() - 1).min(8) as u8, marca, trechos(&juntar(&texto))));
            continue;
        }
        solto.push(l);
    }
    fechar(&mut solto, &mut v);
    v
}

/// As quebras de linha ficam, como no GitHub.
fn juntar(v: &[&str]) -> String {
    v.iter().map(|l| l.trim_start().trim_end_matches('\\')).collect::<Vec<_>>().join("\n")
}

fn endereco_valido(e: &str) -> bool {
    ["http://", "https://", "mailto:"].iter().any(|p| e.starts_with(p))
}

/// Separa negrito, itálico, código, riscado e endereços.
pub fn trechos(t: &str) -> Vec<Trecho> {
    let mut v = Vec::new();
    separar(t, Jeito::default(), None, 0, &mut v);
    v
}

fn separar(t: &str, jeito: Jeito, elo: Option<&str>, fundo: u8, v: &mut Vec<Trecho>) {
    let por = |v: &mut Vec<Trecho>, texto: &str, jeito: Jeito, elo: Option<&str>| {
        if texto.is_empty() {
            return;
        }
        match v.last_mut() {
            Some(u) if u.jeito == jeito && u.elo.as_deref() == elo => u.texto.push_str(texto),
            _ => v.push(Trecho { texto: texto.to_owned(), jeito, elo: elo.map(str::to_owned) }),
        }
    };
    let mut i = 0;
    let mut antes = None;
    while let Some(c) = t[i..].chars().next() {
        let r = &t[i..];
        let palavra_antes = antes.is_some_and(char::is_alphanumeric);
        // Escapes.
        if c == '\\'
            && let Some(p) = r[1..].chars().next().filter(char::is_ascii_punctuation)
        {
            por(v, &r[1..=1], jeito, elo);
            i += 2;
            antes = Some(p);
            continue;
        }
        if c == '`' {
            let n = r.bytes().take_while(|b| *b == b'`').count();
            let marca = &r[..n];
            if let Some(f) = r[n..].find(marca) {
                let dentro = &r[n..n + f];
                let limpo = if dentro.trim().is_empty() { dentro } else { dentro.trim() };
                por(v, limpo, Jeito { codigo: true, ..jeito }, elo);
                i += n * 2 + f;
                antes = Some('`');
                continue;
            }
        }
        if fundo < 6 {
            let mut achou = false;
            for (marca, novo) in [
                ("**", Jeito { forte: true, ..jeito }),
                ("__", Jeito { forte: true, ..jeito }),
                ("~~", Jeito { riscado: true, ..jeito }),
                ("*", Jeito { italico: true, ..jeito }),
                ("_", Jeito { italico: true, ..jeito }),
            ] {
                let Some(d) = r.strip_prefix(marca) else { continue };
                // nome_com_traço não é itálico, e 2 * 3 também não.
                if novo == jeito || d.starts_with(char::is_whitespace) || marca.starts_with('_') && palavra_antes {
                    continue;
                }
                let Some(f) = fim_da_marca(d, marca) else { continue };
                separar(&d[..f], novo, elo, fundo + 1, v);
                i += marca.len() * 2 + f;
                antes = Some('*');
                achou = true;
                break;
            }
            if achou {
                continue;
            }
        }
        if (c == '[' || r.starts_with("![")) && elo.is_none() {
            let imagem = c == '!';
            let d = &r[if imagem { 2 } else { 1 }..];
            if let Some(m) = d.find("](")
                && !d[..m].contains('\n')
                && let Some(f) = d[m + 2..].find(')')
            {
                let destino = d[m + 2..m + 2 + f].split_whitespace().next().unwrap_or_default();
                let nome = if imagem && d[..m].is_empty() { "imagem" } else { &d[..m] };
                separar(nome, jeito, Some(destino).filter(|e| endereco_valido(e)), fundo + 1, v);
                i += if imagem { 2 } else { 1 } + m + 2 + f + 1;
                antes = Some(')');
                continue;
            }
        }
        if c == '<'
            && let Some(f) = r.find('>')
        {
            let d = &r[1..f];
            if endereco_valido(d) {
                por(v, d, jeito, Some(d));
                i += f + 1;
                antes = Some('>');
                continue;
            }
            // Marcas de HTML soltas não dizem nada a quem lê.
            let nome = d.trim_start_matches('/').split([' ', '/']).next().unwrap_or_default().to_ascii_lowercase();
            if ["br", "p", "details", "summary", "sub", "sup", "kbd", "b", "i", "strong", "em", "div", "span", "img", "a", "h1", "h2", "h3", "h4", "ul", "ol", "li"].contains(&nome.as_str()) {
                if nome == "br" {
                    por(v, "\n", jeito, elo);
                }
                i += f + 1;
                continue;
            }
        }
        if c == 'h' && !palavra_antes && elo.is_none() && (r.starts_with("https://") || r.starts_with("http://")) {
            let fim = r.find(|c: char| c.is_whitespace() || "<>\"`".contains(c)).unwrap_or(r.len());
            let mut u = r[..fim].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '\'']);
            if u.ends_with(')') && !u.contains('(') {
                u = &u[..u.len() - 1];
            }
            por(v, u, jeito, Some(u));
            i += u.len();
            antes = u.chars().last();
            continue;
        }
        por(v, &r[..c.len_utf8()], jeito, elo);
        i += c.len_utf8();
        antes = Some(c);
    }
}

/// Onde fecha uma marca, sem cair dentro de código nem numa marca maior.
fn fim_da_marca(t: &str, marca: &str) -> Option<usize> {
    let mut codigo = false;
    let b = t.as_bytes();
    let m = marca.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'`' => codigo = !codigo,
            _ if !codigo && b[i..].starts_with(m) => {
                let n = b[i..].iter().take_while(|x| **x == m[0]).count();
                let cola = i > 0 && !b[i - 1].is_ascii_whitespace();
                let solto = m[0] != b'_' || !t[i + n..].chars().next().is_some_and(char::is_alphanumeric);
                if cola && solto && (n == m.len() || n == 3) {
                    // Em ***, a marca de dentro fecha primeiro.
                    return Some(if n == 3 && m.len() == 2 { i + 1 } else { i });
                }
                i += n - 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

// ---- desenho ----

fn fonte(j: Jeito, tamanho: f32, base: fn(f32) -> FontId) -> FontId {
    match () {
        () if j.codigo => mono(tamanho * 0.93),
        () if j.forte => forte(tamanho),
        () if j.italico => italica(tamanho),
        () => base(tamanho),
    }
}

fn texto(ui: &mut Ui, v: &[Trecho], tamanho: f32, base: fn(f32) -> FontId, cor: Color32) {
    let c = cores();
    let mut job = LayoutJob::default();
    let mut elos: Vec<(Range<usize>, &str)> = Vec::new();
    let mut n = 0;
    for t in v {
        let letras = t.texto.chars().count();
        let azul = t.elo.is_some();
        job.append(&t.texto, 0., TextFormat {
            font_id: fonte(t.jeito, tamanho, base),
            color: if azul { c.marca.texto } else if t.jeito.riscado { c.apagado } else { cor },
            background: if t.jeito.codigo { c.realce } else { Color32::TRANSPARENT },
            strikethrough: if t.jeito.riscado { Stroke::new(1., c.apagado) } else { Stroke::NONE },
            underline: if azul { Stroke::new(1., crate::cor::com_alfa(c.marca.texto, 0.45)) } else { Stroke::NONE },
            line_height: Some(tamanho * 1.5),
            ..Default::default()
        });
        if let Some(e) = &t.elo {
            elos.push((n..n + letras, e));
        }
        n += letras;
    }
    let (onde, galley, resp) = Label::new(job).wrap().selectable(true).sense(Sense::click()).layout_in_ui(ui);
    if ui.is_rect_visible(resp.rect) {
        LabelSelectionState::label_text_selection(ui, &resp, onde, galley.clone(), cor, Stroke::NONE);
    }
    let sob = resp.hover_pos().and_then(|p| {
        let i = galley.cursor_from_pos(p - onde).index.0;
        elos.iter().find(|(r, _)| r.contains(&i)).map(|(_, e)| *e)
    });
    if let Some(e) = sob {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(e));
        }
        resp.on_hover_text_at_pointer(e);
    }
}

fn codigo(ui: &mut Ui, sal: usize, nome: &str, t: &str) {
    let c = cores();
    let moldura = Frame::new().fill(if c.escuro { c.fundo } else { c.realce }).stroke(Stroke::new(1., c.linha)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::symmetric(12, 10));
    let r = moldura.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut job = LayoutJob::default();
        let lingua = Linguagem::do_nome(nome);
        let mut estado = Estado::default();
        for (i, l) in t.split('\n').enumerate() {
            let l = l.replace('\t', "    ");
            let por = |job: &mut LayoutJob, t: &str, cor| job.append(t, 0., TextFormat { font_id: mono(12.5), color: cor, line_height: Some(19.), ..Default::default() });
            if i > 0 {
                por(&mut job, "\n", c.texto);
            }
            let mut fim = 0;
            for (r, classe) in lingua.map(|x| x.pintar(&l, &mut estado)).unwrap_or_default() {
                por(&mut job, &l[fim..r.start], c.texto);
                por(&mut job, &l[r.clone()], classe.cor());
                fim = r.end;
            }
            por(&mut job, &l[fim..], c.texto);
        }
        ScrollArea::horizontal().id_salt(("codigo", sal)).auto_shrink([false, true]).show(ui, |ui| ui.add(Label::new(job).extend().selectable(true)));
    });
    // O botão só aparece com o ponteiro por cima, para não cobrir o código.
    let onde = r.response.rect;
    if ui.rect_contains_pointer(onde) {
        let canto = Rect::from_min_size(pos2(onde.right() - 34., onde.top() + 6.), vec2(28., 26.));
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(("copiar", sal)).max_rect(canto));
        if Botao::so_icone(Icone::Copiar, "Copiar o código").pequeno().ver(&mut u).clicked() {
            ui.ctx().copy_text(t.to_owned());
        }
    }
}

/// Desenha o texto na largura que houver.
pub fn ver(ui: &mut Ui, m: &Marcado, tamanho: f32) {
    ui.push_id("marcado", |ui| ver_blocos(ui, &m.0, tamanho, cores().texto));
}

fn ver_blocos(ui: &mut Ui, v: &[Bloco], tamanho: f32, cor: Color32) {
    let c = cores();
    ui.spacing_mut().item_spacing.y = 0.;
    for (i, b) in v.iter().enumerate() {
        if i > 0 {
            ui.add_space(match (&v[i - 1], b) {
                (Bloco::Item(..), Bloco::Item(..)) => 4.,
                (_, Bloco::Titulo(..)) => 16.,
                (Bloco::Titulo(..), _) => 7.,
                _ => 11.,
            });
        }
        match b {
            Bloco::Titulo(n, t) => {
                let (mais, base): (f32, fn(f32) -> FontId) = match n {
                    1 => (6., titulo),
                    2 => (3.5, titulo),
                    3 => (1.5, forte),
                    _ => (0., forte),
                };
                texto(ui, t, tamanho + mais, base, c.texto);
            }
            Bloco::Paragrafo(t) => texto(ui, t, tamanho, normal, cor),
            Bloco::Item(fundo, marca, t) => {
                let recuo = 6. + f32::from(*fundo) * 20.;
                let largura = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    ui.add_space(recuo);
                    let (onde, _) = ui.allocate_exact_size(vec2(if matches!(marca, Marca::Numero(n) if n.len() > 2) { 28. } else { 20. }, tamanho * 1.5), Sense::hover());
                    match marca {
                        Marca::Ponto => {
                            ui.painter().circle_filled(pos2(onde.left() + 5., onde.center().y), 2.4, c.apagado);
                        }
                        Marca::Numero(n) => {
                            pecas::escrever(ui.painter(), onde, n, media(tamanho), c.suave);
                        }
                        Marca::Caixa(sim) => {
                            let meio = pos2(onde.left() + 7., onde.center().y);
                            if *sim {
                                crate::icones::pintar(ui.painter(), Rect::from_center_size(meio, vec2(15., 15.)), Icone::CertoRedondo, 15., c.marca.texto);
                            } else {
                                ui.painter().circle_stroke(meio, 5.8, Stroke::new(1.4, c.apagado));
                            }
                        }
                    }
                    ui.vertical(|ui| {
                        ui.set_width((largura - recuo - onde.width()).max(40.));
                        texto(ui, t, tamanho, normal, if matches!(marca, Marca::Caixa(true)) { c.suave } else { cor });
                    });
                });
            }
            Bloco::Codigo(nome, t) => codigo(ui, i, nome, t),
            Bloco::Citacao(dentro) => {
                let r = Frame::new().inner_margin(Margin { left: 14, right: 0, top: 2, bottom: 2 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.push_id(("citacao", i), |ui| ver_blocos(ui, dentro, tamanho, c.suave));
                });
                let r = r.response.rect;
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3., r.height())), 2, c.linha_forte);
            }
            Bloco::Tabela(linhas) => tabela(ui, i, linhas, tamanho, cor),
            Bloco::Linha => {
                let (onde, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
                ui.painter().rect_filled(onde, 0, c.linha);
            }
        }
    }
}

fn tabela(ui: &mut Ui, sal: usize, linhas: &[Vec<Vec<Trecho>>], tamanho: f32, cor: Color32) {
    let c = cores();
    let colunas = linhas.iter().map(Vec::len).max().unwrap_or(0).min(12);
    if colunas == 0 {
        return;
    }
    // Cada coluna pega o que o seu texto pede, e todas encolhem juntas se não couber.
    let livre = ui.available_width() - 2.;
    let pede: Vec<f32> = (0..colunas)
        .map(|k| {
            let maior = linhas.iter().filter_map(|l| l.get(k)).map(|t| t.iter().map(|t| t.texto.chars().count()).sum::<usize>()).max().unwrap_or(0);
            (maior as f32 * tamanho * 0.56 + 24.).clamp(56., 420.)
        })
        .collect();
    let soma: f32 = pede.iter().sum();
    let fator = (livre / soma).min(1.);
    Frame::new().stroke(Stroke::new(1., c.linha)).corner_radius(CornerRadius::same(10)).show(ui, |ui| {
        ui.push_id(("tabela", sal), |ui| {
            ui.spacing_mut().item_spacing = vec2(0., 0.);
            for (n, l) in linhas.iter().enumerate() {
                let r = ui.horizontal_top(|ui| {
                    for (k, p) in pede.iter().enumerate() {
                        let largura = p * fator;
                        ui.allocate_ui_with_layout(vec2(largura, 0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.set_width(largura);
                            Frame::new().inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                                ui.set_width((largura - 20.).max(16.));
                                if let Some(t) = l.get(k) {
                                    texto(ui, t, tamanho - 0.5, if n == 0 { forte } else { normal }, if n == 0 { c.texto } else { cor });
                                }
                            });
                        });
                    }
                });
                if n + 1 < linhas.len() {
                    let r = r.response.rect;
                    ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), r.bottom()), vec2(r.width(), 1.)), 0, c.linha);
                }
            }
        });
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    fn simples(v: &[Trecho]) -> String {
        v.iter()
            .map(|t| {
                let j = t.jeito;
                let m = [(j.forte, "F"), (j.italico, "I"), (j.codigo, "C"), (j.riscado, "R"), (t.elo.is_some(), "E")].iter().filter(|x| x.0).map(|x| x.1).collect::<String>();
                if m.is_empty() { t.texto.clone() } else { format!("{m}({})", t.texto) }
            })
            .collect()
    }

    #[test]
    fn dentro_da_linha() {
        for (t, certo) in [
            ("um **dois** e *três*", "um F(dois) e I(três)"),
            ("***tudo***", "FI(tudo)"),
            ("**a `b` c**", "F(a )FC(b)F( c)"),
            ("nome_de_variavel e 2 * 3 * 4", "nome_de_variavel e 2 * 3 * 4"),
            ("_assim_ e __assado__", "I(assim) e F(assado)"),
            ("~~velho~~ `x * y`", "R(velho) C(x * y)"),
            (r"\*não\*", "*não*"),
            ("[aqui](https://a.b/c) fim", "E(aqui) fim"),
            ("[ruim](javascript:x)", "ruim"),
            ("veja https://a.b/c.", "veja E(https://a.b/c)."),
            ("(https://a.b)", "(E(https://a.b))"),
            ("a<br>b<kbd>c</kbd> x < y", "a\nbc x < y"),
            ("sem fim **aberto", "sem fim **aberto"),
            ("ação **çã** é", "ação F(çã) é"),
            ("![](https://a/b.png)", "E(imagem)"),
        ] {
            assert_eq!(simples(&trechos(t)), certo, "{t}");
        }
    }

    #[test]
    fn os_blocos() {
        let m = Marcado::ler("# Título #\n\num\ndois\n\n- a\n  segue\n  - b\n- [x] c\n1. d\n\n```rust\nfn x() {}\n\n# não é título\n```\n> cita\n> - e\n\n---\n<!-- some -->\n| a | b |\n|---|:-:|\n| 1 | 2 \\| 3 |\n");
        let v: Vec<String> = m
            .0
            .iter()
            .map(|b| match b {
                Bloco::Titulo(n, t) => format!("T{n} {}", simples(t)),
                Bloco::Paragrafo(t) => format!("P {}", simples(t)),
                Bloco::Item(f, m, t) => format!("I{f} {m:?} {}", simples(t)),
                Bloco::Codigo(n, t) => format!("C {n} {t}"),
                Bloco::Citacao(v) => format!("Q {}", v.len()),
                Bloco::Tabela(v) => format!("B {}x{} {}", v.len(), v[0].len(), simples(&v[1][1])),
                Bloco::Linha => "L".into(),
            })
            .collect();
        assert_eq!(
            v,
            ["T1 Título", "P um\ndois", "I0 Ponto a\nsegue", "I1 Ponto b", "I0 Caixa(true) c", "I0 Numero(\"1.\") d", "C rust fn x() {}\n\n# não é título", "Q 2", "L", "B 2x2 2 | 3"]
        );
    }

    /// Texto torto não pode derrubar o app.
    #[test]
    fn nada_derruba() {
        let pecas = ["*", "**", "_", "`", "```", "[", "](", ")", "<", ">", "|", "-", "\n", " ", "é", "🙂", "#", "\\", "~~", "https://", "<!--", "-->", "1.", "\t", "a"];
        let mut s = 11u64;
        for _ in 0..4000 {
            let mut t = String::new();
            for _ in 0..24 {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                t.push_str(pecas[(s >> 33) as usize % pecas.len()]);
            }
            Marcado::ler(&t);
        }
    }
}
