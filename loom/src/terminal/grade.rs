//! A grade do terminal: a tela, a outra tela dos programas de tela cheia, e o que já rolou.
use super::{
    celula::{Celula, Estilo, Grupos, Guardada, Linha, Sinal, cauda, marca},
    leitor::Leitor,
};
use std::{
    collections::{HashMap, VecDeque},
    time::Instant,
};
use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Rato {
    #[default]
    Nada,
    /// Só quando aperta, sem soltar nem modificadores.
    Antigo,
    Clique,
    Arraste,
    Tudo,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum FormatoDoCursor {
    /// O que a pessoa escolheu nos ajustes.
    #[default]
    DaPessoa,
    Bloco,
    Sublinhado,
    Barra,
}

/// O que o programa ligou ou desligou.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Modos {
    pub setas_de_aplicacao: bool,
    pub teclado_de_aplicacao: bool,
    pub quebra: bool,
    pub origem: bool,
    pub insere: bool,
    /// A quebra de linha também volta ao começo.
    pub linha_nova: bool,
    pub cursor_visivel: bool,
    pub cursor_pisca: Option<bool>,
    pub cursor: FormatoDoCursor,
    pub rato: Rato,
    pub rato_sgr: bool,
    pub rato_em_pontos: bool,
    pub avisa_foco: bool,
    pub cola_marcada: bool,
    pub rolagem_vira_seta: bool,
    pub avisa_tema: bool,
    /// modifyOtherKeys do xterm.
    pub outras_teclas: u8,
}

impl Default for Modos {
    fn default() -> Self {
        Self {
            setas_de_aplicacao: false,
            teclado_de_aplicacao: false,
            quebra: true,
            origem: false,
            insere: false,
            linha_nova: false,
            cursor_visivel: true,
            cursor_pisca: None,
            cursor: FormatoDoCursor::DaPessoa,
            rato: Rato::Nada,
            rato_sgr: false,
            rato_em_pontos: false,
            avisa_foco: false,
            cola_marcada: false,
            rolagem_vira_seta: true,
            avisa_tema: false,
            outras_teclas: 0,
        }
    }
}

/// As cores da janela, para responder a quem pergunta.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct CoresDoTema {
    pub frente: (u8, u8, u8),
    pub fundo: (u8, u8, u8),
    pub cursor: (u8, u8, u8),
    pub basicas: [(u8, u8, u8); 16],
    pub escuro: bool,
}

impl Default for CoresDoTema {
    fn default() -> Self {
        Self { frente: (230, 230, 235), fundo: (18, 17, 24), cursor: (230, 230, 235), basicas: [(128, 128, 128); 16], escuro: true }
    }
}

/// O que o programa pediu para o mundo de fora.
#[derive(Clone, PartialEq, Debug)]
pub enum Aviso {
    Titulo(String),
    Pasta(String),
    Sino,
    Copiar(String),
    Notificar(String, String),
    /// Andamento de 0 a 100. Nada quando acabou, e verdade no erro.
    Progresso(Option<(u8, bool)>),
    /// Um comando do shell terminou, com o código dele.
    Comando(Option<i32>),
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Cursor {
    pub col: usize,
    pub lin: usize,
    pub estilo: Estilo,
    /// Escreveu na última coluna: a próxima letra desce antes.
    pub no_fim: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Salvo {
    pub cursor: Cursor,
    pub origem: bool,
    pub linhas: [bool; 2],
    pub qual: usize,
}

#[derive(Clone)]
pub(super) struct Quadro {
    pub linhas: Vec<Linha>,
    pub cursor: Cursor,
    pub salvo: Salvo,
    /// O protocolo de teclado do kitty, uma camada por programa.
    pub kitty: Vec<u8>,
    /// A região que rola, guardada enquanto a outra tela está à vista.
    pub regiao: (usize, usize),
}

impl Quadro {
    fn novo(cols: usize, rows: usize) -> Self {
        Self { linhas: (0..rows).map(|_| Linha::nova(cols, Estilo::default())).collect(), cursor: Cursor::default(), salvo: Salvo::default(), kitty: Vec::new(), regiao: (0, rows) }
    }
}

pub struct Terminal {
    pub(super) cols: usize,
    pub(super) rows: usize,
    /// A tela de sempre e a dos programas de tela cheia.
    pub(super) quadros: [Quadro; 2],
    pub(super) na_outra: bool,
    pub(super) historia: VecDeque<Guardada>,
    teto: usize,
    /// Quantas linhas já saíram pelo começo da história. Dá um número fixo a cada linha.
    pub(super) perdidas: u64,
    pub(super) grupos: Grupos,
    pub(super) modos: Modos,
    pub(super) topo: usize,
    /// Uma depois da última linha da região que rola.
    pub(super) base: usize,
    pub(super) paradas: Vec<bool>,
    /// Desenho de linhas ligado em cada um dos dois conjuntos de letras, e qual está em uso.
    pub(super) de_linhas: [bool; 2],
    pub(super) conjunto: usize,
    pub(super) elos: Vec<String>,
    pub(super) numeros_dos_elos: HashMap<String, u16>,
    pub(super) paleta: HashMap<u8, (u8, u8, u8)>,
    pub(super) proprias: [Option<(u8, u8, u8)>; 3],
    pub(super) tema: CoresDoTema,
    pub(super) titulo: String,
    pub(super) titulos: Vec<String>,
    pub(super) pasta: String,
    /// O programa pediu para não desenhar até ele terminar o quadro.
    pub(super) segurando: Option<Instant>,
    pub(super) respostas: Vec<u8>,
    pub(super) avisos: Vec<Aviso>,
    pub(super) ultima_letra: Option<char>,
    /// Linha do último prompt, para marcar como o comando terminou.
    pub(super) ultimo_prompt: Option<u64>,
    /// Muda quando a largura muda ou a história some: posições antigas deixam de valer.
    geracao: u64,
    /// Falso quando quem está do outro lado redesenha a tela sozinho ao mudar de tamanho.
    refaz: bool,
    leitor: Option<Leitor>,
}

impl Terminal {
    pub fn novo(cols: usize, rows: usize, teto: usize) -> Self {
        let (cols, rows) = (cols.clamp(2, 2000), rows.clamp(1, 1000));
        Self {
            cols,
            rows,
            quadros: [Quadro::novo(cols, rows), Quadro::novo(cols, rows)],
            na_outra: false,
            historia: VecDeque::new(),
            teto,
            perdidas: 0,
            grupos: Grupos::default(),
            modos: Modos::default(),
            topo: 0,
            base: rows,
            paradas: paradas(cols),
            de_linhas: [false; 2],
            conjunto: 0,
            elos: Vec::new(),
            numeros_dos_elos: HashMap::new(),
            paleta: HashMap::new(),
            proprias: [None; 3],
            tema: CoresDoTema::default(),
            titulo: String::new(),
            titulos: Vec::new(),
            pasta: String::new(),
            segurando: None,
            respostas: Vec::new(),
            avisos: Vec::new(),
            ultima_letra: None,
            ultimo_prompt: None,
            geracao: 0,
            refaz: true,
            leitor: Some(Leitor::default()),
        }
    }

    /// O console do Windows redesenha a tela inteira quando ela muda de tamanho. Refazer as
    /// quebras aqui também duplicaria as linhas.
    pub fn deixar_a_tela(&mut self) {
        self.refaz = false;
    }

    pub fn alimentar(&mut self, b: &[u8]) {
        let mut leitor = self.leitor.take().unwrap_or_default();
        leitor.alimentar(b, self);
        self.leitor = Some(leitor);
        // Quem pinta só refaz as linhas quando este número anda.
        self.geracao += 1;
    }

    // ---- o que a janela e o núcleo perguntam ----

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn modos(&self) -> &Modos {
        &self.modos
    }

    pub fn na_outra_tela(&self) -> bool {
        self.na_outra
    }

    pub fn titulo(&self) -> &str {
        &self.titulo
    }

    pub fn pasta(&self) -> &str {
        &self.pasta
    }

    pub fn cursor(&self) -> &Cursor {
        &self.quadro().cursor
    }

    pub fn geracao(&self) -> u64 {
        self.geracao
    }

    /// As camadas do protocolo do kitty que valem agora.
    pub fn kitty(&self) -> u8 {
        self.quadro().kitty.last().copied().unwrap_or(0)
    }

    pub fn grupos(&self) -> &Grupos {
        &self.grupos
    }

    pub fn elo(&self, n: u16) -> Option<&str> {
        self.elos.get((n as usize).checked_sub(1)?).map(String::as_str)
    }

    /// Uma cor que o programa trocou: as 256 e depois frente, fundo e cursor.
    pub fn cor_trocada(&self, n: u8) -> Option<(u8, u8, u8)> {
        self.paleta.get(&n).copied()
    }

    pub fn tem_cor_trocada(&self) -> bool {
        !self.paleta.is_empty()
    }

    pub fn cores_proprias(&self) -> [Option<(u8, u8, u8)>; 3] {
        self.proprias
    }

    /// Há quanto tempo o programa pediu para esperar o quadro ficar pronto.
    pub fn segurando(&self) -> Option<Instant> {
        self.segurando
    }

    pub fn respostas(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.respostas)
    }

    pub fn avisos(&mut self) -> Vec<Aviso> {
        std::mem::take(&mut self.avisos)
    }

    pub fn vestir(&mut self, tema: CoresDoTema) {
        if self.modos.avisa_tema && tema.escuro != self.tema.escuro {
            self.responder(if tema.escuro { "\x1b[?997;1n" } else { "\x1b[?997;2n" });
        }
        self.tema = tema;
    }

    pub fn guardar_ate(&mut self, teto: usize) {
        self.teto = teto;
        self.podar();
    }

    // ---- as linhas, por um número que não muda enquanto elas existem ----

    /// Quantas linhas existem acima da tela. Um programa de tela cheia não tem nenhuma.
    pub fn acima(&self) -> usize {
        if self.na_outra { 0 } else { self.historia.len() }
    }

    /// O número da primeira linha que ainda existe.
    pub fn primeira(&self) -> u64 {
        if self.na_outra { self.perdidas + self.historia.len() as u64 } else { self.perdidas }
    }

    /// Uma depois da última.
    pub fn fim(&self) -> u64 {
        self.perdidas + (self.historia.len() + self.rows) as u64
    }

    /// O número da linha de cima da tela.
    pub fn topo_da_tela(&self) -> u64 {
        self.perdidas + self.historia.len() as u64
    }

    /// Copia uma linha, completa até a largura. Diz se ela continua na de baixo e o sinal dela.
    pub fn linha(&mut self, n: u64, em: &mut Vec<Celula>) -> (bool, Sinal) {
        em.clear();
        let i = n.wrapping_sub(self.perdidas) as usize;
        let volta = if let Some(g) = self.historia.get(i) {
            g.casas(&mut self.grupos, em);
            (g.segue, g.sinal)
        } else if let Some(l) = self.quadros[self.na_outra as usize].linhas.get(i.wrapping_sub(self.historia.len())) {
            em.extend_from_slice(&l.casas);
            (l.segue, l.sinal)
        } else {
            (false, Sinal::Nenhum)
        };
        em.resize(self.cols, Celula::default());
        volta
    }

    pub fn sinal(&self, n: u64) -> Sinal {
        let i = n.wrapping_sub(self.perdidas) as usize;
        match self.historia.get(i) {
            Some(g) => g.sinal,
            None => self.quadro().linhas.get(i.wrapping_sub(self.historia.len())).map_or(Sinal::Nenhum, |l| l.sinal),
        }
    }

    /// O texto de uma linha, com o número da casa em que cada letra começa.
    pub fn texto_da_linha(&mut self, n: u64) -> (String, Vec<u16>, bool) {
        let mut casas = Vec::new();
        let (segue, _) = self.linha(n, &mut casas);
        let mut t = String::new();
        let mut onde = Vec::new();
        for (i, c) in casas.iter().enumerate() {
            if c.estilo.tem(marca::CAUDA) {
                continue;
            }
            let antes = t.len();
            self.grupos.juntar(c.letra, &mut t);
            onde.resize(onde.len() + t.len() - antes, i as u16);
        }
        if !segue {
            let fim = casas.iter().rposition(|c| !c.e_vazia()).map_or(0, |i| i + 1);
            let corte = onde.iter().position(|o| *o as usize >= fim).unwrap_or(t.len());
            t.truncate(corte);
            onde.truncate(corte);
        }
        (t, onde, segue)
    }

    pub fn peso(&self) -> usize {
        self.historia.iter().map(Guardada::peso).sum::<usize>() + self.quadros.len() * self.rows * self.cols * size_of::<Celula>()
    }

    // ---- por dentro ----

    pub(super) fn quadro(&self) -> &Quadro {
        &self.quadros[self.na_outra as usize]
    }

    pub(super) fn quadro_mut(&mut self) -> &mut Quadro {
        &mut self.quadros[self.na_outra as usize]
    }

    pub(super) fn responder(&mut self, t: &str) {
        // Quem só pergunta e nunca lê não enche a memória.
        if self.respostas.len() < 1 << 20 {
            self.respostas.extend_from_slice(t.as_bytes());
        }
    }

    pub(super) fn avisar(&mut self, a: Aviso) {
        if self.avisos.len() < 256 {
            self.avisos.push(a);
        }
    }

    fn podar(&mut self) {
        while self.historia.len() > self.teto {
            self.historia.pop_front();
            self.perdidas += 1;
        }
    }

    pub(super) fn guardar(&mut self, g: Guardada) {
        self.historia.push_back(g);
        if self.historia.len() > self.teto {
            self.historia.pop_front();
            self.perdidas += 1;
        }
    }

    pub(super) fn esquecer_historia(&mut self) {
        self.perdidas += self.historia.len() as u64;
        self.historia.clear();
        self.geracao += 1;
    }

    /// As linhas entre `de` e `ate` sobem. O que sai pelo topo da tela vira história.
    pub(super) fn subir(&mut self, de: usize, ate: usize, n: usize) {
        let n = n.min(ate.saturating_sub(de));
        if n == 0 {
            return;
        }
        if de == 0 && !self.na_outra {
            for i in 0..n {
                let g = Guardada::de(&self.quadros[0].linhas[i], &self.grupos);
                self.guardar(g);
            }
        }
        let q = self.quadro_mut();
        let estilo = q.cursor.estilo;
        q.linhas[de..ate].rotate_left(n);
        q.linhas[ate - n..ate].iter_mut().for_each(|l| l.limpar(estilo));
    }

    pub(super) fn descer(&mut self, de: usize, ate: usize, n: usize) {
        let n = n.min(ate.saturating_sub(de));
        let q = self.quadro_mut();
        let estilo = q.cursor.estilo;
        q.linhas[de..ate].rotate_right(n);
        q.linhas[de..de + n].iter_mut().for_each(|l| l.limpar(estilo));
    }

    pub(super) fn linha_de_baixo(&mut self) {
        let (topo, base, rows) = (self.topo, self.base, self.rows);
        let c = &mut self.quadro_mut().cursor;
        c.no_fim = false;
        if c.lin + 1 == base {
            self.subir(topo, base, 1);
        } else if c.lin + 1 < rows {
            c.lin += 1;
        }
    }

    /// Apaga a metade que sobra de uma letra larga cortada por uma escrita entre `de` e `ate`.
    pub(super) fn acertar_largas(l: &mut Linha, de: usize, ate: usize) {
        if de > 0 && l.casas.get(de).is_some_and(|c| c.estilo.tem(marca::CAUDA)) {
            l.casas[de - 1] = Celula::vazia(l.casas[de - 1].estilo);
        }
        if ate > 0 && l.casas.get(ate).is_some_and(|c| c.estilo.tem(marca::CAUDA)) {
            l.casas[ate] = Celula::vazia(l.casas[ate].estilo);
        }
    }

    /// Abre `n` casas em `col`. O que passa da última coluna se perde.
    pub(super) fn empurrar(l: &mut Linha, col: usize, n: usize, vazia: Celula) {
        // Empurrar pelo meio de uma letra larga estraga as duas metades dela.
        if col > 0 && l.casas[col].estilo.tem(marca::CAUDA) {
            l.casas[col - 1] = Celula::vazia(l.casas[col - 1].estilo);
            l.casas[col] = Celula::vazia(l.casas[col].estilo);
        }
        let n = n.min(l.casas.len() - col);
        l.casas[col..].rotate_right(n);
        l.casas[col..col + n].fill(vazia);
        if let Some(c) = l.casas.last_mut()
            && c.estilo.tem(marca::LARGA)
        {
            *c = Celula::vazia(c.estilo);
        }
    }

    pub(super) fn apagar(&mut self, lin: usize, de: usize, ate: usize) {
        let ate = ate.min(self.cols);
        let q = self.quadro_mut();
        let vazia = Celula::vazia(q.cursor.estilo);
        let l = &mut q.linhas[lin];
        if de < ate {
            Self::acertar_largas(l, de, ate);
            l.casas[de..ate].fill(vazia);
        }
        if ate == l.casas.len() {
            l.segue = false;
        }
    }

    fn descer_se_no_fim(&mut self) {
        if self.quadro().cursor.no_fim && self.modos.quebra {
            let q = self.quadro_mut();
            let lin = q.cursor.lin;
            q.linhas[lin].segue = true;
            q.cursor.col = 0;
            self.linha_de_baixo();
        }
        self.quadro_mut().cursor.no_fim = false;
    }

    /// Texto comum. As letras simples vão em bloco, que é o caso de quase tudo.
    pub(super) fn escrever(&mut self, t: &str) {
        let mut b = t.as_bytes();
        while !b.is_empty() {
            let simples = b.iter().position(|x| *x >= 0x80).unwrap_or(b.len());
            if simples > 0 && !self.de_linhas[self.conjunto] && !self.modos.insere {
                self.bloco(&b[..simples]);
                b = &b[simples..];
                continue;
            }
            // Seguro: `b` sempre começa no limite de uma letra.
            let resto = unsafe { std::str::from_utf8_unchecked(b) };
            let Some(l) = resto.chars().next() else { break };
            self.letra(l);
            b = &b[l.len_utf8()..];
        }
    }

    fn bloco(&mut self, mut b: &[u8]) {
        let cols = self.cols;
        self.ultima_letra = b.last().map(|x| *x as char);
        while !b.is_empty() {
            self.descer_se_no_fim();
            let q = self.quadro_mut();
            let Cursor { col, lin, estilo, .. } = q.cursor;
            let n = b.len().min(cols - col);
            let l = &mut q.linhas[lin];
            Self::acertar_largas(l, col, col + n);
            for (casa, x) in l.casas[col..col + n].iter_mut().zip(b) {
                *casa = Celula { letra: *x as u32, estilo };
            }
            b = &b[n..];
            if col + n == cols {
                q.cursor.col = cols - 1;
                q.cursor.no_fim = true;
                l.segue = false;
            } else {
                q.cursor.col = col + n;
            }
        }
    }

    pub(super) fn letra(&mut self, l: char) {
        let l = if self.de_linhas[self.conjunto] { de_linha(l) } else { l };
        let Some(largura) = l.width() else { return };
        if self.junta_na_anterior(l, largura) {
            return;
        }
        if largura == 0 {
            return;
        }
        self.ultima_letra = Some(l);
        let cols = self.cols;
        self.descer_se_no_fim();
        if largura == 2 && self.quadro().cursor.col + 1 == cols {
            // Não cabe a letra larga: a casa que sobra fica vazia e ela desce inteira.
            if !self.modos.quebra {
                return;
            }
            let lin = self.quadro().cursor.lin;
            self.apagar(lin, cols - 1, cols);
            let q = self.quadro_mut();
            q.linhas[lin].segue = true;
            q.cursor.col = 0;
            self.linha_de_baixo();
        }
        let insere = self.modos.insere;
        let q = self.quadro_mut();
        let Cursor { col, lin, mut estilo, .. } = q.cursor;
        let linha = &mut q.linhas[lin];
        if insere {
            Self::empurrar(linha, col, largura, Celula::vazia(estilo));
        }
        Self::acertar_largas(linha, col, col + largura);
        if largura == 2 {
            estilo.marcas |= marca::LARGA;
            linha.casas[col] = Celula::nova(l, estilo);
            linha.casas[col + 1] = cauda(estilo);
        } else {
            linha.casas[col] = Celula::nova(l, estilo);
        }
        if col + largura >= cols {
            q.cursor.col = cols - 1;
            q.cursor.no_fim = true;
            linha.segue = false;
        } else {
            q.cursor.col = col + largura;
        }
    }

    /// Acento combinado, emoji composto, bandeira: a letra entra na casa da anterior.
    fn junta_na_anterior(&mut self, l: char, largura: usize) -> bool {
        let tom = ('\u{1F3FB}'..='\u{1F3FF}').contains(&l);
        let regiao = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
        if largura > 0 && !tom && !regiao(l) && l < '\u{2000}' {
            return false;
        }
        let q = &self.quadros[self.na_outra as usize];
        let Cursor { col, lin, no_fim, .. } = q.cursor;
        let Some(mut de) = (if no_fim { Some(col) } else { col.checked_sub(1) }) else { return false };
        let casas = &q.linhas[lin].casas;
        if casas[de].estilo.tem(marca::CAUDA) && de > 0 {
            de -= 1;
        }
        let antes = casas[de];
        if antes.e_vazia() {
            return false;
        }
        let mut t = String::new();
        self.grupos.juntar(antes.letra, &mut t);
        let ultima = t.chars().next_back().unwrap_or(' ');
        let junta = largura == 0 || ultima == '\u{200D}' || (tom && antes.estilo.tem(marca::LARGA)) || (regiao(l) && t.chars().count() == 1 && regiao(ultima));
        if !junta {
            return false;
        }
        t.push(l);
        let Some(numero) = self.grupos.numero(&t) else { return true };
        // O seletor de emoji transforma um sinal estreito num desenho de duas casas.
        let alarga = (l == '\u{FE0F}' && emoji(ultima) || regiao(l)) && !antes.estilo.tem(marca::LARGA) && de + 1 < self.cols;
        let cols = self.cols;
        let q = self.quadro_mut();
        let linha = &mut q.linhas[lin];
        linha.casas[de].letra = numero;
        if alarga {
            linha.casas[de].estilo.marcas |= marca::LARGA;
            let e = linha.casas[de].estilo;
            Self::acertar_largas(linha, de + 1, de + 2);
            linha.casas[de + 1] = cauda(e);
            if q.cursor.col == de + 1 && !no_fim {
                if de + 2 >= cols {
                    q.cursor.no_fim = true;
                } else {
                    q.cursor.col += 1;
                }
            }
        }
        true
    }

    // ---- mudar de tamanho ----

    pub fn medida(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.clamp(2, 2000), rows.clamp(1, 1000));
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        if self.refaz {
            self.refazer(cols, rows);
        } else {
            if cols != self.cols {
                self.requebrar(cols, usize::MAX, (usize::MAX, 0));
            }
            for l in Self::esticar(&mut self.quadros[0], cols, rows) {
                let g = Guardada::de(&l, &self.grupos);
                self.historia.push_back(g);
            }
            self.ultimo_prompt = None;
        }
        // A tela dos programas de tela cheia não rola: some por cima só o que o cursor exige.
        Self::esticar(&mut self.quadros[1], cols, rows);
        for q in &mut self.quadros {
            q.regiao = (0, rows);
            for c in [&mut q.cursor, &mut q.salvo.cursor] {
                c.col = c.col.min(cols - 1);
                c.lin = c.lin.min(rows - 1);
                c.no_fim = false;
            }
        }
        if cols != self.cols {
            let mut p = paradas(cols);
            let n = cols.min(self.cols);
            p[..n].copy_from_slice(&self.paradas[..n]);
            self.paradas = p;
        }
        self.geracao += 1;
        (self.cols, self.rows) = (cols, rows);
        (self.topo, self.base) = (0, rows);
        self.podar();
    }

    /// Muda o tamanho sem mexer no texto. Devolve as linhas que saíram por cima.
    fn esticar(q: &mut Quadro, cols: usize, rows: usize) -> Vec<Linha> {
        let saem = if rows < q.linhas.len() { (q.cursor.lin + 1).saturating_sub(rows) } else { 0 };
        let saiu: Vec<Linha> = q.linhas.drain(..saem).collect();
        q.cursor.lin -= saem;
        for l in &mut q.linhas {
            if cols < l.casas.len() {
                Self::acertar_largas(l, l.casas.len(), cols);
            }
            l.casas.resize(cols, Celula::default());
        }
        q.linhas.resize_with(rows, || Linha::nova(cols, Estilo::default()));
        saiu
    }

    /// Refaz as quebras da história e da tela de sempre na largura nova, com o cursor no mesmo texto.
    fn refazer(&mut self, cols: usize, rows: usize) {
        let q = &self.quadros[0];
        let usadas = q.linhas.iter().rposition(|l| !l.em_branco()).map_or(0, |i| i + 1).max(q.cursor.lin + 1);
        let sobram = self.rows - usadas;
        let topo_antes = self.historia.len();
        let cursor_antes = topo_antes + q.cursor.lin;
        let coluna = q.cursor.col + q.cursor.no_fim as usize;
        for i in 0..usadas {
            // O cursor pode estar depois do texto: as casas até ele contam.
            let l = &self.quadros[0].linhas[i];
            let g = if topo_antes + i == cursor_antes {
                Guardada::das_casas(&l.casas[..l.cheias().max(coluna.min(l.casas.len()))], l.segue, l.sinal, &self.grupos)
            } else {
                Guardada::de(l, &self.grupos)
            };
            self.historia.push_back(g);
        }
        let mut cursor = (cursor_antes, coluna);
        let mut topo = topo_antes;
        if cols != self.cols {
            (topo, cursor) = self.requebrar(cols, topo_antes, cursor);
        }
        // Tela cheia continua presa embaixo; tela com espaço continua presa em cima.
        let total = self.historia.len();
        let mut de = if sobram == 0 { total.saturating_sub(rows) } else { topo.max(total.saturating_sub(rows)) };
        de = de.min(cursor.0);
        if cursor.0 >= de + rows {
            de = cursor.0 + 1 - rows;
        }
        let mut linhas = Vec::with_capacity(rows);
        for g in self.historia.split_off(de).iter().take(rows) {
            let mut casas = Vec::with_capacity(cols);
            g.casas(&mut self.grupos, &mut casas);
            casas.resize(cols, Celula::default());
            linhas.push(Linha { casas, segue: g.segue, sinal: g.sinal });
        }
        linhas.resize_with(rows, || Linha::nova(cols, Estilo::default()));
        let q = &mut self.quadros[0];
        q.linhas = linhas;
        q.cursor.lin = cursor.0 - de;
        q.cursor.col = cursor.1.min(cols - 1);
        self.ultimo_prompt = None;
    }

    /// Refaz as quebras de tudo o que está na história e diz onde foram parar duas linhas: a
    /// primeira da tela e a do cursor.
    fn requebrar(&mut self, cols: usize, topo_antes: usize, (cursor_antes, coluna): (usize, usize)) -> (usize, (usize, usize)) {
        let mut cursor = (cursor_antes, coluna);
        let mut topo = topo_antes;
        let mut novas: VecDeque<Guardada> = VecDeque::with_capacity(self.historia.len());
        let mut casas = Vec::new();
        let mut junto: Vec<Celula> = Vec::new();
        let mut i = 0;
        let mut achou = [false; 2];
        while i < self.historia.len() {
            let de = i;
            while self.historia[i].segue && i + 1 < self.historia.len() {
                i += 1;
            }
            i += 1;
            if !achou[1] && (de..i).contains(&topo_antes) {
                achou[1] = true;
                topo = novas.len();
            }
            let com_cursor = !achou[0] && (de..i).contains(&cursor_antes);
            if i == de + 1 && self.historia[de].largura() <= cols && !(com_cursor && coluna > cols) {
                if com_cursor {
                    achou[0] = true;
                    cursor.0 = novas.len();
                }
                novas.push_back(std::mem::replace(&mut self.historia[de], Guardada::das_casas(&[], false, Sinal::Nenhum, &self.grupos)));
                continue;
            }
            junto.clear();
            let mut alvo = None;
            let ultima = i - 1;
            for n in de..i {
                self.historia[n].casas(&mut self.grupos, &mut casas);
                if n < ultima {
                    // Linha que continua vale a largura inteira, menos a casa que sobrou de uma letra larga.
                    let larga_depois = self.historia[n + 1].comeca_larga();
                    casas.resize(self.cols, Celula::default());
                    if larga_depois && casas.last().is_some_and(Celula::e_vazia) {
                        casas.pop();
                    }
                }
                if com_cursor && n == cursor_antes {
                    alvo = Some(junto.len() + coluna);
                }
                junto.append(&mut casas);
            }
            let (segue, sinal) = (self.historia[ultima].segue, self.historia[de].sinal);
            let mut p = 0;
            loop {
                let mut ate = (p + cols).min(junto.len());
                if ate < junto.len() && junto[ate].estilo.tem(marca::CAUDA) {
                    ate -= 1;
                }
                let acabou = ate >= junto.len();
                if let Some(a) = alvo
                    && !achou[0]
                    && (a < ate || acabou)
                {
                    achou[0] = true;
                    cursor = (novas.len(), a - p);
                }
                novas.push_back(Guardada::das_casas(&junto[p..ate], if acabou { segue } else { true }, if p == 0 { sinal } else { Sinal::Nenhum }, &self.grupos));
                if acabou {
                    break;
                }
                p = ate;
            }
        }
        self.historia = novas;
        (topo, cursor)
    }

    // ---- voltar ao começo ----

    pub(super) fn zerar(&mut self) {
        let (cols, rows, teto, tema) = (self.cols, self.rows, self.teto, self.tema.clone());
        let respostas = std::mem::take(&mut self.respostas);
        let avisos = std::mem::take(&mut self.avisos);
        let historia = std::mem::take(&mut self.historia);
        let grupos = std::mem::take(&mut self.grupos);
        let (perdidas, geracao) = (self.perdidas, self.geracao);
        *self = Self { respostas, avisos, historia, grupos, perdidas, geracao, tema, refaz: self.refaz, ..Self::novo(cols, rows, teto) };
    }
}

impl Guardada {
    fn comeca_larga(&self) -> bool {
        self.primeiro_estilo().is_some_and(|e| e.tem(marca::LARGA))
    }
}

pub(super) fn paradas(cols: usize) -> Vec<bool> {
    (0..cols).map(|c| c > 0 && c % 8 == 0).collect()
}

/// Sinais que viram desenho colorido com o seletor de emoji.
fn emoji(l: char) -> bool {
    matches!(l, '\u{203C}' | '\u{2049}' | '\u{2122}' | '\u{2139}' | '\u{2194}'..='\u{21AA}' | '\u{231A}'..='\u{23FF}' | '\u{24C2}' | '\u{25AA}'..='\u{25FE}' | '\u{2600}'..='\u{27BF}' | '\u{2934}'..='\u{2B55}' | '\u{3030}'..='\u{3299}' | '\u{1F000}'..='\u{1FAFF}')
}

/// O conjunto de desenho de linhas do VT100.
fn de_linha(l: char) -> char {
    const DESENHOS: [char; 32] = [
        ' ', '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─', '⎼', '⎽', '├', '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·',
    ];
    match l {
        '_'..='~' => DESENHOS[l as usize - '_' as usize],
        _ => l,
    }
}
