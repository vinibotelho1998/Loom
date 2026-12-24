//! O que cabe em cada casa da grade, e as linhas antigas guardadas de um jeito que ocupa pouco.
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub enum Cor {
    #[default]
    Padrao,
    Indice(u8),
    Rgb(u8, u8, u8),
}

/// As marcas de uma casa, uma por bit.
pub mod marca {
    pub const NEGRITO: u16 = 1;
    pub const FRACO: u16 = 1 << 1;
    pub const ITALICO: u16 = 1 << 2;
    pub const PISCA: u16 = 1 << 3;
    pub const INVERTIDO: u16 = 1 << 4;
    pub const OCULTO: u16 = 1 << 5;
    pub const RISCADO: u16 = 1 << 6;
    pub const SOBRELINHA: u16 = 1 << 7;
    /// O tipo de sublinhado: 0 nenhum, 1 simples, 2 duplo, 3 onda, 4 pontos, 5 traços.
    pub const SUBLINHADO: u16 = 7 << 8;
    pub const PASSO_SUBLINHADO: u16 = 8;
    /// A letra ocupa esta casa e a seguinte.
    pub const LARGA: u16 = 1 << 11;
    /// A segunda casa de uma letra larga.
    pub const CAUDA: u16 = 1 << 12;
    /// Casa em que nada foi escrito: sai do texto copiado quando sobra no fim da linha.
    pub const VAZIA: u16 = 1 << 13;
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Estilo {
    pub frente: Cor,
    pub fundo: Cor,
    /// Cor do sublinhado, quando o programa pede uma.
    pub risco: Cor,
    pub marcas: u16,
    /// Endereço que a letra carrega, pelo número dele na lista do terminal. Zero é nenhum.
    pub elo: u16,
}

impl Estilo {
    pub fn tem(&self, m: u16) -> bool {
        self.marcas & m != 0
    }

    pub fn sublinhado(&self) -> u16 {
        (self.marcas & marca::SUBLINHADO) >> marca::PASSO_SUBLINHADO
    }

    /// O que uma casa apagada herda: só o fundo.
    pub fn apagada(&self) -> Self {
        Self { fundo: self.fundo, marcas: marca::VAZIA, ..Default::default() }
    }
}

/// Uma casa. O texto é uma letra, ou, acima do fim do Unicode, um grupo da lista de grupos.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Celula {
    pub letra: u32,
    pub estilo: Estilo,
}

impl Default for Celula {
    fn default() -> Self {
        Self::vazia(Estilo::default())
    }
}

/// O primeiro número que não é uma letra do Unicode.
const GRUPO: u32 = 0x11_0000;

impl Celula {
    pub fn nova(letra: char, estilo: Estilo) -> Self {
        Self { letra: letra as u32, estilo }
    }

    pub fn vazia(estilo: Estilo) -> Self {
        Self { letra: ' ' as u32, estilo: estilo.apagada() }
    }

    pub fn e_vazia(&self) -> bool {
        self.estilo.tem(marca::VAZIA)
    }

    /// Nada a guardar: sem letra e sem fundo.
    fn some(&self) -> bool {
        self.e_vazia() && self.estilo.fundo == Cor::Padrao
    }
}

/// Letras que se juntam numa casa só: acento combinado, emoji de família, bandeira.
#[derive(Default, Clone)]
pub struct Grupos {
    lista: Vec<Box<str>>,
    numeros: HashMap<Box<str>, u32>,
}

impl Grupos {
    pub fn numero(&mut self, texto: &str) -> Option<u32> {
        if let Some(n) = self.numeros.get(texto) {
            return Some(*n);
        }
        // Sem teto, um programa que escreve lixo combinado encheria a memória.
        if self.lista.len() >= 100_000 || texto.len() > 128 {
            return None;
        }
        let n = GRUPO + self.lista.len() as u32;
        self.lista.push(texto.into());
        self.numeros.insert(texto.into(), n);
        Some(n)
    }

    pub fn texto<'a>(&'a self, letra: u32, curta: &'a mut [u8; 4]) -> &'a str {
        match letra.checked_sub(GRUPO) {
            Some(n) => self.lista.get(n as usize).map_or("", |t| t),
            None => char::from_u32(letra).unwrap_or(' ').encode_utf8(curta),
        }
    }

    pub fn juntar(&self, letra: u32, em: &mut String) {
        em.push_str(self.texto(letra, &mut [0; 4]));
    }
}

/// O que o shell disse sobre uma linha.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sinal {
    #[default]
    Nenhum,
    /// O prompt começa aqui.
    Prompt,
    /// Prompt cujo comando terminou bem ou mal.
    Certo,
    Errado,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub casas: Vec<Celula>,
    /// A linha continua na de baixo: o texto só quebrou por falta de largura.
    pub segue: bool,
    pub sinal: Sinal,
}

impl Linha {
    pub fn nova(cols: usize, estilo: Estilo) -> Self {
        Self { casas: vec![Celula::vazia(estilo); cols], segue: false, sinal: Sinal::Nenhum }
    }

    pub fn limpar(&mut self, estilo: Estilo) {
        self.casas.fill(Celula::vazia(estilo));
        self.segue = false;
        self.sinal = Sinal::Nenhum;
    }

    /// Quantas casas têm algo.
    pub fn cheias(&self) -> usize {
        self.casas.iter().rposition(|c| !c.some()).map_or(0, |i| i + 1)
    }

    pub fn em_branco(&self) -> bool {
        self.casas.iter().all(Celula::some)
    }
}

/// Uma linha que já subiu para fora da tela. O texto vai junto e o estilo só quando muda.
#[derive(Clone, Debug)]
pub struct Guardada {
    texto: Box<str>,
    trechos: Box<[(u16, Estilo)]>,
    pub segue: bool,
    pub sinal: Sinal,
}

/// Em volta de um grupo, dentro do texto guardado. Letras de controle nunca chegam a uma casa.
const ABRE: char = '\u{1}';
const FECHA: char = '\u{2}';

impl Guardada {
    pub fn de(linha: &Linha, grupos: &Grupos) -> Self {
        Self::das_casas(&linha.casas[..linha.cheias()], linha.segue, linha.sinal, grupos)
    }

    pub fn das_casas(casas: &[Celula], segue: bool, sinal: Sinal, grupos: &Grupos) -> Self {
        let mut texto = String::with_capacity(casas.len());
        let mut trechos: Vec<(u16, Estilo)> = Vec::new();
        let mut n = 0u16;
        for c in casas {
            if c.estilo.tem(marca::CAUDA) {
                continue;
            }
            if c.letra >= GRUPO {
                texto.push(ABRE);
                grupos.juntar(c.letra, &mut texto);
                texto.push(FECHA);
            } else {
                texto.push(char::from_u32(c.letra).unwrap_or(' '));
            }
            n += 1;
            match trechos.last_mut() {
                Some((ate, e)) if *e == c.estilo => *ate = n,
                _ => trechos.push((n, c.estilo)),
            }
        }
        Self { texto: texto.into(), trechos: trechos.into(), segue, sinal }
    }

    /// De volta para casas, sem completar até a largura.
    pub fn casas(&self, grupos: &mut Grupos, em: &mut Vec<Celula>) {
        em.clear();
        let mut n = 0u16;
        let mut t = 0;
        let mut resto = self.texto.chars();
        while let Some(l) = resto.next() {
            let letra = if l == ABRE {
                let dentro = resto.as_str();
                let fim = dentro.find(FECHA).unwrap_or(dentro.len());
                let g = &dentro[..fim];
                let numero = grupos.numero(g).unwrap_or_else(|| g.chars().next().unwrap_or(' ') as u32);
                resto = dentro.get(fim + 1..).unwrap_or("").chars();
                numero
            } else {
                l as u32
            };
            while self.trechos.get(t).is_some_and(|(ate, _)| *ate <= n) {
                t += 1;
            }
            let estilo = self.trechos.get(t).map_or(Estilo::default(), |(_, e)| *e);
            em.push(Celula { letra, estilo });
            if estilo.tem(marca::LARGA) {
                em.push(cauda(estilo));
            }
            n += 1;
        }
    }

    /// O texto puro, uma letra ou grupo por casa.
    pub fn puro(&self) -> String {
        self.texto.chars().filter(|c| *c != ABRE && *c != FECHA).collect()
    }

    pub fn largura(&self) -> usize {
        let mut antes = 0;
        self.trechos
            .iter()
            .map(|(ate, e)| {
                let n = (*ate - antes) as usize;
                antes = *ate;
                if e.tem(marca::LARGA) { n * 2 } else { n }
            })
            .sum()
    }

    pub fn primeiro_estilo(&self) -> Option<Estilo> {
        self.trechos.first().map(|(_, e)| *e)
    }

    pub fn peso(&self) -> usize {
        self.texto.len() + self.trechos.len() * size_of::<(u16, Estilo)>() + size_of::<Self>()
    }
}

/// A segunda casa de uma letra larga.
pub fn cauda(estilo: Estilo) -> Celula {
    Celula { letra: ' ' as u32, estilo: Estilo { marcas: (estilo.marcas & !marca::LARGA) | marca::CAUDA, ..estilo } }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_e_volta() {
        let mut g = Grupos::default();
        let verde = Estilo { frente: Cor::Indice(2), ..Default::default() };
        let larga = Estilo { marcas: marca::LARGA | marca::NEGRITO, ..Default::default() };
        let mut l = Linha::nova(20, Estilo::default());
        for (i, c) in "olá".chars().enumerate() {
            l.casas[i] = Celula::nova(c, verde);
        }
        l.casas[3] = Celula::nova('漢', larga);
        l.casas[4] = cauda(larga);
        l.casas[5] = Celula { letra: g.numero("e\u{301}").unwrap(), estilo: Estilo::default() };
        l.segue = true;
        let guardada = Guardada::de(&l, &g);
        assert_eq!(guardada.puro(), "olá漢e\u{301}");
        assert_eq!(guardada.largura(), 6);
        let mut volta = Vec::new();
        guardada.casas(&mut g, &mut volta);
        assert_eq!(volta, l.casas[..6]);
        assert!(guardada.segue);
        assert!(size_of::<Celula>() <= 20, "a casa cresceu para {}", size_of::<Celula>());
    }

    #[test]
    fn fundo_pintado_nao_some() {
        let g = Grupos::default();
        let mut l = Linha::nova(5, Estilo::default());
        l.casas[3] = Celula::vazia(Estilo { fundo: Cor::Indice(4), ..Default::default() });
        assert_eq!(l.cheias(), 4);
        assert_eq!(Guardada::de(&l, &g).largura(), 4);
    }
}
