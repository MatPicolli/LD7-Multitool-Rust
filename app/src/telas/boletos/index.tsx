// Boletos (spec 6.2): lista com abas e contadores, painel ao lado, importação, envio por e-mail.
import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Tabs } from "../../relevo";
import {
  BarraAcoes, Cabecalho, Confirmar, Dialogo, EstadoVazio, ListaDados, Menu, MensagemErro, PainelDetalhe, Pesquisa, Realce, Situacao, Tabela,
  abrirArquivo, casa, escolherArquivos, excluirParaLixeira, isoParaBr, lerAjustes, mostrarNaPasta, plural, reais, restaurarDaLixeira, salvarAjuste,
  somar, useAtalhos, useAvisos, type Acao, type Chave, type Coluna, type PropsTela,
} from "../../comum";
import Enviar from "./Enviar";
import FormBoleto from "./FormBoleto";
import Importar, { type Resultado } from "./Importar";
import { ESTADOS, NOVO, boletos, enviadoEm, fraseProcura, nomeArquivo, pastaDe, type Boleto, type Candidato, type Linha, type Lista, type Procura } from "./tipos";
import "./boletos.css";

type Aba = "receber" | "recebidos" | "cancelados" | "todos";
const ABAS: { value: Aba; label: string }[] = [
  { value: "receber", label: "A receber" }, { value: "recebidos", label: "Recebidos" }, { value: "cancelados", label: "Cancelados" }, { value: "todos", label: "Todos" },
];
// Regra 2: 'A receber' mostra Aberto e Protestado; as outras, só a própria situação.
const NA_ABA: Record<Aba, (l: Linha) => boolean> = {
  receber: (l) => l.estado === 0 || l.estado === 3, recebidos: (l) => l.estado === 1, cancelados: (l) => l.estado === 2, todos: () => true,
};

const vencendo = (l: Linha) => l.alerta && !l.vencido;
/** Filtros que o Início e os contadores aplicam (etiqueta removível). */
const ETIQUETAS: Record<string, { rotulo: string; aba: Aba; passa: (l: Linha) => boolean }> = {
  vencidos: { rotulo: "Vencidos", aba: "receber", passa: (l) => l.vencido },
  vencendo: { rotulo: "Vencem em até 2 dias", aba: "receber", passa: vencendo },
  protestados: { rotulo: "Protestados", aba: "receber", passa: (l) => l.estado === 3 },
  conferir: { rotulo: "Precisam de conferência", aba: "todos", passa: (l) => l.conferir },
  "sem-pdf": { rotulo: "Sem PDF", aba: "receber", passa: (l) => l.sem_pdf },
  "sem-nota": { rotulo: "Sem nota fiscal ligada", aba: "receber", passa: (l) => !!l.nfe_referente && !l.caminho_nfe },
  "nao-enviados": { rotulo: "Vencendo e não enviados", aba: "receber", passa: (l) => vencendo(l) && !l.enviado_em },
};
interface Etiqueta { id: string; rotulo: string; ids?: Set<number> }

// Regra 6: a ordem padrão vem do banco (vencimento, depois nome); por coluna, data como data e valor como número.
const ORDENS: Record<string, { rotulo: string; comparar?: (a: Linha, b: Linha) => number }> = {
  vencimento: { rotulo: "Vencimento, do mais antigo" },
  "vencimento-desc": { rotulo: "Vencimento, do mais recente", comparar: (a, b) => b.validade.localeCompare(a.validade) },
  cliente: { rotulo: "Cliente, de A a Z", comparar: (a, b) => a.nome.localeCompare(b.nome, "pt-BR", { sensitivity: "base" }) },
  "valor-maior": { rotulo: "Valor, do maior", comparar: (a, b) => Number(b.valor) - Number(a.valor) },
  "valor-menor": { rotulo: "Valor, do menor", comparar: (a, b) => Number(a.valor) - Number(b.valor) },
  situacao: { rotulo: "Situação", comparar: (a, b) => a.situacao.localeCompare(b.situacao, "pt-BR") },
  nosso: { rotulo: "Nosso número", comparar: (a, b) => a.nosso_numero.localeCompare(b.nosso_numero, "pt-BR", { numeric: true }) },
  nota: { rotulo: "Nº da nota", comparar: (a, b) => a.nfe_referente.localeCompare(b.nfe_referente, "pt-BR", { numeric: true }) },
};

const juntar = (l: string[]) => (l.length < 2 ? l.join("") : `${l.slice(0, -1).join(", ")} e ${l[l.length - 1]}`);
const anexos = (l: Linha) => {
  const pdf = !l.caminho_arquivo ? "Sem PDF" : l.sem_pdf ? "PDF não encontrado" : !l.existe_pdf ? "Pasta fora do ar" : "Boleto";
  return l.existe_nfe ? (pdf === "Boleto" ? "Boleto + nota" : `${pdf}, com nota`) : pdf;
};
const doBoleto = (l: Boleto[]) => (l.length === 1 ? `Boleto de ${l[0].nome}` : plural(l.length, "boleto", "boletos"));

export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [lista, setLista] = useState<Lista | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [aba, setAba] = useState<Aba>("receber");
  const [etiqueta, setEtiqueta] = useState<Etiqueta | null>(null);
  const [busca, setBusca] = useState("");
  const [ordem, setOrdem] = useState("vencimento");
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [form, setForm] = useState<Boleto | null>(null);
  const [importacao, setImportacao] = useState<{ reimportar: boolean; iniciais: Candidato[] | null } | null>(null);
  const [envio, setEnvio] = useState<Linha | null>(null);
  const [confirmar, setConfirmar] = useState<{ tipo: "excluir" | "cancelar"; alvos: Linha[] } | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [ajuda, setAjuda] = useState(false);
  const [avisoNotasVisto, setAvisoNotasVisto] = useState(true);
  const ligouAoAbrir = useRef(false);

  async function recarregar(): Promise<Lista | null> {
    try {
      const l = await boletos<Lista>("listar");
      setLista(l);
      setErro(null);
      setSel((s) => new Set([...s].filter((id) => l.boletos.some((b) => b.id === id))));
      return l;
    } catch (e) {
      setErro(e);
      return null;
    }
  }

  async function procurarNotas(explicito: boolean) {
    try {
      const r = await boletos<Procura>("procurar_notas");
      if (r.ligados) {
        await recarregar();
        atualizarInicio();
      }
      if (!explicito) {
        if (r.ligados) avisar(`Notas ligadas a ${plural(r.ligados, "boleto", "boletos")}.`);
        return;
      }
      if (!r.pasta_configurada) {
        avisar("Para procurar as notas, escolha a pasta das notas fiscais.", { acoes: [{ rotulo: "Escolher pasta", aoClicar: () => abrir("ajustes", "boletos") }] });
        return;
      }
      const ids = new Set(r.ids_sem_nota);
      avisar(fraseProcura(r), ids.size ? { acoes: [{ rotulo: "Ver quais", aoClicar: () => mostrar({ id: "ids", rotulo: "Continuam sem nota", ids }, "todos") }] } : undefined);
    } catch (e) {
      avisarErro(e);
    }
  }

  useEffect(() => {
    recarregar().then((l) => {
      // Ligação automática ao abrir o módulo (regra 19), só se a pasta das notas existe.
      if (l?.pastas.notas && !ligouAoAbrir.current) {
        ligouAoAbrir.current = true;
        procurarNotas(false);
      }
    });
    lerAjustes(["boletos_aviso_notas_visto"]).then((a) => setAvisoNotasVisto(a.boletos_aviso_notas_visto === "1")).catch(() => {});
  }, []);

  function mostrar(e: Etiqueta | null, a: Aba) {
    setEtiqueta(e);
    setAba(a);
    setBusca("");
    setImportacao(null);
  }

  // Filtro pedido pelo Início.
  useEffect(() => {
    if (!filtro) return;
    if (filtro === "importar") return setImportacao({ reimportar: false, iniciais: null });
    if (filtro === "escolher-pasta") return abrir("ajustes", "boletos");
    const e = ETIQUETAS[filtro];
    if (!e) return;
    mostrar({ id: filtro, rotulo: e.rotulo }, e.aba);
    if (filtro === "sem-nota") procurarNotas(true);
  }, [filtro, pedido]);

  const todos = lista?.boletos ?? [];
  const passaEtiqueta = (l: Linha) => !etiqueta || ((ETIQUETAS[etiqueta.id]?.passa ?? (() => true))(l) && (!etiqueta.ids || etiqueta.ids.has(l.id)));
  const visiveis = useMemo(() => {
    const v = todos.filter((l) => NA_ABA[aba](l) && passaEtiqueta(l) && casa(l.busca, busca));
    const c = ORDENS[ordem]?.comparar;
    return c ? [...v].sort(c) : v;
  }, [todos, aba, etiqueta, busca, ordem]);
  const selecionados = todos.filter((l) => sel.has(l.id));
  const foraDaVista = selecionados.filter((l) => !visiveis.includes(l)).length;
  const um = selecionados.length === 1 ? selecionados[0] : null;

  const contar = (f: (l: Linha) => boolean) => {
    const l = todos.filter(f);
    return { n: l.length, total: somar(l.map((x) => x.valor)) };
  };
  const contadores = [
    { id: "vencidos", rotulo: "Vencidos", tom: "perigo" as const, ...contar((l) => l.vencido) },
    { id: "vencendo", rotulo: "Vencem em até 2 dias", tom: "aviso" as const, ...contar(vencendo) },
    { id: "protestados", rotulo: "Protestados", tom: "aviso" as const, ...contar((l) => l.estado === 3) },
  ].filter((c) => c.n > 0);

  // ——— Ações ———
  function lancar() {
    setSel(new Set());
    setForm({ ...NOVO });
  }

  async function aposSalvar(id: number, aviso: string | null) {
    setForm(null);
    const l = await recarregar();
    atualizarInicio();
    const b = l?.boletos.find((x) => x.id === id);
    let limpou = false;
    if (b && !(NA_ABA[aba](b) && passaEtiqueta(b) && casa(b.busca, busca))) {
      mostrar(null, "todos");
      limpou = true;
    }
    setSel(new Set([id]));
    if (aviso) avisar(limpou ? `${aviso} Filtros limpos para mostrar o registro.` : aviso);
  }

  async function marcar(estado: number, alvos = selecionados) {
    const mudam = alvos.filter((b) => b.estado !== estado);
    if (!mudam.length) return;
    try {
      const antes = await boletos<unknown[]>("marcar", { ids: mudam.map((b) => b.id), estado });
      await recarregar();
      atualizarInicio();
      const so1 = mudam.length === 1;
      const feito = [so1 ? "voltou para a receber" : "voltaram para a receber", so1 ? "marcado como recebido" : "marcados como recebidos",
        so1 ? "cancelado" : "cancelados", so1 ? "marcado como protestado" : "marcados como protestados"][estado];
      avisar(`${doBoleto(mudam)} ${feito}.`, {
        desfazer: () => boletos("restaurar_estados", { antes }).then(() => { recarregar(); atualizarInicio(); }).catch(avisarErro),
      });
    } catch (e) {
      avisarErro(e);
    }
  }

  async function excluir(alvos: Linha[]) {
    setConfirmar(null);
    const ids = alvos.map((b) => b.id);
    try {
      await excluirParaLixeira("boletos", ids);
      await recarregar();
      atualizarInicio();
      avisar(`${doBoleto(alvos)} ${alvos.length === 1 ? "foi" : "foram"} para a Lixeira.`, {
        desfazer: () => restaurarDaLixeira("boletos", ids).then(() => { recarregar(); atualizarInicio(); }).catch(avisarErro),
      });
    } catch (e) {
      avisarErro(e);
    }
  }

  async function aposImportar(r: Resultado) {
    setImportacao(null);
    await recarregar();
    atualizarInicio();
    const ids = new Set(r.ids);
    const partes = [`${plural(r.ids.length, "boleto importado", "boletos importados")}.`];
    if (r.com_nota) partes.push(`${r.com_nota === 1 ? "1 já está" : `${r.com_nota} já estão`} com a nota fiscal.`);
    if (r.conferir) partes.push(`${plural(r.conferir, "precisa", "precisam")} de conferência.`);
    avisar(partes.join(" "), {
      desfazer: () => boletos("desfazer_importacao", { ids: r.ids }).then(() => { recarregar(); atualizarInicio(); }).catch(avisarErro),
      acoes: r.conferir ? [{ rotulo: "Conferir agora", aoClicar: () => mostrar({ id: "conferir", rotulo: "Importados para conferir", ids }, "todos") }] : undefined,
    });
  }

  const abrirAnexo = (caminho: string) => abrirArquivo(caminho).catch(avisarErro);
  const semSel = selecionados.length ? undefined : "Escolha um boleto na lista";
  const soUm = um ? undefined : semSel ?? "Escolha um boleto só";
  const vale = (estado: number) => !semSel && selecionados.some((b) => b.estado !== estado);
  const voltarRotulo = selecionados.length && selecionados.every((b) => b.estado === 1 || b.estado === 0) ? "Desfazer recebimento" : "Voltar para a receber";
  // Sem seleção: desabilitadas com a dica. Com seleção: só as que valem para a situação atual (spec 5.9).
  const acoesLinha: Acao[] = ([
    [{ rotulo: "Marcar recebido", aoClicar: () => marcar(1), indisponivel: semSel }, vale(1)],
    [{ rotulo: "Enviar boleto", aoClicar: () => um && setEnvio(um), indisponivel: soUm }, true],
    [{ rotulo: "Editar", aoClicar: () => um && setForm(um), indisponivel: soUm }, true],
    [{ rotulo: "Marcar protestado", aoClicar: () => marcar(3), indisponivel: semSel }, vale(3)],
    [{ rotulo: voltarRotulo, aoClicar: () => marcar(0), indisponivel: semSel }, vale(0)],
    [{ rotulo: "Cancelar boleto", aoClicar: () => setConfirmar({ tipo: "cancelar", alvos: selecionados.filter((b) => b.estado !== 2) }), indisponivel: semSel }, vale(2)],
  ] as [Acao, boolean][]).filter(([, ok]) => !selecionados.length || ok).map(([a]) => a);
  const mais: Acao[] = [
    { rotulo: "Abrir boleto", aoClicar: () => um && abrirAnexo(um.caminho_arquivo), indisponivel: soUm ?? (um?.existe_pdf ? undefined : "Este boleto não tem o PDF na pasta") },
    { rotulo: "Abrir nota", aoClicar: () => um && abrirAnexo(um.caminho_nfe), indisponivel: soUm ?? (um?.existe_nfe ? undefined : "Nenhuma nota ligada") },
    { rotulo: "Procurar notas", aoClicar: () => procurarNotas(true) },
    { rotulo: "Reimportar páginas que faltam", aoClicar: () => setImportacao({ reimportar: true, iniciais: null }) },
    { rotulo: "Atualizar", aoClicar: () => recarregar(), atalho: "F5" },
    { rotulo: "Excluir", aoClicar: () => setConfirmar({ tipo: "excluir", alvos: selecionados }), indisponivel: semSel, perigo: true, atalho: "Delete" },
  ];

  const ocupado = !!(importacao || envio || confirmar || ajuda);
  useAtalhos(ativo && !ocupado, {
    "Ctrl+N": () => { if (!form) lancar(); },
    F5: () => recarregar(),
    F1: () => setAjuda(true),
  });

  // ——— Colunas ———
  // Título da coluna ordena: o primeiro clique usa a primeira ordem da coluna, o seguinte inverte (se houver).
  const ordenavel = (asc: string, desc?: string) => ({
    ordem: ordem === asc ? "ascending" : ordem === desc ? "descending" : "none",
    aoOrdenar: () => setOrdem(ordem === asc && desc ? desc : asc),
  } as const);
  const colunas: Coluna<Linha>[] = [
    { id: "nome", titulo: "Cliente", ...ordenavel("cliente"), celula: (l) => <Realce texto={l.nome} consulta={busca} /> },
    { id: "parcela", titulo: "Parcela", largura: "6rem", celula: (l) => l.parcela },
    { id: "valor", titulo: "Valor", ...ordenavel("valor-menor", "valor-maior"), alinhar: "fim", largura: "8.5rem", celula: (l) => <Realce texto={reais(l.valor)} consulta={busca} /> },
    { id: "venc", titulo: "Vencimento", ...ordenavel("vencimento", "vencimento-desc"), largura: "7.5rem", celula: (l) => <Realce texto={isoParaBr(l.validade)} consulta={busca} /> },
    {
      id: "situacao", titulo: "Situação", ...ordenavel("situacao"), largura: "14rem",
      celula: (l) => (
        <span className="boletos-situacao">
          <Situacao tom={l.tom}>{l.situacao}</Situacao>
          {l.alerta && (
            // Enter e Espaço ficam com o botão: a tabela os usaria para editar e marcar a linha.
            <button type="button" className="boletos-link" aria-label={`Enviar boleto de ${l.nome}`} onKeyDown={(e) => e.stopPropagation()}
              onClick={(e) => { e.stopPropagation(); setEnvio(l); }}>Enviar</button>
          )}
        </span>
      ),
    },
    { id: "nosso", titulo: "Nosso número", ...ordenavel("nosso"), largura: "8rem", celula: (l) => <Realce texto={l.nosso_numero} consulta={busca} /> },
    { id: "nota", titulo: "Nota", ...ordenavel("nota"), largura: "6rem", celula: (l) => <Realce texto={l.nfe_referente} consulta={busca} /> },
    { id: "anexos", titulo: "Anexos", largura: "9rem", celula: (l) => anexos(l) },
    { id: "enviado", titulo: "Enviado", largura: "8rem", celula: (l) => enviadoEm(l.enviado_em) },
  ];

  // Regra 3: o total a receber soma só os abertos exibidos; protestados à parte.
  const totalAbertos = somar(visiveis.filter((l) => l.estado === 0).map((l) => l.valor));
  const totalProtestados = somar(visiveis.filter((l) => l.estado === 3).map((l) => l.valor));
  const nomeAba = ABAS.find((a) => a.value === aba)!.label;

  const vazio = !todos.length ? (
    <EstadoVazio caso="nunca" titulo="Nenhum boleto ainda" texto="Importe os PDFs dos boletos ou lance um à mão."
      acoes={<><Button variant="soft" size="sm" onClick={() => setImportacao({ reimportar: false, iniciais: null })}>Importar PDFs</Button>
        <Button variant="soft" size="sm" onClick={lancar}>Lançar boleto</Button></>} />
  ) : (
    <EstadoVazio caso="filtro" titulo={busca.trim() ? `Nenhum boleto para "${busca.trim()}" em ${nomeAba}.` : `Nenhum boleto em ${nomeAba}${etiqueta ? ` com o filtro ${etiqueta.rotulo}` : ""}.`}
      acoes={<><Button variant="soft" size="sm" onClick={() => { setBusca(""); setEtiqueta(null); }}>Limpar filtros</Button>
        <Button variant="soft" size="sm" onClick={() => mostrar(null, "todos")}>Ver todos</Button></>} />
  );

  if (importacao)
    return (
      <div className="boletos">
        <Cabecalho modulo="boletos" abrir={abrir} />
        <Importar ativo={ativo} reimportar={importacao.reimportar} iniciais={importacao.iniciais} aoVoltar={() => setImportacao(null)} aoImportado={aposImportar} aoEscolherPasta={() => abrir("ajustes", "boletos")} />
      </div>
    );

  const painel = form ? (
    <FormBoleto key={form.id || "novo"} inicial={form} ativo={ativo} abrir={abrir} aoSalvo={aposSalvar} aoVoltar={() => setForm(null)}
      aoVariosNoPdf={(c) => { setForm(null); setImportacao({ reimportar: false, iniciais: c }); }} />
  ) : um ? (
    <PainelVer b={um} pastaNotas={lista?.pastas.notas ?? ""} abrir={abrir} aoEditar={() => setForm(um)} aoEnviar={() => setEnvio(um)}
      aoFechar={() => setSel(new Set())} aoMudou={() => { recarregar(); atualizarInicio(); }} />
  ) : null;

  return (
    <div className="boletos">
      <Cabecalho modulo="boletos" abrir={abrir} />
      {lista && !lista.conta_configurada && (
        <Alert tone="warning" title="O e-mail de envio ainda não foi configurado." className="boletos-alerta">
          Sem ele não dá para enviar boletos. <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "enviar-notas")}>Configurar envio</Button>
        </Alert>
      )}
      {lista?.pastas.conflito && (
        <Alert tone="warning" title="Há duas pastas de boletos diferentes salvas." className="boletos-alerta">
          A importação usa {lista.pastas.conflito[0]} e o Enviar notas usa {lista.pastas.conflito[1]}. Agora é uma pasta só: escolha qual usar.{" "}
          <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "boletos")}>Escolher pasta</Button>
        </Alert>
      )}
      {lista && !lista.pastas.notas && !avisoNotasVisto && (
        <Alert tone="info" title="Para ligar as notas automaticamente, escolha a pasta das notas fiscais." className="boletos-alerta"
          onClose={() => { setAvisoNotasVisto(true); salvarAjuste("boletos_aviso_notas_visto", "1").catch(() => {}); }}>
          <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "boletos")}>Escolher pasta</Button>
        </Alert>
      )}
      {erro !== null && <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={() => recarregar()}>Tentar de novo</Button>} />}

      <Tabs items={ABAS} value={aba} onChange={(v) => setAba(v as Aba)} aria-label="Situação dos boletos" className="boletos-abas" />
      {aba === "receber" && <p className="campo-dica">A receber inclui os protestados.</p>}

      {contadores.length > 0 && (
        <div className="boletos-contadores" role="group" aria-label="Contadores">
          {contadores.map((c) => (
            <Button key={c.id} variant="soft" size="sm" aria-pressed={etiqueta?.id === c.id} icon={c.tom === "perigo" ? "alert" : "bell"}
              onClick={() => (etiqueta?.id === c.id ? setEtiqueta(null) : mostrar({ id: c.id, rotulo: ETIQUETAS[c.id].rotulo }, "receber"))}>
              {c.rotulo}: {c.n} · {reais(c.total)}
            </Button>
          ))}
        </div>
      )}

      <div className="boletos-filtros">
        <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo && !form && !ocupado} rotulo="Pesquisar nome, valor, vencimento, nosso número ou nota" />
        <label className="boletos-ordem">
          <span>Ordem</span>
          <select value={ordem} onChange={(e) => setOrdem(e.target.value)}>
            {Object.entries(ORDENS).map(([v, o]) => <option key={v} value={v}>{o.rotulo}</option>)}
          </select>
        </label>
        {ordem !== "vencimento" && <Button variant="soft" size="sm" onClick={() => setOrdem("vencimento")}>Voltar à ordem por vencimento</Button>}
        {etiqueta && (
          <span className="boletos-etiqueta">
            <span>{etiqueta.rotulo}</span>
            <Button variant="soft" size="sm" aria-label={`Tirar o filtro ${etiqueta.rotulo}`} onClick={() => setEtiqueta(null)}>Tirar</Button>
          </span>
        )}
      </div>

      <BarraAcoes
        destaque={{ rotulo: "Importar PDFs", aoClicar: () => setImportacao({ reimportar: false, iniciais: null }) }}
        acoes={[{ rotulo: "Lançar boleto", aoClicar: lancar, atalho: "Ctrl+N" }, ...acoesLinha]}
        mais={mais}
        resumo={selecionados.length ? `${plural(selecionados.length, "selecionado", "selecionados")} · ${reais(somar(selecionados.map((b) => b.valor)))}` : undefined}
        foraDaVista={foraDaVista}
        aoMostrarSelecionadas={() => mostrar(null, "todos")}
      />

      <div className={"area-lista" + (painel ? "" : " boletos-sem-painel")}>
        <div className="boletos-lista">
          {lista && (
            <Tabela rotulo="Boletos" colunas={colunas} linhas={visiveis} chave={(l) => l.id} selecionadas={sel}
              aoSelecionar={setSel} multipla nomeLinha={(l) => `boleto de ${l.nome}`}
              aoAtivar={(l) => { setSel(new Set([l.id])); setForm(l); }} aoMenu={(_, pos) => setMenu(pos)}
              aoExcluir={() => { if (selecionados.length) setConfirmar({ tipo: "excluir", alvos: selecionados }); }}
              destaque={(l) => (l.vencido ? "perigo" : vencendo(l) ? "aviso" : undefined)} vazio={vazio} />
          )}
          {visiveis.length > 0 && (
            <p className="boletos-rodape" aria-live="polite">
              {plural(visiveis.length, "boleto na lista", "boletos na lista")} · A receber (sem protestados): {reais(totalAbertos)} · Protestados: {reais(totalProtestados)}
            </p>
          )}
        </div>
        {painel}
      </div>

      {menu && <Menu acoes={[...acoesLinha, ...mais]} posicao={menu} aoFechar={() => setMenu(null)} />}
      {envio && (
        <Enviar boleto={envio} abrir={abrir} aoFechar={() => { setEnvio(null); recarregar(); }}
          aoEnviado={(para) => { avisar(`Boleto de ${envio.nome} enviado para ${juntar(para)}.`, { acoes: [{ rotulo: "Ver enviados", aoClicar: () => abrir("enviar-notas", "enviados") }] }); setEnvio(null); recarregar(); atualizarInicio(); }} />
      )}
      <Confirmar
        aberto={confirmar?.tipo === "excluir"}
        titulo={confirmar?.alvos.length === 1
          ? `Excluir o boleto de ${confirmar.alvos[0].nome}, ${reais(confirmar.alvos[0].valor)}, vencimento ${isoParaBr(confirmar.alvos[0].validade)}?`
          : `Excluir ${plural(confirmar?.alvos.length ?? 0, "boleto", "boletos")}?`}
        perigo={confirmar?.alvos.length === 1 ? "Excluir boleto" : `Excluir ${plural(confirmar?.alvos.length ?? 0, "boleto", "boletos")}`}
        alternativa={confirmar?.alvos.some((b) => b.estado !== 2)
          ? { rotulo: "Cancelar boleto", aoClicar: () => setConfirmar((c) => c && { tipo: "cancelar", alvos: c.alvos.filter((b) => b.estado !== 2) }) }
          : undefined}
        aoConfirmar={() => confirmar && excluir(confirmar.alvos)} aoVoltar={() => setConfirmar(null)}>
        <p>{confirmar?.alvos.length === 1 ? "Ele vai para a Lixeira e pode ser restaurado" : "Eles vão para a Lixeira e podem ser restaurados"} por 30 dias. O PDF continua na pasta.</p>
        {confirmar?.alvos.some((b) => b.estado !== 2) && <p>Se só não vai mais ser cobrado, use Cancelar boleto.</p>}
        {foraDaVista > 0 && <p>{foraDaVista === 1 ? "1 deles não aparece" : `${foraDaVista} deles não aparecem`} no filtro atual.</p>}
      </Confirmar>
      <Confirmar
        aberto={confirmar?.tipo === "cancelar"}
        titulo={confirmar?.alvos.length === 1 ? `Cancelar o boleto de ${confirmar.alvos[0].nome}, ${reais(confirmar.alvos[0].valor)}?` : `Cancelar ${plural(confirmar?.alvos.length ?? 0, "boleto", "boletos")}?`}
        perigo={confirmar?.alvos.length === 1 ? "Cancelar boleto" : `Cancelar ${plural(confirmar?.alvos.length ?? 0, "boleto", "boletos")}`}
        aoConfirmar={() => { const a = confirmar?.alvos ?? []; setConfirmar(null); marcar(2, a); }} aoVoltar={() => setConfirmar(null)}>
        <p>{confirmar?.alvos.length === 1 ? "Ele sai da lista a receber e fica em Cancelados." : "Eles saem da lista a receber e ficam em Cancelados."} Dá para desfazer logo depois.</p>
        {foraDaVista > 0 && <p>{foraDaVista === 1 ? "1 deles não aparece" : `${foraDaVista} deles não aparecem`} no filtro atual.</p>}
      </Confirmar>
      <Dialogo aberto={ajuda} titulo="Atalhos de Boletos" aoVoltar={() => setAjuda(false)}>
        <ListaDados itens={[
          ["Ctrl+N", "Lançar boleto"], ["Ctrl+F", "Pesquisar"], ["Enter ou duplo clique", "Editar o boleto"], ["Espaço", "Marcar a linha"],
          ["Ctrl+A", "Selecionar todos os exibidos"], ["Delete", "Excluir (vai para a Lixeira)"], ["Shift+F10 ou tecla Menu", "Mais ações da linha"],
          ["Ctrl+S ou F8", "Salvar o boleto"], ["Ctrl+Enter", "Enviar boleto ou importar, na janela aberta"], ["Ctrl+Z", "Desfazer, enquanto o aviso aparece"], ["F5", "Atualizar"],
        ]} />
      </Dialogo>
    </div>
  );
}

/** Painel do boleto selecionado (spec 5.9): dados, anexos com 'Abrir' e 'Trocar', e as ações. */
function PainelVer({ b, pastaNotas, abrir, aoEditar, aoEnviar, aoFechar, aoMudou }: {
  b: Linha;
  pastaNotas: string;
  abrir: PropsTela["abrir"];
  aoEditar: () => void;
  aoEnviar: () => void;
  aoFechar: () => void;
  aoMudou: () => void;
}) {
  const { avisar, avisarErro } = useAvisos();
  const escolher = async (acao: "trocar_pdf" | "trocar_nota", titulo: string) => {
    const [c] = await escolherArquivos(titulo, [{ nome: "PDF", extensoes: ["pdf"] }]);
    if (c) await boletos(acao, { id: b.id, caminho: c }).then(aoMudou).catch(avisarErro);
  };
  const tirarNota = () => {
    const antes = b.caminho_nfe;
    boletos("trocar_nota", { id: b.id, caminho: "" }).then(() => {
      aoMudou();
      avisar("Nota tirada deste boleto.", { desfazer: () => boletos("trocar_nota", { id: b.id, caminho: antes }).then(aoMudou).catch(avisarErro) });
    }).catch(avisarErro);
  };
  const procurarDeNovo = () =>
    boletos("salvar", { boleto: { ...b, nfe_manual: false }, forcar: true })
      .then(() => boletos<Procura>("procurar_notas"))
      .then((r) => { aoMudou(); avisar(fraseProcura(r)); })
      .catch(avisarErro);
  const botao = (rotulo: string, f: () => void, dica?: string) => <Button variant="soft" size="sm" title={dica} onClick={f}>{rotulo}</Button>;

  const pdf = !b.caminho_arquivo ? (
    <Anexo texto="Este boleto ainda não tem o PDF." botoes={botao("Escolher PDF", () => escolher("trocar_pdf", "PDF do boleto"))} />
  ) : !b.existe_pdf && !b.sem_pdf ? (
    <Anexo texto={`A pasta ${pastaDe(b.caminho_arquivo)} não foi encontrada. Pode ter sido renomeada ou estar num disco desconectado.`}
      botoes={botao("Procurar arquivo", () => escolher("trocar_pdf", "PDF do boleto"))} />
  ) : !b.existe_pdf ? (
    <Anexo texto={`O PDF ${nomeArquivo(b.caminho_arquivo)} não está mais na pasta ${pastaDe(b.caminho_arquivo)}. Pode ter sido movido ou renomeado.`}
      botoes={botao("Procurar arquivo", () => escolher("trocar_pdf", "PDF do boleto"))} />
  ) : (
    <Anexo texto={`PDF do boleto: ${nomeArquivo(b.caminho_arquivo)}`} botoes={<>
      {botao("Abrir", () => abrirArquivo(b.caminho_arquivo).catch(avisarErro))}
      {botao("Abrir pasta", () => mostrarNaPasta(b.caminho_arquivo).catch(avisarErro), b.caminho_arquivo)}
      {botao("Trocar", () => escolher("trocar_pdf", "PDF do boleto"))}
    </>} />
  );
  const escolherNota = botao("Escolher nota", () => escolher("trocar_nota", "Nota fiscal (PDF)"));
  const nota = b.caminho_nfe ? (
    b.existe_nfe ? (
      <Anexo texto={`Nota fiscal: ${nomeArquivo(b.caminho_nfe)}`} botoes={<>
        {botao("Abrir", () => abrirArquivo(b.caminho_nfe).catch(avisarErro), b.caminho_nfe)}
        {botao("Trocar", () => escolher("trocar_nota", "Nota fiscal (PDF)"))}
        {botao("Tirar", tirarNota)}
      </>} />
    ) : (
      <Anexo texto={`A nota ${nomeArquivo(b.caminho_nfe)} não está mais na pasta ${pastaDe(b.caminho_nfe)}.`}
        botoes={<>{botao("Procurar arquivo", () => escolher("trocar_nota", "Nota fiscal (PDF)"))}{botao("Tirar", tirarNota)}</>} />
    )
  ) : !pastaNotas ? (
    <Anexo texto="Para ligar as notas automaticamente, escolha a pasta das notas fiscais." botoes={<>{botao("Escolher pasta", () => abrir("ajustes", "boletos"))}{escolherNota}</>} />
  ) : b.nfe_referente ? (
    <Anexo texto={b.nfe_manual ? "Nenhuma nota ligada (tirada à mão)." : `Nenhuma nota ligada. Procuramos a nota ${b.nfe_referente} na pasta de notas e não encontramos.`}
      botoes={<>{escolherNota}{botao("Procurar de novo", procurarDeNovo)}</>} />
  ) : (
    <Anexo texto="Informe o número da nota fiscal para o programa procurar." botoes={<>{botao("Editar", aoEditar)}{escolherNota}</>} />
  );

  return (
    <PainelDetalhe titulo={b.nome} subtitulo={<Situacao tom={b.tom}>{b.situacao}</Situacao>} aoFechar={aoFechar}
      acoes={<><Button variant="soft" size="sm" onClick={aoEditar}>Editar</Button><Button variant="soft" size="sm" icon="upload" onClick={aoEnviar}>Enviar boleto</Button></>}>
      <ListaDados itens={[
        ["Valor", reais(b.valor)],
        ["Vencimento", isoParaBr(b.validade)],
        ["Situação", ESTADOS[b.estado]],
        ["Nosso número", b.nosso_numero],
        ["Nº da nota", b.nfe_referente],
        ...(b.parcela ? [["Parcela", b.parcela] as [string, string]] : []),
        ...(b.estado === 1 ? [["Recebido em", isoParaBr(b.recebido_em)] as [string, string]] : []),
        ["Enviado", b.enviado_em ? `Enviado em ${enviadoEm(b.enviado_em)}` : "Ainda não enviado por aqui"],
      ]} />
      {b.conferir && <p className="boletos-conferir"><Situacao tom="aviso">Precisa conferir</Situacao> Confira os dados com o PDF e salve.</p>}
      <div className="boletos-anexos">
        <h3 className="boletos-subtitulo">Anexos</h3>
        {pdf}
        {nota}
      </div>
    </PainelDetalhe>
  );
}

function Anexo({ texto, botoes }: { texto: string; botoes: React.ReactNode }) {
  return (
    <div className="boletos-anexo">
      <p>{texto}</p>
      <div className="boletos-anexo-botoes">{botoes}</div>
    </div>
  );
}
