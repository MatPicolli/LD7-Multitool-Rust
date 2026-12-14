import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Badge, Button, RadioGroup } from "../../relevo";
import {
  BarraAcoes, Cabecalho, CampoData, CampoSelecao, Confirmar, Dialogo, EstadoVazio, Menu, MensagemErro, Pesquisa, Realce, Situacao, Tabela,
  casa, chamar, excluirParaLixeira, hojeIso, isoParaBr, plural, reais, restaurarDaLixeira, somar, useAtalhos, useAvisos,
  type Acao, type Chave, type Coluna, type PropsTela,
} from "../../comum";
import { Fechamento } from "./Fechamento";
import { Importar } from "./Importar";
import { Imprimir } from "./Imprimir";
import { LancarVenda } from "./LancarVenda";
import { Painel, type MesmaVenda } from "./Painel";
import { SITUACOES, camposDaPesquisa, comissaoDe, deQuem, estados, naSituacao, pct, resumoParcelas, rotuloParcela, situacao, type Parcela } from "./tipos";
import "./comissoes.css";

interface Lista {
  parcelas: Parcela[];
  percentual_padrao: string;
}

type Janela = "" | "lancar" | "fechar" | "importar" | "imprimir" | "desfazer" | "ja-paguei" | "excluir" | "atalhos";

const ATALHOS: [string, string][] = [
  ["Ctrl+N", "Lançar venda"], ["Ctrl+P", "Imprimir tabela"], ["Ctrl+F", "Pesquisar"], ["F5", "Atualizar a lista"],
  ["Enter", "Editar a parcela em foco"], ["Espaço", "Marcar ou desmarcar a parcela"], ["Ctrl+A", "Selecionar todas as exibidas"],
  ["Delete", "Excluir as selecionadas (vai para a Lixeira)"], ["Shift+F10", "Mais ações da parcela"], ["Ctrl+S", "Salvar (formulários)"],
  ["Ctrl+Z", "Desfazer a última ação, enquanto o aviso estiver na tela"], ["Esc", "Voltar ou limpar a pesquisa"], ["F1", "Esta lista"],
];

export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [dados, setDados] = useState<Lista | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [busca, setBusca] = useState("");
  const [sit, setSit] = useState("");
  const [ano, setAno] = useState("");
  const [soSelecionadas, setSoSelecionadas] = useState(false);
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [janela, setJanela] = useState<Janela>("");
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [editando, setEditando] = useState(false);
  const [mesma, setMesma] = useState<MesmaVenda | null>(null);
  const [aExcluir, setAExcluir] = useState<{ parcelas: Parcela[]; sugestao: boolean } | null>(null);
  const [desfazerQuem, setDesfazerQuem] = useState("cliente");
  const [dataPaga, setDataPaga] = useState("");
  const [ocupado, setOcupado] = useState(false);
  // P7: trocar de linha ou fechar o painel com correção não salva pergunta antes.
  const sujo = useRef(false);
  const [pendente, setPendente] = useState<(() => void) | null>(null);
  const guardar = (f: () => void) => (sujo.current ? setPendente(() => f) : f());

  const carregar = useCallback(async () => {
    try {
      setDados(await chamar<Lista>("comissoes", "listar"));
      setErro(null);
    } catch (e) {
      setErro(e);
    }
  }, []);

  // A tela não é desmontada: recarrega sempre que volta a ficar visível.
  useEffect(() => {
    if (ativo) carregar();
  }, [ativo, carregar]);

  // Filtros de abertura vindos do Início (documentados em modulos/comissoes/mod.rs).
  useEffect(() => {
    if (!filtro) return;
    if (filtro === "a-pagar-vendedor" || filtro === "vencidas" || filtro === "vencendo") {
      setBusca("");
      setAno("");
      setSoSelecionadas(false);
      setSit(filtro);
    }
    if (filtro === "a-pagar-vendedor" || filtro === "fechar-mes") setJanela("fechar");
    if (filtro === "importar") setJanela("importar");
  }, [filtro, pedido]);

  const todas = dados?.parcelas ?? [];
  const hoje = hojeIso();
  const anos = useMemo(() => [...new Set(todas.map((p) => p.vencimento.slice(0, 4)).filter((a) => /^\d{4}$/.test(a)))].sort().reverse(), [todas]);
  const visiveis = useMemo(
    () => todas.filter((p) =>
      soSelecionadas ? sel.has(p.id) : naSituacao(p, sit, hoje) && (!ano || p.vencimento.startsWith(ano)) && casa(camposDaPesquisa(p), busca)),
    [todas, sit, ano, busca, soSelecionadas, sel, hoje],
  );
  const idsVisiveis = useMemo(() => new Set(visiveis.map((p) => p.id)), [visiveis]);
  const filtrado = !!(sit || ano || busca.trim() || soSelecionadas);
  const selecionadas = todas.filter((p) => sel.has(p.id));
  const foraDaVista = selecionadas.filter((p) => !idsVisiveis.has(p.id)).length;
  const mesmaVendaSelecionada =
    selecionadas.length > 1 && selecionadas[0].venda_id !== null && selecionadas.every((p) => p.venda_id === selecionadas[0].venda_id);
  const alvo = selecionadas.length === 1 || (editando && mesmaVendaSelecionada) ? selecionadas[0] : null;

  // Totais sobre o conjunto exibido (regra 15).
  const total = comissaoDe(visiveis);
  const recebidas = comissaoDe(visiveis.filter((p) => p.paga));
  const totais: [string, string, string][] = [
    ["", filtrado ? `Total dos ${visiveis.length} exibidos` : "Total de comissões", total],
    ["recebidas", "Recebidas", recebidas],
    ["a-receber", "A receber do cliente", somar([total, `-${recebidas}`])],
    ["vencidas", "Vencidas", comissaoDe(visiveis.filter((p) => naSituacao(p, "vencidas", hoje)))],
    ["a-pagar-vendedor", "A pagar ao vendedor", comissaoDe(visiveis.filter((p) => naSituacao(p, "a-pagar-vendedor")))],
  ];
  const aPagarTodas = comissaoDe(todas.filter((p) => naSituacao(p, "a-pagar-vendedor")));

  // Painel: parcelas da mesma venda (para 'Aplicar a todas' e 'Excluir venda inteira').
  useEffect(() => {
    setMesma(null);
    if (!alvo) return;
    chamar<MesmaVenda>("comissoes", "mesma_venda", { id: alvo.id }).then(setMesma).catch(() => setMesma(null));
  }, [alvo?.id, dados]);

  const limparFiltros = () => {
    setBusca("");
    setSit("");
    setAno("");
    setSoSelecionadas(false);
  };

  const depois = async () => {
    await carregar();
    atualizarInicio();
  };

  // Lote: diz quantas estão fora da vista (spec 6.4, Acompanhar 7).
  const fora = (l: Parcela[]) => {
    const n = l.filter((p) => !idsVisiveis.has(p.id)).length;
    return n ? ` (${n} fora da vista)` : "";
  };
  const voltarEstado = (antes: ReturnType<typeof estados>) => () => chamar("comissoes", "restaurar_estado", { estados: antes }).then(depois);

  const marcarRecebida = async () => {
    const antes = estados(selecionadas);
    try {
      const feitas = await chamar<number[]>("comissoes", "marcar_recebida", { ids: selecionadas.map((p) => p.id) });
      const l = selecionadas.filter((p) => feitas.includes(p.id));
      const jaPagas = selecionadas.filter((p) => p.data_pagamento);
      const dias = [...new Set(jaPagas.map((p) => isoParaBr(p.data_pagamento).slice(0, 5)))];
      let texto = l.length
        ? `${plural(l.length, "parcela marcada como recebida", "parcelas marcadas como recebidas")}${fora(l)}. ${reais(comissaoDe(l))} entra${l.length > 1 ? "m" : ""} no próximo fechamento.`
        : "Nenhuma parcela mudou: as selecionadas já estavam recebidas.";
      // Q-C3: quem já foi pago ao vendedor não é alterado, e o aviso diz isso.
      if (jaPagas.length) texto += ` ${jaPagas.length === 1 ? "1 destas já foi paga" : `${jaPagas.length} destas já foram pagas`} ao vendedor${dias.length === 1 ? ` em ${dias[0]}` : ""} e não ${jaPagas.length === 1 ? "foi alterada" : "foram alteradas"}.`;
      avisar(texto, l.length ? { desfazer: voltarEstado(antes) } : undefined);
      depois();
    } catch (e) {
      avisarErro(e);
    }
  };

  const jaPaguei = async () => {
    const antes = estados(selecionadas);
    setOcupado(true);
    try {
      const feitas = await chamar<number[]>("comissoes", "pagar_vendedor", { ids: selecionadas.map((p) => p.id), data: dataPaga });
      const l = selecionadas.filter((p) => feitas.includes(p.id));
      const jaPagas = selecionadas.length - l.length;
      let texto = `${plural(l.length, "parcela paga", "parcelas pagas")} ao vendedor em ${isoParaBr(dataPaga)}${fora(l)} · comissão ${reais(comissaoDe(l))}.`;
      if (jaPagas) texto += ` ${jaPagas === 1 ? "1 já tinha data de pagamento e não foi alterada" : `${jaPagas} já tinham data de pagamento e não foram alteradas`}.`;
      setJanela("");
      avisar(texto, l.length ? { desfazer: voltarEstado(antes) } : undefined);
      depois();
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const afetadasDesfazer = selecionadas.filter((p) => (desfazerQuem === "cliente" ? p.paga || !!p.data_pagamento : !!p.data_pagamento));
  const comData = afetadasDesfazer.filter((p) => p.data_pagamento);
  const desfazerPagamento = async () => {
    const antes = estados(afetadasDesfazer);
    setOcupado(true);
    try {
      const feitas = await chamar<number[]>("comissoes", "desfazer_pagamento", { ids: afetadasDesfazer.map((p) => p.id), cliente: desfazerQuem === "cliente" });
      setJanela("");
      const n = feitas.length;
      avisar(
        desfazerQuem === "cliente"
          ? `${plural(n, "parcela voltou", "parcelas voltaram")} para A receber${fora(afetadasDesfazer)}.`
          : `Data de pagamento ao vendedor apagada em ${plural(n, "parcela", "parcelas")}${fora(afetadasDesfazer)}. ${n > 1 ? "Elas voltam" : "Ela volta"} para o próximo fechamento.`,
        { desfazer: voltarEstado(antes) },
      );
      depois();
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const pedirExclusao = (parcelas = selecionadas, sugestao = false) => {
    if (!parcelas.length) return;
    setAExcluir({ parcelas, sugestao });
    setJanela("excluir");
  };
  const excluir = async () => {
    if (!aExcluir) return;
    const ids = aExcluir.parcelas.map((p) => p.id);
    setOcupado(true);
    try {
      await excluirParaLixeira("comissoes", ids);
      setJanela("");
      setSel(new Set());
      setEditando(false);
      avisar(`${plural(ids.length, "parcela excluída", "parcelas excluídas")}${fora(aExcluir.parcelas)}. Ficam na Lixeira por 30 dias.`, {
        desfazer: () => restaurarDaLixeira("comissoes", ids).then(depois),
      });
      depois();
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  // Parcelas recém-criadas: limpa filtros que as esconderiam e as seleciona.
  const mostrarNovas = (ids: number[]) => {
    limparFiltros();
    // Com correção não salva no painel, ela fica: as novas só aparecem na lista.
    if (!sujo.current) {
      setSel(new Set(ids));
      setEditando(false);
    }
    depois();
  };

  const podeEditar = selecionadas.length === 1 || mesmaVendaSelecionada;
  const editar = () => {
    if (podeEditar) setEditando(true);
  };

  const acoesSel: Acao[] = selecionadas.length
    ? [
      { rotulo: "Marcar recebida", icone: "check", aoClicar: marcarRecebida },
      { rotulo: "Já paguei o vendedor", aoClicar: () => { setDataPaga(""); setJanela("ja-paguei"); } },
      { rotulo: "Desfazer pagamento", aoClicar: () => { setDesfazerQuem("cliente"); setJanela("desfazer"); } },
      { rotulo: "Editar", aoClicar: editar, atalho: "Enter", indisponivel: podeEditar ? undefined : "Selecione uma parcela para editar" },
    ]
    : [];
  const mais: Acao[] = [
    { rotulo: "Importar planilha", icone: "upload", aoClicar: () => setJanela("importar") },
    { rotulo: "Excluir", perigo: true, atalho: "Delete", aoClicar: () => pedirExclusao(), indisponivel: selecionadas.length ? undefined : "Marque uma parcela na lista" },
  ];

  useAtalhos(ativo && !janela, {
    "Ctrl+N": () => setJanela("lancar"),
    "Ctrl+P": () => setJanela("imprimir"),
    F5: () => { carregar(); },
    F1: () => setJanela("atalhos"),
  });

  const colunas: Coluna<Parcela>[] = [
    { id: "numero", titulo: "Nº", celula: (p) => p.numero, alinhar: "fim", largura: "4.5rem" },
    { id: "cliente", titulo: "Cliente", celula: (p) => <Realce texto={p.cliente} consulta={busca} /> },
    { id: "nf", titulo: "NF", celula: (p) => <Realce texto={p.nota_fiscal} consulta={busca} />, largura: "6rem" },
    { id: "boleto", titulo: "Boleto", celula: (p) => <Realce texto={p.numero_boleto} consulta={busca} />, largura: "6.5rem" },
    { id: "parcela", titulo: "Parcela", celula: (p) => rotuloParcela(p.parcela), largura: "6.5rem" },
    { id: "venc", titulo: "Vencimento", celula: (p) => isoParaBr(p.vencimento), largura: "7.5rem" },
    { id: "valor", titulo: "Valor da parcela", celula: (p) => reais(p.valor_parcela), alinhar: "fim", largura: "9rem" },
    { id: "comissao", titulo: "Comissão", celula: (p) => reais(p.comissao), alinhar: "fim", largura: "8rem" },
    { id: "situacao", titulo: "Situação", celula: (p) => { const s = situacao(p, hoje); return <Situacao tom={s.tom}>{s.texto}</Situacao>; }, largura: "15rem" },
  ];

  const nomeSit = SITUACOES.find((s) => s.valor === sit)?.rotulo ?? "";
  const anoUsado = ano || anos[0] || hoje.slice(0, 4);
  const vazioFiltro = `Nenhuma parcela${busca.trim() ? ` para "${busca.trim()}"` : ""}${sit ? ` em ${nomeSit}` : ""}${ano ? ` em ${ano}` : ""}.`;
  const pagasExcluir = aExcluir?.parcelas.filter((p) => p.data_pagamento) ?? [];
  const diasExcluir = [...new Set(pagasExcluir.map((p) => isoParaBr(p.data_pagamento)))];

  const cabecalho = (
    <Cabecalho modulo="comissoes" abrir={abrir}>
      <Button variant="soft" size="sm" onClick={() => setJanela("fechar")}>
        Fechar mês {aPagarTodas !== "0" && <Badge tone="warning">{reais(aPagarTodas)}</Badge>}
      </Button>
      <Button variant="soft" size="sm" aria-keyshortcuts="Control+P" title="Ctrl+P" onClick={() => setJanela("imprimir")}>Imprimir tabela</Button>
    </Cabecalho>
  );

  const janelas = (
    <>
      <LancarVenda aberto={janela === "lancar"} percentualPadrao={dados?.percentual_padrao ?? "10"} aoVoltar={() => setJanela("")}
        aoSalvar={(ids, cliente) => {
          setJanela("");
          avisar(`${plural(ids.length, "parcela lançada", "parcelas lançadas")} para ${cliente}.${filtrado ? " Filtros limpos para mostrar as parcelas." : ""}`, {
            desfazer: () => excluirParaLixeira("comissoes", ids).then(depois),
          });
          mostrarNovas(ids);
        }}
        aoVerParcelas={(nf) => { setJanela(""); limparFiltros(); setBusca(nf); }} />
      <Fechamento aberto={janela === "fechar"} aoVoltar={() => setJanela("")} aoMudar={depois} />
      <Importar aberto={janela === "importar"} percentualPadrao={dados?.percentual_padrao ?? "10"} aoVoltar={() => setJanela("")}
        aoImportar={(ids) => { setJanela(""); if (ids.length) mostrarNovas(ids); else depois(); }} />
      <Imprimir aberto={janela === "imprimir"} exibidas={visiveis} todas={todas} ano={anoUsado} anoFiltrado={!!ano} aoVoltar={() => setJanela("")} />

      <Dialogo aberto={janela === "ja-paguei"} titulo="Já paguei o vendedor" aoVoltar={() => setJanela("")}
        acoes={<Button variant="primary" size="sm" disabled={!dataPaga || ocupado} onClick={jaPaguei}>Registrar pagamento</Button>}>
        <p>{resumoParcelas(selecionadas)}{fora(selecionadas)}. Ficam como recebidas e pagas ao vendedor nesta data.</p>
        <CampoData rotulo="Data do pagamento ao vendedor" obrigatorio sugerirHoje valor={dataPaga} aoMudar={(x) => setDataPaga(x ?? "")} />
        <p className="ink-muted">Parcelas que já têm data de pagamento não são alteradas.</p>
      </Dialogo>

      <Confirmar aberto={janela === "desfazer"} ocupado={ocupado || afetadasDesfazer.length === 0} perigo="Voltar parcelas"
        aoConfirmar={desfazerPagamento} aoVoltar={() => setJanela("")} titulo="Desfazer pagamento">
        <RadioGroup label="O que aconteceu" name="comissoes-desfazer" value={desfazerQuem} onChange={setDesfazerQuem}
          options={[{ value: "cliente", label: "O cliente ainda não pagou" }, { value: "vendedor", label: "O vendedor ainda não recebeu" }]} />
        {afetadasDesfazer.length === 0 ? (
          <p>{desfazerQuem === "cliente" ? "Nenhuma das selecionadas foi recebida ainda." : "Nenhuma das selecionadas foi paga ao vendedor ainda."}</p>
        ) : desfazerQuem === "cliente" ? (
          <p>
            Voltar {plural(afetadasDesfazer.length, "parcela", "parcelas")} para A receber{fora(afetadasDesfazer)}?
            {comData.length > 0 && ` ${comData.length === 1 ? "1 delas já foi paga" : `${comData.length} delas já foram pagas`} ao vendedor (${reais(comissaoDe(comData))}). A data desse pagamento será apagada e elas voltam para o próximo fechamento.`}
          </p>
        ) : (
          <p>Apagar a data de pagamento ao vendedor de {plural(afetadasDesfazer.length, "parcela", "parcelas")} ({reais(comissaoDe(afetadasDesfazer))}){fora(afetadasDesfazer)}? Elas continuam Recebidas e voltam para o próximo fechamento.</p>
        )}
      </Confirmar>

      {aExcluir && (
        <Confirmar aberto={janela === "excluir"} ocupado={ocupado} aoConfirmar={excluir} aoVoltar={() => setJanela("")}
          alternativa={fora(aExcluir.parcelas) && aExcluir.parcelas.every((p) => sel.has(p.id)) ? { rotulo: "Mostrar selecionadas", aoClicar: () => { setSoSelecionadas(true); setJanela(""); } } : undefined}
          perigo={aExcluir.parcelas.length === 1 ? "Excluir parcela" : `Excluir ${aExcluir.parcelas.length} parcelas`}
          titulo={`Excluir ${plural(aExcluir.parcelas.length, "parcela", "parcelas")} de ${deQuem(aExcluir.parcelas)}, comissão ${reais(comissaoDe(aExcluir.parcelas))}?`}>
          {aExcluir.sugestao && (
            <>
              <p>Estas parcelas têm a mesma NF e o mesmo cliente, mas não foram lançadas juntas neste programa. Confira a lista:</p>
              <ul>{aExcluir.parcelas.map((p) => <li key={p.id}>{rotuloParcela(p.parcela)} · vence {isoParaBr(p.vencimento)} · {reais(p.valor_parcela)}</li>)}</ul>
            </>
          )}
          {pagasExcluir.length > 0 && (
            <p>
              {pagasExcluir.length === 1 ? "1 delas já foi paga" : `${pagasExcluir.length} delas já foram pagas`} ao vendedor
              {diasExcluir.length === 1 ? ` em ${diasExcluir[0]}` : ""} e {pagasExcluir.length === 1 ? "sai" : "saem"} do histórico.
            </p>
          )}
          {fora(aExcluir.parcelas) && <p>{plural(aExcluir.parcelas.filter((p) => !idsVisiveis.has(p.id)).length, "delas não aparece", "delas não aparecem")} no filtro atual.</p>}
          <p>Vai para a Lixeira por 30 dias.</p>
        </Confirmar>
      )}

      <Confirmar aberto={!!pendente} titulo="Descartar as alterações desta parcela?" perigo="Descartar alterações" aoVoltar={() => setPendente(null)}
        aoConfirmar={() => { sujo.current = false; const f = pendente; setPendente(null); f?.(); }}>
        <p>O que você digitou ainda não foi salvo e vai se perder.</p>
      </Confirmar>

      <Dialogo aberto={janela === "atalhos"} titulo="Atalhos de Comissões" aoVoltar={() => setJanela("")}>
        <dl className="comissoes-atalhos">
          {ATALHOS.map(([t, o]) => <div key={t} style={{ display: "contents" }}><dt>{t}</dt><dd>{o}</dd></div>)}
        </dl>
      </Dialogo>
    </>
  );

  if (!dados) {
    return (
      <div>
        {cabecalho}
        {erro ? <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>} />
          : <p className="ink-muted" role="status">Carregando as comissões…</p>}
      </div>
    );
  }

  if (todas.length === 0) {
    return (
      <div>
        {cabecalho}
        <EstadoVazio caso="nunca" titulo="Nenhuma comissão lançada ainda."
          texto={<>'Importar planilha' traz o histórico do Excel, aba por aba, sem duplicar. Comissão padrão: {pct(dados.percentual_padrao)}.</>}
          acoes={
            <>
              <Button variant="soft" size="sm" icon="upload" onClick={() => setJanela("importar")}>Importar planilha</Button>
              <Button variant="primary" size="sm" icon="plus" aria-keyshortcuts="Control+N" onClick={() => setJanela("lancar")}>Lançar venda</Button>
            </>
          } />
        {janelas}
      </div>
    );
  }

  return (
    <div>
      {cabecalho}
      {erro !== null && <MensagemErro erro={erro} preservado="A lista mostra o que foi lido por último." acoes={<Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>} />}
      <div className="comissoes-totais" role="group" aria-label="Totais (clique para filtrar)">
        {totais.map(([f, rotulo, valor]) => (
          <button key={f || "total"} type="button" className="comissoes-total" aria-pressed={sit === f && !soSelecionadas}
            onClick={() => { setSoSelecionadas(false); setSit(f); }}>
            <span className="comissoes-total-rotulo">{rotulo}</span>
            <span className="comissoes-total-valor">{reais(valor)}</span>
          </button>
        ))}
      </div>

      <div className="comissoes-filtros">
        <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo && !janela} rotulo="Pesquisar cliente, NF, boleto, valor, data ou situação" />
        <CampoSelecao rotulo="Situação" valor={sit} opcoes={SITUACOES.slice(1)} vazio="Todas" aoMudar={(v) => { setSoSelecionadas(false); setSit(v); }} />
        <CampoSelecao rotulo="Ano" valor={ano} opcoes={anos.map((a) => ({ valor: a, rotulo: a }))} vazio="Todos os anos" aoMudar={setAno} />
      </div>

      {filtrado && (
        <div className="comissoes-etiquetas" role="group" aria-label="Filtros aplicados">
          {soSelecionadas && <button type="button" className="comissoes-etiqueta" aria-label="Tirar filtro Só as selecionadas" onClick={() => setSoSelecionadas(false)}>Só as selecionadas ×</button>}
          {sit && <button type="button" className="comissoes-etiqueta" aria-label={`Tirar filtro Situação: ${nomeSit}`} onClick={() => setSit("")}>Situação: {nomeSit} ×</button>}
          {ano && <button type="button" className="comissoes-etiqueta" aria-label={`Tirar filtro Ano: ${ano}`} onClick={() => setAno("")}>Ano: {ano} ×</button>}
          {busca.trim() && <button type="button" className="comissoes-etiqueta" aria-label={`Tirar pesquisa ${busca.trim()}`} onClick={() => setBusca("")}>Pesquisa: "{busca.trim()}" ×</button>}
          <Button variant="soft" size="sm" onClick={limparFiltros}>Limpar filtros</Button>
        </div>
      )}

      <BarraAcoes
        destaque={{ rotulo: "Lançar venda", icone: "plus", atalho: "Ctrl+N", aoClicar: () => setJanela("lancar") }}
        acoes={acoesSel}
        mais={mais}
        resumo={selecionadas.length ? `${plural(selecionadas.length, "selecionada", "selecionadas")} · comissão ${reais(comissaoDe(selecionadas))}` : undefined}
        foraDaVista={foraDaVista}
        aoMostrarSelecionadas={() => setSoSelecionadas(true)}
      />
      <p className="comissoes-ordem">Ordem: vencimento, do mais antigo ao mais recente.</p>

      <div className={alvo ? "area-lista" : undefined}>
        <Tabela
          rotulo="Parcelas de comissão"
          colunas={colunas}
          linhas={visiveis}
          chave={(p) => p.id}
          selecionadas={sel}
          aoSelecionar={(s) => guardar(() => { setSel(s); setEditando(false); })}
          multipla
          nomeLinha={(p) => `parcela ${rotuloParcela(p.parcela)} de ${p.cliente}`}
          aoAtivar={(p) => (!sel.has(p.id) || !podeEditar ? guardar(() => { setSel(new Set([p.id])); setEditando(true); }) : setEditando(true))}
          aoMenu={(_, pos) => setMenu(pos)}
          aoExcluir={() => pedirExclusao()}
          destaque={(p) => (naSituacao(p, "vencidas", hoje) ? "perigo" : undefined)}
          vazio={<EstadoVazio caso="filtro" titulo={vazioFiltro} acoes={<Button variant="soft" size="sm" onClick={limparFiltros}>Limpar filtros</Button>} />}
        />
        {alvo && (
          <Painel parcela={alvo} mesma={mesma} editando={editando} aplicarTodas={mesmaVendaSelecionada}
            setEditando={(v) => (v ? setEditando(true) : guardar(() => setEditando(false)))} aoSujo={(v) => { sujo.current = v; }}
            aoFechar={() => guardar(() => { setSel(new Set()); setEditando(false); })} aoSalvo={() => { avisar("Parcela salva."); depois(); }}
            aoExcluirVenda={(l, sugestao) => pedirExclusao(l, sugestao)} />
        )}
      </div>
      {menu && <Menu acoes={[...acoesSel, ...mais]} posicao={menu} aoFechar={() => setMenu(null)} />}
      {janelas}
    </div>
  );
}
