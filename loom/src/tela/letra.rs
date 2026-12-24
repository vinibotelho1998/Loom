//! A letra do terminal: a que vem com o Loom ou qualquer uma de largura fixa instalada.
use egui::{
    Context, FontData, FontFamily, FontId,
    epaint::text::{FontDefinitions, FontTweak, VariationCoords},
};
use fontique::{Collection, CollectionOptions, FamilyInfo, FontInfo, FontStyle, FontWeight, FontWidth, SourceCache};
use skrifa::{FontRef, MetadataProvider, instance::LocationRef, prelude::Size};
use std::sync::{Arc, LazyLock};

pub const NOSSA: &str = "Geist Mono";

/// As quatro caras, na ordem dos bits: 1 negrito, 2 itálico.
static FAMILIAS: LazyLock<[FontFamily; 4]> = LazyLock::new(|| ["term", "term-n", "term-i", "term-ni"].map(|n| FontFamily::Name(n.into())));

pub fn cara(negrito: bool, italico: bool, tamanho: f32) -> FontId {
    FontId::new(tamanho, FAMILIAS[negrito as usize + 2 * italico as usize].clone())
}

fn colecao() -> Collection {
    Collection::new(CollectionOptions { shared: false, system_fonts: true })
}

/// Todas as letras comuns com a mesma largura.
fn largura_fixa(dados: &[u8], indice: u32) -> bool {
    let Ok(f) = FontRef::from_index(dados, indice) else { return false };
    let (mapa, medidas) = (f.charmap(), f.glyph_metrics(Size::unscaled(), LocationRef::default()));
    let larga = |c: char| mapa.map(c).and_then(|g| medidas.advance_width(g));
    let Some(m) = larga('M').filter(|m| *m > 0.) else { return false };
    "ilW0.~ç".chars().all(|c| larga(c) == Some(m))
}

/// Os nomes das letras que servem, em ordem. Abre cada arquivo, então pede uma linha à parte.
pub fn instaladas() -> Vec<String> {
    let mut c = colecao();
    let mut fontes = SourceCache::default();
    let nomes: Vec<String> = c.family_names().map(str::to_owned).collect();
    let mut v: Vec<String> = nomes
        .into_iter()
        .filter(|n| {
            let Some(f) = c.family_by_name(n) else { return false };
            let Some(i) = f.default_font() else { return false };
            i.load(Some(&mut fontes)).is_some_and(|d| largura_fixa(d.as_ref(), i.index()))
        })
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
}

/// Uma cara da família, já com o peso certo quando a letra é variável.
fn arquivo(f: &FamilyInfo, negrito: bool, italico: bool) -> Option<(FontData, bool)> {
    let estilo = if italico { FontStyle::Italic } else { FontStyle::Normal };
    let peso = if negrito { FontWeight::BOLD } else { FontWeight::NORMAL };
    let i: &FontInfo = f.match_font(FontWidth::NORMAL, estilo, peso, false).or_else(|| f.default_font())?;
    let dados = i.load(None)?;
    let sintese = i.synthesis(FontWidth::NORMAL, estilo, peso);
    let eixos: Vec<([u8; 4], f32)> = sintese.variation_settings().iter().map(|(t, v)| (t.to_be_bytes(), *v)).collect();
    let ajuste = FontTweak { coords: VariationCoords::new(eixos.iter().map(|(t, v)| (t, *v))), ..Default::default() };
    let tem = i.style() == estilo || !italico;
    Some((FontData { index: i.index(), ..FontData::from_owned(dados.as_ref().to_vec()) }.tweak(ajuste), tem))
}

/// O que falta desenhar por conta própria com a letra escolhida.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Falta {
    pub italico: bool,
}

/// Troca a letra do terminal. Vazio, ou uma que saiu do computador, volta para a nossa.
pub fn usar(ctx: &Context, nome: &str) -> Falta {
    let mut falta = Falta::default();
    let f = if nome.is_empty() || nome == NOSSA { None } else { colecao().family_by_name(nome) };
    base::tema::preparar_com(ctx, |d| {
        let nossas = ["mono", "mono-600", "mono-italico", "mono-italico-600"];
        if let Some(i) = d.font_data.get("mono-italico") {
            let i = FontData::clone(i).tweak(FontTweak { coords: VariationCoords::new([(b"wght", 600.)]), ..Default::default() });
            d.font_data.insert("mono-italico-600".into(), Arc::new(i));
        }
        for (n, familia) in FAMILIAS.iter().enumerate() {
            let mut lista = Vec::new();
            if let Some((dados, tem)) = f.as_ref().and_then(|f| arquivo(f, n & 1 == 1, n & 2 == 2)) {
                falta.italico |= !tem;
                let chave = format!("da-pessoa-{n}");
                d.font_data.insert(chave.clone(), Arc::new(dados));
                lista.push(chave);
            }
            lista.push(nossas[n].to_owned());
            d.families.insert(familia.clone(), lista);
        }
        let _: &FontDefinitions = d;
    });
    falta
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_as_de_largura_fixa() {
        let ctx = Context::default();
        assert_eq!(usar(&ctx, "Uma que não existe"), Falta::default());
        let v = instaladas();
        eprintln!("{v:?}");
        for n in v.iter().take(4) {
            usar(&ctx, n);
        }
        assert!(!v.iter().any(|n| n.contains("Emoji")));
    }
}
