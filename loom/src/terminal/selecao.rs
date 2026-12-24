//! Escolher, procurar e achar endereços no que o terminal mostrou.
use super::{
    celula::{Celula, marca},
    grade::Terminal,
};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

/// Um lugar entre duas casas. A linha é o número fixo dela.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
pub struct Ponto {
    pub lin: u64,
    pub col: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Passo {
    #[default]
    Letra,
    Palavra,
    Linha,
    Bloco,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Selecao {
    pub de: Ponto,
    pub ate: Ponto,
    pub bloco: bool,
}

impl Selecao {
    pub fn vazia(&self) -> bool {
        self.de == self.ate || self.bloco && self.de.col == self.ate.col
    }

    /// As casas escolhidas numa linha.
    pub fn na_linha(&self, lin: u64, cols: usize) -> Option<Range<usize>> {
        if lin < self.de.lin || lin > self.ate.lin {
            return None;
        }
        let r = if self.bloco {
            self.de.col..self.ate.col
        } else {
            (if lin == self.de.lin { self.de.col } else { 0 })..(if lin == self.ate.lin { self.ate.col } else { cols })
        };
        (r.start < r.end).then_some(r)
    }
}

/// Um endereço ou arquivo no texto.
#[derive(Clone, PartialEq, Debug)]
pub struct Elo {
    pub de: Ponto,
    pub ate: Ponto,
    pub alvo: String,
    pub arquivo: bool,
}

fn separa(l: char) -> bool {
    l.is_whitespace() || "()[]{}<>'\"`,;|".contains(l) || ('\u{2500}'..='\u{259F}').contains(&l)
}

/// O texto de uma linha inteira, mesmo quebrada em várias, com o lugar de cada byte.
struct Inteira {
    texto: String,
    onde: Vec<Ponto>,
    fim: Ponto,
}

impl Terminal {
    /// Da âncora à ponta, crescendo até a palavra ou a linha inteira quando é o caso.
    pub fn selecionar(&mut self, ancora: Ponto, ponta: Ponto, passo: Passo) -> Selecao {
        let (mut de, mut ate) = (ancora.min(ponta), ancora.max(ponta));
        match passo {
            Passo::Letra => {}
            Passo::Bloco => {
                (de.col, ate.col) = (ancora.col.min(ponta.col), ancora.col.max(ponta.col));
                return Selecao { de, ate, bloco: true };
            }
            Passo::Palavra => {
                de = self.borda_da_palavra(de, false);
                ate = self.borda_da_palavra(ate, true);
            }
            Passo::Linha => {
                while de.lin > self.primeira() && self.continua(de.lin - 1) {
                    de.lin -= 1;
                }
                while ate.lin + 1 < self.fim() && self.continua(ate.lin) {
                    ate.lin += 1;
                }
                (de.col, ate.col) = (0, self.cols());
            }
        }
        Selecao { de, ate, bloco: false }
    }

    fn continua(&mut self, lin: u64) -> bool {
        self.linha(lin, &mut Vec::new()).0
    }

    fn borda_da_palavra(&mut self, p: Ponto, frente: bool) -> Ponto {
        let i = self.inteira(p.lin);
        let na_casa = |n: usize| i.onde.get(n).copied().unwrap_or(i.fim);
        let Some(aqui) = i.onde.iter().position(|o| *o >= p).or(i.onde.len().checked_sub(1)) else { return p };
        // Clicar num espaço escolhe os espaços; numa palavra, a palavra.
        let classe = |b: usize| i.texto[b..].chars().next().map(|l| (separa(l), if separa(l) { Some(l) } else { None }));
        if frente {
            let mut b = i.texto[..aqui].char_indices().next_back().map_or(aqui, |(b, _)| if na_casa(aqui) > p { b } else { aqui });
            let c = classe(b);
            while b < i.texto.len() && classe(b) == c {
                b += i.texto[b..].chars().next().map_or(1, char::len_utf8);
            }
            // A casa seguinte à última letra, sem pular os vazios do fim.
            match i.texto[..b].char_indices().next_back() {
                Some((u, _)) => {
                    let o = na_casa(u);
                    let larga = self.larga_em(o);
                    Ponto { lin: o.lin, col: o.col + 1 + larga as usize }.max(p)
                }
                None => p,
            }
        } else {
            let mut b = if na_casa(aqui) > p { i.texto[..aqui].char_indices().next_back().map_or(aqui, |(b, _)| b) } else { aqui };
            let c = classe(b);
            while let Some((a, _)) = i.texto[..b].char_indices().next_back() {
                if classe(a) != c {
                    break;
                }
                b = a;
            }
            na_casa(b).min(p)
        }
    }

    fn larga_em(&mut self, p: Ponto) -> bool {
        let mut casas = Vec::new();
        self.linha(p.lin, &mut casas);
        casas.get(p.col).is_some_and(|c| c.estilo.tem(marca::LARGA))
    }

    fn inteira(&mut self, lin: u64) -> Inteira {
        let mut de = lin;
        while de > self.primeira() && lin - de < 200 && self.continua(de - 1) {
            de -= 1;
        }
        let mut i = Inteira { texto: String::new(), onde: Vec::new(), fim: Ponto { lin, col: self.cols() } };
        let mut n = de;
        loop {
            let (t, onde, segue) = self.texto_da_linha(n);
            i.texto.push_str(&t);
            i.onde.extend(onde.iter().map(|c| Ponto { lin: n, col: *c as usize }));
            i.fim = Ponto { lin: n, col: self.cols() };
            if !segue || n + 1 >= self.fim() || n - de > 400 {
                return i;
            }
            n += 1;
        }
    }

    pub fn texto_de(&mut self, s: &Selecao) -> String {
        let mut t = String::new();
        let mut casas: Vec<Celula> = Vec::new();
        let cols = self.cols();
        for lin in s.de.lin.max(self.primeira())..=s.ate.lin.min(self.fim().saturating_sub(1)) {
            let (segue, _) = self.linha(lin, &mut casas);
            let Some(mut r) = s.na_linha(lin, cols) else {
                if lin < s.ate.lin {
                    t.push('\n');
                }
                continue;
            };
            // Meia letra larga vale a letra inteira.
            if casas[r.start].estilo.tem(marca::CAUDA) {
                r.start -= 1;
            }
            let junta = segue && !s.bloco && r.end == cols;
            let parte = &casas[r];
            let fim = if junta { parte.len() } else { parte.iter().rposition(|c| !c.e_vazia()).map_or(0, |i| i + 1) };
            for c in parte[..fim].iter().filter(|c| !c.estilo.tem(marca::CAUDA)) {
                self.grupos().juntar(c.letra, &mut t);
            }
            if !junta && lin < s.ate.lin {
                t.push('\n');
            }
        }
        t
    }

    /// Do primeiro ao último texto que existe.
    pub fn tudo(&mut self) -> Option<Selecao> {
        let com_texto = |t: &mut Self, l: u64| !t.texto_da_linha(l).0.trim().is_empty();
        let (de, ate) = (self.primeira(), self.fim());
        let primeira = (de..ate).find(|l| com_texto(self, *l))?;
        let ultima = (de..ate).rev().find(|l| com_texto(self, *l))?;
        Some(Selecao { de: Ponto { lin: primeira, col: 0 }, ate: Ponto { lin: ultima, col: self.cols() }, bloco: false })
    }

    /// Tudo o que combina, do mais antigo ao mais novo, até um teto.
    pub fn procurar(&mut self, busca: &Regex, teto: usize) -> Vec<Selecao> {
        let mut achados = Vec::new();
        let mut lin = self.primeira();
        let fim = self.fim();
        while lin < fim && achados.len() < teto {
            let i = self.inteira_de(lin);
            for m in busca.find_iter(&i.texto).filter(|m| !m.is_empty()) {
                achados.push(self.trecho(&i, m.range()));
                if achados.len() >= teto {
                    break;
                }
            }
            lin = i.fim.lin + 1;
        }
        achados
    }

    /// Como `inteira`, para quem já sabe que a linha começa ali.
    fn inteira_de(&mut self, de: u64) -> Inteira {
        let mut i = Inteira { texto: String::new(), onde: Vec::new(), fim: Ponto { lin: de, col: self.cols() } };
        for n in de..self.fim() {
            let (t, onde, segue) = self.texto_da_linha(n);
            i.texto.push_str(&t);
            i.onde.extend(onde.iter().map(|c| Ponto { lin: n, col: *c as usize }));
            i.fim.lin = n;
            if !segue {
                break;
            }
        }
        i
    }

    fn trecho(&mut self, i: &Inteira, r: Range<usize>) -> Selecao {
        let de = i.onde[r.start];
        let ultima = i.texto[..r.end].char_indices().next_back().map_or(0, |(b, _)| b);
        let o = i.onde[ultima];
        let col = (o.col + 1 + self.larga_em(o) as usize).min(self.cols());
        Selecao { de, ate: Ponto { lin: o.lin, col }, bloco: false }
    }

    /// O endereço ou arquivo debaixo de uma casa.
    pub fn elo_em(&mut self, p: Ponto) -> Option<Elo> {
        static ENDERECO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?:https?|ftp|file)://[^\s<>"'`{}|\\^\[\]\x00-\x1f]+"#).unwrap());
        static ARQUIVO: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?:[A-Za-z]:[\\/]|\\\\|~?/)[^:"<>\r\n]*?\.[A-Za-z0-9]{1,12}:\d+(?::\d+)?|(?:[^\s:"'<>|()\[\]{}\\/]+[\\/])*[^\s:"'<>|()\[\]{}\\/]+\.[A-Za-z0-9]{1,12}:\d+(?::\d+)?"#).unwrap()
        });
        let mut casas = Vec::new();
        self.linha(p.lin, &mut casas);
        let numero = casas.get(p.col)?.estilo.elo;
        if let Some(alvo) = self.elo(numero).map(str::to_owned) {
            let mesma = |c: &Celula| c.estilo.elo == numero;
            let de = casas[..p.col].iter().rposition(|c| !mesma(c)).map_or(0, |i| i + 1);
            let ate = casas[p.col..].iter().position(|c| !mesma(c)).map_or(casas.len(), |i| p.col + i);
            return Some(Elo { de: Ponto { lin: p.lin, col: de }, ate: Ponto { lin: p.lin, col: ate }, alvo, arquivo: false });
        }
        let i = self.inteira(p.lin);
        let b = i.onde.iter().rposition(|o| *o <= p)?;
        // O que já é endereço sai da procura por arquivos.
        let mut resto = i.texto.clone();
        let mut achado = None;
        for m in ENDERECO.find_iter(&i.texto) {
            let r = m.start()..m.start() + sem_ponto_final(m.as_str()).len();
            resto.replace_range(r.clone(), &" ".repeat(r.len()));
            if r.contains(&b) {
                achado = Some((r, false));
            }
        }
        let mut de = 0;
        while achado.is_none()
            && let Some(m) = ARQUIVO.find_at(&resto, de)
        {
            if antes_estraga(&resto[..m.start()]) {
                de = m.start() + resto[m.start()..].chars().next().map_or(1, char::len_utf8);
                continue;
            }
            de = m.end();
            if m.range().contains(&b) {
                achado = Some((m.range(), true));
            }
        }
        let (r, arquivo) = achado?;
        let s = self.trecho(&i, r.clone());
        (s.de..s.ate).contains(&p).then(|| Elo { de: s.de, ate: s.ate, alvo: i.texto[r].to_owned(), arquivo })
    }
}

/// O ponto da frase e o parêntese que abriu antes não são do endereço.
fn sem_ponto_final(t: &str) -> &str {
    let mut t = t;
    loop {
        let antes = t;
        t = t.trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '…']);
        if t.ends_with(')') && t.matches('(').count() < t.matches(')').count() {
            t = &t[..t.len() - 1];
        }
        if t.len() == antes.len() {
            return t;
        }
    }
}

/// O fim de um endereço ou de um caminho maior não vira arquivo solto.
fn antes_estraga(antes: &str) -> bool {
    antes.chars().next_back().is_some_and(|l| !l.is_whitespace() && !"\"'([{:=│⏺●`".contains(l))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn com(cols: usize, t: &str) -> Terminal {
        let mut x = Terminal::novo(cols, 6, 100);
        x.alimentar(t.as_bytes());
        x
    }

    fn em(lin: u64, col: usize) -> Ponto {
        Ponto { lin, col }
    }

    #[test]
    fn palavra_linha_e_bloco() {
        let mut t = com(20, "abrir src/main.rs:12 (já)\r\num dois três");
        let s = t.selecionar(em(0, 8), em(0, 8), Passo::Palavra);
        assert_eq!(t.texto_de(&s), "src/main.rs:12");
        let s = t.selecionar(em(0, 0), em(0, 0), Passo::Palavra);
        assert_eq!(t.texto_de(&s), "abrir");
        let s = t.selecionar(em(1, 2), em(1, 2), Passo::Linha);
        assert_eq!(t.texto_de(&s), "abrir src/main.rs:12 (já)", "a linha quebrada volta inteira");
        let s = t.selecionar(em(2, 3), em(2, 5), Passo::Palavra);
        assert_eq!(t.texto_de(&s), "dois");
        let s = t.selecionar(em(1, 0), em(2, 2), Passo::Bloco);
        assert_eq!(t.texto_de(&s), " (\num");
        let tudo = t.tudo().unwrap();
        assert_eq!(t.texto_de(&tudo), "abrir src/main.rs:12 (já)\num dois três");
    }

    #[test]
    fn letra_larga_sai_inteira() {
        let mut t = com(10, "a漢字b");
        let s = t.selecionar(em(0, 2), em(0, 4), Passo::Letra);
        assert_eq!(t.texto_de(&s), "漢字");
        let s = t.selecionar(em(0, 3), em(0, 3), Passo::Palavra);
        assert_eq!(t.texto_de(&s), "a漢字b");
    }

    #[test]
    fn procura_atravessa_a_quebra() {
        let mut t = com(10, "zero um dois tres um\r\nUM");
        let r = Regex::new("(?i)um").unwrap();
        let a = t.procurar(&r, 10);
        assert_eq!(a.len(), 3);
        assert_eq!((a[0].de, a[0].ate), (em(0, 5), em(0, 7)));
        let r = Regex::new("dois").unwrap();
        let a = t.procurar(&r, 10);
        assert_eq!((a[0].de, a[0].ate), (em(0, 8), em(1, 2)));
        assert_eq!(t.procurar(&Regex::new("(?i)um").unwrap(), 2).len(), 2);
    }

    #[test]
    fn acha_enderecos_e_arquivos() {
        let mut t = com(60, "veja (https://a.b/c?d=1). e tests/x.py:42:3 ou /tmp/a b.rs:9\r\n\x1b]8;;https://longe\x1b\\aqui\x1b]8;;\x1b\\ http://x:80/a.js:7");
        let e = t.elo_em(em(0, 10)).unwrap();
        assert_eq!((e.alvo.as_str(), e.arquivo), ("https://a.b/c?d=1", false));
        let e = t.elo_em(em(0, 30)).unwrap();
        assert_eq!((e.alvo.as_str(), e.arquivo), ("tests/x.py:42:3", true));
        let e = t.elo_em(em(0, 50)).unwrap();
        assert_eq!(e.alvo, "/tmp/a b.rs:9");
        assert_eq!(t.elo_em(em(1, 2)).unwrap().alvo, "https://longe");
        assert!(!t.elo_em(em(1, 18)).unwrap().arquivo);
        assert!(t.elo_em(em(0, 1)).is_none());
        assert!(t.elo_em(em(0, 25)).is_none());
    }
}
