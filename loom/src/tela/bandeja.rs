//! O ícone perto do relógio: quem espera por você, sem abrir a janela.
use super::Loom;
use base::{
    sistema::{Bandeja, LinhaDaBandeja, RetratoDaBandeja},
    texto::plural,
};

#[derive(Default)]
pub struct Icone {
    ligada: Option<Bandeja>,
    tentou: bool,
}

/// O símbolo com um ponto âmbar no canto, para quando alguém espera.
fn com_ponto(png: &[u8]) -> Option<Vec<u8>> {
    let mut i = image::load_from_memory(png).ok()?.to_rgba8();
    let l = i.width() as f32;
    let (cx, cy, raio) = (l * 0.76, l * 0.76, l * 0.21);
    for (x, y, p) in i.enumerate_pixels_mut() {
        let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
        // Um anel vazio separa o ponto do desenho.
        let fora = (raio * 1.32 - d + 0.5).clamp(0., 1.);
        p.0[3] = (p.0[3] as f32 * (1. - fora)) as u8;
        let dentro = (raio - d + 0.5).clamp(0., 1.);
        if dentro > 0. {
            p.0 = [250, 178, 25, (dentro * 255.) as u8];
        }
    }
    let mut b = std::io::Cursor::new(Vec::new());
    i.write_to(&mut b, image::ImageFormat::Png).ok()?;
    Some(b.into_inner())
}

impl Loom {
    fn retrato_da_bandeja(&self) -> RetratoDaBandeja {
        let espera = self.quem_espera();
        let mut menu: Vec<Option<LinhaDaBandeja>> = espera.iter().take(8).map(|a| Some(LinhaDaBandeja::nova(self.nome_da_aba(*a), "dialog-information", format!("aba {a:08x}")))).collect();
        if !menu.is_empty() {
            menu.push(None);
        }
        // O Vigília procura esta linha pelo nome para trazer a janela à frente.
        menu.push(Some(LinhaDaBandeja::nova("Mostrar a janela", "window", "mostrar")));
        menu.push(Some(LinhaDaBandeja::nova("Novo terminal", "utilities-terminal", "novo")));
        menu.push(Some(LinhaDaBandeja::nova("Uso e limites", "office-chart-bar", "uso")));
        menu.push(None);
        menu.push(Some(LinhaDaBandeja::nova("Fechar o Loom", "application-exit", "sair")));
        let texto = match espera.len() {
            0 if self.vivas.is_empty() => "Nenhum terminal aberto".into(),
            0 => plural(self.vivas.len(), "terminal aberto", "terminais abertos"),
            n => plural(n, "conversa esperando você", "conversas esperando você"),
        };
        RetratoDaBandeja { texto, desenho: !espera.is_empty() as usize, menu }
    }

    pub fn cuidar_da_bandeja(&mut self) {
        if !self.guardar {
            return;
        }
        let r = self.retrato_da_bandeja();
        if !self.bandeja.tentou {
            self.bandeja.tentou = true;
            let ponto = com_ponto(crate::ICONE).unwrap_or_else(|| crate::ICONE.to_vec());
            self.bandeja.ligada = Bandeja::ligar(&[crate::ICONE, &ponto], r);
        } else if let Some(b) = &self.bandeja.ligada {
            b.atualizar(r);
        }
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn ponto_no_canto() {
        let b = super::com_ponto(crate::ICONE).unwrap();
        let i = image::load_from_memory(&b).unwrap().to_rgba8();
        let p = (i.width() as f32 * 0.76) as u32;
        assert_eq!(i.get_pixel(p, p).0, [250, 178, 25, 255]);
    }
}
