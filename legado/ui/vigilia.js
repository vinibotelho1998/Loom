/* O Vigília conversa com a própria aba do Loom pelo canal local da janela. */
function vincularVigilia(ponte, abas) {
  if (!ponte.vigiliaPedido) return;
  const ocupadas = new Set();
  const modelos = ['sonnet', 'opus', 'haiku'];
  const esforcos = ['low', 'medium', 'high', 'xhigh', 'max', 'auto'];

  function pertence(aba) {
    const s = aba.sessao;
    return !aba.ehPainel && aba.viva && !aba.elevado && aba.programaVivo === true && s && s.cli !== 'codex' &&
      (!aba.perfil || aba.perfil.ferramenta === 'claude') && s.aba === aba.sessionId && /^[0-9a-f-]{36}$/.test(s.sessao);
  }
  function aceitaEntrada(aba) {
    if (!pertence(aba) || !aba.term || !aba.term.modes.bracketedPasteMode || aba.sessao.espera) return false;
    const buffer = aba.term.buffer.active;
    const linha = buffer.getLine(buffer.baseY + buffer.cursorY);
    if (!linha) return false;
    // O cursor precisa estar no prompt vazio do Claude, inclusive na aba fora de foco.
    // Rascunhos, shell, aprovação, seleção de modelo e outros diálogos ficam com o dono.
    const antes = linha.translateToString(false, 0, buffer.cursorX);
    const depois = linha.translateToString(true, buffer.cursorX);
    return /^\s*❯\s*$/u.test(antes) && !depois.trim();
  }
  function resumo(a) {
    return {sessao:a.sessionId, conversa:a.sessao.sessao, titulo:a.sessao.titulo || '', apelido:a.apelido || '',
            perfil:a.perfil ? a.perfil.id : '', podeEnviar:aceitaEntrada(a) && !ocupadas.has(a.sessionId)};
  }
  async function atender(pedido) {
    if (Date.now() > pedido.deadline) throw Error('O pedido expirou antes de chegar à janela.');
    if (pedido.action === 'list') return {ok:true,tabs:abas.filter(pertence).map(resumo)};
    const a = abas.find(tab => pertence(tab) && tab.sessionId === pedido.tab && tab.sessao.sessao === pedido.session);
    if (!a || ocupadas.has(a.sessionId) || !aceitaEntrada(a)) throw Error('A conversa mudou ou o campo de mensagem está ocupado no Loom.');
    function entregar(texto) {
      if (Date.now() > pedido.deadline || !aceitaEntrada(a) || a.sessao.sessao !== pedido.session) throw Error('O Claude está aguardando uma ação na aba do Loom.');
      a.term.paste(texto);
      ponte.write(a.sessionId, '\r');
    }
    ocupadas.add(a.sessionId);
    try {
      if (pedido.action === 'send') {
        const texto = pedido.text;
        if (typeof texto !== 'string' || !texto.trim() || new TextEncoder().encode(texto).length > 12000 ||
            /^[!/]/.test(texto.trimStart()) || /[\x00-\x09\x0b-\x1f\x7f-\x9f]/.test(texto)) throw Error('Mensagem inválida.');
        entregar(texto);
        return {ok:true};
      }
      if (pedido.action !== 'settings' || (!pedido.model && !pedido.effort) ||
          (pedido.model && !modelos.includes(pedido.model)) || (pedido.effort && !esforcos.includes(pedido.effort))) throw Error('Opção inválida.');
      if (pedido.model) entregar('/model ' + pedido.model);
      if (pedido.model && pedido.effort) {
        await new Promise(r => setTimeout(r, 450));
        if (!aceitaEntrada(a)) return {ok:true, detail:'Modelo solicitado. Conclua a seleção no Loom e depois ajuste o esforço.'};
      }
      if (pedido.effort) entregar('/effort ' + pedido.effort);
      return {ok:true,detail:'Pedido entregue ao Claude. Confira a resposta da aba.'};
    } finally {
      ocupadas.delete(a.sessionId);
    }
  }
  ponte.vigiliaPedido.connect(async function receberPedido(bruto) {
    const pedido = JSON.parse(bruto);
    let resposta;
    try { resposta = await atender(pedido); }
    catch (erro) { resposta = {ok:false,error:erro.message}; }
    ponte.responderVigilia(pedido.request, JSON.stringify(resposta));
  });
}
