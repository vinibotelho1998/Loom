//! O que a pessoa escolheu. Na primeira vez vem do Loom antigo, sem mexer no arquivo dele.
use super::raiz;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub enum AoFechar {
    #[default]
    Perguntar,
    Manter,
    Encerrar,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Cursor {
    #[default]
    Bar,
    Block,
    Underline,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Agrupar {
    /// As que esperam em cima, depois as que trabalham.
    Estado,
    #[default]
    Projeto,
    /// A ordem em que a pessoa arrumou.
    Nenhum,
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Ajustes {
    pub tema: base::tema::Escolha,
    pub zoom: f32,
    /// Vazia é a letra que vem com o Loom.
    pub fonte: String,
    pub tamanho_fonte: f32,
    pub entrelinha: f32,
    pub espaco_letra: f32,
    pub cores: String,
    pub cursor: Cursor,
    pub cursor_pisca: bool,
    pub copiar_ao_selecionar: bool,
    pub historico: usize,
    pub shell_padrao: String,
    pub perfil_padrao: String,
    pub editor: String,
    pub abrir_cli_da_conta: bool,
    pub confiar_pastas: bool,
    pub esconder_status_line: bool,
    pub restaurar_abas: bool,
    pub guardar_historico: bool,
    pub retomar_conversas: bool,
    pub ao_fechar: AoFechar,
    pub confirmar_fechar: bool,
    pub fechar_ao_sair: bool,
    pub avisar_quando_pronta: bool,
    pub aviso_de_limite: bool,
    pub mostrar_recursos: bool,
    pub agrupar: Agrupar,
    pub largura_lateral: f32,
    pub lateral_fechada: bool,
    /// Atender o Vigília, que manda mensagens para as conversas abertas aqui.
    pub vigilia: bool,
    /// O que outra versão gravou e esta não conhece.
    #[serde(flatten)]
    pub outros: Map<String, Value>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            tema: Default::default(),
            zoom: 1.,
            fonte: String::new(),
            tamanho_fonte: 14.,
            entrelinha: 1.25,
            espaco_letra: 0.,
            cores: "loom".into(),
            cursor: Cursor::Bar,
            cursor_pisca: true,
            copiar_ao_selecionar: false,
            historico: 20_000,
            shell_padrao: String::new(),
            perfil_padrao: String::new(),
            editor: "code".into(),
            abrir_cli_da_conta: true,
            confiar_pastas: true,
            esconder_status_line: true,
            restaurar_abas: true,
            guardar_historico: true,
            retomar_conversas: true,
            ao_fechar: AoFechar::Perguntar,
            confirmar_fechar: true,
            fechar_ao_sair: false,
            avisar_quando_pronta: true,
            aviso_de_limite: true,
            mostrar_recursos: true,
            agrupar: Agrupar::Projeto,
            largura_lateral: 276.,
            lateral_fechada: false,
            vigilia: true,
            outros: Map::new(),
        }
    }
}

impl Ajustes {
    pub fn ler() -> Self {
        let nosso = raiz::nossa().join("ajustes.json");
        let mut a = if nosso.exists() {
            let v: Value = base::dados::ler(&nosso);
            Self::de(&v, true)
        } else {
            // O arquivo antigo é só lido: um defeito nele não pode gerar cópia nem mudança lá.
            let v = std::fs::read(raiz::raiz().join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
            Self::de(&v, false)
        };
        a.acertar();
        a
    }

    /// Campo por campo: um valor estragado perde só ele mesmo.
    fn de(v: &Value, nosso: bool) -> Self {
        let Some(o) = v.as_object() else { return Self::default() };
        let padrao = serde_json::to_value(Self::default()).unwrap_or_default();
        let mut certo = padrao.clone();
        for (nome, valor) in o {
            let conhecido = padrao.get(nome).is_some();
            if !conhecido && !nosso {
                continue;
            }
            let antes = certo.as_object_mut().and_then(|c| c.insert(nome.clone(), valor.clone()));
            if conhecido
                && serde_json::from_value::<Self>(certo.clone()).is_err()
                && let (Some(c), Some(a)) = (certo.as_object_mut(), antes)
            {
                c.insert(nome.clone(), a);
            }
        }
        serde_json::from_value(certo).unwrap_or_default()
    }

    pub fn acertar(&mut self) {
        let entre = |v: &mut f32, de: f32, ate: f32, padrao: f32| *v = if v.is_finite() { v.clamp(de, ate) } else { padrao };
        entre(&mut self.zoom, 0.7, 2., 1.);
        entre(&mut self.tamanho_fonte, 8., 28., 14.);
        entre(&mut self.entrelinha, 1., 2., 1.25);
        entre(&mut self.espaco_letra, 0., 3., 0.);
        entre(&mut self.largura_lateral, 200., 520., 276.);
        self.historico = self.historico.clamp(1000, 200_000);
    }

    pub fn gravar(&self) -> anyhow::Result<()> {
        base::dados::gravar(&raiz::nossa().join("ajustes.json"), self)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_valor_estragado_perde_so_ele() {
        let v = serde_json::json!({"tamanhoFonte": 16, "cursor": "torto", "historico": 999999999, "confirmarFechar": false, "fpsNovo": 3, "fonte": "Hack"});
        let mut a = Ajustes::de(&v, true);
        a.acertar();
        assert_eq!((a.tamanho_fonte, a.cursor, a.historico, a.confirmar_fechar), (16., Cursor::Bar, 200_000, false));
        assert_eq!(a.outros["fpsNovo"], 3);
        let volta = serde_json::to_value(&a).unwrap();
        assert_eq!(volta["fpsNovo"], 3);
        assert!(Ajustes::de(&v, false).outros.is_empty(), "do antigo só vem o que se conhece");
        assert_eq!(Ajustes::de(&Value::Null, true), Ajustes::default());
    }
}
