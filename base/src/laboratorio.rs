//! Roteiro de telas para o app de verdade, numa sessão isolada. Vem de LAB_ROTEIRO, com passos
//! separados por ponto e vírgula, cada um com o segundo em que acontece:
//! `1 foto a.png;2 clicar Histórico;3 escrever oi;4 tecla Ctrl+K;5 recado mostrar;6 fechar`
use crate::prova::{Peca, pecas_de};
use egui::{Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, ViewportCommand, accesskit::Role, pos2};
use std::time::Instant;

#[derive(Default)]
pub struct Roteiro {
    passos: Vec<(f32, String, String)>,
    inicio: Option<Instant>,
    pecas: Vec<Peca>,
    eventos: Vec<Vec<Event>>,
}

impl Roteiro {
    pub fn do_ambiente(ctx: &Context) -> Self {
        let texto = std::env::var("LAB_ROTEIRO").unwrap_or_default();
        let mut passos: Vec<(f32, String, String)> = texto
            .split(';')
            .filter_map(|p| {
                let mut partes = p.trim().splitn(3, ' ');
                Some((partes.next()?.parse().ok()?, partes.next()?.to_owned(), partes.next().unwrap_or_default().to_owned()))
            })
            .collect();
        passos.reverse();
        if !passos.is_empty() {
            ctx.enable_accesskit();
        }
        Self { passos, ..Default::default() }
    }

    fn achar(&self, nome: &str) -> Option<Pos2> {
        let serve = |p: &&Peca| !matches!(p.papel, Role::Label | Role::GenericContainer | Role::Window);
        let v: Vec<&Peca> = self.pecas.iter().filter(serve).collect();
        v.iter().rev().find(|p| p.nome == nome).or_else(|| v.iter().rev().find(|p| p.nome.contains(nome))).map(|p| p.onde.center())
    }

    fn clique(&mut self, ponto: Pos2, button: PointerButton) {
        let modifiers = Modifiers::NONE;
        self.eventos.push(vec![Event::PointerMoved(ponto)]);
        self.eventos.push(vec![Event::PointerButton { pos: ponto, button, pressed: true, modifiers }]);
        self.eventos.push(vec![Event::PointerButton { pos: ponto, button, pressed: false, modifiers }]);
    }

    pub fn andar(&mut self, ctx: &Context) {
        if self.passos.is_empty() {
            return;
        }
        let agora = self.inicio.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        while self.passos.last().is_some_and(|p| p.0 <= agora) && self.eventos.is_empty() {
            let (_, nome, resto) = self.passos.pop().unwrap();
            match nome.as_str() {
                "foto" => ctx.request_screenshot(move |img| {
                    let [l, a] = img.resolution();
                    let feito = image::RgbaImage::from_raw(l as u32, a as u32, img.as_raw().to_vec()).map(|i| image::DynamicImage::from(i).to_rgb8().save(&resto));
                    eprintln!("lab: foto {resto} {}", if matches!(feito, Some(Ok(()))) { "certa" } else { "falhou" });
                }),
                "clicar" | "menu" => {
                    let botao = if nome == "menu" { PointerButton::Secondary } else { PointerButton::Primary };
                    match self.achar(&resto) {
                        Some(p) => self.clique(p, botao),
                        None => eprintln!("lab: não achei {resto}"),
                    }
                }
                "ponto" => {
                    let v: Vec<f32> = resto.split(' ').filter_map(|n| n.parse().ok()).collect();
                    if let [x, y] = v[..] {
                        self.clique(pos2(x, y), PointerButton::Primary);
                    }
                }
                "escrever" => self.eventos.push(vec![Event::Text(resto)]),
                "tecla" => {
                    let mut m = Modifiers::NONE;
                    let mut tecla = None;
                    for parte in resto.split('+') {
                        match parte {
                            "Ctrl" => m |= Modifiers::COMMAND | Modifiers::CTRL,
                            "Shift" => m |= Modifiers::SHIFT,
                            "Alt" => m |= Modifiers::ALT,
                            t => tecla = Key::from_name(t),
                        }
                    }
                    if let Some(key) = tecla {
                        for pressed in [true, false] {
                            self.eventos.push(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m }]);
                        }
                    }
                }
                "recado" => crate::sistema::entregar(&resto),
                "pecas" => self.pecas.iter().filter(|p| !p.nome.is_empty()).for_each(|p| eprintln!("lab: {:?} {}", p.papel, p.nome)),
                "fechar" => ctx.send_viewport_cmd(ViewportCommand::Close),
                outro => eprintln!("lab: não conheço {outro}"),
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(15));
    }

    pub fn injetar(&mut self, _: &Context, entrada: &mut RawInput) {
        if !self.eventos.is_empty() {
            entrada.events.extend(self.eventos.remove(0));
        }
    }

    pub fn ouvir(&mut self, saida: &FullOutput) {
        if saida.platform_output.accesskit_update.is_some() {
            self.pecas = pecas_de(saida);
        }
    }
}

