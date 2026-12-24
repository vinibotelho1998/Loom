//! Cores para código, por leitura léxica. Não entende o programa inteiro, só reconhece palavras,
//! textos, números e comentários, e por isso é rápida e nunca trava num arquivo quebrado.
use crate::tema::cores;
use egui::Color32;
use std::{ops::Range, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Classe {
    Normal,
    Palavra,
    Tipo,
    Texto,
    Numero,
    Comentario,
    Funcao,
    /// Nome de campo, atributo ou chave.
    Chave,
    Sinal,
}

impl Classe {
    pub fn cor(self) -> Color32 {
        let c = cores();
        let (l, k) = if c.escuro { (0.78, 0.095) } else { (0.47, 0.12) };
        match self {
            Self::Normal => c.texto,
            Self::Palavra => crate::cor::oklch(l, k + 0.02, 330.),
            Self::Tipo => crate::cor::oklch(l, k, 195.),
            Self::Texto => crate::cor::oklch(l, k, 140.),
            Self::Numero => crate::cor::oklch(l, k + 0.01, 55.),
            Self::Comentario => c.apagado,
            Self::Funcao => crate::cor::oklch(l + 0.02, k, 255.),
            Self::Chave => crate::cor::oklch(l, k, 85.),
            Self::Sinal => c.suave,
        }
    }
}

/// O que uma linha deixou aberto para a próxima.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Estado {
    #[default]
    Livre,
    /// Dentro de um comentário de bloco.
    Bloco,
    /// Dentro de um texto de várias linhas, com o índice do sinal que o fecha.
    Aspas(u8),
    /// Dentro de uma marca de HTML ou XML.
    Marca,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Familia {
    Comum,
    Marcacao,
    /// Uma chave por linha: YAML, TOML, INI.
    Chaves,
    Json,
    Estilo,
    Markdown,
}

pub struct Linguagem {
    pub nome: &'static str,
    familia: Familia,
    /// Terminações e nomes inteiros de arquivo.
    arquivos: &'static str,
    linha: &'static [&'static str],
    bloco: Option<(&'static str, &'static str)>,
    /// Sinais de texto que podem passar de uma linha para outra.
    longas: &'static [&'static str],
    curtas: &'static str,
    palavras: &'static str,
}

const C: Linguagem = Linguagem {
    nome: "",
    familia: Familia::Comum,
    arquivos: "",
    linha: &["//"],
    bloco: Some(("/*", "*/")),
    longas: &[],
    curtas: "\"'",
    palavras: "",
};
const CERQUILHA: Linguagem = Linguagem { linha: &["#"], bloco: None, ..C };

static LINGUAGENS: &[Linguagem] = &[
    Linguagem {
        nome: "Rust",
        arquivos: "rs",
        curtas: "\"",
        longas: &["\"#", "\""],
        palavras: "as async await break const continue crate dyn else enum extern false fn for gen if impl in let loop macro_rules match mod move mut pub ref return self Self static struct super trait true type union unsafe use where while yield",
        ..C
    },
    Linguagem {
        nome: "JavaScript",
        arquivos: "js jsx mjs cjs ts tsx mts cts vue svelte astro",
        longas: &["`"],
        palavras: "abstract any as async await boolean break case catch class const continue debugger declare default delete do else enum export extends false finally for from function get if implements import in infer instanceof interface is keyof let module namespace never new null number object of override private protected public readonly return satisfies set static string super switch symbol this throw true try type typeof undefined unique unknown var void while with yield",
        ..C
    },
    Linguagem {
        nome: "Python",
        arquivos: "py pyi pyw SConstruct SConscript",
        longas: &["\"\"\"", "'''"],
        palavras: "and as assert async await break case class continue def del elif else except False finally for from global if import in is lambda match None nonlocal not or pass raise return self True try type while with yield",
        ..CERQUILHA
    },
    Linguagem {
        nome: "Shell",
        arquivos: "sh bash zsh fish ksh PKGBUILD .bashrc .zshrc .profile .envrc",
        longas: &["\"", "'"],
        palavras: "alias break case cd continue declare do done echo elif else esac eval exec exit export false fi for function if in let local printf read readonly return select set shift source then trap true unset until while",
        ..CERQUILHA
    },
    Linguagem {
        nome: "PowerShell",
        arquivos: "ps1 psm1 psd1",
        bloco: Some(("<#", "#>")),
        palavras: "begin break catch class continue data do dynamicparam else elseif end enum exit filter finally for foreach from function hidden if in param process return static switch throw trap try until using while true false null",
        ..CERQUILHA
    },
    Linguagem {
        nome: "Go",
        arquivos: "go",
        longas: &["`"],
        palavras: "any bool break byte case chan const continue default defer else error fallthrough false float32 float64 for func go goto if import int int32 int64 interface iota map nil package range return rune select string struct switch true type uint uint8 var",
        ..C
    },
    Linguagem {
        nome: "C",
        arquivos: "c h cc cpp cxx hpp hh ino m mm cu hip cl glsl vert frag comp wgsl metal",
        palavras: "alignas alignof auto bool break case catch char class const constexpr continue decltype default delete do double else enum explicit export extern false final float for friend goto if inline int long mutable namespace new noexcept nullptr operator override private protected public register return short signed sizeof static static_assert static_cast struct switch template this throw true try typedef typeid typename union unsigned using virtual void volatile while define include ifdef ifndef endif pragma undef",
        ..C
    },
    Linguagem {
        nome: "C#",
        arquivos: "cs csx",
        longas: &["\"\"\""],
        palavras: "abstract as async await base bool break byte case catch char class const continue decimal default delegate do double else enum event explicit extern false finally fixed float for foreach get if implicit in init int interface internal is lock long namespace new null object operator out override params private protected public readonly record ref return sbyte sealed set short sizeof static string struct switch this throw true try typeof uint ulong unchecked unsafe ushort using var virtual void volatile when where while yield",
        ..C
    },
    Linguagem {
        nome: "Java",
        arquivos: "java kt kts groovy gradle scala dart swift",
        longas: &["\"\"\""],
        palavras: "abstract actor any as assert associatedtype async await boolean break by byte case catch char class companion const constructor continue data def default deinit do double else enum export extends extension external false final finally float for fun func guard if implements import in init inline inout instanceof int interface internal is late lateinit lazy let library long mixin mutating native new nil null object open operator override package part private protected protocol public required return sealed self short static struct super suspend switch synchronized this throw throws trait transient true try typealias val var void volatile when where while with yield",
        ..C
    },
    Linguagem {
        nome: "PHP",
        arquivos: "php phtml",
        linha: &["//", "#"],
        palavras: "abstract and array as break callable case catch class clone const continue declare default do echo else elseif empty enum extends false final finally fn for foreach function global if implements include instanceof interface isset list match namespace new null or print private protected public readonly require return static switch this throw trait true try unset use var while yield",
        ..C
    },
    Linguagem {
        nome: "Ruby",
        arquivos: "rb rake gemspec Gemfile Rakefile Podfile Fastfile",
        palavras: "alias and begin break case class def defined do else elsif end ensure false for if in module next nil not or raise redo require rescue retry return self super then true undef unless until when while yield",
        ..CERQUILHA
    },
    Linguagem {
        nome: "Lua",
        arquivos: "lua",
        linha: &["--"],
        bloco: Some(("--[[", "]]")),
        longas: &["]]"],
        palavras: "and break do else elseif end false for function goto if in local nil not or repeat return self then true until while",
        ..C
    },
    Linguagem {
        nome: "SQL",
        arquivos: "sql",
        linha: &["--"],
        palavras: "add all alter and any as asc auto_increment begin between bigint boolean by cascade case char check column commit constraint count create cross current_timestamp database date datetime decimal default delete desc distinct drop else end exists false float foreign from full function grant group having if in index inner insert int integer into is join json jsonb key left like limit not null numeric offset on or order outer primary procedure references replace returning right rollback row schema select serial set sum table text then time timestamp transaction trigger true union unique update using uuid values varchar view when where with",
        ..C
    },
    Linguagem { nome: "Dockerfile", arquivos: "Dockerfile dockerfile Containerfile", palavras: "ADD ARG AS CMD COPY ENTRYPOINT ENV EXPOSE FROM HEALTHCHECK LABEL ONBUILD RUN SHELL STOPSIGNAL USER VOLUME WORKDIR", ..CERQUILHA },
    Linguagem { nome: "Makefile", arquivos: "mk Makefile makefile GNUmakefile justfile Justfile cmake CMakeLists.txt", palavras: "define else endef endif export ifdef ifeq ifndef ifneq include override function endfunction foreach endforeach set if macro", ..CERQUILHA },
    Linguagem { nome: "Nix", arquivos: "nix", bloco: Some(("/*", "*/")), longas: &["''"], curtas: "\"", palavras: "assert else false if in inherit let null or rec then true with", ..CERQUILHA },
    Linguagem { nome: "JSON", familia: Familia::Json, arquivos: "json jsonc json5 webmanifest ipynb", curtas: "\"", palavras: "true false null", ..C },
    Linguagem { nome: "YAML", familia: Familia::Chaves, arquivos: "yml yaml .clang-format .clangd", palavras: "true false null yes no on off", ..CERQUILHA },
    Linguagem { nome: "TOML", familia: Familia::Chaves, arquivos: "toml Cargo.lock poetry.lock Pipfile", longas: &["\"\"\"", "'''"], palavras: "true false inf nan", ..CERQUILHA },
    Linguagem {
        nome: "Configuração",
        familia: Familia::Chaves,
        arquivos: "ini conf cfg properties desktop service timer socket env gitconfig editorconfig npmrc rules .env .gitconfig .editorconfig .npmrc .gitattributes .gitignore .dockerignore .gitmodules hgignore",
        linha: &["#", ";"],
        palavras: "true false yes no",
        ..CERQUILHA
    },
    Linguagem { nome: "HTML", familia: Familia::Marcacao, arquivos: "html htm xml svg xhtml plist qrc ui xaml csproj fsproj vbproj props targets resx rss atom kml", linha: &[], bloco: Some(("<!--", "-->")), ..C },
    Linguagem { nome: "CSS", familia: Familia::Estilo, arquivos: "css scss sass less qss pcss", ..C },
    Linguagem { nome: "Markdown", familia: Familia::Markdown, arquivos: "md markdown mdx", linha: &[], bloco: None, longas: &["```"], ..C },
];

impl Linguagem {
    /// A linguagem de um arquivo, pelo nome.
    pub fn do_arquivo(caminho: &str) -> Option<&'static Self> {
        let nome = Path::new(caminho).file_name()?.to_str()?;
        let fim = nome.rsplit_once('.').map(|(_, f)| f.to_lowercase());
        LINGUAGENS.iter().find(|l| l.arquivos.split(' ').any(|a| a == nome)).or_else(|| {
            let fim = fim?;
            LINGUAGENS.iter().find(|l| l.arquivos.split(' ').any(|a| a == fim))
        })
    }

    /// Pelo nome que aparece num bloco de Markdown ou num tipo de conteúdo.
    pub fn do_nome(nome: &str) -> Option<&'static Self> {
        let nome = nome.trim().to_lowercase();
        let nome = match nome.as_str() {
            "javascript" | "typescript" | "node" => "js",
            "python" | "python3" => "py",
            "shell" | "console" | "zsh" => "sh",
            "rust" => "rs",
            "c++" => "cpp",
            "csharp" => "cs",
            "powershell" => "ps1",
            "docker" => "Dockerfile",
            n => n,
        };
        LINGUAGENS.iter().find(|l| l.nome.eq_ignore_ascii_case(nome) || l.arquivos.split(' ').any(|a| a == nome))
    }

    /// Pinta uma linha. Cobre a linha inteira, em pedaços seguidos.
    pub fn pintar(&self, linha: &str, estado: &mut Estado) -> Vec<(Range<usize>, Classe)> {
        let mut p = Pintor { l: self, t: linha, i: 0, saida: Vec::new() };
        match self.familia {
            Familia::Markdown => p.markdown(estado),
            Familia::Marcacao => p.marcacao(estado),
            _ => p.comum(estado),
        }
        p.saida
    }

    fn palavra(&self, p: &str) -> bool {
        let igual = |x: &str| x == p || (self.nome == "SQL" && x.eq_ignore_ascii_case(p));
        self.palavras.split(' ').any(igual)
    }
}

struct Pintor<'a> {
    l: &'a Linguagem,
    t: &'a str,
    i: usize,
    saida: Vec<(Range<usize>, Classe)>,
}

fn de_nome(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Pintor<'_> {
    fn resto(&self) -> &str {
        &self.t[self.i..]
    }

    /// Pinta até a posição dada e anda para lá. Junta com o anterior se for igual.
    fn ate(&mut self, fim: usize, classe: Classe) {
        let fim = fim.min(self.t.len());
        if fim <= self.i {
            return;
        }
        match self.saida.last_mut() {
            Some((r, c)) if *c == classe && r.end == self.i => r.end = fim,
            _ => self.saida.push((self.i..fim, classe)),
        }
        self.i = fim;
    }

    /// Onde termina um texto que começou, contando as barras de escape.
    fn fim_do_texto(&self, de: usize, fecha: &str) -> Option<usize> {
        let mut i = de;
        let b = self.t.as_bytes();
        while i < b.len() {
            if self.t.is_char_boundary(i) && self.t[i..].starts_with(fecha) {
                return Some(i + fecha.len());
            }
            i += if b[i] == b'\\' && fecha != "'''" && fecha != "]]" { 2 } else { 1 };
        }
        None
    }

    fn texto(&mut self, abre: usize, fecha: &str) -> bool {
        match self.fim_do_texto(self.i + abre, fecha) {
            Some(f) => {
                let mut f = f;
                while !self.t.is_char_boundary(f) {
                    f += 1;
                }
                self.ate(f, Classe::Texto);
                true
            }
            None => {
                self.ate(self.t.len(), Classe::Texto);
                false
            }
        }
    }

    fn comum(&mut self, estado: &mut Estado) {
        match *estado {
            Estado::Bloco => {
                let fecha = self.l.bloco.map_or("*/", |b| b.1);
                match self.t.find(fecha) {
                    Some(f) => self.ate(f + fecha.len(), Classe::Comentario),
                    None => return self.ate(self.t.len(), Classe::Comentario),
                }
            }
            Estado::Aspas(n) => {
                let fecha = self.l.longas.get(n as usize).copied().unwrap_or("\"");
                if !self.texto(0, fecha) {
                    return;
                }
            }
            _ => {}
        }
        *estado = Estado::Livre;
        let margem = self.t.len() - self.t.trim_start().len();
        if self.l.familia == Familia::Chaves && self.i == 0 {
            self.chave_da_linha(margem);
        }
        while let Some(c) = self.resto().chars().next() {
            if let Some((abre, _)) = self.l.bloco
                && self.resto().starts_with(abre)
            {
                let fecha = self.l.bloco.unwrap().1;
                match self.t[self.i + abre.len()..].find(fecha) {
                    Some(f) => {
                        self.ate(self.i + abre.len() + f + fecha.len(), Classe::Comentario);
                        continue;
                    }
                    None => {
                        *estado = Estado::Bloco;
                        return self.ate(self.t.len(), Classe::Comentario);
                    }
                }
            }
            // Um cerquilha no meio de uma palavra, como em URLs e cores, não abre comentário.
            let solta = self.i == 0 || self.t[..self.i].ends_with(|c: char| c.is_whitespace() || ";)}".contains(c));
            if self.l.linha.iter().any(|l| self.resto().starts_with(l) && (solta || !matches!(*l, "#" | ";"))) && !self.dentro_de_url() {
                return self.ate(self.t.len(), Classe::Comentario);
            }
            if let Some((n, sinal)) = self.l.longas.iter().enumerate().find(|(_, s)| self.resto().starts_with(**s) || (**s == "\"#" && self.resto().starts_with("r#\""))) {
                let abre = if *sinal == "\"#" { 3 } else { sinal.len() };
                if !self.texto(abre, sinal) {
                    *estado = Estado::Aspas(n as u8);
                }
                continue;
            }
            if self.l.curtas.contains(c) {
                let de = self.i;
                self.texto(1, &c.to_string());
                if self.l.familia == Familia::Json && self.resto().trim_start().starts_with(':')
                    && let Some(u) = self.saida.last_mut()
                {
                    // O nome de um campo, e não um texto.
                    if u.0.start == de {
                        u.1 = Classe::Chave;
                    }
                }
                continue;
            }
            if c == '\'' && self.l.nome == "Rust" {
                // Uma letra entre aspas ou o nome de uma vida.
                let letra = self.resto().chars().nth(2) == Some('\'') || self.resto().starts_with("'\\");
                if letra {
                    self.texto(1, "'");
                } else {
                    let n = self.resto()[1..].find(|c| !de_nome(c)).map_or(self.t.len(), |f| self.i + 1 + f);
                    self.ate(n.max(self.i + 1), Classe::Tipo);
                }
                continue;
            }
            if c.is_ascii_digit() {
                let f = self.resto().find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')).map_or(self.t.len(), |f| self.i + f);
                self.ate(f, Classe::Numero);
                continue;
            }
            if self.l.familia == Familia::Estilo && matches!(c, '#' | '.' | '@' | '$') && self.resto()[1..].starts_with(|c: char| de_nome(c) || c == '-') {
                let f = self.resto()[1..].find(|c: char| !(de_nome(c) || c == '-')).map_or(self.t.len(), |f| self.i + 1 + f);
                self.ate(f, if c == '#' || c == '.' { Classe::Tipo } else { Classe::Palavra });
                continue;
            }
            if de_nome(c) || (c == '-' && self.l.familia == Familia::Estilo) || (c == '$' && self.resto()[1..].starts_with(de_nome)) || (c == '@' && self.resto()[1..].starts_with(de_nome)) {
                let traco = self.l.familia == Familia::Estilo;
                let f = self.resto()[c.len_utf8()..].find(|c: char| !(de_nome(c) || (traco && c == '-'))).map_or(self.t.len(), |f| self.i + c.len_utf8() + f);
                let nome = &self.t[self.i..f];
                let depois = self.t[f..].trim_start();
                let classe = if self.l.palavra(nome) {
                    if self.l.familia == Familia::Json || self.l.familia == Familia::Chaves { Classe::Numero } else { Classe::Palavra }
                } else if c == '$' || c == '@' {
                    Classe::Chave
                } else if traco {
                    if depois.starts_with(':') { Classe::Chave } else if depois.starts_with('(') { Classe::Funcao } else { Classe::Normal }
                } else if self.l.familia != Familia::Comum {
                    Classe::Normal
                } else if self.t[f..].starts_with('(') || (self.l.nome == "Rust" && self.t[f..].starts_with("!(")) {
                    Classe::Funcao
                } else if nome.starts_with(char::is_uppercase) && nome.chars().any(char::is_lowercase) {
                    Classe::Tipo
                } else {
                    Classe::Normal
                };
                self.ate(f, classe);
                continue;
            }
            self.ate(self.i + c.len_utf8(), if c.is_whitespace() { Classe::Normal } else { Classe::Sinal });
        }
    }

    fn dentro_de_url(&self) -> bool {
        self.t[..self.i].ends_with(':') && self.resto().starts_with("//")
    }

    /// Em YAML, TOML e INI, o que vem antes do sinal é o nome.
    fn chave_da_linha(&mut self, margem: usize) {
        let corpo = &self.t[margem..];
        if corpo.starts_with('[') {
            self.ate(margem, Classe::Normal);
            let f = corpo.rfind(']').map_or(self.t.len(), |f| margem + f + 1);
            return self.ate(f, Classe::Tipo);
        }
        let tracos = corpo.len() - corpo.trim_start_matches("- ").len();
        let corpo = &corpo[tracos..];
        if corpo.starts_with(['#', ';', '"', '\'']) {
            return;
        }
        let sinal = if self.l.nome == "YAML" { corpo.find(": ").or_else(|| corpo.ends_with(':').then(|| corpo.len() - 1)) } else { corpo.find('=') };
        if let Some(s) = sinal {
            self.ate(margem + tracos, Classe::Sinal);
            self.ate(margem + tracos + s, Classe::Chave);
        }
    }

    fn marcacao(&mut self, estado: &mut Estado) {
        loop {
            if *estado == Estado::Bloco {
                match self.resto().find("-->") {
                    Some(f) => {
                        self.ate(self.i + f + 3, Classe::Comentario);
                        *estado = Estado::Livre;
                    }
                    None => return self.ate(self.t.len(), Classe::Comentario),
                }
            }
            if *estado == Estado::Marca {
                while let Some(c) = self.resto().chars().next() {
                    match c {
                        '>' => {
                            self.ate(self.i + 1, Classe::Sinal);
                            *estado = Estado::Livre;
                            break;
                        }
                        '"' | '\'' => {
                            self.texto(1, &c.to_string());
                        }
                        c if de_nome(c) || c == '-' || c == ':' => {
                            let f = self.resto().find(|c: char| !(de_nome(c) || "-:.".contains(c))).map_or(self.t.len(), |f| self.i + f);
                            self.ate(f, Classe::Chave);
                        }
                        c => self.ate(self.i + c.len_utf8(), if c.is_whitespace() { Classe::Normal } else { Classe::Sinal }),
                    }
                }
                if *estado == Estado::Marca {
                    return;
                }
            }
            match self.resto().find('<') {
                None => return self.ate(self.t.len(), Classe::Normal),
                Some(f) => {
                    self.ate(self.i + f, Classe::Normal);
                    if self.resto().starts_with("<!--") {
                        *estado = Estado::Bloco;
                        continue;
                    }
                    let nome = self.resto()[1..].trim_start_matches(['/', '?', '!']);
                    let de = self.t.len() - nome.len();
                    let f = nome.find(|c: char| !(de_nome(c) || "-:.".contains(c))).map_or(self.t.len(), |f| de + f);
                    self.ate(de, Classe::Sinal);
                    self.ate(f, Classe::Palavra);
                    *estado = Estado::Marca;
                }
            }
        }
    }

    fn markdown(&mut self, estado: &mut Estado) {
        let corpo = self.t.trim_start();
        let cerca = corpo.starts_with("```") || corpo.starts_with("~~~");
        if let Estado::Aspas(_) = *estado {
            if cerca {
                *estado = Estado::Livre;
            }
            return self.ate(self.t.len(), Classe::Texto);
        }
        if cerca {
            *estado = Estado::Aspas(0);
            return self.ate(self.t.len(), Classe::Texto);
        }
        if corpo.starts_with('#') {
            return self.ate(self.t.len(), Classe::Palavra);
        }
        if corpo.starts_with('>') {
            return self.ate(self.t.len(), Classe::Comentario);
        }
        let margem = self.t.len() - corpo.len();
        if corpo.starts_with("- ") || corpo.starts_with("* ") || corpo.starts_with("+ ") {
            self.ate(margem, Classe::Normal);
            self.ate(margem + 1, Classe::Palavra);
        }
        while let Some(c) = self.resto().chars().next() {
            let par = |s: &str| self.resto()[s.len()..].find(s).map(|f| self.i + f + 2 * s.len());
            let (fim, classe) = match c {
                '`' => (par("`"), Classe::Texto),
                '*' if self.resto().starts_with("**") => (par("**"), Classe::Tipo),
                '[' => (self.resto().find("](").and_then(|m| self.resto()[m..].find(')').map(|f| self.i + m + f + 1)), Classe::Funcao),
                _ => (None, Classe::Normal),
            };
            match fim {
                Some(f) => self.ate(f, classe),
                None => self.ate(self.i + c.len_utf8(), Classe::Normal),
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ver(arquivo: &str, linhas: &str) -> Vec<(String, Classe)> {
        let l = Linguagem::do_arquivo(arquivo).expect(arquivo);
        let mut e = Estado::default();
        linhas
            .split('\n')
            .flat_map(|t| {
                let p = l.pintar(t, &mut e);
                // Cobre a linha toda, sem buraco nem sobreposição.
                let mut i = 0;
                for (r, _) in &p {
                    assert_eq!(r.start, i, "{t}");
                    i = r.end;
                }
                assert_eq!(i, t.len(), "{t}");
                p.into_iter().map(|(r, c)| (t[r].to_owned(), c)).collect::<Vec<_>>()
            })
            .collect()
    }

    fn classe(v: &[(String, Classe)], texto: &str) -> Classe {
        v.iter().find(|(t, _)| t == texto).unwrap_or_else(|| panic!("{texto} não está em {v:?}")).1
    }

    #[test]
    fn rust() {
        let v = ver("a/b.rs", "pub fn soma(x: &'a u32) -> String { println!(\"oi // {x}\"); 'c'; 1_000 } // fim\n/* um\ndois */ let");
        assert_eq!(classe(&v, "pub"), Classe::Palavra);
        assert_eq!(classe(&v, "soma"), Classe::Funcao);
        assert_eq!(classe(&v, "'a"), Classe::Tipo);
        assert_eq!(classe(&v, "String"), Classe::Tipo);
        assert_eq!(classe(&v, "\"oi // {x}\""), Classe::Texto);
        assert_eq!(classe(&v, "'c'"), Classe::Texto);
        assert_eq!(classe(&v, "1_000"), Classe::Numero);
        assert_eq!(classe(&v, "// fim"), Classe::Comentario);
        assert_eq!(classe(&v, "dois */"), Classe::Comentario);
        assert_eq!(classe(&v, "let"), Classe::Palavra);
    }

    #[test]
    fn texto_que_passa_da_linha() {
        let v = ver("x.py", "a = \"\"\"um\ndois # nao\n\"\"\" # sim\nprint('fim')");
        assert_eq!(classe(&v, "dois # nao"), Classe::Texto);
        assert_eq!(classe(&v, "# sim"), Classe::Comentario);
        assert_eq!(classe(&v, "print"), Classe::Funcao);
        let v = ver("x.ts", "const a = `um\n${b} dois`;\nreturn a");
        assert_eq!(classe(&v, "${b} dois`"), Classe::Texto);
        assert_eq!(classe(&v, "return"), Classe::Palavra);
    }

    #[test]
    fn dados_e_marcacao() {
        let v = ver("p.json", "{\"nome\": \"valor\", \"n\": 12, \"b\": true}");
        assert_eq!(classe(&v, "\"nome\""), Classe::Chave);
        assert_eq!(classe(&v, "\"valor\""), Classe::Texto);
        assert_eq!(classe(&v, "true"), Classe::Numero);
        let v = ver("p.yml", "  - nome: valor # nota\nurl: https://a.b/#c");
        assert_eq!(classe(&v, "nome"), Classe::Chave);
        assert_eq!(classe(&v, "# nota"), Classe::Comentario);
        assert!(v.iter().all(|(t, c)| !t.contains("#c") || *c != Classe::Comentario));
        let v = ver("p.html", "<a href=\"x\">texto</a><!-- um\ndois --> <b>");
        assert_eq!(classe(&v, "a"), Classe::Palavra);
        assert_eq!(classe(&v, "href"), Classe::Chave);
        assert_eq!(classe(&v, "texto"), Classe::Normal);
        assert_eq!(classe(&v, "dois -->"), Classe::Comentario);
        let v = ver("Cargo.toml", "[package]\nname = \"a\"");
        assert_eq!(classe(&v, "[package]"), Classe::Tipo);
        assert_eq!(classe(&v, "name "), Classe::Chave);
    }

    /// Nenhuma entrada estranha pode travar nem cortar uma letra no meio.
    #[test]
    fn aguenta_qualquer_coisa() {
        let ruins = ["\\", "\"", "'", "'\\", "\"\\é", "ação = \"não\\", "<", "<é", "</", "<!--", "[", "](", "`", "**", "é: ", "#", "$", "@", "-", "\u{1F600}", "r#\"", "'é", "0x", "}{", ""];
        for l in LINGUAGENS {
            for a in ruins {
                for b in ruins {
                    let t = format!("{a}{b}");
                    for mut e in [Estado::Livre, Estado::Bloco, Estado::Aspas(0), Estado::Aspas(9), Estado::Marca] {
                        let p = l.pintar(&t, &mut e);
                        assert_eq!(p.iter().map(|(r, _)| t[r.clone()].len()).sum::<usize>(), t.len(), "{} {t:?}", l.nome);
                    }
                }
            }
        }
    }

    #[test]
    fn por_nome() {
        for (n, esperado) in [("bash", "Shell"), ("javascript", "JavaScript"), ("rust", "Rust"), ("json", "JSON"), ("html", "HTML"), ("C#", "C#")] {
            assert_eq!(Linguagem::do_nome(n).map(|l| l.nome), Some(esperado), "{n}");
        }
        assert!(Linguagem::do_arquivo("foto.png").is_none());
        assert_eq!(Linguagem::do_arquivo("x/Dockerfile").unwrap().nome, "Dockerfile");
        assert_eq!(Linguagem::do_arquivo("X.RS").unwrap().nome, "Rust");
    }
}
