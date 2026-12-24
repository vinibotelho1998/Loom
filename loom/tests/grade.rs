//! A grade, conferida caso a caso.
use loom::terminal::{Aviso, Celula, Cor, Rato, Sinal, Terminal, marca};

fn novo(cols: usize, rows: usize, t: &str) -> Terminal {
    let mut x = Terminal::novo(cols, rows, 1000);
    x.alimentar(t.as_bytes());
    x
}

fn linhas(t: &mut Terminal) -> Vec<String> {
    (t.primeira()..t.fim()).map(|l| t.texto_da_linha(l).0.trim_end().to_owned()).collect()
}

fn tela(t: &mut Terminal) -> Vec<String> {
    let acima = t.acima();
    linhas(t).split_off(acima)
}

fn cursor(t: &Terminal) -> (usize, usize) {
    (t.cursor().col, t.cursor().lin)
}

fn casa(t: &mut Terminal, lin: usize, col: usize) -> Celula {
    let mut c = Vec::new();
    let topo = t.topo_da_tela();
    t.linha(topo + lin as u64, &mut c);
    c[col]
}

#[test]
fn cada_texto_novo_avisa_a_pintura() {
    let mut t = novo(20, 5, "");
    let mut antes = t.geracao();
    for x in ["a", "\r\n", "\x1b[2J", "\x1b[1;1Hb"] {
        t.alimentar(x.as_bytes());
        assert_ne!(t.geracao(), antes, "{x:?}");
        antes = t.geracao();
    }
    t.medida(20, 9);
    assert_ne!(t.geracao(), antes);
}

#[test]
fn escreve_quebra_e_rola() {
    let mut t = novo(5, 3, "abcdefg\r\num\r\ndois\r\ntres");
    assert_eq!(linhas(&mut t), ["abcde", "fg", "um", "dois", "tres"]);
    assert_eq!(t.acima(), 2);
    assert_eq!(cursor(&t), (4, 2));
    // Na última coluna o cursor espera a próxima letra para descer.
    let mut t = novo(5, 3, "abcde");
    assert_eq!(cursor(&t), (4, 0));
    t.alimentar(b"\r\nx");
    assert_eq!(tela(&mut t), ["abcde", "x", ""]);
}

#[test]
fn apaga_insere_e_tira() {
    let mut t = novo(8, 3, "abcdefgh\x1b[1;3H\x1b[2P");
    assert_eq!(tela(&mut t)[0], "abefgh");
    t.alimentar(b"\x1b[3@");
    assert_eq!(tela(&mut t)[0], "ab   efg");
    t.alimentar(b"\x1b[1;4H\x1b[1K");
    assert_eq!(tela(&mut t)[0], "     efg");
    t.alimentar(b"\x1b[1;7H\x1b[K");
    assert_eq!(tela(&mut t)[0], "     e");
    let mut t = novo(4, 4, "1\r\n2\r\n3\r\n4\x1b[2;1H\x1b[L");
    assert_eq!(tela(&mut t), ["1", "", "2", "3"]);
    t.alimentar(b"\x1b[2M");
    assert_eq!(tela(&mut t), ["1", "3", "", ""]);
    assert_eq!(t.acima(), 0, "tirar linhas do meio não vira história");
}

#[test]
fn regiao_que_rola() {
    let mut t = novo(4, 5, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[4;1H\n");
    assert_eq!(tela(&mut t), ["a", "c", "d", "", "e"]);
    t.alimentar(b"\x1b[2;1H\x1bM");
    assert_eq!(tela(&mut t), ["a", "", "c", "d", "e"]);
    // Região que começa no topo manda para a história o que sai.
    let mut t = novo(4, 4, "a\r\nb\r\nc\r\nd\x1b[1;3r\x1b[3;1H\n\n");
    assert_eq!(linhas(&mut t), ["a", "b", "c", "", "", "d"]);
}

#[test]
fn outra_tela_nao_suja_a_de_sempre() {
    let mut t = novo(6, 3, "um\r\ndois\x1b[?1049h\x1b[Hvim\r\n\n\n\n\nfim");
    assert!(t.na_outra_tela());
    assert_eq!(t.acima(), 0);
    assert_eq!(tela(&mut t), ["", "", "fim"]);
    t.alimentar(b"\x1b[?1049l");
    assert_eq!(linhas(&mut t), ["um", "dois", ""]);
    assert_eq!(cursor(&t), (4, 1));
}

#[test]
fn letras_largas_e_compostas() {
    let mut t = novo(6, 3, "a漢b");
    assert!(casa(&mut t, 0, 1).estilo.tem(marca::LARGA));
    assert!(casa(&mut t, 0, 2).estilo.tem(marca::CAUDA));
    assert_eq!(cursor(&t), (4, 0));
    // Escrever em cima da metade apaga a letra inteira.
    t.alimentar(b"\x1b[1;3HX");
    assert_eq!(tela(&mut t)[0], "a Xb");
    // Não cabe no fim da linha: desce inteira e a linha continua sendo uma só.
    let mut t = novo(5, 3, "abcd漢");
    assert_eq!(tela(&mut t)[..2], ["abcd", "漢"]);
    let mut t = novo(10, 2, "e\u{301}x👨\u{200D}👩\u{200D}👧y🇧🇷z❤\u{FE0F}w👍🏽");
    let topo = t.topo_da_tela();
    assert_eq!(t.texto_da_linha(topo).0, "e\u{301}x👨\u{200D}👩\u{200D}👧y🇧🇷z❤\u{FE0F}");
    assert_eq!(tela(&mut t)[1], "w👍🏽");
    assert_eq!(cursor(&t), (3, 1));
}

#[test]
fn estilos() {
    let mut t = novo(20, 2, "\x1b[1;3;4:3;38;5;200;48;2;1;2;3;58:2::9:8:7mA\x1b[22;24;39mB\x1b[0;91;102mC\x1b[mD\x1b[38:2:5:6:7mE\x1b[38:5:9mF");
    let a = casa(&mut t, 0, 0).estilo;
    assert!(a.tem(marca::NEGRITO) && a.tem(marca::ITALICO));
    assert_eq!((a.sublinhado(), a.frente, a.fundo, a.risco), (3, Cor::Indice(200), Cor::Rgb(1, 2, 3), Cor::Rgb(9, 8, 7)));
    let b = casa(&mut t, 0, 1).estilo;
    assert_eq!((b.tem(marca::NEGRITO), b.sublinhado(), b.frente), (false, 0, Cor::Padrao));
    let c = casa(&mut t, 0, 2).estilo;
    assert_eq!((c.frente, c.fundo), (Cor::Indice(9), Cor::Indice(10)));
    assert_eq!(casa(&mut t, 0, 3).estilo, Default::default());
    assert_eq!(casa(&mut t, 0, 4).estilo.frente, Cor::Rgb(5, 6, 7));
    assert_eq!(casa(&mut t, 0, 5).estilo.frente, Cor::Indice(9));
    // Apagar com fundo ligado pinta o fundo.
    let mut t = novo(4, 2, "\x1b[44m\x1b[2J");
    assert_eq!(casa(&mut t, 1, 3).estilo.fundo, Cor::Indice(4));
}

#[test]
fn responde_a_quem_pergunta() {
    let r = |s: &str| String::from_utf8(novo(80, 24, s).respostas()).unwrap();
    assert_eq!(r("\x1b[3;7H\x1b[6n"), "\x1b[3;7R");
    assert_eq!(r("\x1b[5n"), "\x1b[0n");
    assert_eq!(r("\x1b[c"), "\x1b[?62;22;52c");
    assert_eq!(r("\x1b[?2004h\x1b[?2004$p\x1b[?9999$p"), "\x1b[?2004;1$y\x1b[?9999;0$y");
    assert_eq!(r("\x1b[>5u\x1b[?u\x1b[<u\x1b[?u"), "\x1b[?5u\x1b[?0u");
    assert_eq!(r("\x1b]11;?\x07"), "\x1b]11;rgb:1212/1111/1818\x1b\\");
    assert_eq!(r("\x1b]4;17;?\x07"), "\x1b]4;17;rgb:0000/0000/5f5f\x1b\\");
    assert_eq!(r("\x1b[1;31m\x1bP$qm\x1b\\"), "\x1bP1$r0;1;31m\x1b\\");
    assert_eq!(r("\x1bP+q524742;abcd\x1b\\"), "\x1bP1+r524742=382F382F38\x1b\\\x1bP0+rabcd\x1b\\");
    assert_eq!(r("\x1b[18t"), "\x1b[8;24;80t");
    assert!(r("\x1b[>q").contains("Loom"));
    assert_eq!(r("\x1b]52;c;?\x07"), "", "ninguém lê a área de transferência");
}

#[test]
fn avisa_o_mundo_de_fora() {
    let mut t = novo(20, 3, "\x1b]0;Meu título\x07\x07\x1b]7;file://casa/home/vi%20ni\x07\x1b]52;c;b2zDoQ==\x07\x1b]9;4;1;42\x07\x1b]9;9;\"C:\\x\"\x07\x1b]777;notify;Oi;tudo\x07\x1b]9;pronto\x07");
    assert_eq!(
        t.avisos(),
        [
            Aviso::Titulo("Meu título".into()),
            Aviso::Sino,
            Aviso::Pasta("/home/vi ni".into()),
            Aviso::Copiar("olá".into()),
            Aviso::Progresso(Some((42, false))),
            Aviso::Pasta("C:\\x".into()),
            Aviso::Notificar("Oi".into(), "tudo".into()),
            Aviso::Notificar(String::new(), "pronto".into()),
        ]
    );
    let mut t = novo(20, 3, "\x1b]133;A\x07$ ls\x1b]133;C\x07\r\nx\r\n\x1b]133;D;2\x07\x1b]133;A\x07$ ");
    assert_eq!(t.avisos(), [Aviso::Comando(Some(2))]);
    let topo = t.topo_da_tela();
    assert_eq!((t.sinal(topo), t.sinal(topo + 2)), (Sinal::Errado, Sinal::Prompt));
}

#[test]
fn mudar_a_largura_refaz_as_linhas() {
    let mut t = novo(10, 4, "abcdefghijklmno\r\n\x1b[32mverde\x1b[0m\r\nfim");
    t.medida(6, 4);
    assert_eq!(linhas(&mut t), ["abcdef", "ghijkl", "mno", "verde", "fim"]);
    assert_eq!(cursor(&t), (3, 3));
    t.medida(20, 4);
    assert_eq!(linhas(&mut t), ["abcdefghijklmno", "verde", "fim", ""]);
    assert_eq!(cursor(&t), (3, 2));
    assert_eq!(casa(&mut t, 1, 0).estilo.frente, Cor::Indice(2));
    // Letra larga que não cabia volta para o lugar.
    let mut t = novo(5, 3, "abcd漢e");
    t.medida(8, 3);
    assert_eq!(tela(&mut t)[0], "abcd漢e");
    assert_eq!(cursor(&t), (7, 0));
}

#[test]
fn mudar_a_altura_guarda_o_que_sobe() {
    let mut t = novo(5, 5, "1\r\n2\r\n3\r\n4\r\n5");
    t.medida(5, 3);
    assert_eq!(tela(&mut t), ["3", "4", "5"]);
    assert_eq!(cursor(&t), (1, 2));
    t.medida(5, 5);
    assert_eq!(tela(&mut t), ["1", "2", "3", "4", "5"]);
    assert_eq!(cursor(&t), (1, 4));
    // Com espaço embaixo, a tela continua presa em cima.
    let mut t = novo(5, 5, "1\r\n2");
    t.medida(5, 8);
    assert_eq!((cursor(&t), t.acima()), ((1, 1), 0));
    t.medida(5, 2);
    assert_eq!((tela(&mut t), t.acima()), (vec!["1".to_owned(), "2".into()], 0));
}

#[test]
fn a_historia_tem_teto_e_a_linha_tem_numero_fixo() {
    let mut t = Terminal::novo(5, 2, 3);
    t.alimentar(b"a\r\nb\r\nc\r\nd");
    let d = t.fim() - 1;
    t.alimentar(b"\r\ne\r\nf\r\ng");
    assert_eq!(t.texto_da_linha(d).0, "d");
    assert_eq!(t.acima(), 3);
    assert_eq!(linhas(&mut t), ["c", "d", "e", "f", "g"]);
    t.alimentar(b"\x1b[3J");
    assert_eq!(linhas(&mut t), ["f", "g"]);
}

#[test]
fn limpar_a_tela_guarda_o_que_estava_nela() {
    let mut t = novo(10, 3, "um\r\ndois\x1b[2J\x1b[Hnovo");
    assert_eq!(linhas(&mut t), ["um", "dois", "novo", "", ""]);
}

#[test]
fn modos_do_rato_e_volta_ao_comeco() {
    let mut t = novo(10, 3, "\x1b[?1000h\x1b[?1002h\x1b[?1006hx");
    assert_eq!((t.modos().rato, t.modos().rato_sgr), (Rato::Arraste, true));
    t.alimentar(b"\x1bc");
    assert_eq!((t.modos().rato, t.modos().rato_sgr), (Rato::Nada, false));
    assert_eq!(tela(&mut t), ["", "", ""]);
}

/// Quem lê o despejo fica igual a quem despejou.
#[test]
fn despejo_refaz_tudo() {
    let casos = [
        "um\r\ndois \x1b[1;31mforte\x1b[0m  \x1b[44m   \x1b[0m\r\nlinha comprida que quebra em duas partes\r\n$ ",
        "a\r\nb\r\nc\r\nd\r\ne\r\nf\r\ng\r\nh\r\n\x1b[2;3Hmeio",
        "x\x1b[?1049h\x1b[Hcheia\x1b[7m barra \x1b[0m\x1b[4;1Hfim\x1b[?1003h\x1b[?1006h\x1b[?25l\x1b[2;3r\x1b[3;2H\x1b[>1u",
        "\x1b]8;;http://a\x1b\\elo\x1b]8;;\x1b\\ 漢字 👨\u{200D}👩\u{200D}👧 e\u{301}\x1b[?2004h\x1b]2;nome\x07\x1b]9;9;/x\x07\x1b[5 q",
        "0123456789012",
        "\x1b[43m\x1b[2J\x1b[Hpintada",
        "\x1b[3;5Hsolto\x1b[1;8H",
        "\x1b]133;A\x07$ a\r\n\x1b]133;D;1\x07\x1b]133;A\x07$ b\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ",
        "um        \r\nabc\x1b[1;1H\x1b[4mz",
    ];
    for c in casos {
        let mut a = novo(13, 4, c);
        let d = a.despejar(usize::MAX);
        let mut b = novo(13, 4, &d);
        iguais(&mut a, &mut b, c);
        assert_eq!(a.modos(), b.modos(), "modos de {c:?}");
        assert_eq!(a.kitty(), b.kitty());
        assert_eq!((a.titulo(), a.pasta()), (b.titulo(), b.pasta()));
        // E continua igual depois de mais texto.
        for t in [&mut a, &mut b] {
            t.alimentar(b"mais\r\n\r\ntexto\x1b[?1049l!");
        }
        iguais(&mut a, &mut b, c);
    }
}

fn iguais(a: &mut Terminal, b: &mut Terminal, oque: &str) {
    assert_eq!(linhas(a), linhas(b), "{oque:?}");
    assert_eq!((cursor(a), a.cursor().no_fim), (cursor(b), b.cursor().no_fim), "cursor de {oque:?}");
    let (mut x, mut y) = (Vec::new(), Vec::new());
    for i in 0..(a.fim() - a.primeira()) {
        let (sa, sb) = (a.linha(a.primeira() + i, &mut x), b.linha(b.primeira() + i, &mut y));
        assert_eq!(sa, sb, "linha {i} de {oque:?}");
        for (n, (p, q)) in x.iter().zip(&y).enumerate() {
            assert_eq!(p.estilo, q.estilo, "linha {i} casa {n} de {oque:?}");
        }
    }
}

/// Lixo de todo tipo nunca derruba, em tela de qualquer tamanho.
#[test]
fn lixo_nao_derruba() {
    let mut n = 0x1234_5678_u64;
    let mut sorte = move |ate: usize| {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        (n % ate as u64) as usize
    };
    let pedacos = ["\x1b[", "\x1b]", "\x1b", ";", "?", "1", "9", "255", "H", "J", "K", "L", "M", "P", "@", "X", "S", "T", "r", "m", "h", "l", "1049h", "?1049l", "漢", "👨\u{200D}👩", "\u{301}", "\u{FE0F}", "🇧", "🇷", "abc def", "\r", "\n", "\t", "\x08", "\x1b7", "\x1b8", "\x1bM", "\x1bD", "\x1b(0", "\x1b(B", "b", "?7l", "?7h", "?6h", "4h", "\x07", "\x1b\\", "g", "I", "Z", "\x1b[2J", "\x1b[3J", "\x1bc", "q"];
    for _ in 0..400 {
        let mut t = Terminal::novo(1 + sorte(30), 1 + sorte(12), sorte(40));
        for _ in 0..200 {
            if sorte(25) == 0 {
                t.medida(1 + sorte(40), 1 + sorte(15));
            } else {
                t.alimentar(pedacos[sorte(pedacos.len())].as_bytes());
            }
            let c = *t.cursor();
            assert!(c.col < t.cols() && c.lin < t.rows());
        }
        let d = t.despejar(10);
        Terminal::novo(t.cols(), t.rows(), 40).alimentar(d.as_bytes());
        linhas(&mut t);
    }
}

/// Mudar a largura dá no mesmo que ter escrito tudo já na largura nova.
#[test]
fn refazer_as_linhas_e_como_escrever_de_novo() {
    let mut n = 0x9E37_79B9_u64;
    let mut sorte = move |ate: usize| {
        n ^= n << 13;
        n ^= n >> 7;
        n ^= n << 17;
        (n % ate as u64) as usize
    };
    let pedacos = ["abc", "palavra ", "漢", "\r\n", "\r\n", "xxxxxxxxxxxxxxxxxxxxxxxxxxx", "\x1b[31m", "\x1b[m", "é", "👩\u{200D}🚀"];
    for caso in 0..3000 {
        let texto: String = (0..1 + sorte(25)).map(|_| pedacos[sorte(pedacos.len())]).collect();
        let rows = 2 + sorte(8);
        let mut a = novo(4 + sorte(20), rows, &texto);
        for _ in 0..sorte(4) {
            a.medida(4 + sorte(30), rows);
        }
        let cols = 4 + sorte(24);
        a.medida(cols, rows);
        let mut b = novo(cols, rows, &texto);
        let (mut la, mut lb) = (linhas(&mut a), linhas(&mut b));
        for l in [&mut la, &mut lb] {
            while l.last().is_some_and(String::is_empty) {
                l.pop();
            }
        }
        assert_eq!(la, lb, "caso {caso}: {texto:?} em {cols}");
    }
}

/// O console do Windows redesenha sozinho: a tela só estica, e a história é que se refaz.
#[test]
fn tela_que_o_outro_lado_redesenha() {
    let mut t = Terminal::novo(6, 3, 100);
    t.deixar_a_tela();
    t.alimentar(b"abcdefghi\r\num\r\ndois");
    assert_eq!(t.acima(), 1);
    t.medida(12, 5);
    assert_eq!(linhas(&mut t), ["abcdef", "ghi", "um", "dois", "", ""]);
    t.medida(12, 2);
    assert_eq!((tela(&mut t), cursor(&t)), (vec!["um".to_owned(), "dois".into()], (4, 1)));
}

#[test]
fn assentar_guarda_o_texto_e_solta_os_modos() {
    let mut a = novo(20, 4, "um\r\ndois\x1b[?2004h\x1b[31m\x1b]2;x\x07\x1b[?1049h\x1b[Hvim\x1b[?1003h\x1b[>1u");
    let d = a.despejar(100);
    let mut b = novo(20, 4, &d);
    b.assentar("voltou");
    assert_eq!(linhas(&mut b), ["um", "dois", "voltou", ""]);
    assert_eq!(b.modos(), &Default::default());
    assert_eq!((b.kitty(), b.titulo(), cursor(&b)), (0, "", (0, 3)));
    b.alimentar(b"$ ");
    assert_eq!(casa(&mut b, 3, 0).estilo, Default::default());
    let mut c = novo(20, 2, "1\r\n2");
    c.assentar("fim");
    assert_eq!(linhas(&mut c), ["1", "2", "fim", ""]);
}
