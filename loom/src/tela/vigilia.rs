//! Responde ao Vigília, no celular, com as conversas do Claude abertas nesta janela.
//! Nada aqui digita por cima da pessoa: só entra texto com o campo vazio e à espera.
use super::{
    Loom,
    aba::{Novo, Onde},
};
use crate::{
    nucleo::{
        cliente::olhar,
        coletor::{Leitor, Leitura},
        contas::Conta,
        conversas::{Fase, Motivo, Programa},
        vigilia::{self as porta, Chamada, Porta},
    },
    terminal::teclas::da_colagem,
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const SAIU: &str = "A conversa mudou ou saiu da aba do Loom.";
/// O Vigília reconhece esta frase, letra por letra.
const OCUPADO: &str = "O campo de mensagem está ocupado no Loom.";
const NAO_ABRIU: &str = "O Loom não confirmou que o terminal da nova conversa abriu.";
/// O Claude leva um instante para aplicar o modelo antes de aceitar o esforço.
const RESPIRO: Duration = Duration::from_millis(450);

#[derive(Default)]
pub struct Vigia {
    porta: Option<Porta>,
    tentou: Option<Instant>,
    leitor: Arc<Mutex<Leitor>>,
    /// O que cada pedido de abertura já criou: o celular repete o pedido quando a rede falha.
    criacoes: Vec<(String, String, u32)>,
    ocupadas: HashSet<u32>,
    abrindo: Vec<(Chamada, u32)>,
    esforcos: Vec<(Instant, Chamada, u32, String)>,
}

/// Uma aba com uma conversa do Claude confirmada pelo coletor.
struct Viva<'a> {
    aba: u32,
    leitura: &'a Leitura,
}

#[derive(Default)]
struct Pendencia {
    aba: Option<u32>,
    /// Só quando foi este pedido que a abriu.
    dela: bool,
    razao: Option<&'static str>,
    pode_focar: bool,
}

fn id_de_pedido(t: &str) -> bool {
    let p: Vec<&str> = t.split('-').collect();
    p.len() == 5 && p.iter().map(|x| x.len()).eq([8, 4, 4, 4, 12]) && t.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f' | '-'))
}

fn numero(v: &Value) -> Option<u32> {
    v.as_str().filter(|t| t.len() == 8 && t.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))).and_then(|t| u32::from_str_radix(t, 16).ok())
}

fn nome(aba: u32) -> String {
    format!("{aba:08x}")
}

impl Loom {
    /// Uma vez por quadro: abre a porta, atende quem chegou e termina o que ficou esperando.
    pub fn cuidar_do_vigilia(&mut self) {
        if !self.ajustes.vigilia || !self.guardar || self.cliente.is_none() {
            self.vigia.porta = None;
            return;
        }
        if self.vigia.porta.is_none() {
            if self.vigia.tentou.is_some_and(|q| q.elapsed() < Duration::from_secs(10)) {
                return;
            }
            self.vigia.tentou = Some(Instant::now());
            let ctx = self.ctx.clone();
            if Porta::serve() {
                self.vigia.porta = Porta::abrir(move || ctx.request_repaint());
            }
        }
        for c in self.vigia.porta.as_ref().map(Porta::chamadas).unwrap_or_default() {
            self.chamou(c);
        }
        self.terminar_aberturas();
        self.terminar_esforcos();
    }

    /// Lê os avisos do coletor na hora: o retrato da tela pode ter alguns segundos.
    pub fn chamou(&mut self, c: Chamada) {
        if c.venceu() {
            return c.recusar(porta::VENCIDO);
        }
        self.com_leituras(move |a, l| {
            if c.venceu() {
                return c.recusar("O pedido expirou ao conferir as abas do Loom.");
            }
            a.atender_vigilia(c, &l);
        });
    }

    fn com_leituras(&mut self, f: impl FnOnce(&mut Self, Vec<Leitura>) + Send + 'static) {
        let l = self.vigia.leitor.clone();
        self.tarefas.fazer(move || l.lock().unwrap_or_else(PoisonError::into_inner).ler(), f);
    }

    fn conta_de_sempre(&self) -> Option<&Conta> {
        self.contas.lista.iter().find(|c| c.ferramenta == "claude" && self.contas.e_a_de_sempre(c))
    }

    /// Uma aba sem conta usa o login de sempre, que pode ter cadastro.
    fn conta_para_o_vigilia(&self, aba: u32) -> String {
        self.conta_da_aba(aba).or_else(|| self.conta_de_sempre()).map_or(String::new(), |c| c.id.clone())
    }

    fn e_do_claude(&self, aba: u32) -> bool {
        let Some(n) = self.nota(aba) else { return false };
        !n.elevada && self.conta_da_aba(aba).is_none_or(|c| c.ferramenta == "claude") && n.do_programa() != Some(Programa::Codex)
    }

    fn em_pe(&self, aba: u32) -> bool {
        self.vivas.get(&aba).is_some_and(|v| v.saiu.is_none() && v.vista.is_some())
    }

    /// Só vale a conversa que o coletor confirmou nesta aba, com a conta que ela usa.
    fn conversa_na_aba<'a>(&self, aba: u32, leituras: &'a [Leitura]) -> Option<Viva<'a>> {
        let v = self.vivas.get(&aba)?;
        if !self.em_pe(aba) || v.frente.livre || !self.e_do_claude(aba) || v.conversa.as_ref().is_some_and(|c| c.programa == Programa::Codex) {
            return None;
        }
        let l = leituras.iter().filter(|l| l.aba == Some(aba)).max_by(|a, b| a.lido.total_cmp(&b.lido))?;
        let da_aba = self.nota(aba).map_or("", |n| n.conta.as_str());
        let de_sempre = matches!(l.conta.as_str(), "" | "__padrao__") && self.conta_da_aba(aba).is_none_or(|c| self.contas.e_a_de_sempre(c));
        (id_de_pedido(&l.conversa) && (l.conta == da_aba || l.conta == self.conta_para_o_vigilia(aba) || de_sempre)).then_some(Viva { aba, leitura: l })
    }

    fn aceita(&self, v: &Viva) -> bool {
        let Some(x) = self.vivas.get(&v.aba) else { return false };
        let espera = x.conversa.as_ref().is_some_and(|c| c.id == v.leitura.conversa && matches!(c.fase, Fase::Espera(Motivo::Pergunta | Motivo::Permissao)));
        !espera && !self.vigia.ocupadas.contains(&v.aba) && x.vista.as_ref().is_some_and(|t| porta::campo_livre(&mut olhar(t).terminal))
    }

    fn resumo_para_o_vigilia(&self, v: &Viva) -> Value {
        let x = self.vivas.get(&v.aba).and_then(|x| x.conversa.as_ref()).filter(|c| c.id == v.leitura.conversa);
        let pasta = self.pasta_da_aba(v.aba).to_string_lossy().into_owned();
        json!({
            "sessao": nome(v.aba),
            "conversa": v.leitura.conversa,
            "titulo": x.map(|c| c.titulo.as_str()).filter(|t| !t.is_empty()).unwrap_or(&v.leitura.titulo),
            "apelido": self.nota(v.aba).map_or("", |n| n.apelido.as_str()),
            "perfil": self.conta_da_aba(v.aba).map_or("", |c| c.id.as_str()),
            "podeEnviar": self.aceita(v),
            "podeAbrir": true,
            "novoProjeto": !pasta.is_empty(),
            "projeto": Path::new(&pasta).file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
            "pasta": pasta,
        })
    }

    pub fn atender_vigilia(&mut self, c: Chamada, leituras: &[Leitura]) {
        let p = c.pedido.clone();
        let r = match c.acao.as_str() {
            "list" => self.listar_para_o_vigilia(&p, leituras),
            "new" => return self.nova_para_o_vigilia(c, leituras),
            "open" if p.get("pending_tab").is_some() => self.abrir_pendente(&c, leituras),
            _ => {
                let v = numero(&p["tab"]).and_then(|a| self.conversa_na_aba(a, leituras)).filter(|v| p["session"] == v.leitura.conversa.as_str());
                let Some(v) = v else { return c.recusar(SAIU) };
                let (aba, livre) = (v.aba, self.aceita(&v));
                match c.acao.as_str() {
                    "open" => {
                        self.ir_para_a_aba(aba);
                        Ok(json!({"ok": true}))
                    }
                    _ if !livre => Err(OCUPADO.into()),
                    "send" => match p["text"].as_str().filter(|t| porta::mensagem_vale(t)) {
                        Some(t) => {
                            self.entregar(aba, t);
                            Ok(json!({"ok": true}))
                        }
                        None => Err("Mensagem inválida.".into()),
                    },
                    _ => {
                        let t = |n: &str| p[n].as_str().unwrap_or("").to_owned();
                        let (modelo, esforco) = (t("model"), t("effort"));
                        if !porta::ajuste_vale(&modelo, &esforco) {
                            Err("Opção inválida.".into())
                        } else if modelo.is_empty() {
                            self.entregar(aba, &format!("/effort {esforco}"));
                            Ok(pronto())
                        } else {
                            self.entregar(aba, &format!("/model {modelo}"));
                            if !esforco.is_empty() {
                                self.vigia.ocupadas.insert(aba);
                                self.vigia.esforcos.push((Instant::now() + RESPIRO, c, aba, esforco));
                                return self.ctx.request_repaint_after(RESPIRO);
                            }
                            Ok(pronto())
                        }
                    }
                }
            }
        };
        responder(c, r);
    }

    /// Cola e confirma, como a pessoa faria.
    fn entregar(&mut self, aba: u32, texto: &str) {
        self.escrever(aba, &da_colagem(texto, true));
        self.escrever(aba, b"\r");
    }

    fn terminar_esforcos(&mut self) {
        let agora = Instant::now();
        let (prontos, ficam): (Vec<_>, Vec<_>) = std::mem::take(&mut self.vigia.esforcos).into_iter().partition(|e| e.0 <= agora);
        self.vigia.esforcos = ficam;
        for (_, c, aba, esforco) in prontos {
            self.com_leituras(move |a, l| {
                a.vigia.ocupadas.remove(&aba);
                let livre = a.conversa_na_aba(aba, &l).filter(|v| c.pedido["session"] == v.leitura.conversa.as_str()).is_some_and(|v| a.aceita(&v));
                if c.venceu() || !livre {
                    return c.responder(json!({"ok": true, "detail": "Modelo solicitado. Conclua a seleção no Loom e depois ajuste o esforço."}));
                }
                a.entregar(aba, &format!("/effort {esforco}"));
                c.responder(pronto());
            });
        }
    }

    // ---- conversas novas ----

    fn nova_para_o_vigilia(&mut self, c: Chamada, leituras: &[Leitura]) {
        match self.preparar_nova(&c, leituras) {
            Ok(Some(aba)) => {
                self.vigia.abrindo.push((c, aba));
                self.terminar_aberturas();
            }
            Ok(None) => c.responder(json!({"ok": true})),
            Err(e) => c.recusar(&e),
        }
    }

    /// A aba que atende o pedido. Nada quando ele não quer saber qual foi.
    fn preparar_nova(&mut self, c: &Chamada, leituras: &[Leitura]) -> Result<Option<u32>, String> {
        let p = &c.pedido;
        let campo = |n: &str| p.get(n).filter(|v| !v.is_null());
        let ligada = campo("tab").is_some() || campo("session").is_some();
        let origem = if ligada {
            let v = numero(&p["tab"]).and_then(|a| self.conversa_na_aba(a, leituras)).filter(|v| p["session"] == v.leitura.conversa.as_str());
            Some(v.ok_or(SAIU)?.aba)
        } else {
            None
        };
        let Some(pedido) = campo("request_id") else {
            let o = origem.ok_or("Não foi possível abrir outra aba neste projeto.")?;
            self.abrir_do_vigilia(Some(o), None, None, "")?;
            return Ok(None);
        };
        let pedido = pedido.as_str().filter(|t| id_de_pedido(t)).ok_or("Projeto inválido.")?;
        let pasta = match campo("project_path") {
            None => None,
            Some(v) => Some(v.as_str().filter(|p| !ligada && porta::pasta_vale(p)).ok_or("Projeto inválido.")?),
        };
        let conta = match campo("profile_id") {
            None => None,
            Some(v) => Some(v.as_str().filter(|t| !ligada && t.len() <= 80 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).ok_or("Conta do Claude inválida.")?),
        };
        let alvo = match campo("resume_session") {
            None => "",
            Some(v) => v.as_str().filter(|t| id_de_pedido(t) && conta.is_some() && pasta.is_some() && p["existing_only"].is_boolean()).ok_or("Sessão de retomada inválida.")?,
        };
        let assinatura = json!([p["tab"], p["session"], pasta, conta, alvo]).to_string();
        if let Some((_, a, aba)) = self.vigia.criacoes.iter().find(|x| x.0 == pedido) {
            return if *a == assinatura { Ok(Some(*aba)) } else { Err("Este pedido já pertence a outra conversa.".into()) };
        }
        let mut aba = None;
        if let (false, Some(conta), Some(pasta)) = (alvo.is_empty(), conta, pasta) {
            let v: Vec<u32> = self
                .vivas
                .iter()
                .filter(|(a, v)| {
                    let a = **a;
                    let agora = self.conversa_na_aba(a, leituras);
                    // Uma aba que ainda está subindo já é dona da conversa que vai retomar.
                    let subindo = || self.em_pe(a) && self.e_do_claude(a) && v.conversa.is_none() && !v.frente.livre && !leituras.iter().any(|l| l.aba == Some(a)) && self.nota(a).is_some_and(|n| n.conversa == alvo) && self.pasta_da_aba(a) == Path::new(pasta);
                    self.conta_para_o_vigilia(a) == conta && agora.map_or_else(subindo, |x| x.leitura.conversa == alvo)
                })
                .map(|x| *x.0)
                .collect();
            if v.len() > 1 {
                return Err("Há mais de uma aba com esta sessão. Confira o Loom no PC.".into());
            }
            aba = v.first().copied();
            if let Some(a) = aba {
                self.ir_para_a_aba(a);
            } else if p["existing_only"] == true {
                return Err("Esta sessão já está aberta em outro terminal. Confira a tela do PC.".into());
            }
        }
        let aba = match aba {
            Some(a) => a,
            None => self.abrir_do_vigilia(origem, pasta, conta, alvo)?,
        };
        let sobram = (self.vigia.criacoes.len() + 1).saturating_sub(256);
        self.vigia.criacoes.drain(..sobram);
        self.vigia.criacoes.push((pedido.into(), assinatura, aba));
        Ok(Some(aba))
    }

    fn abrir_do_vigilia(&mut self, origem: Option<u32>, pasta: Option<&str>, conta: Option<&str>, conversa: &str) -> Result<u32, String> {
        let do_claude: Vec<&Conta> = self.contas.lista.iter().filter(|c| c.ferramenta == "claude").collect();
        let achar = |id: &str| do_claude.iter().find(|c| c.id == id).map(|c| c.id.clone());
        let (id, shell) = match (origem, conta) {
            (Some(a), _) => (self.nota(a).map_or(String::new(), |n| n.conta.clone()), self.nota(a).map_or(String::new(), |n| n.shell.clone())),
            (None, Some("")) => (String::new(), String::new()),
            (None, Some(id)) => (achar(id).ok_or("Esta conta do Claude saiu do Loom. Atualize o histórico.")?, String::new()),
            // Sem conta o coletor não vê a conversa: melhor uma cadastrada.
            (None, None) => {
                let atual = self.aba_atual().and_then(|a| self.nota(a)).map_or("", |n| n.conta.as_str());
                (achar(&self.ajustes.perfil_padrao).or_else(|| self.conta_de_sempre().map(|c| c.id.clone())).or_else(|| achar(atual)).or_else(|| do_claude.first().map(|c| c.id.clone())).unwrap_or_default(), String::new())
            }
        };
        let onde = origem.map_or_else(|| pasta.map_or_else(base::sistema::casa, Into::into), |a| self.pasta_da_aba(a));
        let comando = self.contas.ferramenta("claude").map(|f| f.linha(conversa)).ok_or("Não foi possível abrir uma nova aba do Claude no Loom.")?;
        let n = Novo { shell, conta: Some(id), pasta: onde, conversa: conversa.into(), programa: Some(Programa::Claude), comando: Some(comando), ..Default::default() };
        self.abrir(n, Onde::Tela).ok_or_else(|| "Não foi possível abrir uma nova aba do Claude no Loom.".into())
    }

    fn terminar_aberturas(&mut self) {
        for (c, aba) in std::mem::take(&mut self.vigia.abrindo) {
            match self.vivas.get(&aba) {
                Some(v) if v.saiu.is_none() && v.vista.is_some() && !v.abrindo => c.responder(json!({"ok": true, "tab": nome(aba)})),
                Some(v) if v.saiu.is_none() && !c.venceu() => self.vigia.abrindo.push((c, aba)),
                _ => c.recusar(NAO_ABRIU),
            }
        }
        if !self.vigia.abrindo.is_empty() {
            self.ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    // ---- o que ainda não começou ----

    fn listar_para_o_vigilia(&self, p: &Value, leituras: &[Leitura]) -> Result<Value, String> {
        let abas: Vec<Value> = self.vivas.keys().filter_map(|a| self.conversa_na_aba(*a, leituras)).map(|v| self.resumo_para_o_vigilia(&v)).collect();
        let q = self.pendencia(p, leituras)?;
        let form = if q.pode_focar && q.razao == Some("trust") { q.aba.map(|a| self.formulario_da_pasta(a)) } else { None };
        let mut r = json!({
            "ok": true, "create": true, "resume": true, "trust_decision": true, "focus_pending": true,
            "tabs": abas,
            "trust_form": form.as_ref().and_then(|f| f.as_ref().ok()).map(porta::Formulario::json),
            "can_focus_pending": q.pode_focar,
            "pending_selected": q.pode_focar && self.nos_terminais() && q.aba == self.aba_atual(),
        });
        if let Some(a) = q.aba.filter(|_| q.dela) {
            r["tab"] = json!(nome(a));
        }
        if let Some(x) = q.razao {
            r["pending_reason"] = json!(x);
        }
        if p["inspect_trust"] == true {
            r["trust_check"] = form.and_then(Result::err).map_or(json!({}), |e| json!({"reason": e}));
        }
        Ok(r)
    }

    fn formulario_da_pasta(&self, aba: u32) -> Result<porta::Formulario, &'static str> {
        let v = self.vivas.get(&aba).and_then(|v| v.vista.as_ref()).ok_or("terminal")?;
        porta::formulario(&mut olhar(v).terminal, &nome(aba), &self.pasta_da_aba(aba).to_string_lossy(), &self.conta_para_o_vigilia(aba))
    }

    fn pendencia(&self, p: &Value, leituras: &[Leitura]) -> Result<Pendencia, String> {
        let pedida = numero(&p["pending_tab"]);
        let Some(pedido) = p["request_id"].as_str().filter(|t| id_de_pedido(t)) else {
            return Ok(Pendencia { razao: pedida.filter(|_| p["action"] == "list").map(|a| self.o_que_falta(a)), ..Default::default() });
        };
        let dela = self.vigia.criacoes.iter().find(|x| x.0 == pedido).map(|x| x.2);
        if dela.is_some() && pedida.is_some() && pedida != dela {
            return Err("A aba deste pedido mudou. Atualize as conversas.".into());
        }
        let Some(aba) = dela.or(pedida) else { return Ok(Pendencia::default()) };
        let razao = self.o_que_falta(aba);
        let pode_focar = self.em_pe(aba) && self.e_do_claude(aba) && self.conversa_na_aba(aba, leituras).is_none() && matches!(razao, "trust" | "login");
        Ok(Pendencia { aba: Some(aba), dela: dela.is_some(), razao: Some(razao), pode_focar })
    }

    fn o_que_falta(&self, aba: u32) -> &'static str {
        match self.vivas.get(&aba) {
            Some(v) if v.saiu.is_none() => match &v.vista {
                Some(t) if !v.abrindo => porta::espera(&mut olhar(t).terminal),
                _ => "starting",
            },
            _ => "stopped",
        }
    }

    fn abrir_pendente(&mut self, c: &Chamada, leituras: &[Leitura]) -> Result<Value, String> {
        let p = &c.pedido;
        let q = self.pendencia(p, leituras)?;
        let aba = q.aba.filter(|_| q.pode_focar && !c.venceu());
        if p.get("trust_stage").is_some() {
            const MUDOU: &str = "A confirmação da pasta mudou. Atualize a conversa.";
            let aba = aba.filter(|_| q.razao == Some("trust")).ok_or(MUDOU)?;
            let f = self.formulario_da_pasta(aba).map_err(|_| MUDOU)?;
            let (destino, etapa) = (p["trust_decision"].as_str().unwrap_or(""), p["trust_stage"].as_str().unwrap_or(""));
            let igual = p["trust_anchor"] == f.ancora.as_str() && p["trust_notice"] == f.aviso.as_str() && p["expected_selection"] == f.escolhido;
            if !igual || !matches!(destino, "trust" | "decline") || !matches!(etapa, "choose" | "confirm") {
                return Err(MUDOU.into());
            }
            if etapa == "choose" && f.escolhido != destino {
                let primeiro = if f.sim_primeiro { "trust" } else { "decline" };
                self.escrever(aba, if destino == primeiro { b"\x1b[A" } else { b"\x1b[B" });
            } else if etapa == "confirm" {
                if f.escolhido != destino {
                    return Err("O Claude mudou a opção selecionada.".into());
                }
                self.escrever(aba, b"\r");
            }
            return Ok(json!({"ok": true, "tab": nome(aba), "stage": etapa}));
        }
        let aba = aba.ok_or("Esta aba já não aguarda confirmação. Volte à conversa para atualizar.")?;
        self.ir_para_a_aba(aba);
        Ok(json!({"ok": true, "focused": true, "tab": nome(aba), "action_required": q.razao}))
    }
}

fn pronto() -> Value {
    json!({"ok": true, "detail": "Pedido entregue ao Claude. Confira a resposta da aba."})
}

fn responder(c: Chamada, r: Result<Value, String>) {
    match r {
        Ok(v) => c.responder(v),
        Err(e) => c.recusar(&e),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_identificador_inteiro() {
        assert!(id_de_pedido("0123abcd-0000-4000-8000-0123456789ab"));
        for ruim in ["", "0123ABCD-0000-4000-8000-0123456789ab", "0123abcd000040008000-0123456789ab", "0123abcd-0000-4000-8000-0123456789a", "../abcd-0000-4000-8000-0123456789ab"] {
            assert!(!id_de_pedido(ruim), "{ruim}");
        }
        assert_eq!((numero(&json!("0000002a")), numero(&json!("2a")), numero(&json!(42)), numero(&json!("+000002a"))), (Some(42), None, None, None));
    }
}
