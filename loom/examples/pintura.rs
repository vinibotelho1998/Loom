//! Fotografa o terminal desenhado, sem janela: `pintura SAIDA.png [claro] [ppp] [letra]`.
use base::{janela::Programa, prova::Prova};
use egui::{Color32, Sense, vec2};
use loom::{
    tela::{cores, letra, pintura::{Folha, Jeito, Pintor}},
    terminal::{FormatoDoCursor, Terminal},
};

struct Um {
    p: Pintor,
    t: Terminal,
    f: Folha,
    letra: String,
    pronto: bool,
}

impl Programa for Um {
    fn tela(&mut self, ui: &mut egui::Ui) {
        if !self.pronto {
            self.pronto = true;
            let falta = letra::usar(ui.ctx(), &self.letra);
            eprintln!("{falta:?}");
            self.p.esquecer(falta);
            ui.ctx().request_repaint();
            return;
        }
        self.p.preparar(ui, &Jeito { tamanho: 14., entrelinha: 1.25, espaco: 0. });
        let (r, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let m = self.p.medidas;
        ui.painter().rect_filled(r, 0., self.p.fundo(&self.t));
        let ini = std::time::Instant::now();
        let topo = self.t.topo_da_tela();
        self.p.montar(ui, &mut self.t, &mut self.f, topo, 60);
        let canto = r.min + vec2(8., 8.);
        let p = ui.painter().clone();
        self.p.pintar_fundos(&p, &self.f, canto);
        self.p.pintar_letras(&p, &self.f, canto);
        for (i, (f, foco)) in [(FormatoDoCursor::Bloco, true), (FormatoDoCursor::Barra, true), (FormatoDoCursor::Sublinhado, true), (FormatoDoCursor::Bloco, false)].into_iter().enumerate() {
            self.p.pintar_cursor(ui, &p, &mut self.t, canto + vec2(m.larga * (40 + 4 * i) as f32, 0.), f, foco);
        }
        eprintln!("{:?} {m:?}", ini.elapsed());
        let _ = Color32::RED;
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let escuro = a.get(1).is_none_or(|x| x != "claro");
    let mut t = Terminal::novo(110, 44, 1000);
    let mut s = String::from("Loom: ação, não, É ü ß → ← ↑ ↓ … “aspas” • ✓ ✗\x1b[0m\r\n");
    s += "fi fl -> => != === >= 0O1lI| \x1b[1mnegrito\x1b[0m \x1b[3mitálico\x1b[0m \x1b[1;3mos dois\x1b[0m \x1b[2mfraco\x1b[0m \x1b[7minvertido\x1b[0m \x1b[9mriscado\x1b[0m \x1b[53msobre\x1b[0m\r\n";
    s += "\x1b[4msimples\x1b[0m \x1b[4:2mduplo\x1b[0m \x1b[4:3;58:2::240:80:80monda larga\x1b[0m \x1b[4:4mpontos\x1b[0m \x1b[4:5mtraços\x1b[0m\r\n\r\n";
    s += "╭──────────────────────╮ ┌─┬─┐ ┏━┳━┓ ╔═╦═╗ ╒═╤═╕ ╓─╥─╖ ┍━┯━┑\r\n│ ✻ Welcome to Claude  │ │ │ │ ┃ ┃ ┃ ║ ║ ║ │ │ │ ║ ║ ║ │ │ │\r\n│                      │ ├─┼─┤ ┣━╋━┫ ╠═╬═╣ ╞═╪═╡ ╟─╫─╢ ┝━┿━┥\r\n╰──────────────────────╯ └─┴─┘ ┗━┻━┛ ╚═╩═╝ ╘═╧═╛ ╙─╨─╜ ┕━┷━┙\r\n";
    s += "┄┄┄┄ ┅┅┅┅ ┈┈┈┈ ┉┉┉┉ ╌╌╌╌ ╍╍╍╍ ╱╲╳ ╼━╾─╴ ▁▂▃▄▅▆▇█ ▏▎▍▌▋▊▉█ ▀▄▐▌ ░░▒▒▓▓ ▖▗▘▙▚▛▜▝▞▟\r\n";
    s += "⠁⠂⠄⡀⠈⠐⠠⢀⣿⣷⣯⣟⡿⢿⣻⣽⣾ ⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏  \u{E0A0} main \u{E0B0}\x1b[44m\u{E0B0}\x1b[0;34m\u{E0B0}\x1b[0m \u{E0B1} \u{E0B2} \u{E0B3} \u{E0B4} \u{E0B6} \u{E0B8}\u{E0BA}\u{E0BC}\u{E0BE} \u{1FB00}\u{1FB10}\u{1FB20}\u{1FB3B}\r\n";
    s += "⏺ Bash(cargo test)\r\n  ⎿  ok\r\n● ○ ◉ ◯ ★ ☆ ✳ ✶ ✻ ✽ ✢ · ❯ ❮ ▶ ◀ ▲ ▼ ■ □ ◆ ◇ ☐ ☑ ☒ ⏵⏵ ⚠ ⚡ ℹ ✔ ✘ ⌘ ⌥ ⇧ ⏎ ⎋ ␣\r\n";
    s += "日本語テキスト 中文字符 한국어|\r\nemoji: 😀 🚀 👍🏽 👨‍👩‍👧 🇧🇷 ❤️ ✅ ❌ ⚠️|\r\ne\u{301} a\u{303} n\u{303}| ไทย عربي עברית\r\n";
    for linha in 0..2 {
        for i in 0..8 {
            s += &format!("\x1b[{}m Texto {i} \x1b[0m", if linha == 0 { 30 + i } else { 90 + i });
        }
        s += "\r\n";
    }
    for i in 0..8 {
        s += &format!("\x1b[{}m fundo {i} \x1b[0m", 40 + i);
    }
    s += "\r\n";
    for i in 16..88 {
        s += &format!("\x1b[48;5;{i}m \x1b[0m");
    }
    s += "\r\n";
    for i in 0..100 {
        s += &format!("\x1b[48;2;{};{};180m \x1b[0m", i * 2, 200 - i * 2);
    }
    s += "\r\n\x1b[32mana@casa\x1b[0m:\x1b[34m~/projetos/loom\x1b[0m$ git log --oneline | head\r\n\x1b[33ma1b2c3d\x1b[0m Ajusta a grade e o cursor\r\n";
    s += "\x1b[41;97m erro \x1b[0m \x1b[42;30m certo \x1b[0m \x1b[1;30mnegrito preto\x1b[0m \x1b[38;5;208mlaranja 208\x1b[0m\r\n";
    t.alimentar(s.as_bytes());
    let ppp: f32 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(1.);
    let mut p = Prova::nova(base::tema::Marca { matiz: 292., croma: 0.15, luz: (0.74, 0.52), neutro: (292., 0.01) }, 960., 640., escuro).com_letras_do_sistema();
    let mut um = Um { p: Pintor::novo(cores::paleta("loom", escuro)), t, f: Folha::default(), letra: a.get(3).cloned().unwrap_or_default(), pronto: false };
    p.escala = ppp;
    p.quadro(&mut um);
    p.assentar(&mut um);
    p.foto(&mut um, &a[0]);
}
