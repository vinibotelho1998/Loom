//! O terminal em formas prontas. Cada linha é montada uma vez e reaproveitada enquanto não muda:
//! rolar ou mexer numa linha só não refaz as outras.
use base::cor::contraste;
use super::{caixas, cores, letra};
use crate::terminal::{Cor, CoresDoTema, Celula, Estilo, FormatoDoCursor, Terminal, marca};
use egui::{
    Color32, Galley, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui,
    epaint::TextShape,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    sync::Arc,
};

/// O tamanho de cada casa, sempre em pontos físicos inteiros.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Medidas {
    pub larga: f32,
    pub alta: f32,
    pub tamanho: f32,
    pub ppp: f32,
    /// Quanto somar a cada letra, por cara, para fechar na largura da casa.
    folga: [f32; 4],
    avanco: [f32; 4],
    base: f32,
}

impl Default for Medidas {
    fn default() -> Self {
        Self { larga: 8., alta: 16., tamanho: 13., ppp: 1., folga: [0.; 4], avanco: [8.; 4], base: 12. }
    }
}

/// O que a pessoa pediu para a letra.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Jeito {
    pub tamanho: f32,
    pub entrelinha: f32,
    pub espaco: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Cabe {
    /// Tem a largura da casa e entra no texto corrido.
    Corre,
    /// Vai sozinha, com este encolhimento.
    Solta(f32),
}

pub struct Pintor {
    pub medidas: Medidas,
    pub falta: letra::Falta,
    jeito: Jeito,
    tema: CoresDoTema,
    tabela: [Color32; 256],
    cabe: HashMap<(char, u8, bool), Cabe>,
    /// Muda quando as formas prontas deixam de valer.
    epoca: u64,
    sentinela: Option<Arc<Galley>>,
}

#[derive(Default)]
pub struct Desenho {
    fundos: Vec<(u16, u16, Color32)>,
    textos: Vec<(f32, f32, Arc<Galley>)>,
    formas: Mesh,
}

type Chave = (u64, u64, usize, usize, u64);

/// As linhas prontas de um terminal.
#[derive(Default)]
pub struct Folha {
    chave: Option<Chave>,
    linhas: Vec<Rc<Desenho>>,
    guardadas: HashMap<u64, (Rc<Desenho>, u32)>,
    volta: u32,
}

/// As cores de um terminal, que pode ter trocado algumas.
struct Roupa<'a> {
    tabela: &'a [Color32; 256],
    trocadas: Option<&'a Terminal>,
    frente: Color32,
    fundo: Color32,
}

impl Roupa<'_> {
    fn cor(&self, c: Cor, padrao: Color32) -> Color32 {
        match c {
            Cor::Padrao => padrao,
            Cor::Indice(i) => self.trocadas.and_then(|t| t.cor_trocada(i)).map_or(self.tabela[i as usize], cores::cor),
            Cor::Rgb(r, g, b) => Color32::from_rgb(r, g, b),
        }
    }

    /// A cor da letra e a do fundo, quando não é a do terminal.
    fn de(&self, e: &Estilo) -> (Color32, Option<Color32>) {
        // Preto em negrito é como muito prompt pede cinza.
        let frente = if e.frente == Cor::Indice(0) && e.tem(marca::NEGRITO) { Cor::Indice(8) } else { e.frente };
        let (mut frente, mut fundo) = (self.cor(frente, self.frente), (e.fundo != Cor::Padrao).then(|| self.cor(e.fundo, self.fundo)));
        if e.tem(marca::INVERTIDO) {
            let f = fundo.unwrap_or(self.fundo);
            fundo = Some(frente);
            frente = f;
        }
        let atras = fundo.unwrap_or(self.fundo);
        if e.tem(marca::FRACO) {
            frente = base::cor::misturar(frente, atras, 0.42);
        }
        if e.tem(marca::OCULTO) {
            frente = atras;
        }
        (frente, fundo.filter(|f| *f != self.fundo))
    }
}

impl Pintor {
    pub fn novo(tema: CoresDoTema) -> Self {
        Self {
            medidas: Medidas::default(),
            falta: letra::Falta::default(),
            jeito: Jeito::default(),
            tabela: cores::as_256(&tema),
            tema,
            cabe: HashMap::new(),
            epoca: 1,
            sentinela: None,
        }
    }

    pub fn tema(&self) -> &CoresDoTema {
        &self.tema
    }

    pub fn vestir(&mut self, tema: CoresDoTema) {
        if tema != self.tema {
            self.tabela = cores::as_256(&tema);
            self.tema = tema;
            self.epoca += 1;
        }
    }

    /// Depois de trocar a letra, tudo se mede de novo.
    pub fn esquecer(&mut self, falta: letra::Falta) {
        self.falta = falta;
        self.jeito = Jeito::default();
    }

    /// Uma vez por quadro, antes de qualquer terminal.
    pub fn preparar(&mut self, ui: &Ui, jeito: &Jeito) {
        // Quando o egui limpa a folha de letras, esta linha volta diferente e as prontas não servem mais.
        let s = ui.fonts_mut(|f| f.layout_no_wrap("0".into(), letra::cara(false, false, 13.), Color32::WHITE));
        if !self.sentinela.as_ref().is_some_and(|a| Arc::ptr_eq(a, &s)) {
            self.sentinela = Some(s);
            self.epoca += 1;
        }
        let ppp = ui.pixels_per_point();
        if *jeito == self.jeito && ppp == self.medidas.ppp {
            return;
        }
        self.jeito = jeito.clone();
        self.cabe.clear();
        self.epoca += 1;
        let t = jeito.tamanho;
        let avanco = [0, 1, 2, 3].map(|n| ui.fonts_mut(|f| f.glyph_width(&letra::cara(n & 1 == 1, n & 2 == 2, t), '0')));
        let larga = ((avanco[0] + jeito.espaco) * ppp).round().max(3.) / ppp;
        // Pelo tamanho, e não pela altura de cada letra: trocar de letra não muda quantas linhas cabem.
        let alta = (t * (jeito.entrelinha * 1.08).max(1.05) * ppp).round().max(4.) / ppp;
        self.medidas = Medidas { larga, alta, tamanho: t, ppp, folga: avanco.map(|a| larga - a), avanco, base: alta * 0.75 };
        let g = self.texto(ui, vec![("M".into(), 0, Color32::WHITE)], 1.);
        if let Some(l) = g.rows.first().and_then(|r| r.glyphs.first()) {
            self.medidas.base = l.pos.y;
        }
    }

    fn texto(&self, ui: &Ui, trechos: Vec<(String, u8, Color32)>, escala: f32) -> Arc<Galley> {
        let mut job = LayoutJob { break_on_newline: false, ..Default::default() };
        job.wrap.max_width = f32::INFINITY;
        for (t, cara, cor) in trechos {
            let formato = TextFormat {
                font_id: letra::cara(cara & 1 == 1, cara & 2 == 2, self.medidas.tamanho * escala),
                extra_letter_spacing: if escala == 1. { self.medidas.folga[cara as usize] } else { 0. },
                line_height: Some(self.medidas.alta),
                color: cor,
                italics: cara & 2 == 2 && self.falta.italico,
                ..Default::default()
            };
            job.append(&t, 0., formato);
        }
        ui.fonts_mut(|f| f.layout_job(job))
    }

    fn cabe(&mut self, ui: &Ui, c: char, cara: u8, larga: bool) -> Cabe {
        if c.is_ascii() {
            return Cabe::Corre;
        }
        if let Some(v) = self.cabe.get(&(c, cara, larga)) {
            return *v;
        }
        let id = letra::cara(cara & 1 == 1, cara & 2 == 2, self.medidas.tamanho);
        let l = ui.fonts_mut(|f| f.glyph_width(&id, c));
        let espaco = self.medidas.larga * if larga { 2. } else { 1. };
        let v = if !larga && (l - self.medidas.avanco[cara as usize]).abs() < 0.02 {
            Cabe::Corre
        } else {
            Cabe::Solta(if l > espaco * 1.08 { (espaco * 1.08 / l).max(0.4) } else { 1. })
        };
        self.cabe.insert((c, cara, larga), v);
        v
    }

    fn roupa<'a>(&'a self, t: &'a Terminal) -> Roupa<'a> {
        let [frente, fundo, _] = t.cores_proprias();
        Roupa {
            tabela: &self.tabela,
            trocadas: t.tem_cor_trocada().then_some(t),
            frente: cores::cor(frente.unwrap_or(self.tema.frente)),
            fundo: cores::cor(fundo.unwrap_or(self.tema.fundo)),
        }
    }

    pub fn fundo(&self, t: &Terminal) -> Color32 {
        self.roupa(t).fundo
    }

    fn linha(&mut self, ui: &Ui, t: &Terminal, casas: &[Celula], so: Option<Color32>) -> Desenho {
        let m = self.medidas;
        let mut d = Desenho::default();
        let mut trechos: Vec<(String, u8, Color32)> = Vec::new();
        let mut comeco = 0usize;
        let mut vazias = 0usize;
        let mut soltas: Vec<(usize, String, u8, Color32, bool, f32)> = Vec::new();
        let mut curta = [0; 4];
        let px = 1. / m.ppp;
        let traco = (m.tamanho * m.ppp / 14.).round().max(1.) * px;
        let papel = self.fundo(t);
        let fechar = |eu: &Self, trechos: &mut Vec<(String, u8, Color32)>, comeco: usize, d: &mut Desenho| {
            if trechos.iter().any(|t| t.0.bytes().any(|b| b != b' ')) {
                d.textos.push((comeco as f32 * m.larga, 0., eu.texto(ui, std::mem::take(trechos), 1.)));
            }
            trechos.clear();
        };
        for (i, c) in casas.iter().enumerate() {
            let e = &c.estilo;
            let (mut cor, fundo) = self.roupa(t).de(e);
            if let Some(so) = so {
                cor = so;
            } else if let Some(f) = fundo {
                match d.fundos.last_mut() {
                    Some((_, ate, u)) if *ate as usize == i && *u == f => *ate += 1,
                    _ => d.fundos.push((i as u16, i as u16 + 1, f)),
                }
            }
            if e.tem(marca::CAUDA) {
                continue;
            }
            let larga = e.tem(marca::LARGA);
            let r = Rect::from_min_size(pos2(i as f32 * m.larga, 0.), vec2(m.larga * if larga { 2. } else { 1. }, m.alta));
            self.riscos(&mut d.formas, e, r, cor, traco, t, so.is_some());
            let texto = t.grupos().texto(c.letra, &mut curta);
            let mut letras = texto.chars();
            let l = letras.next().unwrap_or(' ');
            let sozinha = letras.next().is_none();
            let vazia = l == ' ' && sozinha;
            if vazia || e.tem(marca::OCULTO) {
                vazias += 1;
                continue;
            }
            // Letra que quase some no fundo: vale a que se lê. Quem pediu as duas cores exatas manda,
            // e o fraco é fraco de propósito.
            let exata = |x: Cor| matches!(x, Cor::Rgb(..));
            let duvida = match fundo {
                Some(f) => (!(exata(e.frente) && exata(e.fundo)) && e.frente != e.fundo).then_some((f, 3.)),
                // Branco puro num tema claro, de um programa que contava com fundo escuro.
                None => exata(e.frente).then_some((papel, 1.7)),
            };
            if so.is_none()
                && let Some((f, menor)) = duvida
                && !e.tem(marca::FRACO)
                && !caixas::e_nossa(l)
                && contraste(cor, f) < menor
            {
                let (a, b) = (cores::cor(self.tema.frente), cores::cor(self.tema.fundo));
                cor = if contraste(a, f) > contraste(b, f) { a } else { b };
            }
            // Poucas casas em branco seguem no mesmo texto; muitas começam outro.
            if vazias > 3 {
                fechar(self, &mut trechos, comeco, &mut d);
            }
            if sozinha && caixas::e_nossa(l) {
                vazias += 1;
                if vazias > 3 {
                    fechar(self, &mut trechos, comeco, &mut d);
                }
                caixas::desenhar(&mut d.formas, l, r, m.ppp, cor);
                continue;
            }
            let cara = e.tem(marca::NEGRITO) as u8 + 2 * e.tem(marca::ITALICO) as u8;
            let cabe = if sozinha { self.cabe(ui, l, cara, larga) } else { Cabe::Solta(1.) };
            match cabe {
                Cabe::Corre => {
                    if trechos.is_empty() {
                        comeco = i;
                    } else if vazias > 0
                        && let Some(u) = trechos.last_mut()
                    {
                        u.0.extend(std::iter::repeat_n(' ', vazias));
                    }
                    match trechos.last_mut() {
                        Some(u) if u.1 == cara && u.2 == cor => u.0.push(l),
                        _ => trechos.push((l.into(), cara, cor)),
                    }
                    vazias = 0;
                }
                Cabe::Solta(escala) => {
                    soltas.push((i, texto.to_owned(), cara, cor, larga, escala));
                    vazias += 1 + larga as usize;
                }
            }
        }
        fechar(self, &mut trechos, comeco, &mut d);
        for (i, texto, cara, cor, larga, escala) in soltas {
            let espaco = m.larga * if larga { 2. } else { 1. };
            let mut g = self.texto(ui, vec![(texto.clone(), cara, cor)], escala);
            // Os grupos só se medem depois de montados.
            let sobra = g.size().x - if escala == 1. { m.folga[cara as usize] } else { 0. };
            if escala == 1. && sobra > espaco * 1.1 {
                g = self.texto(ui, vec![(texto, cara, cor)], espaco / sobra);
            }
            let x = i as f32 * m.larga + ((espaco - g.size().x) / 2. * m.ppp).round() / m.ppp;
            d.textos.push((x, 0., g));
        }
        d
    }

    /// Sublinhado, risco e linha por cima.
    fn riscos(&self, malha: &mut Mesh, e: &Estilo, r: Rect, cor: Color32, traco: f32, t: &Terminal, so: bool) {
        let tipo = e.sublinhado();
        if tipo == 0 && !e.tem(marca::RISCADO | marca::SOBRELINHA) {
            return;
        }
        let px = 1. / self.medidas.ppp;
        let fio = |malha: &mut Mesh, y: f32, cor: Color32| malha.add_colored_rect(Rect::from_min_size(pos2(r.left(), (y / px).round() * px), vec2(r.width(), traco)), cor);
        let base = r.top() + self.medidas.base;
        let y = (base + (self.medidas.tamanho * 0.14).max(2. * px)).min(r.bottom() - traco);
        if tipo > 0 {
            let cor = if so { cor } else { self.roupa(t).cor(e.risco, cor) };
            let y = (y / px).round() * px;
            match tipo {
                2 => {
                    let baixo = (y + traco).min(r.bottom() - traco);
                    fio(malha, baixo - 2. * traco, cor);
                    fio(malha, baixo, cor);
                }
                3 => {
                    // Onda: um período por casa, então ela emenda na vizinha.
                    let passos = (r.width() / px).round() as i32;
                    let alto = (traco * 1.2).max(px);
                    for i in 0..passos {
                        let x = r.left() + i as f32 * px;
                        let f = (i as f32 + 0.5) / passos as f32 * std::f32::consts::TAU * (r.width() / self.medidas.larga).round();
                        let yy = (y - traco * 0.5 + f.sin() * alto).min(r.bottom() - traco);
                        malha.add_colored_rect(Rect::from_min_size(pos2(x, yy), vec2(px, traco * 1.15)), cor);
                    }
                }
                4 | 5 => {
                    let (cheio, vao) = if tipo == 4 { (traco, traco) } else { ((r.width() / 3.).max(2. * px), (r.width() / 6.).max(px)) };
                    let mut x = r.left();
                    while x < r.right() - px * 0.5 {
                        malha.add_colored_rect(Rect::from_min_max(pos2(x, y), pos2((x + cheio).min(r.right()), y + traco)), cor);
                        x += cheio + vao;
                    }
                }
                _ => fio(malha, y, cor),
            }
        }
        if e.tem(marca::RISCADO) {
            fio(malha, base - self.medidas.tamanho * 0.28, cor);
        }
        if e.tem(marca::SOBRELINHA) {
            fio(malha, r.top(), cor);
        }
    }

    /// Deixa prontas as linhas de `topo` em diante.
    pub fn montar(&mut self, ui: &Ui, t: &mut Terminal, folha: &mut Folha, topo: u64, quantas: usize) {
        let chave = (t.geracao(), topo, quantas, t.cols(), self.epoca);
        if folha.chave == Some(chave) {
            return;
        }
        if folha.chave.is_some_and(|c| c.4 != self.epoca) {
            folha.guardadas.clear();
        }
        folha.chave = Some(chave);
        folha.volta += 1;
        folha.linhas.clear();
        let mut casas = Vec::with_capacity(t.cols());
        for n in topo..(topo + quantas as u64).min(t.fim()) {
            t.linha(n, &mut casas);
            let fim = casas.iter().rposition(|c| c.letra != ' ' as u32 || c.estilo.fundo != Cor::Padrao || c.estilo.marcas & !marca::VAZIA != 0).map_or(0, |i| i + 1);
            let mut h = DefaultHasher::new();
            casas[..fim].hash(&mut h);
            if t.tem_cor_trocada() {
                t.geracao().hash(&mut h);
            }
            t.cores_proprias().hash(&mut h);
            let h = h.finish();
            let d = match folha.guardadas.get_mut(&h) {
                Some((d, visto)) => {
                    *visto = folha.volta;
                    d.clone()
                }
                None => {
                    let d = Rc::new(self.linha(ui, t, &casas[..fim], None));
                    folha.guardadas.insert(h, (d.clone(), folha.volta));
                    d
                }
            };
            folha.linhas.push(d);
        }
        if folha.guardadas.len() > 600 + 4 * quantas {
            let volta = folha.volta;
            folha.guardadas.retain(|_, (_, v)| volta - *v < 60);
            if folha.guardadas.len() > 4000 {
                folha.guardadas.clear();
            }
        }
    }

    /// Os fundos das casas.
    pub fn pintar_fundos(&self, p: &Painter, folha: &Folha, canto: Pos2) {
        let m = self.medidas;
        let mut malha = Mesh::default();
        for (i, d) in folha.linhas.iter().enumerate() {
            let y = canto.y + i as f32 * m.alta;
            for (de, ate, cor) in &d.fundos {
                malha.add_colored_rect(Rect::from_min_max(pos2(canto.x + *de as f32 * m.larga, y), pos2(canto.x + *ate as f32 * m.larga, y + m.alta)), *cor);
            }
        }
        if !malha.is_empty() {
            p.add(Shape::mesh(malha));
        }
    }

    pub fn pintar_letras(&self, p: &Painter, folha: &Folha, canto: Pos2) {
        let m = self.medidas;
        let mut malha = Mesh::default();
        let mut textos = Vec::new();
        for (i, d) in folha.linhas.iter().enumerate() {
            let o = canto + vec2(0., i as f32 * m.alta);
            por(&mut malha, &d.formas, o);
            textos.extend(d.textos.iter().map(|(x, y, g)| Shape::Text(TextShape::new(o + vec2(*x, *y), g.clone(), Color32::PLACEHOLDER))));
        }
        if !malha.is_empty() {
            p.add(Shape::mesh(malha));
        }
        p.extend(textos);
    }

    /// O cursor. Sem foco fica só o contorno.
    pub fn pintar_cursor(&mut self, ui: &Ui, p: &Painter, t: &mut Terminal, onde: Pos2, formato: FormatoDoCursor, foco: bool) {
        let m = self.medidas;
        let px = 1. / m.ppp;
        let c = *t.cursor();
        let cor = cores::cor(t.cores_proprias()[2].unwrap_or(self.tema.cursor));
        let mut casas = Vec::new();
        t.linha(t.topo_da_tela() + c.lin as u64, &mut casas);
        let larga = casas.get(c.col).is_some_and(|x| x.estilo.tem(marca::LARGA));
        let r = Rect::from_min_size(onde, vec2(m.larga * if larga { 2. } else { 1. }, m.alta));
        if !foco {
            p.rect_stroke(r, 0., Stroke::new(px.max(1.), cor.gamma_multiply(0.75)), StrokeKind::Inside);
            return;
        }
        let fino = (m.tamanho / 9. * m.ppp).round().max(1.) * px;
        match formato {
            FormatoDoCursor::Sublinhado => {
                p.add(cheio(Rect::from_min_max(pos2(r.left(), r.bottom() - fino), r.max), cor));
            }
            FormatoDoCursor::Barra | FormatoDoCursor::DaPessoa => {
                p.add(cheio(Rect::from_min_size(r.min, vec2(fino, r.height())), cor));
            }
            FormatoDoCursor::Bloco => {
                p.add(cheio(r, cor));
                if let Some(casa) = casas.get(c.col..(c.col + 1 + larga as usize).min(casas.len())) {
                    let frente = if contraste(cor, self.fundo(t)) > 1.6 { self.fundo(t) } else { cores::cor(self.tema.frente) };
                    let d = self.linha(ui, t, casa, Some(frente));
                    let mut malha = Mesh::default();
                    por(&mut malha, &d.formas, r.min);
                    p.add(Shape::mesh(malha));
                    for (x, y, g) in d.textos {
                        p.add(Shape::Text(TextShape::new(r.min + vec2(x, y), g, Color32::PLACEHOLDER)));
                    }
                }
            }
        }
    }
}

/// Um retângulo de borda seca.
pub fn cheio(r: Rect, cor: Color32) -> Shape {
    let mut m = Mesh::default();
    m.add_colored_rect(r, cor);
    Shape::mesh(m)
}

fn por(em: &mut Mesh, m: &Mesh, o: Pos2) {
    if m.is_empty() {
        return;
    }
    let n = em.vertices.len() as u32;
    em.vertices.extend(m.vertices.iter().map(|v| {
        let mut v = *v;
        v.pos += o.to_vec2();
        v
    }));
    em.indices.extend(m.indices.iter().map(|i| i + n));
}
