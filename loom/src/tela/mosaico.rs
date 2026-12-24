//! A área central: os terminais lado a lado, as alças entre eles e onde se solta um cartão.
use super::Loom;
use crate::nucleo::mosaico::{self, Corte, Rumo, Tela};
use base::{cor::com_alfa, tema::{RAIO_ILHA, cores}};
use egui::{CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

const VAO: f32 = 8.;

/// Um terminal sendo arrastado, pelo cabeçalho ou pelo cartão da lateral.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Arrasta(pub u32);

/// Onde cai o que se solta num painel. Nada é o meio: troca de lugar.
fn destino(r: Rect, p: Pos2) -> Option<Rumo> {
    let (x, y) = ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
    if (0.32..0.68).contains(&x) && (0.32..0.68).contains(&y) {
        return None;
    }
    [(x, Rumo::Esquerda), (1. - x, Rumo::Direita), (y, Rumo::Cima), (1. - y, Rumo::Baixo)].into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

fn pedaco(r: Rect, rumo: Option<Rumo>) -> Rect {
    let c = r.center();
    match rumo {
        None => r,
        Some(Rumo::Esquerda) => r.with_max_x(c.x),
        Some(Rumo::Direita) => r.with_min_x(c.x),
        Some(Rumo::Cima) => r.with_max_y(c.y),
        Some(Rumo::Baixo) => r.with_min_y(c.y),
    }
}

impl Loom {
    pub fn ver_terminais(&mut self, ui: &mut Ui, r: Rect) {
        if self.cliente.is_none() && self.vivas.is_empty() || self.abas.telas.is_empty() {
            return self.ver_sem_terminal(ui, r);
        }
        let jeito = self.jeito();
        self.pintor.preparar(ui, &jeito);
        if self.grade && self.vivas.len() < 2 {
            self.grade = false;
        }
        if self.grade {
            let ordem = self.ordem_da_lateral();
            for (aba, q) in ordem.iter().zip(mosaico::grade(r, ordem.len(), VAO)) {
                self.ver_painel(ui, q, *aba, true);
            }
            return;
        }
        let Some(tela) = self.abas.tela().cloned() else { return };
        let (paineis, alcas) = tela.medir(r, VAO);
        for (i, a) in alcas.iter().enumerate() {
            let resp = ui.interact(a.rect.expand(1.), ui.make_persistent_id(("alca", self.abas.ativa, i)), Sense::click_and_drag());
            let em_pe = a.corte == Corte::Lado;
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(if em_pe { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical });
                let m = a.rect.center();
                let l = if em_pe { vec2(3., 44.) } else { vec2(44., 3.) };
                ui.painter().rect_filled(Rect::from_center_size(m, l), 1.5, cores().marca.cor);
            }
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                self.abas.telas[self.abas.ativa].arrastar_alca(a, p, VAO);
            }
            if resp.drag_stopped() {
                self.guardar_abas();
            }
            if resp.double_clicked() {
                self.abas.telas[self.abas.ativa].igualar();
                self.guardar_abas();
            }
        }
        for (aba, q) in &paineis {
            self.ver_painel(ui, *q, *aba, false);
        }
        self.soltar_aqui(ui, &paineis);
    }

    fn soltar_aqui(&mut self, ui: &mut Ui, paineis: &[(u32, Rect)]) {
        let Some(Arrasta(aba)) = egui::DragAndDrop::payload::<Arrasta>(ui.ctx()).map(|a| *a) else { return };
        let Some(p) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let Some((alvo, r)) = paineis.iter().find(|(a, r)| *a != aba && r.contains(p)).copied() else { return };
        let rumo = destino(r, p);
        // O meio só troca quem já está nesta tela.
        let rumo = rumo.or_else(|| (!paineis.iter().any(|x| x.0 == aba)).then_some(Rumo::Direita));
        let c = cores();
        let q = pedaco(r, rumo).shrink(6.);
        let camada = egui::LayerId::new(egui::Order::Foreground, ui.make_persistent_id("soltar"));
        let pintor = ui.ctx().layer_painter(camada);
        pintor.rect_filled(q, RAIO_ILHA - 4, com_alfa(c.marca.cor, 0.2));
        pintor.rect_stroke(q, RAIO_ILHA - 4, Stroke::new(1.5, c.marca.cor), StrokeKind::Inside);
        if ui.input(|i| i.pointer.any_released()) {
            egui::DragAndDrop::clear_payload(ui.ctx());
            self.mover(aba, alvo, rumo);
        }
    }

    /// Leva um terminal para o lado de outro, ou troca os dois de lugar.
    pub fn mover(&mut self, aba: u32, alvo: u32, rumo: Option<Rumo>) {
        let (Some(de), Some(para)) = (self.abas.tela_de(aba), self.abas.tela_de(alvo)) else { return };
        if aba == alvo {
            return;
        }
        match rumo {
            None if de == para => self.abas.telas[de].trocar(aba, alvo),
            _ => {
                let sobrou = self.abas.telas[de].tirar(aba);
                self.abas.telas[para].dividir(alvo, aba, rumo.unwrap_or(Rumo::Direita));
                if !sobrou {
                    self.abas.telas.remove(de);
                }
            }
        }
        self.ir_para_a_aba(aba);
    }

    /// Põe a tela de um terminal antes da de outro, na ordem da lateral.
    pub fn reordenar(&mut self, aba: u32, antes_de: Option<u32>) {
        let Some(de) = self.abas.tela_de(aba) else { return };
        if antes_de.is_some_and(|x| self.abas.tela_de(x) == Some(de)) {
            return;
        }
        let foco = self.aba_atual();
        // Dividido com outros, ele sai para uma tela própria.
        let t = if self.abas.telas[de].abas().len() > 1 {
            self.abas.telas[de].tirar(aba);
            Tela::nova(aba)
        } else {
            self.abas.telas.remove(de)
        };
        let i = antes_de.and_then(|x| self.abas.tela_de(x)).unwrap_or(self.abas.telas.len());
        self.abas.telas.insert(i, t);
        self.abas.ativa = foco.and_then(|f| self.abas.tela_de(f)).unwrap_or(0);
        self.guardar_abas();
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use egui::pos2;

    #[test]
    fn onde_cai() {
        let r = Rect::from_min_size(pos2(100., 100.), vec2(400., 200.));
        assert_eq!(destino(r, r.center()), None);
        assert_eq!(destino(r, pos2(110., 200.)), Some(Rumo::Esquerda));
        assert_eq!(destino(r, pos2(300., 290.)), Some(Rumo::Baixo));
        assert_eq!(pedaco(r, Some(Rumo::Direita)), Rect::from_min_max(pos2(300., 100.), pos2(500., 300.)));
    }
}
