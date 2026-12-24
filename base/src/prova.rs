//! Banco de provas: roda as telas sem janela, clica nas peças pelo nome e tira fotos. É o mesmo
//! caminho que o leitor de tela usa, então o que passa aqui também tem nome para quem não vê.
use crate::sistema::Fora;
use crate::{
    janela::Programa,
    tema::{self, Escolha, Marca},
};
use egui::{
    Color32, ColorImage, Context, Event, FullOutput, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TextureId, TouchPhase,
    Vec2,
    accesskit::{Node, Role, Toggled},
    epaint::{ClippedPrimitive, ImageData, Mesh, Primitive, Vertex},
    pos2, vec2,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, Instant},
};

/// Uma peça da tela como o leitor de tela enxerga.
#[derive(Clone, Debug)]
pub struct Peca {
    pub nome: String,
    pub valor: String,
    pub papel: Role,
    pub onde: Rect,
    pub ligada: bool,
    pub marcada: Option<bool>,
}

fn peca(n: &Node) -> Option<Peca> {
    let b = n.bounds()?;
    Some(Peca {
        nome: n.label().unwrap_or_default().to_owned(),
        valor: n.value().unwrap_or_default().to_owned(),
        papel: n.role(),
        onde: Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)),
        ligada: !n.is_disabled(),
        marcada: n.is_selected().or_else(|| n.toggled().map(|t| t == Toggled::True)),
    })
}

/// As peças que saíram num quadro, na ordem da árvore: o que está por cima vem depois.
pub fn pecas_de(saida: &FullOutput) -> Vec<Peca> {
    let Some(u) = &saida.platform_output.accesskit_update else { return Vec::new() };
    let nos: HashMap<_, _> = u.nodes.iter().map(|(id, n)| (*id, n)).collect();
    let filhos: HashSet<_> = u.nodes.iter().flat_map(|(_, n)| n.children().iter().copied()).collect();
    // A lista vem de uma tabela sem ordem, então se desce a partir da raiz.
    let mut pilha: Vec<_> = u.nodes.iter().map(|(id, _)| *id).filter(|id| !filhos.contains(id)).collect();
    pilha.sort_by_key(|id| std::cmp::Reverse(id.0));
    let mut v = Vec::with_capacity(u.nodes.len());
    while let Some(id) = pilha.pop() {
        let Some(n) = nos.get(&id) else { continue };
        v.extend(peca(n));
        pilha.extend(n.children().iter().rev().copied());
    }
    v
}

pub struct Prova {
    pub ctx: Context,
    pub tamanho: Vec2,
    pub escala: f32,
    marca: Marca,
    escuro: bool,
    escolha: Option<Escolha>,
    tempo: f64,
    eventos: Vec<Event>,
    ponteiro: Pos2,
    texturas: HashMap<TextureId, ColorImage>,
    pub pecas: Vec<Peca>,
    /// O que o app mandou para a área de transferência.
    pub copiado: Option<String>,
    /// Endereços que o app pediu para abrir.
    pub abertos: Vec<String>,
    /// O resto do que o app fez para fora: avisos, pastas mostradas, arquivos copiados.
    pub fora: Vec<Fora>,
    /// O app pediu para fechar.
    pub fechou: bool,
    ultima: Option<FullOutput>,
}

impl Prova {
    pub fn nova(marca: Marca, largura: f32, altura: f32, escuro: bool) -> Self {
        crate::sistema::em_prova();
        let ctx = Context::default();
        ctx.enable_accesskit();
        tema::preparar(&ctx);
        Self {
            ctx,
            tamanho: vec2(largura, altura),
            escala: 1.,
            marca,
            escuro,
            escolha: None,
            tempo: 0.,
            eventos: Vec::new(),
            ponteiro: pos2(-10., -10.),
            texturas: HashMap::new(),
            pecas: Vec::new(),
            copiado: None,
            abertos: Vec::new(),
            fora: Vec::new(),
            fechou: false,
            ultima: None,
        }
    }

    /// Usa também as letras do sistema, para emoji e outros alfabetos aparecerem nas fotos.
    pub fn com_letras_do_sistema(self) -> Self {
        self.ctx.add_font_provider(std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()));
        self
    }

    /// Troca entre claro e escuro.
    pub fn escurecer(&mut self, escuro: bool) {
        self.escuro = escuro;
        self.escolha = None;
    }

    /// Um quadro do app.
    pub fn quadro(&mut self, p: &mut impl Programa) {
        for c in crate::sistema::recolher() {
            p.recado(&self.ctx, &c);
        }
        let escolha = p.tema();
        if self.escolha != Some(escolha) {
            self.escolha = Some(escolha);
            tema::aplicar(&self.ctx, &self.marca, escolha, self.escuro);
        }
        self.ctx.set_zoom_factor(p.zoom());
        self.tempo += 1. / 60.;
        let mut entrada = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.tamanho)),
            time: Some(self.tempo),
            focused: true,
            events: std::mem::take(&mut self.eventos),
            max_texture_side: Some(8192),
            ..Default::default()
        };
        entrada.viewports.entry(entrada.viewport_id).or_default().native_pixels_per_point = Some(self.escala);
        let ctx = self.ctx.clone();
        let saida = ctx.run_ui(entrada, |ui| {
            p.antes(ui.ctx());
            p.tela(ui);
        });
        self.guardar(saida);
    }

    fn guardar(&mut self, mut saida: FullOutput) {
        for (id, partes) in &saida.textures_delta.set {
            for d in partes {
                let ImageData::Color(img) = &d.image;
                match d.pos {
                    None => {
                        self.texturas.insert(*id, (**img).clone());
                    }
                    Some([x, y]) => {
                        if let Some(t) = self.texturas.get_mut(id) {
                            let passo = t.width();
                            for (l, linha) in img.pixels().chunks(img.width()).enumerate() {
                                let para = (y + l) * passo + x;
                                t.pixels_mut()[para..para + linha.len()].copy_from_slice(linha);
                            }
                        }
                    }
                }
            }
        }
        for id in &saida.textures_delta.free {
            self.texturas.remove(id);
        }
        saida.textures_delta.clear();
        for c in &saida.platform_output.commands {
            match c {
                egui::OutputCommand::CopyText(t) => self.copiado = Some(t.clone()),
                egui::OutputCommand::OpenUrl(u) => self.abertos.push(u.url.clone()),
                _ => {}
            }
        }
        for f in crate::sistema::anotados() {
            match f {
                Fora::Copiou(t) => self.copiado = Some(t),
                Fora::Abriu(u) => self.abertos.push(u),
                f => self.fora.push(f),
            }
        }
        for v in saida.viewport_output.values() {
            self.fechou |= v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close));
        }
        self.pecas = pecas_de(&saida);
        self.ultima = Some(saida);
    }

    /// Vários quadros seguidos, para animações e tamanhos assentarem.
    pub fn assentar(&mut self, p: &mut impl Programa) {
        for _ in 0..24 {
            self.quadro(p);
        }
    }

    /// Roda quadros até a condição valer. Falha com a lista de peças se demorar demais.
    pub fn esperar<P: Programa>(&mut self, p: &mut P, oque: &str, condicao: impl Fn(&P, &Self) -> bool) {
        let inicio = Instant::now();
        loop {
            self.quadro(p);
            if condicao(p, self) {
                return self.assentar(p);
            }
            assert!(inicio.elapsed() < Duration::from_secs(20), "demorou demais: {oque}\n{}", self.lista());
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Os nomes que estão na tela, para entender uma falha.
    pub fn lista(&self) -> String {
        self.pecas
            .iter()
            .filter(|p| !p.nome.is_empty() || !p.valor.is_empty())
            .map(|p| format!("{:?} \"{}\"{}{}\n", p.papel, p.nome, if p.valor.is_empty() { String::new() } else { format!(" = \"{}\"", p.valor) }, if p.ligada { "" } else { " desligada" }))
            .collect()
    }

    /// Verdade quando o texto aparece em algum lugar da tela.
    pub fn tem(&self, texto: &str) -> bool {
        self.pecas.iter().any(|p| p.nome.contains(texto) || p.valor.contains(texto))
    }

    /// A peça com este nome. Prefere nome inteiro a pedaço, e a que está por cima.
    pub fn achar(&self, nome: &str) -> Option<&Peca> {
        let tela = Rect::from_min_size(Pos2::ZERO, self.tamanho / self.ctx.zoom_factor());
        let clicavel = |p: &&Peca| !matches!(p.papel, Role::Label | Role::GenericContainer | Role::Window) && tela.contains(p.onde.center());
        let v: Vec<&Peca> = self.pecas.iter().filter(clicavel).collect();
        v.iter()
            .rev()
            .find(|p| p.nome == nome && p.ligada)
            .or_else(|| v.iter().rev().find(|p| p.nome == nome))
            .or_else(|| v.iter().rev().find(|p| p.nome.starts_with(nome) && p.ligada))
            .or_else(|| v.iter().rev().find(|p| p.nome.contains(nome)))
            .copied()
    }

    fn exigir(&self, nome: &str) -> Peca {
        let p = self.achar(nome).unwrap_or_else(|| panic!("não achei \"{nome}\" na tela:\n{}", self.lista())).clone();
        assert!(p.ligada, "\"{nome}\" está desligada");
        p
    }

    pub fn apontar(&mut self, p: &mut impl Programa, ponto: Pos2) {
        self.ponteiro = ponto;
        self.eventos.push(Event::PointerMoved(ponto));
        self.quadro(p);
        self.quadro(p);
    }

    pub fn apertar(&mut self, botao: PointerButton, desce: bool, modifiers: Modifiers) {
        self.eventos.push(Event::PointerButton { pos: self.ponteiro, button: botao, pressed: desce, modifiers });
    }

    pub fn clicar_em(&mut self, p: &mut impl Programa, ponto: Pos2, botao: PointerButton, modifiers: Modifiers) {
        // Os modificadores também precisam estar apertados no teclado.
        let com_tecla = !modifiers.is_none();
        if com_tecla {
            self.eventos.push(Event::ModifiersChanged(modifiers));
        }
        self.apontar(p, ponto);
        self.apertar(botao, true, modifiers);
        self.quadro(p);
        self.apertar(botao, false, modifiers);
        self.quadro(p);
        if com_tecla {
            self.eventos.push(Event::ModifiersChanged(Modifiers::NONE));
        }
        // Longe o bastante do próximo clique para não virar clique duplo.
        self.tempo += 0.6;
        self.assentar(p);
    }

    pub fn clicar(&mut self, p: &mut impl Programa, nome: &str) {
        let onde = self.exigir(nome).onde.center();
        self.clicar_em(p, onde, PointerButton::Primary, Modifiers::NONE);
    }

    pub fn clicar_com(&mut self, p: &mut impl Programa, nome: &str, modifiers: Modifiers) {
        let onde = self.exigir(nome).onde.center();
        self.clicar_em(p, onde, PointerButton::Primary, modifiers);
    }

    /// Clique duplo.
    pub fn duas_vezes(&mut self, p: &mut impl Programa, nome: &str) {
        let onde = self.exigir(nome).onde.center();
        self.varias_vezes(p, onde, 2);
    }
    /// Cliques seguidos no mesmo ponto, sem tempo entre eles.
    pub fn varias_vezes(&mut self, p: &mut impl Programa, onde: Pos2, quantas: usize) {
        self.apontar(p, onde);
        for _ in 0..quantas {
            self.apertar(PointerButton::Primary, true, Modifiers::NONE);
            self.quadro(p);
            self.apertar(PointerButton::Primary, false, Modifiers::NONE);
            self.quadro(p);
        }
        self.tempo += 0.6;
        self.assentar(p);
    }

    /// Botão direito.
    pub fn menu(&mut self, p: &mut impl Programa, nome: &str) {
        let onde = self.exigir(nome).onde.center();
        self.clicar_em(p, onde, PointerButton::Secondary, Modifiers::NONE);
    }

    pub fn arrastar(&mut self, p: &mut impl Programa, de: Pos2, para: Pos2) {
        self.apontar(p, de);
        self.apertar(PointerButton::Primary, true, Modifiers::NONE);
        self.quadro(p);
        for i in 1..=8 {
            self.apontar(p, de + (para - de) * (i as f32 / 8.));
        }
        self.apertar(PointerButton::Primary, false, Modifiers::NONE);
        self.quadro(p);
        self.assentar(p);
    }

    pub fn rolar(&mut self, p: &mut impl Programa, ponto: Pos2, quanto: f32) {
        self.apontar(p, ponto);
        self.eventos.push(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., -quanto),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: MouseWheelSource::Wheel,
        });
        self.assentar(p);
    }

    /// O gesto de aproximar, ou a roda com o Ctrl, no lugar em que o ponteiro está.
    pub fn zoom(&mut self, p: &mut impl Programa, vezes: f32) {
        self.eventos.push(Event::Zoom(vezes));
        self.assentar(p);
    }

    pub fn digitar(&mut self, p: &mut impl Programa, texto: &str) {
        self.eventos.push(Event::Text(texto.to_owned()));
        self.assentar(p);
    }

    pub fn tecla(&mut self, p: &mut impl Programa, modifiers: Modifiers, key: Key) {
        let com_tecla = !modifiers.is_none();
        if com_tecla {
            self.eventos.push(Event::ModifiersChanged(modifiers));
        }
        for pressed in [true, false] {
            // Numa janela de verdade, copiar e recortar chegam prontos, sem a tecla.
            let pronto = match key {
                Key::C => Some(Event::Copy),
                Key::X => Some(Event::Cut),
                _ => None,
            };
            let pronto = pronto.filter(|_| pressed && modifiers.command && !modifiers.shift && !modifiers.alt);
            self.eventos.push(pronto.unwrap_or(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }));
            self.quadro(p);
        }
        if com_tecla {
            self.eventos.push(Event::ModifiersChanged(Modifiers::NONE));
        }
        self.assentar(p);
    }

    /// Clica no campo com este nome ou texto de dica e troca o conteúdo.
    pub fn preencher(&mut self, p: &mut impl Programa, nome: &str, texto: &str) {
        let campo = self
            .pecas
            .iter()
            .rev()
            .find(|x| matches!(x.papel, Role::TextInput | Role::MultilineTextInput | Role::PasswordInput) && (x.nome.contains(nome) || x.valor.contains(nome)))
            .unwrap_or_else(|| panic!("não achei o campo \"{nome}\":\n{}", self.lista()))
            .onde
            .center();
        self.clicar_em(p, campo, PointerButton::Primary, Modifiers::NONE);
        self.tecla(p, Modifiers::COMMAND, Key::A);
        if texto.is_empty() {
            self.tecla(p, Modifiers::NONE, Key::Backspace);
        } else {
            self.digitar(p, texto);
        }
    }

    /// A imagem do último quadro.
    pub fn imagem(&mut self) -> image::RgbImage {
        let Some(saida) = self.ultima.take() else { return image::RgbImage::new(1, 1) };
        let escala = saida.pixels_per_point;
        let formas = self.ctx.tessellate(saida.shapes, escala);
        let (l, a) = ((self.tamanho.x * self.escala).round() as usize, (self.tamanho.y * self.escala).round() as usize);
        let mut tela = Tela { largura: l, altura: a, pixels: vec![tema::cores().fundo; l * a] };
        for ClippedPrimitive { clip_rect, primitive } in &formas {
            if let Primitive::Mesh(m) = primitive
                && let Some(t) = self.texturas.get(&m.texture_id)
            {
                tela.malha(m, t, *clip_rect, escala);
            }
        }
        image::RgbImage::from_fn(l as u32, a as u32, |x, y| {
            let c = tela.pixels[y as usize * l + x as usize];
            image::Rgb([c.r(), c.g(), c.b()])
        })
    }

    /// Grava a tela como está agora.
    pub fn foto(&mut self, p: &mut impl Programa, arquivo: impl AsRef<Path>) {
        self.assentar(p);
        let img = self.imagem();
        let arquivo = arquivo.as_ref();
        if let Some(pasta) = arquivo.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        img.save(arquivo).expect("gravar a foto");
    }
}

/// Pinta os triângulos do egui direto na memória, com as mesmas contas da placa de vídeo.
struct Tela {
    largura: usize,
    altura: usize,
    pixels: Vec<Color32>,
}

fn texel(t: &ColorImage, x: i32, y: i32) -> [f32; 4] {
    let [l, a] = t.resolution();
    let x = x.clamp(0, l as i32 - 1) as usize;
    let y = y.clamp(0, a as i32 - 1) as usize;
    t.pixels()[y * l + x].to_array().map(f32::from)
}

fn amostra(t: &ColorImage, uv: Pos2) -> [f32; 4] {
    let (x, y) = (uv.x * t.width() as f32 - 0.5, uv.y * t.height() as f32 - 0.5);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (x0, y0) = (x0 as i32, y0 as i32);
    if fx < 0.004 && fy < 0.004 {
        return texel(t, x0, y0);
    }
    let (a, b, c, d) = (texel(t, x0, y0), texel(t, x0 + 1, y0), texel(t, x0, y0 + 1), texel(t, x0 + 1, y0 + 1));
    std::array::from_fn(|i| (a[i] * (1. - fx) + b[i] * fx) * (1. - fy) + (c[i] * (1. - fx) + d[i] * fx) * fy)
}

impl Tela {
    fn malha(&mut self, m: &Mesh, t: &ColorImage, recorte: Rect, escala: f32) {
        let x0 = ((recorte.min.x * escala).round().max(0.) as usize).min(self.largura);
        let y0 = ((recorte.min.y * escala).round().max(0.) as usize).min(self.altura);
        let x1 = ((recorte.max.x * escala).round().max(0.) as usize).min(self.largura);
        let y1 = ((recorte.max.y * escala).round().max(0.) as usize).min(self.altura);
        for tri in m.indices.as_chunks::<3>().0 {
            let v = tri.map(|i| m.vertices[i as usize]);
            self.triangulo(v, t, (x0, y0, x1, y1), escala);
        }
    }

    fn triangulo(&mut self, mut v: [Vertex; 3], t: &ColorImage, (rx0, ry0, rx1, ry1): (usize, usize, usize, usize), escala: f32) {
        let mut p = v.map(|v| v.pos.to_vec2() * escala);
        let area = (p[1] - p[0]).x * (p[2] - p[0]).y - (p[1] - p[0]).y * (p[2] - p[0]).x;
        if area == 0. || !area.is_finite() {
            return;
        }
        if area < 0. {
            v.swap(1, 2);
            p.swap(1, 2);
        }
        let area = area.abs();
        let menor = |f: fn(&Vec2) -> f32| p.iter().map(f).fold(f32::INFINITY, f32::min);
        let maior = |f: fn(&Vec2) -> f32| p.iter().map(f).fold(f32::NEG_INFINITY, f32::max);
        let x0 = (menor(|v| v.x).floor().max(0.) as usize).max(rx0);
        let y0 = (menor(|v| v.y).floor().max(0.) as usize).max(ry0);
        let x1 = (maior(|v| v.x).ceil().max(0.) as usize).min(rx1);
        let y1 = (maior(|v| v.y).ceil().max(0.) as usize).min(ry1);
        let mesma_cor = v[0].color == v[1].color && v[1].color == v[2].color;
        let chapado = (v[0].uv == v[1].uv && v[1].uv == v[2].uv).then(|| amostra(t, v[0].uv));
        let cor = v.map(|v| v.color.to_array().map(f32::from));
        // Cada lado: a função que diz de que lado o ponto está, e se o lado conta quando dá zero.
        let lados: [(Vec2, Vec2, bool); 3] = [1, 2, 0].map(|i| {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            let d = b - a;
            (a, d, (d.y == 0. && d.x > 0.) || d.y < 0.)
        });
        for y in y0..y1 {
            for x in x0..x1 {
                let q = vec2(x as f32 + 0.5, y as f32 + 0.5);
                let mut w = [0f32; 3];
                let dentro = lados.iter().zip(&mut w).all(|((a, d, conta), w)| {
                    *w = d.x * (q.y - a.y) - d.y * (q.x - a.x);
                    *w > 0. || (*w == 0. && *conta)
                });
                if !dentro {
                    continue;
                }
                let w = w.map(|w| w / area);
                let c = if mesma_cor { cor[0] } else { std::array::from_fn(|i| cor[0][i] * w[0] + cor[1][i] * w[1] + cor[2][i] * w[2]) };
                let s = chapado.unwrap_or_else(|| amostra(t, pos2(v[0].uv.x * w[0] + v[1].uv.x * w[1] + v[2].uv.x * w[2], v[0].uv.y * w[0] + v[1].uv.y * w[1] + v[2].uv.y * w[2])));
                let fonte: [f32; 4] = std::array::from_fn(|i| c[i] * s[i] / 255.);
                if fonte[3] <= 0. && fonte[0] <= 0. {
                    continue;
                }
                let alvo = &mut self.pixels[y * self.largura + x];
                let resto = 1. - fonte[3] / 255.;
                let [r, g, b, _] = alvo.to_array();
                let junta = |f: f32, d: u8| (f + f32::from(d) * resto + 0.5).clamp(0., 255.) as u8;
                *alvo = Color32::from_rgb(junta(fonte[0], r), junta(fonte[1], g), junta(fonte[2], b));
            }
        }
    }
}
