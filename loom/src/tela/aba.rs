//! Cada terminal na janela: o que se sabe dele e como abrir, retomar e fechar.
use super::{Loom, visor::Visor};
use crate::{
    nucleo::{
        abas::{Nota, texto_guardado},
        cliente::{Noticia, Vista, olhar},
        coletor,
        contas::{self, Conta, Ferramenta},
        conversas::{Conversa, Fase, Programa, projeto},
        mosaico::{Rumo, Tela},
        protocolo::{Guardado, Ida},
        pty::{Frente, Pedido},
        raiz,
        shells::{self, Elevar, Shell},
    },
    terminal::Aviso,
};
use base::{
    moldura::{ComMoldura, Pergunta},
    pecas::TomDoRecado,
    sistema,
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Aba {
    pub vista: Option<Vista>,
    pub visor: Visor,
    pub pid: u32,
    pub frente: Frente,
    pub saiu: Option<i32>,
    pub erro: String,
    /// O que o programa disse ser o título e a pasta.
    pub titulo: String,
    pub pasta: String,
    pub progresso: Option<(u8, bool)>,
    /// Aconteceu algo aqui enquanto a pessoa olhava outra.
    pub novidade: bool,
    pub conversa: Option<Conversa>,
    /// O que digitar depois que o shell subir.
    pub depois: Vec<(Instant, Vec<u8>)>,
    pub abrindo: bool,
}

/// Um terminal a abrir.
#[derive(Default, Clone)]
pub struct Novo {
    pub shell: String,
    /// Nada usa a conta padrão dos ajustes, e vazio é a de sempre.
    pub conta: Option<String>,
    pub pasta: PathBuf,
    pub conversa: String,
    pub programa: Option<Programa>,
    pub titulo: String,
    pub elevada: bool,
    /// Em vez do programa da conta. Vazio deixa só o shell.
    pub comando: Option<String>,
    /// Digitado uns segundos depois de o comando subir.
    pub digitar: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Onde {
    /// Numa tela só dele, com o foco.
    Tela,
    Ao(u32, Rumo),
    /// Numa tela só dele, sem tirar a pessoa de onde está.
    Atras,
}

fn numero_novo(usados: impl Fn(u32) -> bool) -> u32 {
    loop {
        match u32::from_str_radix(&contas::novo_id(), 16) {
            Ok(n) if n != 0 && !usados(n) => return n,
            _ => {}
        }
    }
}

/// O título que diz algo além do lugar. O Prompt de Comando, por exemplo, põe o caminho dele mesmo.
fn titulo_do_programa(t: &str) -> bool {
    let unidade = matches!(t.as_bytes(), [l, b':', b'\\' | b'/', ..] if l.is_ascii_alphabetic());
    !t.trim().is_empty() && !t.contains('@') && !t.starts_with(['~', '/']) && !unidade
}

impl Loom {
    pub fn nota(&self, aba: u32) -> Option<&Nota> {
        self.abas.notas.get(&aba)
    }

    pub fn conta_da_aba(&self, aba: u32) -> Option<&Conta> {
        self.contas.conta(&self.nota(aba)?.conta)
    }

    /// O programa que a conversa da aba usa, ou o da conta dela.
    fn ferramenta_da_nota(&self, n: &Nota) -> Option<&Ferramenta> {
        match (self.contas.conta(&n.conta), n.do_programa()) {
            (Some(c), _) => self.contas.da_conta(c),
            (None, Some(p)) => self.contas.ferramenta(p.id()),
            _ => None,
        }
    }

    /// Onde a aba está agora: o que a conversa diz, o que o shell anuncia, ou onde nasceu.
    pub fn pasta_da_aba(&self, aba: u32) -> PathBuf {
        let v = self.vivas.get(&aba);
        let da_conversa = v.and_then(|v| v.conversa.as_ref()).map(|c| c.pasta.as_str()).unwrap_or("");
        let dita = v.map_or("", |v| v.pasta.as_str());
        let nasceu = self.nota(aba).map_or("", |n| n.pasta.as_str());
        [da_conversa, dita, nasceu].into_iter().find(|p| !p.is_empty()).map_or_else(sistema::casa, PathBuf::from)
    }

    pub fn nome_do_shell(&self, id: &str) -> String {
        self.shells.iter().find(|s| s.id == id).map_or_else(|| if id.is_empty() { "Terminal".into() } else { id.to_owned() }, |s| s.nome.clone())
    }

    pub fn nome_da_aba(&self, aba: u32) -> String {
        let (Some(n), Some(v)) = (self.nota(aba), self.vivas.get(&aba)) else { return "Terminal".into() };
        if !n.apelido.is_empty() {
            return n.apelido.clone();
        }
        if let Some(c) = &v.conversa {
            return if c.titulo.is_empty() { projeto(&c.pasta) } else { c.titulo.clone() };
        }
        if !v.frente.livre && v.saiu.is_none() && !v.abrindo {
            // O título que o shell deixou, como `ana@casa:~/loja`, não diz o que está rodando.
            if titulo_do_programa(&v.titulo) {
                return v.titulo.clone();
            }
            if !v.frente.programa.is_empty() {
                return v.frente.programa.clone();
            }
        }
        if !n.titulo.is_empty() && !n.conversa.is_empty() {
            return n.titulo.clone();
        }
        projeto(&self.pasta_da_aba(aba).to_string_lossy())
    }

    /// Tem algo no meio que se perderia ao fechar.
    pub fn trabalha(&self, aba: u32) -> bool {
        self.vivas.get(&aba).is_some_and(|v| v.saiu.is_none() && !v.abrindo && (v.conversa.as_ref().is_some_and(|c| c.fase.trabalha()) || !v.frente.livre && !v.frente.programa.is_empty()))
    }

    pub fn shell(&self, id: &str) -> Option<&Shell> {
        self.shells.iter().find(|s| s.id == id).or_else(|| self.shells.iter().find(|s| s.id == self.ajustes.shell_padrao)).or(self.shells.first())
    }

    // ---- abrir ----

    pub fn abrir(&mut self, n: Novo, onde: Onde) -> Option<u32> {
        let Some(shell) = self.shell(&n.shell).map(|s| s.id.clone()) else {
            self.dizer_erro("Não achei nenhum shell", "Instale o bash, o zsh ou o fish para abrir um terminal.");
            return None;
        };
        let conta = n.conta.unwrap_or_else(|| self.ajustes.perfil_padrao.clone());
        let conta = if self.contas.conta(&conta).is_some() { conta } else { String::new() };
        let pasta = if n.pasta.is_dir() { n.pasta } else { sistema::casa() };
        let aba = numero_novo(|x| self.abas.notas.contains_key(&x));
        let nota = Nota {
            shell,
            conta,
            pasta: pasta.to_string_lossy().into_owned(),
            conversa: n.conversa,
            programa: n.programa.map_or(String::new(), |p| p.id().into()),
            titulo: n.titulo,
            elevada: n.elevada,
            ..Default::default()
        };
        self.abas.notas.insert(aba, nota);
        self.vivas.insert(aba, Aba::default());
        match onde {
            Onde::Ao(alvo, rumo) if self.abas.tela_de(alvo).is_some() => {
                let t = self.abas.tela_de(alvo).unwrap_or(0);
                self.abas.telas[t].dividir(alvo, aba, rumo);
                self.abas.ativa = t;
            }
            Onde::Atras => self.abas.telas.push(Tela::nova(aba)),
            _ => {
                // Ao lado da atual na ordem, como um navegador faz.
                let i = (self.abas.ativa + 1).min(self.abas.telas.len());
                self.abas.telas.insert(i, Tela::nova(aba));
                self.abas.ativa = i;
            }
        }
        if onde != Onde::Atras {
            self.ir_para_os_terminais();
        }
        self.lembrar_pasta(&pasta);
        self.subir(aba, n.comando, n.digitar, None);
        self.guardar_abas();
        Some(aba)
    }

    /// Abre o shell de uma aba que já tem lugar na tela.
    fn subir(&mut self, aba: u32, comando: Option<String>, digitar: Option<&'static str>, antes: Option<Guardado>) {
        let Some(nota) = self.nota(aba).cloned() else { return };
        let Some(shell) = self.shell(&nota.shell).cloned() else { return };
        let comando = comando.unwrap_or_else(|| {
            let f = self.ferramenta_da_nota(&nota);
            let abre = self.contas.conta(&nota.conta).is_some() && self.ajustes.abrir_cli_da_conta;
            match f {
                Some(f) if !nota.conversa.is_empty() && (antes.is_none() || self.ajustes.retomar_conversas) => f.linha(&nota.conversa),
                // Quem estava num programa volta para ele. O que estava só no shell volta ao shell.
                Some(f) if abre && nota.conversa.is_empty() && antes.is_none() => f.linha(""),
                _ => String::new(),
            }
        });
        let mut depois = Vec::new();
        let agora = Instant::now();
        let (mut programa, mut args, mut cauda) = match shell.com(&comando) {
            Some(l) => l,
            None => {
                // Este shell não sabe nascer com um comando: ele é digitado quando o prompt subir.
                depois.push((agora + Duration::from_millis(700), format!("{comando}\r").into_bytes()));
                shell.so()
            }
        };
        if let Some(t) = digitar {
            depois.push((agora + Duration::from_secs(4), format!("{t}\r").into_bytes()));
        }
        if nota.elevada {
            match shells::elevar() {
                Elevar::Com(p) => {
                    args.insert(0, programa.to_string_lossy().into_owned());
                    (programa, cauda) = (p, None);
                }
                Elevar::Nao(m) => return self.falhou(aba, m.into()),
            }
        }
        // Quem acabou aqui mesmo foi reaberto agora. Quem veio do disco parou na hora em que foi guardado.
        let acabou = self.vivas.get(&aba).is_some_and(|v| v.saiu.is_some());
        if let Some(v) = self.vivas.get_mut(&aba) {
            (v.saiu, v.erro, v.abrindo, v.pid) = (None, String::new(), true, 0);
            (v.depois, v.conversa, v.progresso) = (depois, None, None);
            v.frente = Frente::default();
        }
        let aviso = antes.as_ref().filter(|g| g.em > 0).map_or_else(String::new, |g| {
            let em = if acabou { chrono::Local::now() } else { chrono::DateTime::from_timestamp(g.em, 0).unwrap_or_default().with_timezone(&chrono::Local) };
            format!("{} · {}", if acabou { "Reaberto" } else { "Restaurado" }, em.format("%d/%m %H:%M"))
        });
        let guardar = self.ajustes.guardar_historico && !nota.elevada;
        let (contas, confiar) = (self.contas.clone(), self.ajustes.confiar_pastas);
        let (cols, rows) = self.medida;
        let pasta = PathBuf::from(&nota.pasta);
        self.tarefas.fazer(
            move || {
                let conta = contas.conta(&nota.conta);
                let mut erro = None;
                if let Some(c) = conta {
                    if confiar && let Err(e) = contas.confiar(c, &pasta) {
                        erro = Some(format!("{e:#}"));
                    }
                    if let Err(e) = coletor::instalar(&contas, c) {
                        erro = Some(format!("{e:#}"));
                    }
                }
                let pasta = if pasta.is_dir() { pasta } else { sistema::casa() };
                (Pedido { programa, args, cauda, ambiente: contas::ambiente(&contas, conta, aba), pasta, cols, rows }, erro)
            },
            move |a: &mut Loom, (pedido, erro)| {
                if let Some(e) = erro {
                    a.dizer_erro("Não preparei a conta por completo", &e);
                }
                let Some(n) = a.abas.notas.get_mut(&aba) else { return };
                n.aberta = coletor::agora();
                let nota = serde_json::to_value(&*n).unwrap_or_default();
                let Some(c) = &a.cliente else { return a.falhou(aba, "O núcleo dos terminais não respondeu.".into()) };
                let vista = c.abrir(aba, pedido, antes, aviso, guardar.then(|| raiz::historico(aba)), nota);
                if let Some(v) = a.vivas.get_mut(&aba) {
                    v.vista = Some(vista);
                    v.visor = Visor::default();
                }
            },
        );
    }

    fn falhou(&mut self, aba: u32, erro: String) {
        if let Some(v) = self.vivas.get_mut(&aba) {
            (v.abrindo, v.erro, v.saiu) = (false, erro, Some(-1));
        }
    }

    /// Começa outra sessão no lugar da que acabou.
    pub fn abrir_de_novo(&mut self, aba: u32) {
        let antes = self.vivas.get(&aba).and_then(|v| v.vista.as_ref()).map(|v| {
            let mut t = olhar(v);
            Guardado { em: coletor::agora() as i64, cols: t.terminal.cols() as u16, rows: t.terminal.rows() as u16, texto: t.terminal.despejar(2000) }
        });
        if let Some(c) = &self.cliente {
            c.fechar(aba);
        }
        if let Some(n) = self.abas.notas.get_mut(&aba) {
            n.conversa.clear();
        }
        self.subir(aba, Some(String::new()), None, antes);
    }

    /// Ao abrir a janela: o que está vivo no núcleo continua, o resto volta de onde parou.
    pub fn reencontrar(&mut self, vivas: Vec<crate::nucleo::protocolo::Viva>) {
        let Some(c) = &self.cliente else { return };
        for v in &vivas {
            let nota = serde_json::from_value(v.nota.clone()).unwrap_or_default();
            self.abas.notas.entry(v.aba).or_insert(nota);
            self.vivas.insert(v.aba, Aba { vista: Some(c.ver(v.aba)), pid: v.pid, frente: v.frente.clone(), saiu: v.saiu, ..Default::default() });
        }
        let mortas: Vec<u32> = self.abas.notas.keys().copied().filter(|a| !self.vivas.contains_key(a)).collect();
        for a in mortas {
            if self.ajustes.restaurar_abas {
                self.vivas.insert(a, Aba { abrindo: true, ..Default::default() });
                self.a_subir.push(a);
            } else {
                self.abas.notas.remove(&a);
                let _ = std::fs::remove_file(raiz::historico(a));
            }
        }
        self.abas.acertar();
        // As que estão à vista abrem primeiro.
        let a_vista = self.abas.tela().map(Tela::abas).unwrap_or_default();
        self.a_subir.sort_by_key(|a| a_vista.contains(a));
        self.guardar_abas();
    }

    /// Uma de cada vez, para não subir dez programas pesados no mesmo instante.
    pub fn subir_as_que_faltam(&mut self) {
        if self.a_subir.is_empty() || self.cliente.is_none() {
            return;
        }
        let espera = Duration::from_millis(350);
        if let Some(q) = self.subiu_em.filter(|q| q.elapsed() < espera) {
            return self.ctx.request_repaint_after(espera - q.elapsed());
        }
        self.subiu_em = Some(Instant::now());
        if let Some(a) = self.a_subir.pop() {
            self.subir(a, None, None, Some(texto_guardado(a).unwrap_or_default()));
        }
        self.ctx.request_repaint_after(espera);
    }

    /// O que ficou combinado de digitar depois que o programa subisse.
    pub fn digitar_o_combinado(&mut self) {
        let agora = Instant::now();
        for (a, v) in &mut self.vivas {
            if v.abrindo || v.depois.is_empty() {
                continue;
            }
            v.depois.retain(|(q, b)| {
                if *q > agora {
                    self.ctx.request_repaint_after(*q - agora);
                    return true;
                }
                if let Some(c) = &self.cliente {
                    c.escrever(*a, b);
                }
                false
            });
        }
    }

    // ---- fechar ----

    pub fn fechar_aba(&mut self, aba: u32) {
        if self.ajustes.confirmar_fechar && self.trabalha(aba) {
            let nome = self.nome_da_aba(aba);
            let v = &self.vivas[&aba];
            let oque = match &v.conversa {
                Some(c) => format!("O {} ainda está trabalhando aqui.", c.programa.nome()),
                None => format!("O programa {} ainda está rodando aqui.", v.frente.programa),
            };
            return self.mostrar(Pergunta::nova(format!("Fechar {nome}?"), format!("{oque} Fechar encerra."), "Fechar").perigo().sim(move |a: &mut Self, _| a.fechar_ja(aba)));
        }
        self.fechar_ja(aba);
    }

    pub fn fechar_ja(&mut self, aba: u32) {
        if let Some(c) = &self.cliente {
            c.fechar(aba);
        }
        let _ = std::fs::remove_file(raiz::historico(aba));
        self.vivas.remove(&aba);
        self.a_subir.retain(|a| *a != aba);
        if let Some(n) = self.abas.notas.remove(&aba) {
            self.fechadas.push((aba, n));
            if self.fechadas.len() > 20 {
                self.fechadas.remove(0);
            }
        }
        if let Some(i) = self.abas.tela_de(aba)
            && !self.abas.telas[i].tirar(aba)
        {
            self.abas.telas.remove(i);
            if i < self.abas.ativa || self.abas.ativa >= self.abas.telas.len() {
                self.abas.ativa = self.abas.ativa.saturating_sub(1);
            }
        }
        self.guardar_abas();
    }

    /// Devolve a última que a pessoa fechou, na mesma pasta, conta e conversa.
    pub fn reabrir_fechada(&mut self) {
        let Some((_, n)) = self.fechadas.pop() else {
            return self.dizer(TomDoRecado::Info, "Nenhum terminal foi fechado nesta janela.");
        };
        let programa = n.do_programa();
        let volta = Novo { shell: n.shell, conta: Some(n.conta), pasta: n.pasta.into(), conversa: n.conversa, programa, titulo: n.titulo, elevada: n.elevada, ..Default::default() };
        if let Some(a) = self.abrir(volta, Onde::Tela)
            && let Some(x) = self.abas.notas.get_mut(&a)
        {
            x.apelido = n.apelido;
        }
    }

    // ---- ir ----

    pub fn ir_para_a_aba(&mut self, aba: u32) {
        let Some(i) = self.abas.tela_de(aba) else { return };
        self.abas.ativa = i;
        let t = &mut self.abas.telas[i];
        t.foco = aba;
        if t.ampliado.is_some() {
            t.ampliado = Some(aba);
        }
        self.ir_para_os_terminais();
        if let Some(v) = self.vivas.get_mut(&aba) {
            v.novidade = false;
        }
        self.focar_terminal = true;
        self.guardar_abas();
    }

    pub fn a_vista(&self, aba: u32) -> bool {
        self.nos_terminais() && (self.grade || self.abas.tela().is_some_and(|t| t.tem(aba) && t.ampliado.is_none_or(|a| a == aba)))
    }

    pub fn escrever(&self, aba: u32, b: &[u8]) {
        if let Some(c) = &self.cliente {
            c.escrever(aba, b);
        }
    }

    /// Retoma uma conversa: vai para onde ela já está, usa o shell parado da frente ou abre outro.
    pub fn retomar(&mut self, programa: Programa, conta: &str, id: &str, pasta: &str, titulo: &str) {
        if let Some(a) = self.vivas.iter().find(|(_, v)| v.conversa.as_ref().is_some_and(|c| c.id == id && c.programa == programa)).map(|(a, _)| *a) {
            return self.ir_para_a_aba(a);
        }
        // A que está voltando com esta conversa ainda não aparece como dona dela.
        if let Some(a) = self.abas.notas.iter().find(|(a, n)| n.conversa == id && self.vivas.get(a).is_some_and(|v| v.saiu.is_none() && (v.abrindo || !v.frente.livre))).map(|(a, _)| *a) {
            return self.ir_para_a_aba(a);
        }
        let dela = self.retrato.conversas.iter().find(|c| c.id == id && c.programa == programa);
        if let Some(c) = dela.filter(|c| c.fase.trabalha()) {
            let (programa, conta, id, pasta, titulo) = (programa, conta.to_owned(), id.to_owned(), pasta.to_owned(), titulo.to_owned());
            let texto = format!("O {} está trabalhando nela em outro lugar. Duas janelas na mesma conversa embaralham o que cada uma grava.", c.programa.nome());
            return self.mostrar(Pergunta::nova("Esta conversa está em uso", texto, "Retomar assim mesmo").perigo().sim(move |a: &mut Self, _| a.retomar_ja(programa, conta, id, pasta, titulo)));
        }
        self.retomar_ja(programa, conta.into(), id.into(), pasta.into(), titulo.into());
    }

    fn retomar_ja(&mut self, programa: Programa, conta: String, id: String, pasta: String, titulo: String) {
        let n = Novo { conta: Some(conta), pasta: PathBuf::from(pasta), conversa: id, programa: Some(programa), titulo, ..Default::default() };
        self.abrir(n, Onde::Tela);
    }

    // ---- notícias ----

    pub fn noticia(&mut self, n: Noticia) {
        match n {
            Noticia::Abriu(a, pid) => {
                if let Some(v) = self.vivas.get_mut(&a) {
                    (v.pid, v.abrindo, v.saiu) = (pid, false, None);
                }
                self.olheiro_mudou = true;
            }
            Noticia::Falhou(a, erro) => self.falhou(a, erro),
            Noticia::Saiu(a, codigo) => {
                if self.ajustes.fechar_ao_sair && codigo == 0 {
                    return self.fechar_ja(a);
                }
                let a_vista = self.a_vista(a);
                if let Some(v) = self.vivas.get_mut(&a) {
                    (v.saiu, v.abrindo, v.conversa, v.progresso) = (Some(codigo), false, None, None);
                    v.novidade |= !a_vista;
                }
                self.olheiro_mudou = true;
            }
            Noticia::Frente(a, f) => {
                if let Some(v) = self.vivas.get_mut(&a) {
                    if f.livre {
                        v.progresso = None;
                    }
                    v.frente = f;
                }
                self.olheiro_mudou = true;
            }
            Noticia::Avisos(a, avisos) => avisos.into_iter().for_each(|x| self.aviso(a, x)),
            Noticia::Mudou(_) => {}
            Noticia::Caiu => self.nucleo_caiu(),
        }
    }

    fn aviso(&mut self, aba: u32, x: Aviso) {
        let a_vista = self.a_vista(aba);
        let olhando = a_vista && self.com_foco;
        let Some(v) = self.vivas.get_mut(&aba) else { return };
        match x {
            Aviso::Titulo(t) => v.titulo = base::texto::limpo(&t).trim().trim_start_matches(['✳', '⠂', '⠐', '✻', '✽', '·']).trim().to_owned(),
            Aviso::Pasta(p) => v.pasta = p,
            Aviso::Sino => v.novidade |= !a_vista,
            Aviso::Copiar(t) => {
                // Um programa num servidor também pode pedir. Só vale para a aba que a pessoa vê.
                if olhando {
                    self.ctx.copy_text(t);
                    self.dizer(TomDoRecado::Certo, "O programa do terminal copiou um texto.");
                }
            }
            Aviso::Notificar(titulo, texto) => {
                v.novidade |= !a_vista;
                // O Claude avisa por aqui e pelo coletor. O nosso aviso já conta o que importa.
                if !olhando && v.conversa.is_none() {
                    let nome = if titulo.is_empty() { self.nome_da_aba(aba) } else { titulo };
                    sistema::avisar(&nome, &texto, &format!("aba {aba:08x}"));
                }
            }
            Aviso::Progresso(p) => v.progresso = p,
            Aviso::Comando(codigo) => {
                v.progresso = None;
                v.novidade |= !a_vista && codigo.is_some();
            }
        }
    }

    /// Casa o retrato novo com as abas e avisa quem acabou de precisar da pessoa.
    pub fn chegou_retrato(&mut self, r: super::olheiro::Retrato) {
        let mut avisos = Vec::new();
        let mut mudou = false;
        let abas: Vec<u32> = self.vivas.keys().copied().collect();
        for a in abas {
            let nova = r.conversas.iter().find(|c| c.aba == Some(a)).cloned();
            let a_vista = self.a_vista(a);
            let olhando = a_vista && self.com_foco;
            let Some(v) = self.vivas.get_mut(&a) else { continue };
            let antes = v.conversa.as_ref().map(|c| c.fase);
            if let Some(c) = &nova {
                if antes.is_some_and(Fase::trabalha)
                    && let Fase::Espera(m) = c.fase
                {
                    v.novidade |= !a_vista;
                    if !olhando {
                        avisos.push((a, m));
                    }
                }
                if let Some(n) = self.abas.notas.get_mut(&a)
                    && (n.conversa != c.id || n.titulo != c.titulo || n.programa != c.programa.id())
                {
                    (n.conversa, n.titulo, n.programa) = (c.id.clone(), c.titulo.clone(), c.programa.id().into());
                    mudou = true;
                }
            }
            // Quem saiu do programa para o prompt não retoma a conversa na próxima abertura.
            if nova.is_none()
                && v.frente.livre
                && !v.abrindo
                && v.depois.is_empty()
                && let Some(n) = self.abas.notas.get_mut(&a).filter(|n| !n.conversa.is_empty() && coletor::agora() - n.aberta > 15.)
            {
                n.conversa.clear();
                n.programa.clear();
                mudou = true;
            }
            v.conversa = nova;
        }
        self.retrato = r;
        if mudou {
            self.guardar_abas();
        }
        self.avisar_limites();
        for (a, m) in avisos {
            if self.ajustes.avisar_quando_pronta && !self.com_foco {
                sistema::avisar(&self.nome_da_aba(a), super::lateral::frase_do_aviso(m), &format!("aba {a:08x}"));
            }
        }
    }

    /// Manda ao núcleo o que se sabe de cada aba e agenda a gravação.
    pub fn guardar_abas(&mut self) {
        self.guardar_abas_em.get_or_insert(Instant::now() + Duration::from_millis(500));
        self.olheiro_mudou = true;
    }

    pub fn gravar_abas(&mut self) {
        self.guardar_abas_em = None;
        if let Some(c) = &self.cliente {
            for (a, n) in &self.abas.notas {
                c.mandar(&Ida::Nota { aba: *a, nota: serde_json::to_value(n).unwrap_or_default() });
            }
        }
        if self.guardar
            && let Err(e) = self.abas.gravar()
        {
            self.dizer_erro("Não consegui guardar as abas", &format!("{e:#}"));
        }
    }

    pub fn lembrar_pasta(&mut self, p: &Path) {
        if p == sistema::casa() {
            return;
        }
        let t = p.to_string_lossy().into_owned();
        self.pastas.retain(|x| *x != t);
        self.pastas.insert(0, t);
        self.pastas.truncate(12);
        self.guardar_pastas = true;
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn titulo_que_vale() {
        for t in ["✳ arrumar o frete", "vim notas.md", "npm run dev"] {
            assert!(super::titulo_do_programa(t), "{t}");
        }
        for t in ["", " ", "ana@casa:~/loja", "~/loja", "/usr/bin", "C:\\windows\\system32\\cmd.exe - ping", "D:/loja"] {
            assert!(!super::titulo_do_programa(t), "{t}");
        }
    }
}
