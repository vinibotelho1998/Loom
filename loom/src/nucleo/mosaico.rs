//! Como os terminais dividem a tela: cada um num pedaço, e cada pedaço pode ser cortado em dois.
use egui::{Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Corte {
    /// Um ao lado do outro.
    Lado,
    /// Um em cima do outro.
    Baixo,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rumo {
    Esquerda,
    Direita,
    Cima,
    Baixo,
}

impl Rumo {
    fn corte(self) -> Corte {
        if matches!(self, Self::Esquerda | Self::Direita) { Corte::Lado } else { Corte::Baixo }
    }
    fn antes(self) -> bool {
        matches!(self, Self::Esquerda | Self::Cima)
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum No {
    Aba(u32),
    Par { corte: Corte, fracao: f32, a: Box<No>, b: Box<No> },
}

/// Uma tela com um ou mais terminais.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tela {
    pub no: No,
    /// O terminal que recebe o teclado.
    pub foco: u32,
    /// O que tomou a tela toda, escondendo os outros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ampliado: Option<u32>,
}

/// O menor pedaço em que ainda dá para ler alguma coisa.
pub const MENOR: Vec2 = vec2(220., 120.);

/// A alça entre dois pedaços.
#[derive(Clone, PartialEq, Debug)]
pub struct Alca {
    pub rect: Rect,
    pub corte: Corte,
    /// O espaço que ela divide.
    pub todo: Rect,
    /// O caminho até ela na árvore: falso é o primeiro lado.
    pub caminho: Vec<bool>,
}

impl No {
    pub fn abas(&self) -> Vec<u32> {
        match self {
            Self::Aba(a) => vec![*a],
            Self::Par { a, b, .. } => [a.abas(), b.abas()].concat(),
        }
    }

    fn achar(&mut self, aba: u32) -> Option<&mut No> {
        match self {
            Self::Aba(a) if *a == aba => Some(self),
            Self::Aba(_) => None,
            Self::Par { a, b, .. } => a.achar(aba).or_else(|| b.achar(aba)),
        }
    }

    fn sem(self, aba: u32) -> Option<No> {
        match self {
            Self::Aba(a) => (a != aba).then_some(Self::Aba(a)),
            Self::Par { corte, fracao, a, b } => match (a.sem(aba), b.sem(aba)) {
                (Some(a), Some(b)) => Some(Self::Par { corte, fracao, a: Box::new(a), b: Box::new(b) }),
                (a, b) => a.or(b),
            },
        }
    }

    fn por(&self, r: Rect, vao: f32, caminho: &mut Vec<bool>, abas: &mut Vec<(u32, Rect)>, alcas: &mut Vec<Alca>) {
        let Self::Par { corte, fracao, a, b } = self else {
            if let Self::Aba(n) = self {
                abas.push((*n, r));
            }
            return;
        };
        let (ra, alca, rb) = cortar(r, *corte, *fracao, vao);
        alcas.push(Alca { rect: alca, corte: *corte, todo: r, caminho: caminho.clone() });
        for (lado, no, r) in [(false, a, ra), (true, b, rb)] {
            caminho.push(lado);
            no.por(r, vao, caminho, abas, alcas);
            caminho.pop();
        }
    }

    /// Quantos pedaços seguidos há neste sentido, para dividir por igual.
    fn peso(&self, c: Corte) -> usize {
        match self {
            Self::Par { corte, a, b, .. } if *corte == c => a.peso(c) + b.peso(c),
            _ => 1,
        }
    }

    fn igualar(&mut self) {
        if let Self::Par { corte, fracao, a, b } = self {
            let (x, y) = (a.peso(*corte) as f32, b.peso(*corte) as f32);
            *fracao = x / (x + y);
            a.igualar();
            b.igualar();
        }
    }
}

fn cortar(r: Rect, corte: Corte, fracao: f32, vao: f32) -> (Rect, Rect, Rect) {
    let (tudo, menor) = if corte == Corte::Lado { (r.width(), MENOR.x) } else { (r.height(), MENOR.y) };
    let livre = (tudo - vao).max(0.);
    // Janela apertada demais para os dois mínimos: reparte ao meio.
    let a = if livre > menor * 2. { (livre * fracao).clamp(menor, livre - menor) } else { livre / 2. }.round();
    match corte {
        Corte::Lado => {
            let x = r.left() + a;
            (Rect::from_min_max(r.min, pos2(x, r.bottom())), Rect::from_min_max(pos2(x, r.top()), pos2(x + vao, r.bottom())), Rect::from_min_max(pos2(x + vao, r.top()), r.max))
        }
        Corte::Baixo => {
            let y = r.top() + a;
            (Rect::from_min_max(r.min, pos2(r.right(), y)), Rect::from_min_max(pos2(r.left(), y), pos2(r.right(), y + vao)), Rect::from_min_max(pos2(r.left(), y + vao), r.max))
        }
    }
}

impl Tela {
    pub fn nova(aba: u32) -> Self {
        Self { no: No::Aba(aba), foco: aba, ampliado: None }
    }

    pub fn abas(&self) -> Vec<u32> {
        self.no.abas()
    }

    pub fn tem(&self, aba: u32) -> bool {
        self.abas().contains(&aba)
    }

    /// Onde fica cada terminal e cada alça.
    pub fn medir(&self, r: Rect, vao: f32) -> (Vec<(u32, Rect)>, Vec<Alca>) {
        if let Some(a) = self.ampliado.filter(|a| self.tem(*a)) {
            return (vec![(a, r)], Vec::new());
        }
        let (mut abas, mut alcas) = (Vec::new(), Vec::new());
        self.no.por(r, vao, &mut Vec::new(), &mut abas, &mut alcas);
        (abas, alcas)
    }

    /// Põe `nova` ao lado de `alvo`, dividindo o pedaço dele.
    pub fn dividir(&mut self, alvo: u32, nova: u32, rumo: Rumo) {
        self.ampliado = None;
        self.foco = nova;
        let tudo = self.no.clone();
        let (no, velho) = match self.no.achar(alvo) {
            Some(n) => {
                let v = n.clone();
                (n, v)
            }
            None => (&mut self.no, tudo),
        };
        let (a, b) = if rumo.antes() { (No::Aba(nova), velho) } else { (velho, No::Aba(nova)) };
        *no = No::Par { corte: rumo.corte(), fracao: 0.5, a: Box::new(a), b: Box::new(b) };
    }

    /// Tira um terminal. Diz se ainda sobrou algum.
    pub fn tirar(&mut self, aba: u32) -> bool {
        let ordem = self.abas();
        self.ampliado = self.ampliado.filter(|a| *a != aba);
        let Some(no) = self.no.clone().sem(aba) else { return false };
        self.no = no;
        if self.foco == aba {
            // O foco vai para o vizinho de lista, como quem fecha uma aba espera.
            let i = ordem.iter().position(|a| *a == aba).unwrap_or(0);
            self.foco = ordem.get(i + 1).or(i.checked_sub(1).and_then(|i| ordem.get(i))).copied().unwrap_or(self.abas()[0]);
        }
        true
    }

    /// Troca dois terminais de lugar.
    pub fn trocar(&mut self, a: u32, b: u32) {
        fn ir(n: &mut No, a: u32, b: u32) {
            match n {
                No::Aba(x) if *x == a => *x = b,
                No::Aba(x) if *x == b => *x = a,
                No::Aba(_) => {}
                No::Par { a: x, b: y, .. } => {
                    ir(x, a, b);
                    ir(y, a, b);
                }
            }
        }
        if a != b && self.tem(a) && self.tem(b) {
            ir(&mut self.no, a, b);
        }
    }

    pub fn arrastar_alca(&mut self, alca: &Alca, p: Pos2, vao: f32) {
        let mut no = &mut self.no;
        for lado in &alca.caminho {
            let No::Par { a, b, .. } = no else { return };
            no = if *lado { b } else { a };
        }
        if let No::Par { fracao, .. } = no {
            let (ini, tudo) = if alca.corte == Corte::Lado { (p.x - alca.todo.left(), alca.todo.width()) } else { (p.y - alca.todo.top(), alca.todo.height()) };
            *fracao = ((ini - vao / 2.) / (tudo - vao).max(1.)).clamp(0.05, 0.95);
        }
    }

    pub fn igualar(&mut self) {
        self.no.igualar();
    }

    /// O terminal mais perto naquele rumo.
    pub fn vizinho(&self, de: u32, rumo: Rumo) -> Option<u32> {
        let mut sem_ampliar = self.clone();
        sem_ampliar.ampliado = None;
        let (abas, _) = sem_ampliar.medir(Rect::from_min_size(Pos2::ZERO, vec2(100_000., 60_000.)), 0.);
        let eu = abas.iter().find(|a| a.0 == de)?.1;
        abas.iter()
            .filter(|(a, r)| {
                *a != de
                    && match rumo {
                        Rumo::Esquerda => r.right() <= eu.left() + 1.,
                        Rumo::Direita => r.left() >= eu.right() - 1.,
                        Rumo::Cima => r.bottom() <= eu.top() + 1.,
                        Rumo::Baixo => r.top() >= eu.bottom() - 1.,
                    }
            })
            .min_by(|a, b| {
                let longe = |r: &Rect| {
                    let d = r.center() - eu.center();
                    // Quem está de frente vem antes de quem está na diagonal.
                    let encosta = if rumo.corte() == Corte::Lado { r.y_range().intersection(eu.y_range()).span() } else { r.x_range().intersection(eu.x_range()).span() };
                    d.length() + if encosta > 0. { 0. } else { 1e6 }
                };
                longe(&a.1).total_cmp(&longe(&b.1))
            })
            .map(|a| a.0)
    }
}

/// Uma grade com todos do mesmo tamanho, para ver tudo de uma vez.
pub fn grade(r: Rect, quantos: usize, vao: f32) -> Vec<Rect> {
    if quantos == 0 {
        return Vec::new();
    }
    // O número de colunas que deixa cada pedaço mais perto da forma de um terminal.
    let colunas = (1..=quantos)
        .min_by(|a, b| {
            let torto = |c: usize| {
                let l = quantos.div_ceil(c);
                let (w, h) = ((r.width() - vao * (c - 1) as f32) / c as f32, (r.height() - vao * (l - 1) as f32) / l as f32);
                (w / h.max(1.) / 1.6).ln().abs() + (c * l - quantos) as f32 * 0.05
            };
            torto(*a).total_cmp(&torto(*b))
        })
        .unwrap_or(1);
    let filas = quantos.div_ceil(colunas);
    let h = (r.height() - vao * (filas - 1) as f32) / filas as f32;
    (0..quantos)
        .map(|i| {
            let (c, f) = (i % colunas, i / colunas);
            // A última fila estica para não sobrar buraco.
            let nesta = if f == filas - 1 { quantos - f * colunas } else { colunas };
            let w = (r.width() - vao * (nesta - 1) as f32) / nesta as f32;
            Rect::from_min_size(r.min + vec2(c as f32 * (w + vao), f as f32 * (h + vao)), vec2(w, h))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn r() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(1000., 600.))
    }

    #[test]
    fn divide_tira_e_anda() {
        let mut t = Tela::nova(1);
        t.dividir(1, 2, Rumo::Direita);
        t.dividir(2, 3, Rumo::Baixo);
        t.dividir(1, 4, Rumo::Esquerda);
        assert_eq!((t.abas(), t.foco), (vec![4, 1, 2, 3], 4));
        let (abas, alcas) = t.medir(r(), 8.);
        assert_eq!((abas.len(), alcas.len()), (4, 3));
        let area: f32 = abas.iter().map(|a| a.1.area()).sum::<f32>() + alcas.iter().map(|a| a.rect.area()).sum::<f32>();
        assert!((area - r().area()).abs() < 1., "nada sobra e nada se cobre");
        assert_eq!(t.vizinho(4, Rumo::Direita), Some(1));
        assert_eq!(t.vizinho(1, Rumo::Direita), Some(2));
        assert_eq!(t.vizinho(3, Rumo::Cima), Some(2));
        assert_eq!(t.vizinho(3, Rumo::Esquerda), Some(1));
        assert_eq!(t.vizinho(4, Rumo::Esquerda), None);
        t.igualar();
        let (abas, _) = t.medir(r(), 0.);
        assert!(abas.iter().take(2).all(|a| (a.1.width() - 1000. / 3.).abs() < 2.), "{abas:?}");
        t.ampliado = Some(3);
        assert_eq!(t.medir(r(), 8.), (vec![(3, r())], vec![]));
        t.foco = 3;
        assert!(t.tirar(3) && t.ampliado.is_none());
        assert_eq!((t.abas(), t.foco), (vec![4, 1, 2], 2));
        t.trocar(4, 2);
        assert_eq!(t.abas(), [2, 1, 4]);
        assert!(t.tirar(1) && t.tirar(2) && !t.tirar(4));
    }

    #[test]
    fn a_alca_segue_o_mouse() {
        let mut t = Tela::nova(1);
        t.dividir(1, 2, Rumo::Direita);
        t.dividir(2, 3, Rumo::Baixo);
        let (_, alcas) = t.medir(r(), 8.);
        t.arrastar_alca(&alcas[0], pos2(704., 100.), 8.);
        t.arrastar_alca(&alcas[1], pos2(900., 5.), 8.);
        let (abas, alcas) = t.medir(r(), 8.);
        assert_eq!(alcas[0].rect.center().x, 704.);
        assert_eq!(abas[1].1.height(), MENOR.y, "não some");
        let j = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<Tela>(&j).unwrap(), t);
    }

    #[test]
    fn grade_sem_buraco() {
        for n in 1..=17 {
            let v = grade(r(), n, 8.);
            assert_eq!(v.len(), n);
            assert!(v.iter().all(|x| r().expand(0.5).contains_rect(*x) && x.width() > 100.), "{n} {v:?}");
        }
        assert_eq!(grade(r(), 4, 0.)[3], Rect::from_min_size(pos2(500., 300.), vec2(500., 300.)));
    }
}
