//! Frases, datas e limpeza de texto.
use chrono::{DateTime, Datelike, Local, TimeZone};

/// Minúsculas e sem acento, para comparar.
pub fn sem_acento(texto: &str) -> String {
    texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Quantidade com o nome certo: 1 commit, 2 commits.
pub fn plural(quantos: usize, um: &str, varios: &str) -> String {
    format!("{} {}", milhar(quantos), if quantos == 1 { um } else { varios })
}

/// 12345 vira 12.345.
pub fn milhar(n: usize) -> String {
    let t = n.to_string();
    let mut s = String::with_capacity(t.len() + t.len() / 3);
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            s.push('.');
        }
        s.push(c);
    }
    s
}

/// Um número com vírgula e sem zeros à toa.
pub fn decimal(v: f32, casas: usize) -> String {
    let s = format!("{v:.casas$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.replace('.', t(",", ".")) }
}

static INGLES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Para os apps que falam as duas línguas. Vale também para o que a base escreve.
pub fn em_ingles(sim: bool) {
    INGLES.store(sim, std::sync::atomic::Ordering::Relaxed);
}

/// O texto na língua de agora.
pub fn t<'a>(pt: &'a str, en: &'a str) -> &'a str {
    if INGLES.load(std::sync::atomic::Ordering::Relaxed) { en } else { pt }
}
/// Lê o que a pessoa escreveu num campo de número, com vírgula ou ponto e com a unidade ou sem ela.
pub fn ler_decimal(t: &str) -> Option<f32> {
    let t = t.trim().trim_end_matches(|c: char| c.is_alphabetic() || c == '"' || c == '%' || c.is_whitespace());
    t.replace(',', ".").parse().ok().filter(|v: &f32| v.is_finite())
}

pub fn tamanho(bytes: u64) -> String {
    const NOMES: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024. && i < NOMES.len() - 1 {
        v /= 1024.;
        i += 1;
    }
    if i == 0 || v >= 100. { format!("{v:.0} {}", NOMES[i]) } else { format!("{v:.1} {}", NOMES[i]).replace('.', ",") }
}

pub fn agora() -> i64 {
    Local::now().timestamp()
}

fn local(quando: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(quando, 0).single()
}

/// Há quanto tempo foi, em poucas palavras.
pub fn faz(quando: i64) -> String {
    faz_desde(quando, agora())
}

pub fn faz_desde(quando: i64, agora: i64) -> String {
    if quando <= 0 {
        return "nunca".into();
    }
    let passou = agora - quando;
    match passou {
        ..-60 => "no futuro".into(),
        ..45 => "agora".into(),
        ..3600 => format!("há {} min", (passou / 60).max(1)),
        ..86_400 => format!("há {} h", passou / 3600),
        ..172_800 => "ontem".into(),
        ..2_592_000 => format!("há {} dias", passou / 86_400),
        ..5_184_000 => "há 1 mês".into(),
        ..31_536_000 => format!("há {} meses", passou / 2_592_000),
        ..63_072_000 => "há 1 ano".into(),
        _ => format!("há {} anos", passou / 31_536_000),
    }
}

/// 21/12/2026 14:03
pub fn data_e_hora(quando: i64) -> String {
    local(quando).map_or_else(String::new, |d| d.format("%d/%m/%Y %H:%M").to_string())
}

pub fn hora(quando: i64) -> String {
    local(quando).map_or_else(String::new, |d| d.format("%H:%M").to_string())
}

/// O nome do dia numa linha do tempo: Hoje, Ontem, o dia da semana ou a data.
pub fn dia(quando: i64) -> String {
    let (Some(d), Some(h)) = (local(quando), local(agora())) else { return String::new() };
    const SEMANA: [&str; 7] = ["Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado", "Domingo"];
    const MESES: [&str; 12] =
        ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
    match (h.date_naive() - d.date_naive()).num_days() {
        ..=0 => "Hoje".into(),
        1 => "Ontem".into(),
        2..=6 => SEMANA[d.weekday().num_days_from_monday() as usize].into(),
        _ if d.year() == h.year() => format!("{} de {}", d.day(), MESES[d.month0() as usize]),
        _ => format!("{} de {} de {}", d.day(), MESES[d.month0() as usize], d.year()),
    }
}

/// Letras invisíveis ou que invertem a direção, usadas para disfarçar um texto.
fn disfarce(c: char) -> bool {
    matches!(c, '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{100000}'..='\u{10ffff}')
}

/// Texto de fora pronto para uma linha: sem controle, sem quebra e sem disfarce.
pub fn limpo(texto: &str) -> String {
    limpar(texto, |_| false)
}

/// O mesmo para um bloco, guardando quebras de linha e tabulação.
pub fn bloco_limpo(texto: &str) -> String {
    limpar(&texto.replace("\r\n", "\n"), |c| c == '\n' || c == '\t')
}

fn limpar(texto: &str, guarda: impl Fn(char) -> bool) -> String {
    if texto.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        return texto.to_owned();
    }
    texto
        .chars()
        .map(|c| match c {
            c if guarda(c) => c,
            '\t' | '\n' | '\r' | '\u{b}' | '\u{c}' => ' ',
            c if c.is_control() || disfarce(c) => '\u{fffd}',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numeros() {
        assert_eq!(milhar(0), "0");
        assert_eq!(milhar(999), "999");
        assert_eq!(milhar(1000), "1.000");
        assert_eq!(milhar(1_234_567), "1.234.567");
        assert_eq!(plural(1, "commit", "commits"), "1 commit");
        assert_eq!(plural(0, "commit", "commits"), "0 commits");
        assert_eq!(tamanho(900), "900 B");
        assert_eq!(tamanho(1536), "1,5 KB");
        assert_eq!(tamanho(5 * 1024 * 1024 * 1024), "5,0 GB");
    }

    #[test]
    fn tempo_passado() {
        let a = 1_700_000_000;
        let casos = [(0, "agora"), (60, "há 1 min"), (3599, "há 59 min"), (7200, "há 2 h"), (90_000, "ontem"), (3 * 86_400, "há 3 dias"), (40 * 86_400, "há 1 mês"), (70 * 86_400, "há 2 meses"), (400 * 86_400, "há 1 ano"), (800 * 86_400, "há 2 anos")];
        for (atras, texto) in casos {
            assert_eq!(faz_desde(a - atras, a), texto, "{atras}");
        }
        assert_eq!(faz_desde(0, a), "nunca");
        assert_eq!(faz_desde(a + 500, a), "no futuro");
    }

    #[test]
    fn limpeza() {
        assert_eq!(limpo("abc"), "abc");
        assert_eq!(limpo("a\u{202e}b"), "a\u{fffd}b");
        assert_eq!(limpo("a\nb\tc"), "a b c");
        assert_eq!(limpo("a\u{1b}[31m"), "a\u{fffd}[31m");
        assert_eq!(limpo("👩‍💻 ação"), "👩‍💻 ação");
        assert_eq!(bloco_limpo("a\r\nb\tc"), "a\nb\tc");
    }
}
