import { useCallback, useEffect, useMemo, useState } from "react";
import { Alert, Button } from "../../relevo";
import {
  BarraAcoes, Cabecalho, CampoSelecao, Confirmar, Dialogo, EstadoVazio, ListaDados, Menu, MensagemErro, PainelDetalhe, Pesquisa,
  Realce, Situacao, Tabela, abrirArquivo, abrirSite, casa, chamar, copiar, documento, escolherArquivos, excluirParaLixeira,
  isoParaBr, lerAjustes, plural, reais, restaurarDaLixeira, salvarAjuste, somar, useAtalhos, useAvisos,
  type Acao, type Chave, type Coluna, type PropsTela,
} from "../../comum";
import { Busca } from "./Busca";
import { FormConta } from "./FormConta";
import { FormItem } from "./FormItem";
import { ORIGENS, comoChega, situacaoConta, type AjustesDespesas, type Conta, type Corrigir, type Item, type Linha } from "./tipos";
import "./despesas.css";

const FILTROS = [
  { valor: "todos", rotulo: "Todos os itens" },
  { valor: "faltam", rotulo: "Falta a conta do mês" },
  { valor: "a-pagar", rotulo: "Com conta a pagar" },
  { valor: "vencidas", rotulo: "Com conta vencida" },
  { valor: "vencendo", rotulo: "Vencem em até 3 dias" },
  { valor: "atencao", rotulo: "Precisam de atenção" },
  { valor: "completar", rotulo: "Contas para completar" },
  { valor: "buscam", rotulo: "Buscam sozinhas" },
  { valor: "senhas", rotulo: "Senha salva em outro computador" },
  { valor: "inativos", rotulo: "Inativos" },
];
const atencao = (l: Linha) => l.ativo && (!!l.parada || (l.metodo !== 0 && l.busca_erro) || l.completar > 0);
const PASSA: Record<string, (l: Linha) => boolean> = {
  todos: () => true,
  faltam: (l) => l.falta,
  "a-pagar": (l) => l.ativo && l.a_pagar > 0,
  vencidas: (l) => l.ativo && l.vencidas > 0,
  vencendo: (l) => l.ativo && l.vencendo > 0,
  atencao,
  completar: (l) => l.completar > 0,
  buscam: (l) => l.metodo !== 0,
  senhas: (l) => l.senha === "ilegivel",
  inativos: (l) => !l.ativo,
};
// Regra 25: ordena pelos valores reais; 'Mês da conta' e 'Vencimento' pelo vencimento da última conta.
const ORDENS = [
  { valor: "relatorio", rotulo: "Ordem do relatório" },
  { valor: "nome", rotulo: "Item" },
  { valor: "vencimento", rotulo: "Mês da conta e vencimento" },
  { valor: "valor", rotulo: "Valor" },
  { valor: "situacao", rotulo: "Situação" },
  { valor: "como", rotulo: "Como chega" },
];
const PESO_TOM: Record<string, number> = { perigo: 0, aviso: 1, neutro: 2, info: 2, sucesso: 3 };
const comparar: Record<string, (a: Linha, b: Linha) => number> = {
  relatorio: (a, b) => a.ordem - b.ordem || a.nome.localeCompare(b.nome, "pt-BR"),
  nome: (a, b) => a.nome.localeCompare(b.nome, "pt-BR"),
  vencimento: (a, b) => (a.contas[0]?.vencimento ?? "").localeCompare(b.contas[0]?.vencimento ?? ""),
  valor: (a, b) => {
    const d = somar([a.contas[0]?.valor ?? "0", "-" + (b.contas[0]?.valor ?? "0")]);
    return d.startsWith("-") ? -1 : d === "0" ? 0 : 1;
  },
  situacao: (a, b) => PESO_TOM[a.situacao.tom] - PESO_TOM[b.situacao.tom] || a.situacao.texto.localeCompare(b.situacao.texto, "pt-BR"),
  como: (a, b) => comoChega(a).localeCompare(comoChega(b), "pt-BR"),
};

const contaVazia = (l: Linha): Conta => ({
  id: 0, despesa_id: l.id, competencia: "", vencimento: l.vencimento_sugerido, valor: "0", linha_digitavel: "", situacao: 0,
  caminho_arquivo: "", origem: 0, coletado_em: "", mes: "", completar: false,
});
const itemNovo = (): Item => ({
  id: 0, nome: "", fornecedor: "", forma: 0, metodo: 0, url_portal: "", identificador: "", documento: "", login: "", dia_vencimento: 0,
  padrao_arquivo: "", email_remetente: "", email_assunto: "", config_http: "", observacoes: "", ativo: true, ordem: 0,
});
const pastaDe = (c: string) => c.replace(/[\\/][^\\/]*$/, "");
const nomeArquivo = (c: string) => c.split(/[\\/]/).pop() ?? c;

/** Despesas (spec 6.5): o que falta, o que venceu, onde e com que senha tirar cada 2ª via. */
export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [linhas, setLinhas] = useState<Linha[] | null>(null);
  const [erroLista, setErroLista] = useState<unknown>(null);
  const [ajustes, setAjustes] = useState<AjustesDespesas | null>(null);
  const [faixaFechada, setFaixaFechada] = useState(true);
  const [busca, setBusca] = useState("");
  const [mostrar, setMostrar] = useState("todos");
  const [ordem, setOrdem] = useState("relatorio");
  const [desc, setDesc] = useState(false);
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [selContas, setSelContas] = useState<Set<Chave>>(new Set());
  const [menu, setMenu] = useState<{ pos: { x: number; y: number }; contas: boolean } | null>(null);
  const [formItem, setFormItem] = useState<{ item: Item; senha: Linha["senha"]; foco?: string } | null>(null);
  const [formConta, setFormConta] = useState<{ conta: Conta; nome: string } | null>(null);
  const [buscando, setBuscando] = useState<Linha[] | null>(null);
  const [nadaABuscar, setNadaABuscar] = useState(false);
  const [excluirItem, setExcluirItem] = useState<Linha | null>(null);
  const [excluirContas, setExcluirContas] = useState<Conta[] | null>(null);

  const carregar = useCallback(async () => {
    try {
      setLinhas(await chamar<Linha[]>("despesas", "listar"));
      setErroLista(null);
    } catch (e) {
      setErroLista(e);
    }
    chamar<AjustesDespesas>("despesas", "ler_ajustes").then(setAjustes).catch(() => {});
  }, []);
  useEffect(() => {
    lerAjustes(["despesas_para_comecar_fechado"]).then((a) => setFaixaFechada(a.despesas_para_comecar_fechado === "1")).catch(() => {});
  }, []);
  // Lê de novo ao voltar para a tela (Ajustes ou a Lixeira podem ter mudado algo).
  useEffect(() => { if (ativo) carregar(); }, [ativo, carregar]);
  useEffect(() => {
    if (filtro && filtro in PASSA) { setMostrar(filtro); setBusca(""); }
  }, [filtro, pedido]);

  const depois = useCallback(async () => { await carregar(); atualizarInicio(); }, [carregar, atualizarInicio]);

  const todas = useMemo(() => linhas ?? [], [linhas]);
  const visiveis = useMemo(() => {
    const l = todas.filter((x) => PASSA[mostrar](x) && casa([x.pesquisa], busca));
    const f = comparar[ordem];
    return l.sort((a, b) => (desc ? -1 : 1) * f(a, b) || comparar.relatorio(a, b));
  }, [todas, mostrar, busca, ordem, desc]);
  const item = todas.find((l) => sel.has(l.id)) ?? null;
  const contasSel = item?.contas.filter((c) => selContas.has(c.id)) ?? [];
  useEffect(() => setSelContas(new Set()), [item?.id]);

  const ativos = todas.filter((l) => l.ativo);
  const nFaltam = ativos.filter((l) => l.falta).length;
  const nVencidas = ativos.reduce((t, l) => t + l.vencidas, 0);
  const nVencendo = ativos.reduce((t, l) => t + l.vencendo, 0);
  const nAtencao = todas.filter(atencao).length;
  const ilegiveis = todas.filter((l) => l.senha === "ilegivel").length;
  // Q-D7: o total do rodapé soma só a última conta de cada item, como no programa antigo.
  const ultimasAPagar = visiveis.map((l) => l.contas[0]).filter((c) => c && c.situacao === 0);
  const passos = [!!ajustes?.pasta, !!ajustes?.usuario, todas.some((l) => l.senha === "sim")];

  // ——— Ações ———
  const cadastrar = () => setFormItem({ item: itemNovo(), senha: "nao" });
  const editar = (l: Linha, foco?: string) => setFormItem({ item: l, senha: l.senha, foco });
  const lancar = (l: Linha) => setFormConta({ conta: contaVazia(l), nome: l.nome });
  const corrigir = (l: Linha, c: Corrigir) => {
    setBuscando(null);
    if (c.onde === "ajustes") abrir("ajustes", "despesas");
    else editar(l, { "Escolher um PDF de exemplo": "pdf-exemplo", "Escolher um e-mail de exemplo": "email-exemplo", "Abrir item": "roteiro" }[c.botao] ?? "metodo");
  };
  const buscarItens = (lista: Linha[]) => {
    if (!lista.length) setNadaABuscar(true);
    else setBuscando(lista);
  };
  const buscarTodos = () => buscarItens(todas.filter((l) => l.ativo && l.metodo !== 0));
  const buscarEste = (l: Linha) => {
    if (l.metodo !== 0) return buscarItens([l]);
    avisarErro(`${l.nome} ainda não chega sozinho. Escolha como a conta chega e o programa passa a buscá-la.`,
      [{ rotulo: "Configurar agora", aoClicar: () => editar(l, "metodo") }]);
  };

  const abrirSiteDo = (l: Linha) => {
    if (!l.url_portal.trim()) {
      avisarErro(`Este item não tem site cadastrado.${l.observacoes.trim() ? ` Como tirar a 2ª via: ${l.observacoes.trim()}` : ""}`, [{ rotulo: "Adicionar site", aoClicar: () => editar(l) }]);
      return;
    }
    abrirSite(l.url_portal.trim()).catch(() =>
      avisarErro("Não conseguimos abrir o site deste item. Confira o endereço (precisa começar com https://).", [{ rotulo: "Corrigir endereço", aoClicar: () => editar(l) }]));
  };
  const copiarLogin = (l: Linha) => {
    if (!l.login) return avisarErro("Este item ainda não tem login.", [{ rotulo: "Adicionar login", aoClicar: () => editar(l, "senha") }]);
    copiar(l.login).then(() => avisar("Login copiado."), avisarErro);
  };
  const copiarSenha = (l: Linha) => {
    if (l.senha === "nao") return avisarErro("Este item ainda não tem senha.", [{ rotulo: "Adicionar senha", aoClicar: () => editar(l, "senha") }]);
    chamar("despesas", "copiar_senha", { id: l.id })
      .then(() => avisar("Senha copiada. Ela sai da área de transferência em 30 segundos."))
      .catch((e) => avisarErro(e, [{ rotulo: "Digitar senha", aoClicar: () => editar(l, "senha") }]));
  };
  const copiarCodigo = (c: Conta | undefined, l: Linha, qual = "A conta") => {
    if (!c) return avisarErro("Este item ainda não tem conta.", [{ rotulo: "Lançar conta", aoClicar: () => lancar(l) }]);
    if (!c.linha_digitavel) {
      return avisarErro(`${qual} não tem código de barras. Abra a conta e cole o código, ou leia o PDF.`, [{ rotulo: "Editar conta", aoClicar: () => setFormConta({ conta: c, nome: l.nome }) }]);
    }
    copiar(c.linha_digitavel).then(() => avisar("Código copiado."), avisarErro);
  };
  const copiarTexto = (texto: string, frase: string) => copiar(texto).then(() => avisar(frase), avisarErro);

  const marcar = async (l: Linha, contas: Conta[], situacao: number) => {
    // Conta cancelada não vira paga por aqui (spec 6.5, 'Marcar paga').
    const mudam = contas.filter((c) => c.situacao !== situacao && !(situacao === 1 && c.situacao === 2));
    if (!mudam.length) return;
    try {
      await chamar("despesas", "marcar", { ids: mudam.map((c) => c.id), situacao });
      const quais = mudam.length === 1 ? `Conta de ${mudam[0].mes}` : plural(mudam.length, "conta", "contas");
      avisar(`${quais} de ${l.nome} marcada${mudam.length === 1 ? "" : "s"} como ${situacao === 1 ? "paga" : "a pagar"}.`, {
        desfazer: async () => {
          for (const c of mudam) await chamar("despesas", "marcar", { ids: [c.id], situacao: c.situacao });
          await depois();
        },
      });
      await depois();
    } catch (e) {
      avisarErro(e);
    }
  };
  const marcarUltimaPaga = (l: Linha) => {
    const u = l.contas[0];
    if (!u) return avisarErro("Este item ainda não tem conta.", [{ rotulo: "Lançar conta", aoClicar: () => lancar(l) }]);
    if (u.situacao === 2) return avisarErro("A última conta está cancelada. Abra a conta se quiser mudar a situação.");
    if (u.situacao === 1) return avisar(`A conta de ${u.mes} de ${l.nome} já está paga.`);
    marcar(l, [u], 1);
  };
  const ativar = async (l: Linha, valor: boolean) => {
    setExcluirItem(null);
    try {
      await chamar("despesas", "ativar", { id: l.id, ativo: valor });
      avisar(valor ? `${l.nome} reativado.` : `${l.nome} desativado. Itens inativos não são buscados nem contados como pendentes.`, {
        desfazer: async () => { await chamar("despesas", "ativar", { id: l.id, ativo: !valor }); await depois(); },
      });
      await depois();
    } catch (e) {
      avisarErro(e);
    }
  };
  const confirmarExcluirItem = async () => {
    const l = excluirItem!;
    setExcluirItem(null);
    try {
      await excluirParaLixeira("despesas", [l.id]);
      setSel(new Set());
      avisar(`${l.nome} foi para a Lixeira, com as contas dele.`, { desfazer: async () => { await restaurarDaLixeira("despesas", [l.id]); await depois(); } });
      await depois();
    } catch (e) {
      avisarErro(e);
    }
  };
  const confirmarExcluirContas = async () => {
    const cs = excluirContas!;
    setExcluirContas(null);
    try {
      const ids = cs.map((c) => c.id);
      await excluirParaLixeira("despesas_lancamentos", ids);
      setSelContas(new Set());
      avisar(`${cs.length === 1 ? `Conta de ${cs[0].mes}` : plural(cs.length, "conta", "contas")} na Lixeira. O PDF continua na pasta.`, {
        desfazer: async () => { await restaurarDaLixeira("despesas_lancamentos", ids); await depois(); },
      });
      await depois();
    } catch (e) {
      avisarErro(e);
    }
  };
  const procurarPdf = async (c: Conta) => {
    const [p] = await escolherArquivos("Escolha o PDF desta conta", [{ nome: "PDF", extensoes: ["pdf"] }]);
    if (!p) return;
    try {
      await chamar("despesas", "anexar_pdf", { id: c.id, caminho: p });
      avisar("PDF anexado à conta.");
      await carregar();
    } catch (e) {
      avisarErro(e);
    }
  };
  const abrirPdf = (c: Conta) => {
    if (!c.caminho_arquivo) return avisarErro("Esta conta não tem PDF.", [{ rotulo: "Anexar PDF", aoClicar: () => procurarPdf(c) }]);
    abrirArquivo(c.caminho_arquivo).catch(() =>
      avisarErro(`O PDF desta conta não está mais em ${pastaDe(c.caminho_arquivo)}.`, [{ rotulo: "Procurar arquivo", aoClicar: () => procurarPdf(c) }]));
  };

  const semItem = item ? undefined : "Escolha um item na lista";
  const acoesItem: Acao[] = [
    { rotulo: "Cadastrar item", icone: "plus", aoClicar: cadastrar },
    { rotulo: "Lançar conta", atalho: "Ctrl+N", aoClicar: () => item && lancar(item), indisponivel: semItem },
    { rotulo: "Editar item", aoClicar: () => item && editar(item), indisponivel: semItem },
    { rotulo: "Abrir site", aoClicar: () => item && abrirSiteDo(item), indisponivel: semItem },
    { rotulo: "Buscar este item", aoClicar: () => item && buscarEste(item), indisponivel: semItem },
  ];
  const maisItem: Acao[] = [
    { rotulo: "Copiar login", aoClicar: () => item && copiarLogin(item), indisponivel: semItem },
    { rotulo: "Copiar senha", aoClicar: () => item && copiarSenha(item), indisponivel: semItem },
    { rotulo: "Copiar código de barras", aoClicar: () => item && copiarCodigo(item.contas[0], item, "A última conta"), indisponivel: semItem },
    { rotulo: "Marcar última conta como paga", aoClicar: () => item && marcarUltimaPaga(item), indisponivel: semItem },
    item?.ativo === false
      ? { rotulo: "Reativar item", aoClicar: () => item && ativar(item, true) }
      : { rotulo: "Desativar item", aoClicar: () => item && ativar(item, false), indisponivel: semItem },
    { rotulo: "Excluir item", perigo: true, aoClicar: () => item && setExcluirItem(item), indisponivel: semItem },
  ];
  const semConta = contasSel.length ? undefined : "Escolha uma conta";
  const umaConta = contasSel.length === 1 ? undefined : semConta ?? "Escolha só uma conta";
  const acoesConta: Acao[] = [
    { rotulo: "Lançar conta", aoClicar: () => item && lancar(item) },
    { rotulo: "Marcar paga", aoClicar: () => item && marcar(item, contasSel, 1), indisponivel: semConta ?? (contasSel.some((c) => c.situacao === 0) ? undefined : "Nenhuma das escolhidas está a pagar") },
    { rotulo: "Marcar a pagar", aoClicar: () => item && marcar(item, contasSel, 0), indisponivel: semConta ?? (contasSel.some((c) => c.situacao !== 0) ? undefined : "Todas as escolhidas já estão a pagar") },
    { rotulo: "Copiar código", aoClicar: () => item && copiarCodigo(contasSel[0], item), indisponivel: umaConta },
    { rotulo: "Abrir PDF", aoClicar: () => abrirPdf(contasSel[0]), indisponivel: umaConta },
    { rotulo: "Editar conta", aoClicar: () => item && setFormConta({ conta: contasSel[0], nome: item.nome }), indisponivel: umaConta },
  ];
  const maisConta: Acao[] = [
    { rotulo: "Anexar PDF", aoClicar: () => procurarPdf(contasSel[0]), indisponivel: umaConta },
    { rotulo: contasSel.length > 1 ? `Excluir ${contasSel.length} contas` : "Excluir conta", perigo: true, aoClicar: () => setExcluirContas(contasSel), indisponivel: semConta },
  ];

  useAtalhos(ativo && !formItem && !formConta && !buscando, {
    "Ctrl+N": () => (item ? lancar(item) : cadastrar()),
    F5: () => { carregar(); },
  });

  // Título da coluna ordena; clicar de novo inverte. 'Mês da conta' e 'Vencimento' ordenam pelo vencimento (regra 25).
  const ordenavel = (k: string) => ({
    ordem: k === ordem ? (desc ? "descending" : "ascending") : "none",
    aoOrdenar: () => { if (k === ordem) setDesc(!desc); else { setOrdem(k); setDesc(false); } },
  } as const);
  const colunas: Coluna<Linha>[] = [
    {
      id: "nome", titulo: "Item", ...ordenavel("nome"),
      celula: (l) => (
        <span>
          <Realce texto={l.nome} consulta={busca} />
          {l.fornecedor && <span className="ink-muted"> · <Realce texto={l.fornecedor} consulta={busca} /></span>}
        </span>
      ),
    },
    { id: "mes", titulo: "Mês da conta", ...ordenavel("vencimento"), largura: "8rem", celula: (l) => l.contas[0]?.mes || "—" },
    { id: "venc", titulo: "Vencimento", ...ordenavel("vencimento"), largura: "8rem", celula: (l) => (l.contas[0] ? isoParaBr(l.contas[0].vencimento) : "—") },
    { id: "valor", titulo: "Valor", ...ordenavel("valor"), largura: "8rem", alinhar: "fim", celula: (l) => (l.contas[0] ? reais(l.contas[0].valor) : "—") },
    { id: "situacao", titulo: "Situação", ...ordenavel("situacao"), largura: "12rem", celula: (l) => <Situacao tom={l.situacao.tom}>{l.situacao.texto}</Situacao> },
    { id: "como", titulo: "Como chega", ...ordenavel("como"), largura: "13rem", celula: (l) => comoChega(l) },
  ];
  const colunasConta: Coluna<Conta>[] = [
    { id: "mes", titulo: "Mês da conta", largura: "8rem", celula: (c) => c.mes },
    { id: "venc", titulo: "Vencimento", largura: "8rem", celula: (c) => isoParaBr(c.vencimento) },
    { id: "valor", titulo: "Valor", largura: "8rem", alinhar: "fim", celula: (c) => reais(c.valor) },
    { id: "situacao", titulo: "Situação", largura: "12rem", celula: (c) => { const s = situacaoConta(c); return <Situacao tom={s.tom}>{s.texto}</Situacao>; } },
    { id: "origem", titulo: "Veio por", largura: "6rem", celula: (c) => ORIGENS[c.origem] ?? "—" },
    { id: "pdf", titulo: "PDF", celula: (c) => (c.caminho_arquivo ? <span title={c.caminho_arquivo}>{nomeArquivo(c.caminho_arquivo)}</span> : "—") },
  ];

  const contador = (texto: string, n: number, f: string, tom: "perigo" | "aviso") =>
    n > 0 && (
      <button type="button" className="desp-contador" aria-pressed={mostrar === f} onClick={() => setMostrar(mostrar === f ? "todos" : f)}>
        <Situacao tom={tom}>{texto}</Situacao>
      </button>
    );
  const valorComAcao = (texto: React.ReactNode, botao: React.ReactNode) => <span className="desp-valor-acao"><span>{texto}</span>{botao}</span>;

  return (
    <div className="desp">
      <Cabecalho modulo="despesas" abrir={abrir}>
        <Button variant="soft" size="sm" aria-keyshortcuts="F5" onClick={() => carregar()}>Atualizar</Button>
      </Cabecalho>

      {!faixaFechada && linhas && passos.some((p) => !p) && (
        <Alert tone="info" title={`Seus ${plural(todas.length, "item", "itens")} de despesa já estão aqui. Para começar: ${passos.filter(Boolean).length} de 3 feitos`}
          onClose={() => { setFaixaFechada(true); salvarAjuste("despesas_para_comecar_fechado", "1").catch(() => {}); }}>
          <ol className="desp-passos">
            <li>{passos[0] ? "Feito: c" : "C"}onfirme a pasta onde você salva as 2ª vias.{" "}
              {!passos[0] && <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "despesas")}>Confirmar pasta</Button>}</li>
            <li>{passos[1] ? "Feito: i" : "I"}nforme o e-mail onde as contas chegam (opcional).{" "}
              {!passos[1] && <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "despesas")}>Informar e-mail</Button>}</li>
            <li>{passos[2] ? "Feito: p" : "P"}reencha login e senha dos sites que você usa, em Editar item.</li>
          </ol>
        </Alert>
      )}
      {ilegiveis > 0 && mostrar !== "senhas" && (
        <Alert tone="warning" title={`As senhas foram salvas em outro computador. ${plural(ilegiveis, "item precisa", "itens precisam")} da senha de novo${ajustes?.senha === "ilegivel" ? ", e o e-mail também" : ""}.`}>
          <Button variant="soft" size="sm" onClick={() => setMostrar("senhas")}>Revisar</Button>
        </Alert>
      )}

      <div className="desp-contadores" role="group" aria-label="Resumo">
        {contador(nFaltam === 1 ? "Falta 1 conta" : `Faltam ${nFaltam} contas`, nFaltam, "faltam", "aviso")}
        {contador(nVencidas === 1 ? "1 vencida" : `${nVencidas} vencidas`, nVencidas, "vencidas", "perigo")}
        {contador(nVencendo === 1 ? "1 vence em até 3 dias" : `${nVencendo} vencem em até 3 dias`, nVencendo, "vencendo", "aviso")}
        {contador(`Precisam de atenção: ${nAtencao}`, nAtencao, "atencao", "aviso")}
      </div>

      <div className="desp-filtros">
        <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo} rotulo="Pesquisar itens" />
        <CampoSelecao rotulo="Mostrar" valor={mostrar} aoMudar={setMostrar} opcoes={FILTROS} />
        <CampoSelecao rotulo="Ordenar por" valor={ordem} aoMudar={setOrdem} opcoes={ORDENS} />
        <Button variant="soft" size="sm" onClick={() => setDesc(!desc)}>{desc ? "Ordem decrescente" : "Ordem crescente"}</Button>
      </div>

      <BarraAcoes destaque={{ rotulo: "Buscar contas", icone: "download", aoClicar: buscarTodos }} acoes={acoesItem} mais={maisItem}
        resumo={`${plural(visiveis.length, "item", "itens")} · A pagar: ${reais(somar(ultimasAPagar.map((c) => c.valor)))} em ${plural(ultimasAPagar.length, "conta", "contas")} (a última de cada item)`} />

      {erroLista !== null ? (
        <MensagemErro erro={erroLista} acoes={<Button variant="soft" size="sm" onClick={() => carregar()}>Tentar de novo</Button>} />
      ) : (
        <div className="area-lista">
          <div className="desp-esquerda">
            <Tabela rotulo="Itens de despesa" colunas={colunas} linhas={visiveis} chave={(l) => l.id} selecionadas={sel} aoSelecionar={setSel}
              aoAtivar={(l) => editar(l)} aoMenu={(_, pos) => setMenu({ pos, contas: false })} aoExcluir={() => item && setExcluirItem(item)}
              destaque={(l) => (l.situacao.tom === "perigo" ? "perigo" : l.situacao.tom === "aviso" ? "aviso" : undefined)}
              vazio={linhas === null ? <p className="ink-muted" aria-live="polite">Carregando…</p> : todas.length === 0 ? (
                <EstadoVazio caso="nunca" titulo="Nenhum item de despesa." acoes={<Button variant="soft" size="sm" onClick={cadastrar}>Cadastrar item</Button>} />
              ) : (
                <EstadoVazio caso="filtro" titulo="Nenhum item com esse filtro."
                  acoes={<Button variant="soft" size="sm" onClick={() => { setBusca(""); setMostrar("todos"); }}>Limpar filtros</Button>} />
              )} />

            {item && (
              <section className="desp-contas" aria-label={`Contas de ${item.nome}`}>
                <h2 className="desp-titulo-secao">Contas de {item.nome}</h2>
                <BarraAcoes acoes={acoesConta} mais={maisConta}
                  resumo={contasSel.length ? `${plural(contasSel.length, "conta escolhida", "contas escolhidas")} · ${reais(somar(contasSel.map((c) => c.valor)))}` : undefined} />
                <Tabela rotulo={`Contas de ${item.nome}`} colunas={colunasConta} linhas={item.contas} chave={(c) => c.id} multipla
                  nomeLinha={(c) => `conta de ${c.mes}`} selecionadas={selContas} aoSelecionar={setSelContas}
                  aoAtivar={(c) => setFormConta({ conta: c, nome: item.nome })} aoMenu={(_, pos) => setMenu({ pos, contas: true })}
                  aoExcluir={() => { if (contasSel.length) setExcluirContas(contasSel); }}
                  destaque={(c) => { const t = situacaoConta(c).tom; return t === "perigo" || t === "aviso" ? t : undefined; }}
                  vazio={
                    <EstadoVazio caso="nunca" titulo="Nenhuma conta registrada para este item."
                      acoes={<>
                        <Button variant="soft" size="sm" onClick={() => lancar(item)}>Lançar conta</Button>
                        {item.metodo !== 0 && item.ativo && <Button variant="soft" size="sm" onClick={() => buscarItens([item])}>Buscar agora</Button>}
                      </>} />
                  } />
              </section>
            )}
          </div>

          {item ? (
            <PainelDetalhe titulo={item.nome} subtitulo={`${item.fornecedor ? item.fornecedor + " · " : ""}${comoChega(item)}`} aoFechar={() => setSel(new Set())}
              acoes={<>
                <Button variant="soft" size="sm" onClick={() => lancar(item)}>Lançar conta</Button>
                <Button variant="soft" size="sm" onClick={() => editar(item)}>Editar item</Button>
                {item.ativo
                  ? <Button variant="soft" size="sm" onClick={() => ativar(item, false)}>Desativar</Button>
                  : <Button variant="soft" size="sm" onClick={() => ativar(item, true)}>Reativar</Button>}
              </>}>
              <Situacao tom={item.situacao.tom}>{item.situacao.texto}</Situacao>
              {!item.ativo && <p className="ink-muted">Itens inativos não são buscados nem contados como pendentes.</p>}
              {item.parada && item.corrigir && (
                <Alert tone="warning" title="A busca deste item está parada">
                  <p>{item.parada}</p>
                  <Button variant="soft" size="sm" onClick={() => corrigir(item, item.corrigir!)}>{item.corrigir.botao}</Button>
                </Alert>
              )}
              {item.metodo !== 0 && item.busca_em && (
                <p className="ink-muted">Última busca em {isoParaBr(item.busca_em.slice(0, 10))} às {item.busca_em.slice(11, 16)}: {item.busca_resultado}</p>
              )}
              {item.metodo !== 0 && item.ativo && !item.parada && (
                <span><Button variant="soft" size="sm" onClick={() => buscarItens([item])}>Buscar este item</Button></span>
              )}

              <h3 className="desp-titulo-secao">Acesso</h3>
              <ListaDados itens={[
                ["Site", item.url_portal
                  ? valorComAcao(<span className="caminho-curto">{item.url_portal}</span>, <Button variant="soft" size="sm" onClick={() => abrirSiteDo(item)}>Abrir site</Button>)
                  : valorComAcao(<span className="ink-muted">Sem site</span>, <Button variant="soft" size="sm" onClick={() => editar(item)}>Adicionar site</Button>)],
                ["Login", item.login ? valorComAcao(item.login, <Button variant="soft" size="sm" aria-label="Copiar login" onClick={() => copiarLogin(item)}>Copiar</Button>) : ""],
                ["Senha", item.senha === "sim"
                  ? valorComAcao("Guardada", <Button variant="soft" size="sm" aria-label="Copiar senha" onClick={() => copiarSenha(item)}>Copiar</Button>)
                  : item.senha === "ilegivel"
                    ? valorComAcao("Senha salva em outro computador. Digite de novo.", <Button variant="soft" size="sm" onClick={() => editar(item, "senha")}>Digitar senha</Button>)
                    : ""],
                ["CPF/CNPJ", item.documento
                  ? valorComAcao(documento(item.documento), <Button variant="soft" size="sm" aria-label="Copiar CPF/CNPJ" onClick={() => copiarTexto(item.documento, "CPF/CNPJ copiado.")}>Copiar</Button>)
                  : ""],
                ["Código da conta", item.identificador
                  ? valorComAcao(item.identificador, <Button variant="soft" size="sm" aria-label="Copiar código da conta" onClick={() => copiarTexto(item.identificador, "Código da conta copiado.")}>Copiar</Button>)
                  : ""],
                ["Como tirar a 2ª via", item.observacoes ? <span className="desp-texto-livre">{item.observacoes}</span> : ""],
                ...(item.pasta_anexos
                  ? [["PDFs guardados em", valorComAcao(<span className="caminho-curto">{item.pasta_anexos}</span>,
                      <Button variant="soft" size="sm" onClick={() => abrirArquivo(item.pasta_anexos!).catch(() => avisarErro("Esta pasta ainda não existe: ela é criada na primeira busca."))}>Abrir pasta</Button>)] as [string, React.ReactNode]]
                  : []),
              ]} />
            </PainelDetalhe>
          ) : (
            todas.length > 0 && <aside className="painel-detalhe"><p className="ink-muted">Escolha um item na lista para ver o acesso ao site e as contas.</p></aside>
          )}
        </div>
      )}

      {menu && (
        <Menu acoes={menu.contas ? [...acoesConta, ...maisConta] : [...acoesItem, ...maisItem]} posicao={menu.pos} aoFechar={() => setMenu(null)} />
      )}

      {formItem && (
        <FormItem inicial={formItem.item} senhaGuardada={formItem.senha} foco={formItem.foco} aoVoltar={() => setFormItem(null)}
          abrirAjustes={() => { setFormItem(null); abrir("ajustes", "despesas"); }}
          aoSalvo={(id, nome) => {
            setFormItem(null);
            setSel(new Set([id]));
            avisar(formItem.item.id ? `${nome} salvo.` : `${nome} cadastrado.`);
            depois();
          }} />
      )}
      {formConta && (
        <FormConta inicial={formConta.conta} nomeItem={formConta.nome} aoVoltar={() => setFormConta(null)}
          aoSalvo={(texto) => { setFormConta(null); avisar(texto); depois(); }} />
      )}
      {buscando && (
        <Busca itens={buscando}
          aoFechar={() => { setBuscando(null); depois(); }}
          aoCorrigir={(l, c) => { depois(); corrigir(l, c); }}
          aoCompletar={async (l, contaId) => {
            setBuscando(null);
            try {
              const atual = await chamar<Linha[]>("despesas", "listar");
              setLinhas(atual);
              const c = atual.find((x) => x.id === l.id)?.contas.find((x) => x.id === contaId);
              if (c) { setSel(new Set([l.id])); setFormConta({ conta: c, nome: l.nome }); }
              atualizarInicio();
            } catch (e) {
              avisarErro(e);
            }
          }} />
      )}

      <Dialogo aberto={nadaABuscar} titulo="Nenhuma conta está configurada para chegar sozinha" aoVoltar={() => setNadaABuscar(false)} rotuloVoltar="Agora não"
        acoes={<Button variant="soft" size="sm" onClick={() => {
          setNadaABuscar(false);
          const alvo = item ?? todas.find((l) => l.ativo && (l.forma === 1 || l.forma === 0));
          if (alvo) editar(alvo, "metodo");
        }}>Configurar busca</Button>}>
        <p>Comece pelas que chegam por e-mail ou que você baixa do site.</p>
      </Dialogo>

      <Confirmar aberto={excluirItem !== null} titulo={excluirItem?.contas.length ? `Excluir ${excluirItem.nome} e ${plural(excluirItem.contas.length, "conta registrada", "contas registradas")} nele?` : `Excluir ${excluirItem?.nome ?? ""}?`}
        perigo="Excluir item" aoConfirmar={confirmarExcluirItem} aoVoltar={() => setExcluirItem(null)}
        alternativa={excluirItem?.ativo ? { rotulo: "Desativar", aoClicar: () => ativar(excluirItem, false) } : undefined}>
        <p>Vai para a Lixeira e pode ser restaurado por 30 dias. Os PDFs continuam na pasta. Se quiser só parar de acompanhar, use Desativar.</p>
      </Confirmar>
      <Confirmar aberto={excluirContas !== null}
        titulo={excluirContas?.length === 1 ? `Excluir a conta de ${excluirContas[0].mes} (${reais(excluirContas[0].valor)})?` : `Excluir ${plural(excluirContas?.length ?? 0, "conta", "contas")}?`}
        perigo={excluirContas && excluirContas.length > 1 ? `Excluir ${excluirContas.length} contas` : "Excluir conta"}
        aoConfirmar={confirmarExcluirContas} aoVoltar={() => setExcluirContas(null)}>
        <p>O PDF continua na pasta. Vai para a Lixeira e pode ser restaurada por 30 dias.</p>
        {excluirContas?.some((c) => c.origem !== 0) && (
          <p>{excluirContas.length === 1 && excluirContas[0].caminho_arquivo ? `Ela veio do arquivo ${nomeArquivo(excluirContas[0].caminho_arquivo)}. ` : "Veio da busca. "}
            Enquanto estiver na Lixeira, a próxima busca não a traz de volta.</p>
        )}
      </Confirmar>
    </div>
  );
}
