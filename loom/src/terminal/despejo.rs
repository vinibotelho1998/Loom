//! O terminal inteiro de volta em sequências: quem ler isto fica com a mesma tela, a mesma
//! história e os mesmos modos. É assim que uma janela nova encontra o que já estava aberto, e é
//! isto que vai para o disco.
use super::{
    acoes::{numero_do_cursor, numeros_do_estilo},
    celula::{Celula, Estilo, Sinal, marca},
    grade::{Rato, Terminal},
};
use std::fmt::Write;

struct Saida {
    t: String,
    estilo: Estilo,
}

impl Terminal {
    /// Com `teto`, só as últimas linhas da história.
    pub fn despejar(&mut self, teto: usize) -> String {
        let mut s = Saida { t: String::with_capacity(64 * 1024), estilo: Estilo::default() };
        let outra = std::mem::replace(&mut self.na_outra, false);
        let de = self.historia.len().saturating_sub(teto);
        let mut casas = Vec::new();
        for i in de..self.historia.len() {
            let g = &self.historia[i];
            let (segue, sinal) = (g.segue, g.sinal);
            g.clone().casas(&mut self.grupos, &mut casas);
            self.linha_despejada(&mut s, &mut casas, segue, sinal);
        }
        let ultima = self.quadros[0].linhas.iter().rposition(|l| !l.em_branco()).unwrap_or(0).max(self.quadros[0].cursor.lin);
        self.tela_despejada(&mut s, 0, ultima);
        // A tela tem que ficar no mesmo lugar: o que falta embaixo empurra a história para cima.
        for _ in ultima + 1..self.rows {
            s.t.push_str("\r\n");
        }
        self.cursor_despejado(&mut s, 0);
        if outra {
            s.t.push_str("\x1b[?1049h\x1b[H");
            self.tela_despejada(&mut s, 1, self.rows - 1);
            self.cursor_despejado(&mut s, 1);
        }
        self.na_outra = outra;
        self.modos_despejados(&mut s.t);
        s.t
    }

    /// Depois de ler um despejo antigo: o programa que ligou aqueles modos não existe mais. O texto
    /// fica, tudo o mais volta ao começo, e o cursor vai para uma linha nova com o aviso.
    pub fn assentar(&mut self, aviso: &str) {
        self.na_outra = false;
        self.avisos.clear();
        self.respostas.clear();
        self.alimentar(b"\x1b[!p\x1b[?1000l\x1b[?1004l\x1b[?1006l\x1b[?1016l\x1b[?2004l\x1b[?2031l\x1b[>4;0m\x1b]104\x1b\\\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\\x1b]8;;\x1b\\");
        self.quadros.iter_mut().for_each(|q| q.kitty.clear());
        self.titulo.clear();
        self.pasta.clear();
        let usadas = self.quadros[0].linhas.iter().rposition(|l| !l.em_branco()).map_or(0, |i| i + 1);
        let lin = usadas.min(self.rows - 1);
        self.quadros[0].cursor.lin = lin;
        self.quadros[0].cursor.col = 0;
        if usadas == self.rows {
            self.alimentar(b"\n");
        }
        self.alimentar(format!("\x1b[0;2m{aviso}\x1b[0m\r\n").as_bytes());
        self.avisos.clear();
    }

    fn tela_despejada(&mut self, s: &mut Saida, qual: usize, ultima: usize) {
        for i in 0..=ultima {
            let l = &self.quadros[qual].linhas[i];
            let mut casas = l.casas[..l.cheias()].to_vec();
            let (segue, sinal) = (l.segue, l.sinal);
            self.linha_despejada(s, &mut casas, segue && i < ultima, sinal);
        }
        // A última não pode rolar a tela.
        if s.t.ends_with("\r\n") {
            s.t.truncate(s.t.len() - 2);
        }
    }

    fn linha_despejada(&self, s: &mut Saida, casas: &mut Vec<Celula>, segue: bool, sinal: Sinal) {
        match sinal {
            Sinal::Nenhum => {}
            Sinal::Prompt => s.t.push_str("\x1b]133;A\x07"),
            Sinal::Certo => s.t.push_str("\x1b]133;A\x07\x1b]133;D;0\x07"),
            Sinal::Errado => s.t.push_str("\x1b]133;A\x07\x1b]133;D;1\x07"),
        }
        if segue {
            casas.resize(self.cols, Celula::default());
        }
        let mut pulo = 0;
        for c in casas.iter() {
            if c.estilo.tem(marca::CAUDA) {
                continue;
            }
            // Casa vazia sem fundo é só andar: assim ela continua vazia do outro lado.
            if c.e_vazia() && c.estilo.fundo == Default::default() && !segue {
                pulo += 1;
                continue;
            }
            if pulo > 0 {
                let _ = write!(s.t, "\x1b[{pulo}C");
                pulo = 0;
            }
            let e = Estilo { marcas: c.estilo.marcas & !(marca::LARGA | marca::VAZIA), ..c.estilo };
            if e != s.estilo {
                if e.elo != s.estilo.elo {
                    let _ = write!(s.t, "\x1b]8;;{}\x1b\\", self.elo(e.elo).unwrap_or(""));
                }
                let _ = write!(s.t, "\x1b[{}m", numeros_do_estilo(&e));
                s.estilo = e;
            }
            if c.e_vazia() && !segue {
                s.t.push_str("\x1b[X\x1b[C");
            } else {
                self.grupos.juntar(c.letra, &mut s.t);
            }
        }
        if !segue {
            if s.estilo != Estilo::default() {
                if s.estilo.elo != 0 {
                    s.t.push_str("\x1b]8;;\x1b\\");
                }
                s.t.push_str("\x1b[0m");
                s.estilo = Estilo::default();
            }
            s.t.push_str("\r\n");
        }
    }

    fn cursor_despejado(&self, s: &mut Saida, qual: usize) {
        let c = &self.quadros[qual].cursor;
        let _ = write!(s.t, "\x1b[{};{}H", c.lin + 1, c.col + 1);
        if c.no_fim {
            // Escrever de novo a última letra deixa o cursor à espera da quebra.
            let l = &self.quadros[qual].linhas[c.lin];
            let col = if l.casas[c.col].estilo.tem(marca::CAUDA) { c.col - 1 } else { c.col };
            let e = l.casas[col].estilo;
            let _ = write!(s.t, "\x1b[{}G\x1b[{}m", col + 1, numeros_do_estilo(&Estilo { marcas: e.marcas & !(marca::LARGA | marca::VAZIA), ..e }));
            self.grupos.juntar(l.casas[col].letra, &mut s.t);
        }
        let _ = write!(s.t, "\x1b[{}m", numeros_do_estilo(&c.estilo));
        s.estilo = Estilo::default();
        for k in &self.quadros[qual].kitty {
            let _ = write!(s.t, "\x1b[>{k}u");
        }
    }

    fn modos_despejados(&self, t: &mut String) {
        let m = &self.modos;
        if self.topo > 0 || self.base < self.rows {
            let c = self.quadro().cursor;
            let _ = write!(t, "\x1b[{};{}r\x1b[{};{}H", self.topo + 1, self.base, c.lin + 1, c.col + 1);
        }
        for (ligado, n) in [
            (m.setas_de_aplicacao, 1),
            (m.avisa_foco, 1004),
            (m.rato_sgr, 1006),
            (m.rato_em_pontos, 1016),
            (m.cola_marcada, 2004),
            (m.avisa_tema, 2031),
            (m.rato == Rato::Antigo, 9),
            (m.rato == Rato::Clique, 1000),
            (m.rato == Rato::Arraste, 1002),
            (m.rato == Rato::Tudo, 1003),
        ] {
            if ligado {
                let _ = write!(t, "\x1b[?{n}h");
            }
        }
        for (desligado, n) in [(!m.quebra, 7), (!m.cursor_visivel, 25), (!m.rolagem_vira_seta, 1007)] {
            if desligado {
                let _ = write!(t, "\x1b[?{n}l");
            }
        }
        if m.insere {
            t.push_str("\x1b[4h");
        }
        if m.teclado_de_aplicacao {
            t.push_str("\x1b=");
        }
        if m.outras_teclas > 0 {
            let _ = write!(t, "\x1b[>4;{}m", m.outras_teclas);
        }
        if numero_do_cursor(m) > 0 {
            let _ = write!(t, "\x1b[{} q", numero_do_cursor(m));
        }
        for (i, (r, g, b)) in &self.paleta {
            let _ = write!(t, "\x1b]4;{i};#{r:02x}{g:02x}{b:02x}\x1b\\");
        }
        for (i, c) in self.proprias.iter().enumerate() {
            if let Some((r, g, b)) = c {
                let _ = write!(t, "\x1b]{};#{r:02x}{g:02x}{b:02x}\x1b\\", 10 + i);
            }
        }
        if !self.titulo.is_empty() {
            let _ = write!(t, "\x1b]2;{}\x1b\\", self.titulo);
        }
        if !self.pasta.is_empty() {
            let _ = write!(t, "\x1b]9;9;{}\x1b\\", self.pasta);
        }
    }
}
