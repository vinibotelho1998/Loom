//! O que cada sequência faz na grade.
use super::{
    celula::{Celula, Cor, Estilo, Guardada, Sinal, marca},
    grade::{Aviso, FormatoDoCursor, Modos, Rato, Salvo, Terminal, paradas},
    leitor::{Destino, Numeros, Sequencia},
};
use base64::Engine;
use std::time::Instant;

impl Destino for Terminal {
    fn texto(&mut self, t: &str) {
        self.escrever(t);
    }

    fn controle(&mut self, b: u8) {
        match b {
            0x07 => self.avisar(Aviso::Sino),
            0x08 => {
                let c = &mut self.quadro_mut().cursor;
                c.col = c.col.saturating_sub(1);
                c.no_fim = false;
            }
            0x09 => self.tabular(1),
            0x0A..=0x0C => {
                if self.modos.linha_nova {
                    self.quadro_mut().cursor.col = 0;
                }
                self.linha_de_baixo();
            }
            0x0D => {
                let c = &mut self.quadro_mut().cursor;
                c.col = 0;
                c.no_fim = false;
            }
            0x0E => self.conjunto = 1,
            0x0F => self.conjunto = 0,
            _ => {}
        }
    }

    fn esc(&mut self, meio: u8, fim: u8) {
        match (meio, fim) {
            (0, b'7') => self.salvar_cursor(),
            (0, b'8') => self.voltar_cursor(),
            (0, b'D') => self.linha_de_baixo(),
            (0, b'E') => {
                self.quadro_mut().cursor.col = 0;
                self.linha_de_baixo();
            }
            (0, b'M') => {
                let lin = self.quadro().cursor.lin;
                if lin == self.topo {
                    self.descer(self.topo, self.base, 1);
                } else {
                    self.quadro_mut().cursor.lin = lin.saturating_sub(1);
                }
                self.quadro_mut().cursor.no_fim = false;
            }
            (0, b'H') => {
                let col = self.quadro().cursor.col;
                self.paradas[col] = true;
            }
            (0, b'c') => self.zerar(),
            (0, b'=') => self.modos.teclado_de_aplicacao = true,
            (0, b'>') => self.modos.teclado_de_aplicacao = false,
            (b'(', f) => self.de_linhas[0] = f == b'0',
            (b')', f) => self.de_linhas[1] = f == b'0',
            // Enche a tela de E, para acertar o monitor.
            (b'#', b'8') => {
                for l in &mut self.quadro_mut().linhas {
                    l.casas.fill(Celula::nova('E', Estilo::default()));
                }
            }
            _ => {}
        }
    }

    fn csi(&mut self, s: &Sequencia, fim: u8) {
        let n = &s.numeros;
        let um = n.ou(0, 1) as usize;
        let (cols, rows) = (self.cols, self.rows);
        match (s.abre, s.meio, fim) {
            (0, 0, b'@') => self.abrir_casas(um),
            (0, 0, b'A') => self.andar(0, -(um as isize)),
            (0, 0, b'B' | b'e') => self.andar(0, um as isize),
            (0, 0, b'C' | b'a') => self.andar(um as isize, 0),
            (0, 0, b'D') => self.andar(-(um as isize), 0),
            (0, 0, b'E') => {
                self.andar(0, um as isize);
                self.quadro_mut().cursor.col = 0;
            }
            (0, 0, b'F') => {
                self.andar(0, -(um as isize));
                self.quadro_mut().cursor.col = 0;
            }
            (0, 0, b'G' | b'`') => {
                let c = &mut self.quadro_mut().cursor;
                c.col = um.min(cols) - 1;
                c.no_fim = false;
            }
            (0, 0, b'H' | b'f') => self.ir_para(n.ou(1, 1) as usize - 1, um - 1),
            (0, 0, b'I') => self.tabular(um),
            (0, 0 | b'?', b'J') | (b'?', 0, b'J') => self.apagar_tela(n.em(0)),
            (0 | b'?', 0, b'K') => {
                let (col, lin) = (self.quadro().cursor.col, self.quadro().cursor.lin);
                match n.em(0) {
                    0 => self.apagar(lin, col, cols),
                    1 => self.apagar(lin, 0, col + 1),
                    _ => self.apagar(lin, 0, cols),
                }
            }
            (0, 0, b'L' | b'M') => {
                let lin = self.quadro().cursor.lin;
                if (self.topo..self.base).contains(&lin) {
                    if fim == b'L' {
                        self.descer(lin, self.base, um);
                    } else {
                        self.tirar_linhas(lin, um);
                    }
                    let c = &mut self.quadro_mut().cursor;
                    c.col = 0;
                    c.no_fim = false;
                }
            }
            (0, 0, b'P') => self.fechar_casas(um),
            (0, 0, b'S') => self.subir(self.topo, self.base, um),
            (0, 0, b'T') if n.quantos() < 2 => self.descer(self.topo, self.base, um),
            (0, 0, b'X') => {
                let (col, lin) = (self.quadro().cursor.col, self.quadro().cursor.lin);
                self.apagar(lin, col, col + um);
                self.quadro_mut().cursor.no_fim = false;
            }
            (0, 0, b'Z') => self.tabular_atras(um),
            (0, 0, b'b') => {
                if let Some(l) = self.ultima_letra {
                    for _ in 0..um.min(cols * rows) {
                        self.letra(l);
                    }
                }
            }
            (0, 0, b'c') => self.responder("\x1b[?62;22;52c"),
            (b'>', 0, b'c') => self.responder("\x1b[>1;20000;0c"),
            (b'=', 0, b'c') => self.responder("\x1bP!|4C4F4F4D\x1b\\"),
            (0, 0, b'd') => {
                let base = if self.modos.origem { self.topo } else { 0 };
                let teto = if self.modos.origem { self.base } else { rows };
                let c = &mut self.quadro_mut().cursor;
                c.lin = (base + um - 1).min(teto - 1);
                c.no_fim = false;
            }
            (0, 0, b'g') => match n.em(0) {
                0 => {
                    let col = self.quadro().cursor.col;
                    self.paradas[col] = false;
                }
                3 => self.paradas.fill(false),
                _ => {}
            },
            (0 | b'?', 0, b'h' | b'l') => {
                for g in n.grupos() {
                    if s.abre == 0 {
                        match g[0] {
                            4 => self.modos.insere = fim == b'h',
                            20 => self.modos.linha_nova = fim == b'h',
                            _ => {}
                        }
                    } else {
                        self.modo(g[0], fim == b'h');
                    }
                }
            }
            (0, 0, b'm') => self.vestir_letra(n),
            (b'>', 0, b'm') => {
                if n.em(0) == 4 || n.quantos() == 0 {
                    self.modos.outras_teclas = n.em(1).min(2) as u8;
                }
            }
            (b'>', 0, b'n') => {
                if n.em(0) == 4 {
                    self.modos.outras_teclas = 0;
                }
            }
            (0, 0, b'n') => match n.em(0) {
                5 => self.responder("\x1b[0n"),
                6 => {
                    let (l, c) = self.lugar();
                    self.responder(&format!("\x1b[{l};{c}R"));
                }
                _ => {}
            },
            (b'?', 0, b'n') => match n.em(0) {
                6 => {
                    let (l, c) = self.lugar();
                    self.responder(&format!("\x1b[?{l};{c}R"));
                }
                996 => {
                    let t = if self.tema.escuro { 1 } else { 2 };
                    self.responder(&format!("\x1b[?997;{t}n"));
                }
                _ => {}
            },
            (_, b'$', b'p') => {
                let qual = n.em(0);
                let v = if s.abre == b'?' { self.estado_do_modo(qual) } else { matches!(qual, 4 | 20).then_some(if qual == 4 { self.modos.insere } else { self.modos.linha_nova }) };
                let abre = if s.abre == b'?' { "?" } else { "" };
                self.responder(&format!("\x1b[{abre}{qual};{}$y", v.map_or(0, |v| if v { 1 } else { 2 })));
            }
            (0, b'!', b'p') => self.zerar_de_leve(),
            (0, b' ', b'q') => {
                let q = n.em(0);
                self.modos.cursor = match q {
                    1 | 2 => FormatoDoCursor::Bloco,
                    3 | 4 => FormatoDoCursor::Sublinhado,
                    5 | 6 => FormatoDoCursor::Barra,
                    _ => FormatoDoCursor::DaPessoa,
                };
                self.modos.cursor_pisca = (1..=6).contains(&q).then_some(q % 2 == 1);
            }
            (b'>', 0, b'q') => self.responder(concat!("\x1bP>|Loom ", env!("CARGO_PKG_VERSION"), "\x1b\\")),
            (0, 0, b'r') => {
                let topo = um - 1;
                let base = (n.ou(1, rows as u32) as usize).min(rows);
                if topo + 1 < base {
                    (self.topo, self.base) = (topo, base);
                    self.ir_para(0, 0);
                }
            }
            (0, 0, b's') => self.salvar_cursor(),
            (0, 0, b'u') => self.voltar_cursor(),
            (b'?', 0, b'u') => {
                let k = self.kitty();
                self.responder(&format!("\x1b[?{k}u"));
            }
            (b'>', 0, b'u') => {
                let k = &mut self.quadro_mut().kitty;
                if k.len() >= 32 {
                    k.remove(0);
                }
                k.push((n.em(0) & 31) as u8);
            }
            (b'<', 0, b'u') => {
                let k = &mut self.quadro_mut().kitty;
                k.truncate(k.len().saturating_sub(um));
            }
            (b'=', 0, b'u') => {
                let v = (n.em(0) & 31) as u8;
                let k = &mut self.quadro_mut().kitty;
                if k.is_empty() {
                    k.push(0);
                }
                if let Some(u) = k.last_mut() {
                    *u = match n.ou(1, 1) {
                        2 => *u | v,
                        3 => *u & !v,
                        _ => v,
                    };
                }
            }
            (0, 0, b't') => match n.em(0) {
                18 => self.responder(&format!("\x1b[8;{rows};{cols}t")),
                22 if n.em(1) != 1 && self.titulos.len() < 32 => self.titulos.push(self.titulo.clone()),
                23 if n.em(1) != 1 => {
                    if let Some(t) = self.titulos.pop() {
                        self.dar_titulo(t);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn osc(&mut self, dado: &[u8]) {
        let dado = String::from_utf8_lossy(dado);
        let (numero, resto) = dado.split_once(';').unwrap_or((&dado, ""));
        match numero {
            "0" | "2" => self.dar_titulo(resto.chars().filter(|c| !c.is_control()).take(300).collect()),
            "4" => {
                let mut partes = resto.split(';');
                while let (Some(i), Some(c)) = (partes.next(), partes.next()) {
                    let Ok(i) = i.parse::<u8>() else { continue };
                    if c == "?" {
                        let (r, g, b) = self.cor_trocada(i).unwrap_or_else(|| cor_das_256(i, &self.tema.basicas));
                        self.responder(&format!("\x1b]4;{i};{}\x1b\\", em_x11(r, g, b)));
                    } else if let Some(c) = ler_cor(c) {
                        self.paleta.insert(i, c);
                    }
                }
            }
            "104" => {
                if resto.is_empty() {
                    self.paleta.clear();
                }
                for i in resto.split(';').filter_map(|i| i.parse::<u8>().ok()) {
                    self.paleta.remove(&i);
                }
            }
            "10" | "11" | "12" => {
                let primeira = numero.parse::<usize>().unwrap_or(10) - 10;
                for (i, c) in resto.split(';').enumerate() {
                    let qual = primeira + i;
                    if qual > 2 {
                        break;
                    }
                    if c == "?" {
                        let do_tema = [self.tema.frente, self.tema.fundo, self.tema.cursor][qual];
                        let (r, g, b) = self.proprias[qual].unwrap_or(do_tema);
                        self.responder(&format!("\x1b]{};{}\x1b\\", 10 + qual, em_x11(r, g, b)));
                    } else if let Some(c) = ler_cor(c) {
                        self.proprias[qual] = Some(c);
                    }
                }
            }
            "110" | "111" | "112" => self.proprias[numero.parse::<usize>().unwrap_or(110) - 110] = None,
            "7" => self.dar_pasta(pasta_do_endereco(resto)),
            "8" => {
                let (_, endereco) = resto.split_once(';').unwrap_or(("", ""));
                let elo = self.numero_do_elo(endereco);
                self.quadro_mut().cursor.estilo.elo = elo;
            }
            "9" => match resto.split_once(';') {
                Some(("9", p)) => self.dar_pasta(p.trim_matches('"').to_owned()),
                Some(("4", p)) => {
                    let (estado, v) = p.split_once(';').unwrap_or((p, "0"));
                    let v = v.parse::<u32>().unwrap_or(0).min(100) as u8;
                    self.avisar(Aviso::Progresso(match estado {
                        "1" | "4" => Some((v, false)),
                        "2" => Some((v, true)),
                        _ => None,
                    }));
                }
                _ if !resto.is_empty() => self.avisar(Aviso::Notificar(String::new(), limpo(resto))),
                _ => {}
            },
            "777" => {
                let mut p = resto.splitn(3, ';');
                if p.next() == Some("notify") {
                    let titulo = limpo(p.next().unwrap_or(""));
                    self.avisar(Aviso::Notificar(titulo, limpo(p.next().unwrap_or(""))));
                }
            }
            // Só escrever. Deixar um programa ler a área de transferência entregaria senhas.
            "52" => {
                let (_, dado) = resto.split_once(';').unwrap_or(("", ""));
                if dado != "?"
                    && let Ok(b) = base64::engine::general_purpose::STANDARD.decode(dado.trim())
                    && let Ok(t) = String::from_utf8(b)
                    && !t.is_empty()
                {
                    self.avisar(Aviso::Copiar(t));
                }
            }
            "133" => self.sinal_do_shell(resto),
            _ => {}
        }
    }

    fn dcs(&mut self, s: &Sequencia, fim: u8, dado: &[u8]) {
        match (s.meio, fim) {
            (b'$', b'q') => {
                let r = match dado {
                    b"m" => Some(format!("{}m", numeros_do_estilo(&self.quadro().cursor.estilo))),
                    b"r" => Some(format!("{};{}r", self.topo + 1, self.base)),
                    b" q" => Some(format!("{} q", numero_do_cursor(&self.modos))),
                    _ => None,
                };
                match r {
                    Some(r) => self.responder(&format!("\x1bP1$r{r}\x1b\\")),
                    None => self.responder("\x1bP0$r\x1b\\"),
                }
            }
            // O que o terminal sabe fazer, pelo nome do terminfo em hexadecimal.
            (b'+', b'q') => {
                for nome in String::from_utf8_lossy(dado).split(';') {
                    let valor = match nome.to_ascii_uppercase().as_str() {
                        "524742" => Some("8/8/8"),
                        "544E" | "6E616D65" => Some("xterm-256color"),
                        "436F" | "636F6C6F7273" => Some("256"),
                        _ => None,
                    };
                    match valor {
                        Some(v) => {
                            let v: String = v.bytes().map(|b| format!("{b:02X}")).collect();
                            self.responder(&format!("\x1bP1+r{nome}={v}\x1b\\"));
                        }
                        None => self.responder(&format!("\x1bP0+r{nome}\x1b\\")),
                    }
                }
            }
            _ => {}
        }
    }
}

impl Terminal {
    fn lugar(&self) -> (usize, usize) {
        let c = &self.quadro().cursor;
        (c.lin + 1 - if self.modos.origem { self.topo.min(c.lin) } else { 0 }, c.col + 1)
    }

    fn ir_para(&mut self, col: usize, lin: usize) {
        let (de, ate) = if self.modos.origem { (self.topo, self.base) } else { (0, self.rows) };
        let cols = self.cols;
        let c = &mut self.quadro_mut().cursor;
        c.col = col.min(cols - 1);
        c.lin = (de + lin).min(ate - 1);
        c.no_fim = false;
    }

    /// Anda sem sair da região que rola, quando começou dentro dela.
    fn andar(&mut self, dx: isize, dy: isize) {
        let (cols, rows, topo, base) = (self.cols, self.rows, self.topo, self.base);
        let c = &mut self.quadro_mut().cursor;
        c.no_fim = false;
        c.col = c.col.saturating_add_signed(dx).min(cols - 1);
        let de = if c.lin >= topo { topo } else { 0 };
        let ate = if c.lin < base { base } else { rows };
        c.lin = c.lin.saturating_add_signed(dy).clamp(de, ate - 1);
    }

    fn tabular(&mut self, n: usize) {
        let cols = self.cols;
        let mut col = self.quadro().cursor.col;
        for _ in 0..n.min(cols) {
            col = (col + 1..cols).find(|c| self.paradas[*c]).unwrap_or(cols - 1);
        }
        self.quadro_mut().cursor.col = col;
    }

    fn tabular_atras(&mut self, n: usize) {
        let mut col = self.quadro().cursor.col;
        for _ in 0..n.min(self.cols) {
            col = (0..col).rev().find(|c| self.paradas[*c]).unwrap_or(0);
        }
        let c = &mut self.quadro_mut().cursor;
        c.col = col;
        c.no_fim = false;
    }

    fn abrir_casas(&mut self, n: usize) {
        let q = self.quadro_mut();
        let (col, lin, vazia) = (q.cursor.col, q.cursor.lin, Celula::vazia(q.cursor.estilo));
        q.cursor.no_fim = false;
        Self::empurrar(&mut q.linhas[lin], col, n, vazia);
    }

    fn fechar_casas(&mut self, n: usize) {
        let cols = self.cols;
        let q = self.quadro_mut();
        let (col, lin, vazia) = (q.cursor.col, q.cursor.lin, Celula::vazia(q.cursor.estilo));
        q.cursor.no_fim = false;
        let l = &mut q.linhas[lin];
        let n = n.min(cols - col);
        Self::acertar_largas(l, col, col + n);
        l.casas[col..].rotate_left(n);
        l.casas[cols - n..].fill(vazia);
        l.segue = false;
    }

    /// Apagar linhas no meio da tela não manda nada para a história.
    fn tirar_linhas(&mut self, lin: usize, n: usize) {
        let base = self.base;
        let n = n.min(base - lin);
        let q = self.quadro_mut();
        let estilo = q.cursor.estilo;
        q.linhas[lin..base].rotate_left(n);
        q.linhas[base - n..base].iter_mut().for_each(|l| l.limpar(estilo));
    }

    fn apagar_tela(&mut self, modo: u32) {
        let (cols, rows) = (self.cols, self.rows);
        let (col, lin) = (self.quadro().cursor.col, self.quadro().cursor.lin);
        match modo {
            0 => {
                // Do canto para baixo é a tela toda: o que havia nela não se perde.
                if (col, lin) == (0, 0) {
                    self.salvar_tela();
                }
                self.apagar(lin, col, cols);
                (lin + 1..rows).for_each(|l| self.limpar_linha(l));
            }
            1 => {
                (0..lin).for_each(|l| self.limpar_linha(l));
                self.apagar(lin, 0, col + 1);
            }
            2 => {
                self.salvar_tela();
                (0..rows).for_each(|l| self.limpar_linha(l));
            }
            3 if !self.na_outra => self.esquecer_historia(),
            _ => {}
        }
        self.quadro_mut().cursor.no_fim = false;
    }

    fn limpar_linha(&mut self, lin: usize) {
        let q = self.quadro_mut();
        let estilo = q.cursor.estilo;
        q.linhas[lin].limpar(estilo);
    }

    /// Limpar a tela de sempre guarda na história o que estava à vista.
    fn salvar_tela(&mut self) {
        if self.na_outra {
            return;
        }
        let Some(ultima) = self.quadros[0].linhas.iter().rposition(|l| !l.em_branco()) else { return };
        for i in 0..=ultima {
            let mut g = Guardada::de(&self.quadros[0].linhas[i], &self.grupos);
            g.segue &= i < ultima;
            self.guardar(g);
        }
    }

    fn salvar_cursor(&mut self) {
        let (origem, linhas, qual) = (self.modos.origem, self.de_linhas, self.conjunto);
        let q = self.quadro_mut();
        q.salvo = Salvo { cursor: q.cursor, origem, linhas, qual };
    }

    fn voltar_cursor(&mut self) {
        let s = self.quadro().salvo;
        self.modos.origem = s.origem;
        self.de_linhas = s.linhas;
        self.conjunto = s.qual;
        self.quadro_mut().cursor = s.cursor;
    }

    fn outra_tela(&mut self, sim: bool, limpar: bool) {
        if sim == self.na_outra {
            return;
        }
        // O cursor é um só: ele passa de uma tela para a outra onde está.
        let cursor = self.quadro().cursor;
        self.quadro_mut().regiao = (self.topo, self.base);
        self.na_outra = sim;
        let q = self.quadro_mut();
        q.cursor = cursor;
        if sim && limpar {
            q.kitty.clear();
            q.linhas.iter_mut().for_each(|l| l.limpar(cursor.estilo));
        }
        (self.topo, self.base) = q.regiao;
    }

    fn modo(&mut self, n: u32, sim: bool) {
        let m = &mut self.modos;
        match n {
            1 => m.setas_de_aplicacao = sim,
            6 => {
                m.origem = sim;
                self.ir_para(0, 0);
            }
            7 => m.quebra = sim,
            9 => m.rato = if sim { Rato::Antigo } else { Rato::Nada },
            12 => m.cursor_pisca = Some(sim),
            25 => m.cursor_visivel = sim,
            47 => self.outra_tela(sim, false),
            1000 | 1002 | 1003 => {
                m.rato = match (sim, n) {
                    (false, _) => Rato::Nada,
                    (_, 1000) => Rato::Clique,
                    (_, 1002) => Rato::Arraste,
                    _ => Rato::Tudo,
                }
            }
            1004 => m.avisa_foco = sim,
            1006 => m.rato_sgr = sim,
            1007 => m.rolagem_vira_seta = sim,
            1016 => (m.rato_sgr, m.rato_em_pontos) = (sim, sim),
            1047 => self.outra_tela(sim, true),
            1048 if sim => self.salvar_cursor(),
            1048 => self.voltar_cursor(),
            1049 if sim => {
                self.salvar_cursor();
                self.outra_tela(true, true);
            }
            1049 => {
                if self.na_outra {
                    self.outra_tela(false, false);
                    self.voltar_cursor();
                }
            }
            2004 => m.cola_marcada = sim,
            2026 => self.segurando = sim.then(Instant::now),
            2031 => m.avisa_tema = sim,
            _ => {}
        }
    }

    fn estado_do_modo(&self, n: u32) -> Option<bool> {
        let m = &self.modos;
        Some(match n {
            1 => m.setas_de_aplicacao,
            6 => m.origem,
            7 => m.quebra,
            9 => m.rato == Rato::Antigo,
            12 => m.cursor_pisca.unwrap_or(false),
            25 => m.cursor_visivel,
            47 | 1047 | 1049 => self.na_outra,
            1000 => m.rato == Rato::Clique,
            1002 => m.rato == Rato::Arraste,
            1003 => m.rato == Rato::Tudo,
            1004 => m.avisa_foco,
            1006 => m.rato_sgr,
            1007 => m.rolagem_vira_seta,
            1016 => m.rato_em_pontos,
            2004 => m.cola_marcada,
            2026 => self.segurando.is_some(),
            2031 => m.avisa_tema,
            _ => return None,
        })
    }

    fn zerar_de_leve(&mut self) {
        self.modos = Modos { rato: self.modos.rato, rato_sgr: self.modos.rato_sgr, avisa_foco: self.modos.avisa_foco, cola_marcada: self.modos.cola_marcada, ..Modos::default() };
        (self.topo, self.base) = (0, self.rows);
        self.de_linhas = [false; 2];
        self.conjunto = 0;
        self.paradas = paradas(self.cols);
        self.quadro_mut().cursor.estilo = Estilo::default();
        self.quadro_mut().salvo = Salvo::default();
    }

    fn dar_titulo(&mut self, t: String) {
        if t != self.titulo {
            self.titulo.clone_from(&t);
            self.avisar(Aviso::Titulo(t));
        }
    }

    fn dar_pasta(&mut self, p: String) {
        if !p.is_empty() && p != self.pasta && !p.contains(char::is_control) {
            self.pasta.clone_from(&p);
            self.avisar(Aviso::Pasta(p));
        }
    }

    fn numero_do_elo(&mut self, endereco: &str) -> u16 {
        if endereco.is_empty() || endereco.len() > 4096 {
            return 0;
        }
        if let Some(n) = self.numeros_dos_elos.get(endereco) {
            return *n;
        }
        if self.elos.len() >= u16::MAX as usize {
            return 0;
        }
        self.elos.push(endereco.to_owned());
        let n = self.elos.len() as u16;
        self.numeros_dos_elos.insert(endereco.to_owned(), n);
        n
    }

    fn sinal_do_shell(&mut self, t: &str) {
        let aqui = self.topo_da_tela() + self.quadro().cursor.lin as u64;
        let mut partes = t.split(';');
        match partes.next() {
            Some("A") => {
                let lin = self.quadro().cursor.lin;
                self.quadro_mut().linhas[lin].sinal = Sinal::Prompt;
                self.ultimo_prompt = Some(aqui);
            }
            Some("D") => {
                let codigo = partes.next().and_then(|c| c.parse::<i32>().ok());
                if let Some(p) = self.ultimo_prompt.take() {
                    let sinal = if codigo.unwrap_or(0) == 0 { Sinal::Certo } else { Sinal::Errado };
                    let topo = self.topo_da_tela();
                    if p >= topo {
                        if let Some(l) = self.quadro_mut().linhas.get_mut((p - topo) as usize) {
                            l.sinal = sinal;
                        }
                    } else if let Some(g) = p.checked_sub(self.perdidas).and_then(|i| self.historia.get_mut(i as usize)) {
                        g.sinal = sinal;
                    }
                }
                self.avisar(Aviso::Comando(codigo));
            }
            _ => {}
        }
    }

    fn vestir_letra(&mut self, n: &Numeros) {
        let mut e = self.quadro().cursor.estilo;
        if n.quantos() == 0 {
            e = Estilo { elo: e.elo, ..Default::default() };
        }
        let mut grupos = n.grupos();
        while let Some(g) = grupos.next() {
            use marca::*;
            match g[0] {
                0 => e = Estilo { elo: e.elo, ..Default::default() },
                1 => e.marcas |= NEGRITO,
                2 => e.marcas |= FRACO,
                3 => e.marcas |= ITALICO,
                4 => {
                    let tipo = g.get(1).copied().unwrap_or(1).min(5) as u16;
                    e.marcas = (e.marcas & !SUBLINHADO) | tipo << PASSO_SUBLINHADO;
                }
                5 | 6 => e.marcas |= PISCA,
                7 => e.marcas |= INVERTIDO,
                8 => e.marcas |= OCULTO,
                9 => e.marcas |= RISCADO,
                21 => e.marcas = (e.marcas & !SUBLINHADO) | 2 << PASSO_SUBLINHADO,
                22 => e.marcas &= !(NEGRITO | FRACO),
                23 => e.marcas &= !ITALICO,
                24 => e.marcas &= !SUBLINHADO,
                25 => e.marcas &= !PISCA,
                27 => e.marcas &= !INVERTIDO,
                28 => e.marcas &= !OCULTO,
                29 => e.marcas &= !RISCADO,
                c @ 30..=37 => e.frente = Cor::Indice(c as u8 - 30),
                39 => e.frente = Cor::Padrao,
                c @ 40..=47 => e.fundo = Cor::Indice(c as u8 - 40),
                49 => e.fundo = Cor::Padrao,
                53 => e.marcas |= SOBRELINHA,
                55 => e.marcas &= !SOBRELINHA,
                59 => e.risco = Cor::Padrao,
                c @ 90..=97 => e.frente = Cor::Indice(c as u8 - 82),
                c @ 100..=107 => e.fundo = Cor::Indice(c as u8 - 92),
                qual @ (38 | 48 | 58) => {
                    // Com dois pontos vem tudo junto. Com ponto e vírgula os valores são os próximos.
                    let cor = if g.len() > 1 {
                        match g[1] {
                            5 => g.get(2).map(|i| Cor::Indice((*i).min(255) as u8)),
                            2 if g.len() >= 6 => Some(rgb(g[3], g[4], g[5])),
                            2 if g.len() == 5 => Some(rgb(g[2], g[3], g[4])),
                            _ => None,
                        }
                    } else {
                        let mut v = || grupos.next().map_or(0, |g| g[0]);
                        match v() {
                            5 => Some(Cor::Indice(v().min(255) as u8)),
                            2 => Some(rgb(v(), v(), v())),
                            _ => None,
                        }
                    };
                    if let Some(c) = cor {
                        match qual {
                            38 => e.frente = c,
                            48 => e.fundo = c,
                            _ => e.risco = c,
                        }
                    }
                }
                _ => {}
            }
        }
        self.quadro_mut().cursor.estilo = e;
    }
}

fn rgb(r: u32, g: u32, b: u32) -> Cor {
    Cor::Rgb(r.min(255) as u8, g.min(255) as u8, b.min(255) as u8)
}

/// Os números de uma sequência SGR que refaz o estilo a partir do zero.
pub(super) fn numeros_do_estilo(e: &Estilo) -> String {
    use marca::*;
    let mut t = String::from("0");
    for (m, n) in [(NEGRITO, ";1"), (FRACO, ";2"), (ITALICO, ";3"), (PISCA, ";5"), (INVERTIDO, ";7"), (OCULTO, ";8"), (RISCADO, ";9"), (SOBRELINHA, ";53")] {
        if e.tem(m) {
            t.push_str(n);
        }
    }
    match e.sublinhado() {
        0 => {}
        1 => t.push_str(";4"),
        s => t.push_str(&format!(";4:{s}")),
    }
    for (c, basica, clara, longa) in [(e.frente, 30, 90, 38), (e.fundo, 40, 100, 48)] {
        match c {
            Cor::Padrao => {}
            Cor::Indice(i @ 0..=7) => t.push_str(&format!(";{}", basica + i as u32)),
            Cor::Indice(i @ 8..=15) => t.push_str(&format!(";{}", clara + i as u32 - 8)),
            Cor::Indice(i) => t.push_str(&format!(";{longa};5;{i}")),
            Cor::Rgb(r, g, b) => t.push_str(&format!(";{longa};2;{r};{g};{b}")),
        }
    }
    match e.risco {
        Cor::Padrao => {}
        Cor::Indice(i) => t.push_str(&format!(";58:5:{i}")),
        Cor::Rgb(r, g, b) => t.push_str(&format!(";58:2::{r}:{g}:{b}")),
    }
    t
}

pub(super) fn numero_do_cursor(m: &Modos) -> u8 {
    let pisca = m.cursor_pisca.unwrap_or(false) as u8;
    match m.cursor {
        FormatoDoCursor::DaPessoa => 0,
        FormatoDoCursor::Bloco => 2 - pisca,
        FormatoDoCursor::Sublinhado => 4 - pisca,
        FormatoDoCursor::Barra => 6 - pisca,
    }
}

/// O cubo de 256 cores do xterm.
pub fn cor_das_256(i: u8, basicas: &[(u8, u8, u8); 16]) -> (u8, u8, u8) {
    match i {
        0..=15 => basicas[i as usize],
        16..=231 => {
            let n = i - 16;
            let v = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
            (v(n / 36), v(n / 6 % 6), v(n % 6))
        }
        _ => {
            let v = 8 + (i - 232) * 10;
            (v, v, v)
        }
    }
}

fn em_x11(r: u8, g: u8, b: u8) -> String {
    format!("rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}")
}

fn ler_cor(t: &str) -> Option<(u8, u8, u8)> {
    if let Some(h) = t.strip_prefix('#') {
        let n = h.len() / 3;
        if !h.is_ascii() || h.len() % 3 != 0 || !(1..=4).contains(&n) {
            return None;
        }
        return canais([&h[..n], &h[n..2 * n], &h[2 * n..]]);
    }
    let p: Vec<&str> = t.strip_prefix("rgb:")?.split('/').collect();
    canais(p.try_into().ok()?)
}

fn canais(p: [&str; 3]) -> Option<(u8, u8, u8)> {
    let v = |t: &str| {
        let n = u32::from_str_radix(t, 16).ok()?;
        (1..=4).contains(&t.len()).then(|| (n * 255 / ((1u32 << (4 * t.len())) - 1)) as u8)
    };
    Some((v(p[0])?, v(p[1])?, v(p[2])?))
}

/// `file://maquina/pasta%20x` vira o caminho. No Windows sai a barra antes da letra do disco.
fn pasta_do_endereco(t: &str) -> String {
    let Some(resto) = t.strip_prefix("file://") else { return t.to_owned() };
    let Some(barra) = resto.find('/') else { return String::new() };
    let b = resto[barra..].as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hexa = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hexa) {
            (b'%', Some(x)) => {
                v.push(x);
                i += 3;
            }
            (x, _) => {
                v.push(x);
                i += 1;
            }
        }
    }
    let p = String::from_utf8_lossy(&v).into_owned();
    match p.as_bytes() {
        [b'/', letra, b':', ..] if letra.is_ascii_alphabetic() => p[1..].to_owned(),
        _ => p,
    }
}

fn limpo(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(400).collect()
}
