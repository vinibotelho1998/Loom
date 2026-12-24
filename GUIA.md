# Apps em Rust: guia da base

Workspace com um crate por app e o `base`, que todos usam. Compilar sempre com `--offline`.
Nomes, comentários e textos em português. Texto para a pessoa sem travessão e sem parênteses.

## Regras de desenho
- Fundo `cores().fundo`, conteúdo em ilhas `pintar_ilha` com vão de 8 e margem de janela 10.
  O Arbor é a exceção, de propósito: segue o jeito do GitHub Desktop, chapado, sem ilhas, com canto 6 por `tema::cantos(6)`
  chamado antes de a janela aparecer. Os traços dele estão em `arbor/src/tela/tinta.rs`.
- Uma cor de marca por app, no `Marca { matiz, croma, luz: (escuro, claro), neutro: (matiz, croma) }`.
- No máximo um botão `principal()` por tela. Barras usam `leve()` ou `so_icone`.
- Letras: `titulo` 16 a 20, `forte` e `media` 13.5 a 15, `normal` 13.5, detalhe 12 a 12.5, `mono` 12.5.
- Toda peça tem nome para o leitor de tela. Os testes clicam por esse nome.
- Nada anima parado. Nada bloqueia o quadro: o que demora vai em `Tarefas`.

## Módulos do `base`
- `cor`: `oklch(l, croma, matiz)`, `misturar(a, b, t)`, `com_alfa(cor, t)`, `contraste`.
- `tema`: `cores()` com fundo, painel, elevado, flutuante, realce, escolhido, linha, linha_forte, texto, suave,
  apagado, destaque, destaque_vivo, sobre_destaque, selecao, sombra, cortina, escuro, e os tons `marca bom ruim aviso
  info neutro`, cada um `Tom { fundo, cor, texto }`. Letras `normal media forte titulo italica mono mono_forte
  mono_italica (tamanho) -> FontId`. `ALTURA 32 ALTURA_P 26 ALTURA_G 38 RAIO_ILHA 14 RAIO_PECA 9 RAIO_ITEM 8`.
  `Escolha { Sistema, Claro, Escuro }` com `TODAS` e `nome()`. `medir(ui, texto, fonte)`.
- `icones`: `Icone::X`, `pintar(painter, rect, icone, lado, cor)`, `mostrar(ui, icone, lado, cor)`, `pintar_girado`.
  Folha com todos: `cargo run --offline -p base --example folha -- saida.png`. Para criar mais, a macro `icones!`.
- `pecas`: `Botao::novo(texto)` e `Botao::so_icone(icone, nome)` com `.icone .depois .principal .leve .perigo .pequeno
  .grande .altura .minimo .cheio .ligado .desligado_se(Option) .ativo .ocupado .contador(Option) .dica .atalho .cor
  .ver(ui) -> Response`. `Campo::novo(&mut String, dica)` e `::busca` com `.icone .linhas(n) .mono .senha .limpavel
  .erro .aceso .com_foco .id .largura .altura .folga .quebra .ver(ui)`. `interruptor(ui, &mut bool, nome)`, `deslizante(ui, &mut f32, faixa, passo, largura, nome)`,
  `caixa(ui, bool ou Marca, texto, nome)`, `opcao(ui, escolhida, titulo, texto)`, `abas(ui, sal, &mut valor, &[Aba::nova(v,
  nome).icone().quantos()], cheia) -> bool`, `seletor(ui, sal, icone, atual, largura, |m| ..)`.
  Menus: `menu_do_botao(&resp, largura, |m| ..)`, `menu_de_contexto(&resp, |m| ..)`, `menu_em`, com `m.item(icone, texto)
  -> bool`, `m.com(Item::novo(icone, texto).atalho().detalhe().marcado().perigo().desligado_se())`, `m.sub(icone, texto,
  |m| ..)`, `m.separar()`, `m.titulo()`.
  `etiqueta`, `pintar_etiqueta(p, esquerda, icone, texto, tom, max) -> Rect`, `tecla`, `girando`, `progresso`, `vazio(ui,
  icone, titulo, texto, |ui| ..)`, `faixa(ui, tom, icone, texto, |ui| ..)`, `avatar`, `pintar_avatar`, `cor_do_nome`.
  `Janela::nova(id, titulo).icone(i, tom).largura().altura().firme().ver(ctx, |ui| ..) -> (fechar, R)`, `rodape(ui, |ui| ..)`
  da direita para a esquerda. `Recados::dizer(TomDoRecado, texto)`, `com_acao(.., Some((nome, numero)))`, `ver(ctx) ->
  Option<numero>`. `Paleta` com `Entrada { valor, icone, nome, detalhe, atalho }`. `parecido(procura, texto)`.
  `Corte(rect).topo/base/esquerda/direita(tamanho, vao)`, `ilha`, `pintar_ilha`, `divisoria(ui, sal, vao, &mut valor, faixa,
  padrao, da_direita)`, `linhas(ui, sal, altura, total, alvo, |ui, i, rect| ..)`. Pintura: `escrever(p, rect, texto, fonte,
  cor) -> fim`, `escrever_fim`, `cortado`, `linha`, `paragrafo`, `paragrafo_copiavel`, `dica`.
- `texto`: `sem_acento plural milhar tamanho agora faz data_e_hora hora dia limpo bloco_limpo`.
- `dados`: `ler::<T>(arquivo)`, `gravar(arquivo, &valor)`, `gravar_bytes`.
- `processo`: `Pedido::novo(cmd).entrada().teto().limite().ate_o_fim().parar(&Parar).ao_andar(&mut |linha|).rodar() -> Saida`.
- `tarefas`: `Tarefas::<App>::novas(ctx)`, `.fazer(|| trabalho, |app, r| ..)`, `.voltas()`, `.ponta()`, `Vez` e `Senha`.
- `codigo`: `Linguagem::do_arquivo(nome)`, `.pintar(linha, &mut Estado) -> Vec<(Range, Classe)>`, `Classe::cor()`.
- `sistema`: `App`, `iniciar`, `comando`, `soltar`, `achar`, `Grupo`, `proteger`, `casa dados configuracao cache estado
  documentos videos downloads`, `abrir_endereco abrir_caminho mostrar_na_pasta`, `lixeira`, `copiar_texto copiar_arquivos`,
  `avisar(titulo, texto, comando)`, `Bandeja`, `mandar servir entregar recolher`, `abrir_com_o_sistema`, `escolher::*`.
- `janela`: `trait Programa { antes recado tela tema zoom pode_fechar fim sem_janela pede_janela }`, `abrir(Abertura, criar)`, `passar_adiante`, `ouvir`.
  Para continuar só com a bandeja: `escondida(criar)` roda sem janela nenhuma e devolve o comando que pediu a janela,
  e `trocar_por(&["--bandeja"])` troca o processo por outro do mesmo programa. Modelo em `telegram-watcher/src/main.rs`.
- `qr`: `Qr::novo(texto)`, até 2.331 letras, `.ver(ui, tamanho, nome)`.
- `prova`: telas sem janela. `Prova::nova(marca, l, a, escuro)`, `.quadro .assentar .esperar(app, oque, |app, p| ..) .clicar
  .clicar_com .menu .preencher .digitar .tecla .arrastar .rolar .tem .achar .lista .foto(app, arquivo)`.
- `laboratorio`, com o recurso do mesmo nome: roteiro em `LAB_ROTEIRO` para o app aberto de verdade.

  Dentro de uma `Prova` nada chega na área de trabalho da pessoa: copiar, abrir endereço, avisar, mostrar na pasta e
  abrir com o sistema ficam anotados em `.copiado`, `.abertos` e `.fora`, e os seletores de arquivo devolvem nada.
  Um teste sem `Prova` que chame `base::sistema` começa com `sistema::em_prova()`.
- `moldura`: o que toda janela principal tem. `trait Dialogo<A> { ver(&mut self, app, ctx) -> bool }`, `Comandos::novos`,
  `Moldura<A>` com `dialogos recados paleta`, `trait ComMoldura` com `dizer dizer_com dizer_erro mostrar copiar livre
  ver_teclas ver_moldura`. Janelas prontas: `Pergunta`, `Pedir`, `Escolher`, `Texto`, `Teclas`, `Sobre`.
- `marcacao`: `Marcado::ler(texto)` e `ver(ui, &marcado, tamanho)` para markdown.
- Também: `pecas::{dentro, em_fila, do_fim}(ui, rect, |ui| ..)` para pôr peças num retângulo sem puxar o cursor,
  `linhas_de(ui, sal, &alturas, alvo, ..)`, `largura_da_etiqueta`, `dados::gravar_ligeiro(arquivo, bytes)`,
  `tema::preparar_com(ctx, |letras| ..)`, `sistema::copiar_selecao`.

## Ferramentas
- `ferramentas/icones.sh APP`: de `recursos/APP.svg` e `APP-pequeno.svg` saem PNG, ICO e os tamanhos do menu.
- `ferramentas/testar.sh APP [parte do nome]`: um processo por teste, porque o tema é global. `FILTRO`, `LINHAS`, `JUNTOS`, `FOTOS`.
- `ferramentas/laboratorio.sh PASTA APP`: o app de verdade numa sessão invisível, sem internet. `WINE=1` faz com a versão Windows.
- `ferramentas/instalar.sh APP` e `ferramentas/pacote-windows.sh APP`: leem `APP/app.conf`.
- `ferramentas/leve.sh COMANDO`: roda com teto de memória, `TETO=2G`, e prioridade baixa. `PICO=1` mostra o máximo usado.
  As outras ferramentas e tudo o que o `cargo` roda já passam por ela. Este PC é de uso diário: um teste sem teto já o derrubou.
- Nada de pasta de trabalho em `/dev/shm`: ela é a memória do PC.
- `ferramentas/wine.sh PREFIXO EXE`: um executável do Windows sem tela, som, rede nem câmera. `WINE_BASE` copia um prefixo pronto.
- `ferramentas/apk.sh`, `android.sh` e `emulador.sh`: montam o APK sem Gradle e sobem um Android isolado, sem falar com celular nenhum.
- `cargo test -p APP` recompila o executável sem o recurso `laboratorio`. Antes de um `LAB_ROTEIRO`: `cargo build -p APP --features laboratorio`.

## Android
- As telas são descritas em Rust com a `casca`, que monta peças nativas por uma camada fina em Java. No PC as mesmas telas saem no egui.
- `setSingleLine(true)` desliga os pontinhos da senha: o `PasswordTransformationMethod` vai depois dele.
- `ritmo/assinar.sh` e `ambar/assinar.sh` recusam uma chave que não seja a do aplicativo publicado. Só o dono da chave roda.
- Nunca entregar APK do Âmbar ou do Ritmo com a chave de depuração: obrigaria a desinstalar, e os dados iriam junto.

## Armadilhas do egui 0.38
- Nunca chamar o `ctx` dentro de `ui.data`, `memory` ou `input`: trava. `ctx.zoom_factor()` também conta.
- `ui.scope_builder(max_rect)` puxa o cursor de quem chamou. `ui.set_max_width(n)` pode alargar: usar `available_width().min(n)`.
- `Id::unique`, `ui.scope_id()`, `egui::Role` no lugar de `WidgetType`, `Event::ModifiersChanged` para os modificadores.
- Um `Galley` guardado deixa de valer quando a folha de letras é limpa. Ver a sentinela em `loom/src/tela/pintura.rs`.
- O que é guardado para não refazer precisa de um contador que ande em toda mudança. Teste de texto não pega isso: só a foto.
- Os caminhos de `sistema::dados()`, `cache()` e `configuracao()` já terminam na pasta do app.
- Texto com `painter` não aparece para leitor de tela nem para `prova.tem()`: usar `resp.widget_info(..)`.
- Teste de tela que clica em ajustes precisa de `HOME` e de todos os `XDG_*` em pasta temporária.

## Um app pronto tem
1. Tudo o que o antigo fazia, com ajustes e dados importados sem mexer nos antigos.
2. Testes do núcleo e das telas, fotos conferidas no claro e no escuro, e uma rodada no cage e no Wine.
3. Ícone novo em `recursos/`, `instalar.sh` com atalho no menu e na área de trabalho, e pacote do Windows com instalador
   que cria os mesmos atalhos.
