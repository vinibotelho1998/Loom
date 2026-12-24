//! O que se lembra das abas de uma vez para outra.
use super::{
    contas::id_de_conversa,
    conversas::Programa,
    mosaico::Tela,
    raiz::{historico, nossa, raiz},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf};

/// Uma aba, como ela volta. Vai também para o núcleo, junto do terminal.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Nota {
    pub shell: String,
    pub conta: String,
    pub pasta: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub conversa: String,
    /// De qual programa é a conversa.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub programa: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub titulo: String,
    /// O nome que a pessoa deu.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub apelido: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub elevada: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fixada: bool,
    /// Quando o shell nasceu, em segundos desde 1970.
    pub aberta: f64,
}

impl Nota {
    pub fn do_programa(&self) -> Option<Programa> {
        [Programa::Claude, Programa::Codex].into_iter().find(|p| p.id() == self.programa)
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Abas {
    versao: u32,
    pub telas: Vec<Tela>,
    pub ativa: usize,
    pub notas: BTreeMap<u32, Nota>,
}

impl Abas {
    fn arquivo() -> PathBuf {
        nossa().join("abas.json")
    }

    pub fn ler() -> Self {
        let mut a: Self = base::dados::ler(&Self::arquivo());
        a.acertar();
        a
    }

    pub fn gravar(&mut self) -> anyhow::Result<()> {
        self.versao = 1;
        base::dados::gravar_ligeiro(&Self::arquivo(), &serde_json::to_vec(self)?)
    }

    /// Cada aba em uma tela só, e nenhuma tela com aba que não existe.
    pub fn acertar(&mut self) {
        let mut vistas = std::collections::HashSet::new();
        let ativa = self.telas.get(self.ativa).map(|t| t.foco);
        for t in &mut self.telas {
            for a in t.abas() {
                if (!self.notas.contains_key(&a) || !vistas.insert(a)) && !t.tirar(a) {
                    // Era a única: a tela sai logo abaixo.
                    t.foco = 0;
                }
            }
            if t.foco != 0 && !t.tem(t.foco) {
                t.foco = t.abas()[0];
            }
        }
        self.telas.retain(|t| t.foco != 0);
        let soltas: Vec<u32> = self.notas.keys().copied().filter(|a| !vistas.contains(a)).collect();
        self.telas.extend(soltas.into_iter().map(Tela::nova));
        self.ativa = ativa.and_then(|f| self.telas.iter().position(|t| t.tem(f))).unwrap_or(0);
    }

    pub fn tela_de(&self, aba: u32) -> Option<usize> {
        self.telas.iter().position(|t| t.tem(aba))
    }

    pub fn tela(&self) -> Option<&Tela> {
        self.telas.get(self.ativa)
    }

    /// A aba que recebe o teclado.
    pub fn foco(&self) -> Option<u32> {
        self.tela().map(|t| t.foco)
    }
}

/// O texto guardado de uma aba, para voltar a aparecer.
pub fn texto_guardado(aba: u32) -> Option<super::protocolo::Guardado> {
    serde_json::from_slice(&fs::read(historico(aba)).ok()?).ok()
}

/// As abas do Loom antigo, com o texto que ele guardou de cada uma.
pub fn do_antigo() -> Vec<(Nota, Option<super::protocolo::Guardado>)> {
    let v: Value = fs::read(raiz().join("abas.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.as_array()
        .into_iter()
        .flatten()
        .take(100)
        .filter_map(|a| {
            let t = |n: &str| a[n].as_str().unwrap_or("").to_owned();
            let id = Some(t("sessao")).filter(|s| id_de_conversa(s))?;
            let conversa = Some(t("conversa")).filter(|c| c.is_empty() || id_de_conversa(c)).unwrap_or_default();
            let nota = Nota { shell: t("shell"), conta: t("perfil"), pasta: t("pasta"), conversa, titulo: t("titulo"), apelido: t("apelido"), ..Default::default() };
            let texto = fs::read(raiz().join("historico").join(format!("{id}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok());
            Some((nota, texto))
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::nucleo::mosaico::Rumo;

    #[test]
    fn arruma_o_que_veio_torto() {
        let mut t1 = Tela::nova(1);
        t1.dividir(1, 2, Rumo::Direita);
        t1.dividir(2, 9, Rumo::Baixo);
        let mut a = Abas { telas: vec![t1, Tela::nova(2), Tela::nova(8), Tela::nova(3)], ativa: 3, notas: [1, 2, 3, 4].map(|n| (n, Nota::default())).into(), ..Default::default() };
        a.acertar();
        assert_eq!(a.telas.iter().map(Tela::abas).collect::<Vec<_>>(), [vec![1, 2], vec![3], vec![4]]);
        assert_eq!((a.ativa, a.foco()), (1, Some(3)));
        let j = serde_json::to_vec(&a).unwrap();
        assert_eq!(serde_json::from_slice::<Abas>(&j).unwrap(), a);
        let mut vazia = Abas::default();
        vazia.acertar();
        assert_eq!(vazia.foco(), None);
    }
}
