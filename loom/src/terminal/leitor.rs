//! Separa o que chega do programa em texto, controles e sequências. Aqui só se corta: quem
//! entende cada sequência é a grade.

/// Os números de uma sequência. Os que vieram depois de dois pontos pertencem ao anterior.
#[derive(Clone, Copy, Default)]
pub struct Numeros {
    valores: [u32; Self::TETO],
    quantos: usize,
    /// Um bit ligado em cada valor que é parte do anterior.
    partes: u32,
}

impl Numeros {
    const TETO: usize = 32;

    pub fn quantos(&self) -> usize {
        self.quantos
    }

    /// O valor, ou o padrão quando falta ou veio zero.
    pub fn ou(&self, i: usize, padrao: u32) -> u32 {
        match self.valores[..self.quantos].get(i) {
            Some(0) | None => padrao,
            Some(v) => *v,
        }
    }

    pub fn em(&self, i: usize) -> u32 {
        self.valores[..self.quantos].get(i).copied().unwrap_or(0)
    }

    /// Cada parâmetro com as partes dele.
    pub fn grupos(&self) -> impl Iterator<Item = &[u32]> {
        let mut i = 0;
        std::iter::from_fn(move || {
            if i >= self.quantos {
                return None;
            }
            let de = i;
            i += 1;
            while i < self.quantos && self.partes & (1 << i) != 0 {
                i += 1;
            }
            Some(&self.valores[de..i])
        })
    }

    fn zerar(&mut self) {
        self.valores[0] = 0;
        self.quantos = 0;
        self.partes = 0;
    }

    fn algarismo(&mut self, b: u8) {
        if self.quantos == 0 {
            self.quantos = 1;
        }
        let v = &mut self.valores[self.quantos - 1];
        *v = v.saturating_mul(10).saturating_add((b - b'0') as u32).min(0xFF_FFFF);
    }

    fn separar(&mut self, parte: bool) {
        if self.quantos == 0 {
            self.quantos = 1;
        }
        if self.quantos < Self::TETO {
            self.valores[self.quantos] = 0;
            if parte {
                self.partes |= 1 << self.quantos;
            }
            self.quantos += 1;
        }
    }
}

/// Uma sequência CSI ou DCS já inteira.
#[derive(Clone, Copy, Default)]
pub struct Sequencia {
    pub numeros: Numeros,
    /// O sinal que abre as sequências particulares: `?`, `>`, `<` ou `=`. Zero é nenhum.
    pub abre: u8,
    /// O sinal que vem antes da letra final. Zero é nenhum.
    pub meio: u8,
}

pub trait Destino {
    fn texto(&mut self, t: &str);
    fn controle(&mut self, b: u8);
    fn esc(&mut self, meio: u8, fim: u8);
    fn csi(&mut self, s: &Sequencia, fim: u8);
    fn osc(&mut self, dado: &[u8]);
    fn dcs(&mut self, s: &Sequencia, fim: u8, dado: &[u8]);
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
enum Estado {
    #[default]
    Chao,
    Esc,
    EscMeio,
    Csi,
    CsiIgnora,
    Osc,
    Dcs,
    DcsDado,
    /// Textos que não interessam: APC, PM e SOS.
    Ignora,
}

/// Até onde um texto dentro de uma sequência é guardado. Cabe uma cópia grande por OSC 52.
const TETO_DO_DADO: usize = 4 << 20;

#[derive(Default)]
pub struct Leitor {
    estado: Estado,
    s: Sequencia,
    dado: Vec<u8>,
    fim_do_dcs: u8,
    /// Chegou um ESC dentro de um texto: a barra invertida fecha.
    esc_no_dado: bool,
    /// Pedaço de uma letra que ficou para a próxima leitura.
    metade: [u8; 4],
    na_metade: usize,
}

impl Leitor {
    pub fn alimentar(&mut self, mut b: &[u8], d: &mut impl Destino) {
        while !b.is_empty() {
            let usados = match self.estado {
                Estado::Chao => self.chao(b, d),
                Estado::Osc | Estado::DcsDado | Estado::Ignora => self.no_dado(b, d),
                _ => {
                    self.passo(b[0], d);
                    1
                }
            };
            b = &b[usados..];
        }
    }

    fn chao(&mut self, b: &[u8], d: &mut impl Destino) -> usize {
        if self.na_metade > 0 {
            return self.completar(b, d);
        }
        let fim = b.iter().position(|x| *x < 0x20 || *x == 0x7F).unwrap_or(b.len());
        if fim == 0 {
            self.passo(b[0], d);
            return 1;
        }
        let mut t = &b[..fim];
        loop {
            match std::str::from_utf8(t) {
                Ok(s) => {
                    if !s.is_empty() {
                        d.texto(s);
                    }
                    break;
                }
                Err(e) => {
                    let (bom, resto) = t.split_at(e.valid_up_to());
                    if !bom.is_empty() {
                        d.texto(unsafe { std::str::from_utf8_unchecked(bom) });
                    }
                    match e.error_len() {
                        Some(n) => {
                            d.texto("\u{FFFD}");
                            t = &resto[n..];
                        }
                        // A letra acabou no fim da leitura: o resto dela vem na próxima.
                        None if fim == b.len() => {
                            self.metade[..resto.len()].copy_from_slice(resto);
                            self.na_metade = resto.len();
                            break;
                        }
                        None => {
                            d.texto("\u{FFFD}");
                            break;
                        }
                    }
                }
            }
        }
        fim
    }

    fn completar(&mut self, b: &[u8], d: &mut impl Destino) -> usize {
        if b[0] & 0xC0 != 0x80 {
            self.na_metade = 0;
            d.texto("\u{FFFD}");
            return 0;
        }
        self.metade[self.na_metade] = b[0];
        self.na_metade += 1;
        match std::str::from_utf8(&self.metade[..self.na_metade]) {
            Ok(s) => {
                d.texto(s);
                self.na_metade = 0;
            }
            Err(e) if e.error_len().is_some() || self.na_metade == 4 => {
                d.texto("\u{FFFD}");
                self.na_metade = 0;
            }
            Err(_) => {}
        }
        1
    }

    fn no_dado(&mut self, b: &[u8], d: &mut impl Destino) -> usize {
        if self.esc_no_dado {
            self.esc_no_dado = false;
            self.fechar_dado(d);
            if b[0] == b'\\' {
                return 1;
            }
            // Não era o fecho: é o começo de outra sequência.
            self.abrir_esc();
            return 0;
        }
        let fim = b.iter().position(|x| matches!(x, 0x07 | 0x18 | 0x1A | 0x1B)).unwrap_or(b.len());
        if self.estado != Estado::Ignora {
            let cabe = TETO_DO_DADO.saturating_sub(self.dado.len()).min(fim);
            self.dado.extend_from_slice(&b[..cabe]);
        }
        let Some(x) = b.get(fim) else { return fim };
        match x {
            0x1B => self.esc_no_dado = true,
            0x07 if self.estado == Estado::Osc => self.fechar_dado(d),
            0x07 => {}
            _ => {
                self.dado = Vec::new();
                self.estado = Estado::Chao;
            }
        }
        fim + 1
    }

    fn fechar_dado(&mut self, d: &mut impl Destino) {
        let dado = std::mem::take(&mut self.dado);
        match self.estado {
            Estado::Osc => d.osc(&dado),
            Estado::DcsDado => d.dcs(&self.s, self.fim_do_dcs, &dado),
            _ => {}
        }
        self.estado = Estado::Chao;
        // Uma cópia enorme não fica ocupando memória depois.
        if dado.capacity() < 4096 {
            self.dado = dado;
            self.dado.clear();
        }
    }

    fn abrir_esc(&mut self) {
        self.estado = Estado::Esc;
        self.s.abre = 0;
        self.s.meio = 0;
        self.s.numeros.zerar();
    }

    fn passo(&mut self, b: u8, d: &mut impl Destino) {
        match b {
            0x1B => return self.abrir_esc(),
            0x18 | 0x1A => {
                self.estado = Estado::Chao;
                return;
            }
            // Os controles valem mesmo no meio de uma sequência.
            0..=0x1F => return d.controle(b),
            0x7F => return,
            _ => {}
        }
        match self.estado {
            Estado::Esc => match b {
                b'[' => self.estado = Estado::Csi,
                b']' => self.estado = Estado::Osc,
                b'P' => self.estado = Estado::Dcs,
                b'X' | b'^' | b'_' => self.estado = Estado::Ignora,
                0x20..=0x2F => {
                    self.s.meio = b;
                    self.estado = Estado::EscMeio;
                }
                _ => {
                    self.estado = Estado::Chao;
                    d.esc(0, b);
                }
            },
            Estado::EscMeio => {
                if b >= 0x30 {
                    self.estado = Estado::Chao;
                    d.esc(self.s.meio, b);
                }
            }
            Estado::Csi | Estado::Dcs => match b {
                b'0'..=b'9' => self.s.numeros.algarismo(b),
                b';' | b':' => self.s.numeros.separar(b == b':'),
                b'<'..=b'?' if self.s.numeros.quantos == 0 && self.s.abre == 0 => self.s.abre = b,
                b'<'..=b'?' => self.estado = Estado::CsiIgnora,
                0x20..=0x2F => self.s.meio = b,
                0x40..=0x7E if self.estado == Estado::Dcs => {
                    self.fim_do_dcs = b;
                    self.estado = Estado::DcsDado;
                }
                0x40..=0x7E => {
                    self.estado = Estado::Chao;
                    d.csi(&self.s, b);
                }
                _ => self.estado = Estado::CsiIgnora,
            },
            Estado::CsiIgnora => {
                if (0x40..=0x7E).contains(&b) {
                    self.estado = Estado::Chao;
                }
            }
            Estado::Chao | Estado::Osc | Estado::DcsDado | Estado::Ignora => {}
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[derive(Default)]
    struct Diario(Vec<String>);

    impl Destino for Diario {
        fn texto(&mut self, t: &str) {
            match self.0.last_mut() {
                Some(u) if u.starts_with("t:") => u.push_str(t),
                _ => self.0.push(format!("t:{t}")),
            }
        }
        fn controle(&mut self, b: u8) {
            self.0.push(format!("c:{b}"));
        }
        fn esc(&mut self, m: u8, f: u8) {
            self.0.push(format!("e:{}{}", if m > 0 { (m as char).to_string() } else { String::new() }, f as char));
        }
        fn csi(&mut self, s: &Sequencia, f: u8) {
            let n: Vec<String> = s.numeros.grupos().map(|g| g.iter().map(u32::to_string).collect::<Vec<_>>().join(":")).collect();
            let sinal = |b: u8| if b > 0 { (b as char).to_string() } else { String::new() };
            self.0.push(format!("s:{}{}{}{}", sinal(s.abre), n.join(";"), sinal(s.meio), f as char));
        }
        fn osc(&mut self, d: &[u8]) {
            self.0.push(format!("o:{}", String::from_utf8_lossy(d)));
        }
        fn dcs(&mut self, s: &Sequencia, f: u8, d: &[u8]) {
            self.0.push(format!("d:{}{}{}", if s.meio > 0 { (s.meio as char).to_string() } else { String::new() }, f as char, String::from_utf8_lossy(d)));
        }
    }

    fn ler(b: &[u8]) -> Vec<String> {
        let mut d = Diario::default();
        Leitor::default().alimentar(b, &mut d);
        // O corte da leitura nunca muda o resultado.
        for tamanho in 1..=3 {
            let mut p = Diario::default();
            let mut l = Leitor::default();
            for c in b.chunks(tamanho) {
                l.alimentar(c, &mut p);
            }
            assert_eq!(p.0, d.0, "em pedaços de {tamanho}");
        }
        d.0
    }

    #[test]
    fn separa_tudo() {
        assert_eq!(ler("olá\r\n".as_bytes()), ["t:olá", "c:13", "c:10"]);
        assert_eq!(ler(b"\x1b[1;38:2:1:2:3;mX"), ["s:1;38:2:1:2:3;0m", "t:X"]);
        assert_eq!(ler(b"\x1b[?25h\x1b[>4;2m\x1b[ q\x1b[2$p"), ["s:?25h", "s:>4;2m", "s: q", "s:2$p"]);
        assert_eq!(ler(b"\x1b]0;um\x07\x1b]8;;http://a\x1b\\b"), ["o:0;um", "o:8;;http://a", "t:b"]);
        assert_eq!(ler(b"\x1b]0;um\x1b[31mb"), ["o:0;um", "s:31m", "t:b"]);
        assert_eq!(ler(b"\x1bP$qm\x1b\\a\x1b_segredo\x07x\x1b\\b"), ["d:$qm", "t:ab"]);
        assert_eq!(ler(b"\x1b(0\x1b7\x1b="), ["e:(0", "e:7", "e:="]);
        assert_eq!(ler(b"\x1b[12\r;5H"), ["c:13", "s:12;5H"]);
        assert_eq!(ler(b"\x1b[1?2ha"), ["t:a"]);
        assert_eq!(ler(b"\x1b[31\x18a"), ["t:a"]);
    }

    #[test]
    fn letra_quebrada_vira_sinal_de_duvida() {
        assert_eq!(ler(b"a\xFFb"), ["t:a\u{FFFD}b"]);
        assert_eq!(ler(b"a\xE2\x82b"), ["t:a\u{FFFD}b"]);
        assert_eq!(ler("é🎉漢".as_bytes()), ["t:é🎉漢"]);
        assert_eq!(ler(b"\xE2\x82\x1b[m"), ["t:\u{FFFD}", "s:m"]);
    }

    #[test]
    fn muitos_numeros_nao_derrubam() {
        let s = format!("\x1b[{}mX", "1;".repeat(200));
        assert_eq!(ler(s.as_bytes()).len(), 2);
        assert_eq!(ler(b"\x1b[99999999999999999999Aa")[1], "t:a");
    }
}
