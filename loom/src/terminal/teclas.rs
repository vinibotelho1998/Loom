//! Das teclas e do rato para o que os programas esperam receber.
use super::grade::{Modos, Rato};
use egui::{Key, Modifiers};

/// Uma tecla que desceu ou subiu, com o texto que ela escreveria.
#[derive(Clone, Debug, Default)]
pub struct Toque {
    pub tecla: Option<Key>,
    pub texto: String,
    pub mods: Modifiers,
    pub solta: bool,
    pub repete: bool,
}

/// O que o protocolo do kitty pode ligar.
mod kitty {
    pub const DISTINGUE: u8 = 1;
    pub const EVENTOS: u8 = 2;
    pub const ALTERNATIVAS: u8 = 4;
    pub const TUDO: u8 = 8;
    pub const TEXTO: u8 = 16;
}

enum Forma {
    /// CSI número u
    Numero(u32),
    /// CSI número ~
    Til(u8),
    /// CSI letra, ou SS3 letra
    Letra(u8, bool),
}

fn especial(k: Key) -> Option<Forma> {
    use Forma::*;
    Some(match k {
        Key::Escape => Numero(27),
        Key::Enter => Numero(13),
        Key::Tab => Numero(9),
        Key::Backspace => Numero(127),
        Key::Insert => Til(2),
        Key::Delete => Til(3),
        Key::PageUp => Til(5),
        Key::PageDown => Til(6),
        Key::ArrowUp => Letra(b'A', true),
        Key::ArrowDown => Letra(b'B', true),
        Key::ArrowRight => Letra(b'C', true),
        Key::ArrowLeft => Letra(b'D', true),
        Key::Home => Letra(b'H', true),
        Key::End => Letra(b'F', true),
        Key::F1 => Letra(b'P', false),
        Key::F2 => Letra(b'Q', false),
        Key::F3 => Letra(b'R', false),
        Key::F4 => Letra(b'S', false),
        Key::F5 => Til(15),
        Key::F6 => Til(17),
        Key::F7 => Til(18),
        Key::F8 => Til(19),
        Key::F9 => Til(20),
        Key::F10 => Til(21),
        Key::F11 => Til(23),
        Key::F12 => Til(24),
        Key::F13 => Til(25),
        Key::F14 => Til(26),
        Key::F15 => Til(28),
        Key::F16 => Til(29),
        Key::F17 => Til(31),
        Key::F18 => Til(32),
        Key::F19 => Til(33),
        Key::F20 => Til(34),
        _ => return None,
    })
}

/// A letra que a tecla escreve sem nada apertado junto.
fn letra_da_tecla(k: Key) -> Option<char> {
    Some(match k {
        Key::Space => ' ',
        Key::Minus => '-',
        Key::Plus => '+',
        Key::Equals => '=',
        Key::Comma => ',',
        Key::Period => '.',
        Key::Slash => '/',
        Key::Backslash => '\\',
        Key::Semicolon => ';',
        Key::Colon => ':',
        Key::Quote => '\'',
        Key::Backtick => '`',
        Key::OpenBracket => '[',
        Key::CloseBracket => ']',
        Key::OpenCurlyBracket => '{',
        Key::CloseCurlyBracket => '}',
        Key::Pipe => '|',
        Key::Questionmark => '?',
        Key::Exclamationmark => '!',
        _ => {
            let n = k.name();
            let mut l = n.chars();
            match (l.next(), l.next()) {
                (Some(c), None) if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
                _ => return None,
            }
        }
    })
}

fn numero_dos_mods(m: Modifiers) -> u8 {
    1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8
}

/// O controle que Ctrl com uma letra produz.
fn controle(l: char) -> Option<u8> {
    Some(match l {
        'a'..='z' => l as u8 - b'a' + 1,
        ' ' | '2' | '@' => 0,
        '3' | '[' | '{' => 0x1B,
        '4' | '\\' | '|' => 0x1C,
        '5' | ']' | '}' => 0x1D,
        '6' | '^' => 0x1E,
        '7' | '/' | '-' | '_' | '?' => 0x1F,
        '8' => 0x7F,
        _ => return None,
    })
}

/// O que mandar para o programa. Vazio quando não há nada a mandar.
pub fn da_tecla(t: &Toque, modos: &Modos, camadas: u8) -> Vec<u8> {
    let m = t.mods;
    if camadas & (kitty::DISTINGUE | kitty::TUDO | kitty::EVENTOS) != 0
        && let Some(v) = do_kitty(t, modos, camadas)
    {
        return v;
    }
    if t.solta {
        return Vec::new();
    }
    let n = numero_dos_mods(m);
    let com_alt = |v: &[u8]| if m.alt { [b"\x1b", v].concat() } else { v.to_vec() };
    let Some(k) = t.tecla else { return t.texto.as_bytes().to_vec() };
    // Quem ligou modifyOtherKeys quer saber de cada combinação.
    if modos.outras_teclas > 0 && n > 1 {
        let codigo = match k {
            Key::Enter => Some(13),
            Key::Tab => Some(9),
            Key::Backspace if modos.outras_teclas > 1 => Some(127),
            Key::Escape if modos.outras_teclas > 1 => Some(27),
            _ if m.ctrl || m.alt => letra_da_tecla(k).filter(|l| modos.outras_teclas > 1 || m.shift && !l.is_ascii_alphabetic()).map(|l| if m.shift { l.to_ascii_uppercase() } else { l } as u32),
            _ => None,
        };
        if let Some(c) = codigo {
            return format!("\x1b[27;{n};{c}~").into_bytes();
        }
    }
    match k {
        // Quebra de linha sem enviar, como os agentes esperam.
        Key::Enter if m.shift || m.alt => return b"\x1b\r".to_vec(),
        Key::Enter => return b"\r".to_vec(),
        Key::Tab if m.shift => return b"\x1b[Z".to_vec(),
        Key::Tab => return com_alt(b"\t"),
        Key::Backspace if m.ctrl => return com_alt(b"\x08"),
        Key::Backspace => return com_alt(b"\x7f"),
        Key::Escape => return com_alt(b"\x1b"),
        _ => {}
    }
    match especial(k) {
        Some(Forma::Til(c)) if n > 1 => return format!("\x1b[{c};{n}~").into_bytes(),
        Some(Forma::Til(c)) => return format!("\x1b[{c}~").into_bytes(),
        Some(Forma::Letra(l, _)) if n > 1 => return format!("\x1b[1;{n}{}", l as char).into_bytes(),
        Some(Forma::Letra(l, anda)) => return vec![0x1B, if anda && !modos.setas_de_aplicacao { b'[' } else { b'O' }, l],
        _ => {}
    }
    if m.ctrl
        && let Some(c) = letra_da_tecla(k).and_then(controle)
    {
        return com_alt(&[c]);
    }
    if m.alt && !m.ctrl {
        let l = if t.texto.is_empty() { letra_da_tecla(k).map(|l| if m.shift { l.to_ascii_uppercase() } else { l }).map(String::from).unwrap_or_default() } else { t.texto.clone() };
        return if l.is_empty() { Vec::new() } else { com_alt(l.as_bytes()) };
    }
    t.texto.as_bytes().to_vec()
}

fn do_kitty(t: &Toque, modos: &Modos, camadas: u8) -> Option<Vec<u8>> {
    let k = t.tecla?;
    let tudo = camadas & kitty::TUDO != 0;
    let eventos = camadas & kitty::EVENTOS != 0;
    if t.solta && !eventos {
        return Some(Vec::new());
    }
    let n = numero_dos_mods(t.mods);
    let evento = if !eventos {
        ""
    } else if t.solta {
        ":3"
    } else if t.repete {
        ":2"
    } else {
        ""
    };
    let com_mods = n > 1 || !evento.is_empty();
    match especial(k) {
        Some(Forma::Numero(c)) => {
            // Enter, Tab e Backspace sozinhos continuam como sempre, senão o shell fica sem saída.
            if c != 27 && !tudo {
                if t.solta {
                    return Some(Vec::new());
                }
                if n == 1 {
                    return None;
                }
            }
            if c == 27 && camadas & (kitty::DISTINGUE | kitty::TUDO) == 0 && !t.solta {
                return None;
            }
            return Some(if com_mods { format!("\x1b[{c};{n}{evento}u") } else { format!("\x1b[{c}u") }.into_bytes());
        }
        Some(Forma::Til(c)) => return Some(if com_mods { format!("\x1b[{c};{n}{evento}~") } else { format!("\x1b[{c}~") }.into_bytes()),
        // F3 no formato antigo se confunde com a resposta da posição do cursor.
        Some(Forma::Letra(b'R', _)) => return Some(if com_mods { format!("\x1b[13;{n}{evento}~") } else { "\x1b[13~".into() }.into_bytes()),
        Some(Forma::Letra(l, anda)) => {
            return Some(match com_mods {
                true => format!("\x1b[1;{n}{evento}{}", l as char).into_bytes(),
                false => vec![0x1B, if anda && !modos.setas_de_aplicacao { b'[' } else { b'O' }, l],
            });
        }
        None => {}
    }
    let l = letra_da_tecla(k)?;
    let texto = !t.texto.is_empty() && !t.mods.ctrl && !t.mods.alt;
    if !tudo && (texto || !t.mods.ctrl && !t.mods.alt) {
        // Letra comum continua letra comum; soltar só se conta a quem pediu tudo.
        return if t.solta { Some(Vec::new()) } else { None };
    }
    if camadas & (kitty::DISTINGUE | kitty::TUDO) == 0 {
        return None;
    }
    let mut c = (l as u32).to_string();
    if camadas & kitty::ALTERNATIVAS != 0
        && t.mods.shift
        && let Some(s) = t.texto.chars().next().filter(|s| *s != l).or(l.is_ascii_lowercase().then(|| l.to_ascii_uppercase()))
    {
        c.push_str(&format!(":{}", s as u32));
    }
    let falado = if camadas & kitty::TEXTO != 0 && texto && !t.solta { t.texto.chars().map(|l| (l as u32).to_string()).collect::<Vec<_>>().join(":") } else { String::new() };
    Some(
        match (com_mods, falado.is_empty()) {
            (false, true) => format!("\x1b[{c}u"),
            (true, true) => format!("\x1b[{c};{n}{evento}u"),
            (_, false) => format!("\x1b[{c};{}{evento};{falado}u", if com_mods { n.to_string() } else { String::new() }),
        }
        .into_bytes(),
    )
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Acao {
    Aperta,
    Solta,
    /// Andou, com o botão apertado ou sem nenhum.
    Anda,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Botao {
    Esquerdo,
    Meio,
    Direito,
    Nenhum,
    RodaCima,
    RodaBaixo,
    RodaEsquerda,
    RodaDireita,
}

/// Onde o rato está, em casas e em pontos da tela a partir de zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lugar {
    pub col: usize,
    pub lin: usize,
    pub x: u32,
    pub y: u32,
}

/// O programa quer saber deste gesto?
pub fn do_rato(acao: Acao, botao: Botao, onde: Lugar, mods: Modifiers, m: &Modos) -> Option<Vec<u8>> {
    let roda = matches!(botao, Botao::RodaCima | Botao::RodaBaixo | Botao::RodaEsquerda | Botao::RodaDireita);
    let serve = match m.rato {
        Rato::Nada => false,
        Rato::Antigo => acao == Acao::Aperta,
        Rato::Clique => acao != Acao::Anda,
        Rato::Arraste => acao != Acao::Anda || botao != Botao::Nenhum,
        Rato::Tudo => true,
    };
    if !serve || roda && acao != Acao::Aperta {
        return None;
    }
    let mut b = match botao {
        Botao::Esquerdo => 0,
        Botao::Meio => 1,
        Botao::Direito => 2,
        Botao::Nenhum => 3,
        Botao::RodaCima => 64,
        Botao::RodaBaixo => 65,
        Botao::RodaEsquerda => 66,
        Botao::RodaDireita => 67,
    };
    if acao == Acao::Anda {
        b += 32;
    }
    if m.rato != Rato::Antigo {
        b += 4 * mods.shift as u32 + 8 * mods.alt as u32 + 16 * mods.ctrl as u32;
    }
    if m.rato_sgr {
        let (x, y) = if m.rato_em_pontos { (onde.x + 1, onde.y + 1) } else { (onde.col as u32 + 1, onde.lin as u32 + 1) };
        return Some(format!("\x1b[<{b};{x};{y}{}", if acao == Acao::Solta { 'm' } else { 'M' }).into_bytes());
    }
    // O formato antigo não diz qual botão soltou, nem passa da coluna 223.
    if acao == Acao::Solta {
        b = b & !3 | 3;
    }
    let casa = |n: usize| (n < 223).then_some(33 + n as u8);
    Some(vec![0x1B, b'[', b'M', 32 + b as u8, casa(onde.col)?, casa(onde.lin)?])
}

/// O texto colado, do jeito que o programa pediu.
pub fn da_colagem(texto: &str, marcada: bool) -> Vec<u8> {
    let t = texto.replace("\r\n", "\r").replace('\n', "\r");
    if marcada {
        // Um texto com o fecho escondido dentro sairia da colagem e rodaria como digitado.
        format!("\x1b[200~{}\x1b[201~", t.replace('\x1b', "\u{241B}")).into_bytes()
    } else {
        t.into_bytes()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn t(k: Key, m: Modifiers, texto: &str) -> Toque {
        Toque { tecla: Some(k), texto: texto.into(), mods: m, ..Default::default() }
    }

    fn de(q: &Toque, camadas: u8) -> String {
        String::from_utf8(da_tecla(q, &Modos::default(), camadas)).unwrap()
    }

    const N: Modifiers = Modifiers::NONE;
    const C: Modifiers = Modifiers::CTRL;
    const A: Modifiers = Modifiers::ALT;
    const S: Modifiers = Modifiers::SHIFT;

    #[test]
    fn teclas_de_sempre() {
        for (q, esperado) in [
            (t(Key::A, N, "a"), "a"),
            (t(Key::C, C, ""), "\x03"),
            (t(Key::B, A, "b"), "\x1bb"),
            (t(Key::Space, C, ""), "\0"),
            (t(Key::Slash, C, ""), "\x1f"),
            (t(Key::Enter, N, ""), "\r"),
            (t(Key::Enter, S, ""), "\x1b\r"),
            (t(Key::Tab, S, ""), "\x1b[Z"),
            (t(Key::Backspace, N, ""), "\x7f"),
            (t(Key::ArrowUp, N, ""), "\x1b[A"),
            (t(Key::ArrowLeft, C, ""), "\x1b[1;5D"),
            (t(Key::Delete, N, ""), "\x1b[3~"),
            (t(Key::F5, S, ""), "\x1b[15;2~"),
            (t(Key::F1, N, ""), "\x1bOP"),
        ] {
            assert_eq!(de(&q, 0), esperado, "{q:?}");
        }
        let m = Modos { setas_de_aplicacao: true, ..Default::default() };
        assert_eq!(da_tecla(&t(Key::ArrowUp, N, ""), &m, 0), b"\x1bOA");
        assert_eq!(da_tecla(&Toque { solta: true, ..t(Key::A, N, "") }, &m, 0), b"");
        assert_eq!(da_tecla(&Toque { texto: "ção".into(), ..Default::default() }, &m, 0), "ção".as_bytes());
        let m = Modos { outras_teclas: 2, ..Default::default() };
        assert_eq!(da_tecla(&t(Key::Enter, S, ""), &m, 0), b"\x1b[27;2;13~");
        assert_eq!(da_tecla(&t(Key::I, C, ""), &m, 0), b"\x1b[27;5;105~");
    }

    #[test]
    fn protocolo_do_kitty() {
        for (q, camadas, esperado) in [
            (t(Key::A, N, "a"), 1, "a"),
            (t(Key::A, S, "A"), 1, "A"),
            (t(Key::Escape, N, ""), 1, "\x1b[27u"),
            (t(Key::Enter, N, ""), 1, "\r"),
            (t(Key::Enter, S, ""), 1, "\x1b[13;2u"),
            (t(Key::C, C, ""), 1, "\x1b[99;5u"),
            (t(Key::B, A, "b"), 1, "\x1b[98;3u"),
            (t(Key::ArrowUp, N, ""), 1, "\x1b[A"),
            (t(Key::ArrowUp, C, ""), 1, "\x1b[1;5A"),
            (t(Key::F3, N, ""), 1, "\x1b[13~"),
            (t(Key::A, N, "a"), 8, "\x1b[97u"),
            (t(Key::A, N, "a"), 24, "\x1b[97;;97u"),
            (t(Key::A, S, "A"), 28, "\x1b[97:65;2;65u"),
            (Toque { solta: true, ..t(Key::A, N, "") }, 3, ""),
            (Toque { solta: true, ..t(Key::ArrowUp, N, "") }, 3, "\x1b[1;1:3A"),
            (Toque { repete: true, ..t(Key::A, N, "a") }, 10, "\x1b[97;1:2u"),
            (Toque { solta: true, ..t(Key::A, N, "") }, 10, "\x1b[97;1:3u"),
        ] {
            assert_eq!(de(&q, camadas), esperado, "{q:?} com {camadas}");
        }
    }

    #[test]
    fn rato_e_colagem() {
        let l = Lugar { col: 4, lin: 2, x: 40, y: 50 };
        let mut m = Modos { rato: Rato::Clique, rato_sgr: true, ..Default::default() };
        let s = |v: Option<Vec<u8>>| v.map(|v| String::from_utf8_lossy(&v).into_owned());
        assert_eq!(s(do_rato(Acao::Aperta, Botao::Esquerdo, l, N, &m)).unwrap(), "\x1b[<0;5;3M");
        assert_eq!(s(do_rato(Acao::Solta, Botao::Direito, l, C, &m)).unwrap(), "\x1b[<18;5;3m");
        assert_eq!(s(do_rato(Acao::Anda, Botao::Esquerdo, l, N, &m)), None);
        assert_eq!(s(do_rato(Acao::Aperta, Botao::RodaCima, l, N, &m)).unwrap(), "\x1b[<64;5;3M");
        m.rato = Rato::Tudo;
        assert_eq!(s(do_rato(Acao::Anda, Botao::Nenhum, l, N, &m)).unwrap(), "\x1b[<35;5;3M");
        m.rato_em_pontos = true;
        assert_eq!(s(do_rato(Acao::Aperta, Botao::Esquerdo, l, N, &m)).unwrap(), "\x1b[<0;41;51M");
        m.rato_sgr = false;
        assert_eq!(do_rato(Acao::Aperta, Botao::Esquerdo, l, N, &m).unwrap(), b"\x1b[M %#");
        assert!(do_rato(Acao::Aperta, Botao::Esquerdo, Lugar { col: 300, ..l }, N, &m).is_none());
        assert_eq!(da_colagem("a\nb\r\nc", false), b"a\rb\rc");
        assert_eq!(da_colagem("a\x1b[201~b", true), "\x1b[200~a\u{241B}[201~b\x1b[201~".as_bytes());
    }
}
