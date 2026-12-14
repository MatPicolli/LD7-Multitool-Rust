import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, IconButton, Tabs } from "../../relevo";
import {
  BarraAcoes, Cabecalho, CampoSelecao, Confirmar, Dialogo, EstadoVazio, ListaDados, Menu, MensagemErro, PainelDetalhe, Pesquisa, Realce,
  Situacao, Tabela, abrirArquivo, casa, copiar, documento, excluirParaLixeira, isoParaBr, mostrarNaPasta, plural, restaurarDaLixeira,
  useAtalhos, useAvisos, type Acao, type Chave, type Coluna, type PropsTela,
} from "../../comum";
import { FormCliente, type Salvo } from "./FormCliente";
import { Importar, type Resultado } from "./Importar";
import { AbaRepresentantes } from "./Representantes";
import { FISICA, camposPesquisa, cl, docDe, mascara, nomeRep, type Cliente, type Dono, type Representante } from "./tipos";
import "./clientes.css";

type FiltroSituacao = "todos" | "ativos" | "inativos";

const ORDENS: Record<string, { rotulo: string; coluna: string; chave: (c: Cliente) => string }> = {
  razao: { rotulo: "Razão social", coluna: "razao", chave: (c) => c.razao_social },
  codigo: { rotulo: "Código", coluna: "codigo", chave: (c) => c.codigo },
  cidade: { rotulo: "Cidade", coluna: "cidade", chave: (c) => `${c.cidade} ${c.uf}` },
  representante: { rotulo: "Representante", coluna: "rep", chave: nomeRep },
};

const ATALHOS: [string, string][] = [
  ["Ctrl+N", "Cadastrar cliente (ou representante, na aba Representantes)"],
  ["Ctrl+F", "Ir para a pesquisa"],
  ["Enter ou duplo clique", "Editar o cliente escolhido"],
  ["Ctrl+P", "Gerar a ficha do cliente escolhido"],
  ["Delete", "Excluir (vai para a Lixeira)"],
  ["Ctrl+S ou F8", "Salvar, no formulário"],
  ["Enter, no formulário", "Ir para o próximo campo"],
  ["Esc", "Voltar (pergunta se houve alteração)"],
  ["Ctrl+Z", "Desfazer, enquanto o aviso estiver na tela"],
  ["F5", "Atualizar a lista"],
  ["F1", "Ver estes atalhos"],
];

const telefone = (c: Cliente) => c.telefone1 || c.telefone2 || c.contato_telefone;
const email = (c: Cliente) => c.email1 || c.email2 || c.contato_email;

export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [clientes, setClientes] = useState<Cliente[] | null>(null);
  const [reps, setReps] = useState<Representante[]>([]);
  const [erroCarga, setErroCarga] = useState<unknown>(null);
  const [aba, setAba] = useState<"clientes" | "representantes">("clientes");

  const [busca, setBusca] = useState("");
  const [situacao, setSituacao] = useState<FiltroSituacao>("todos");
  const [repFiltro, setRepFiltro] = useState<Representante | null>(null);
  const [emDobro, setEmDobro] = useState(false);
  const [incompletos, setIncompletos] = useState(false);
  const [ordem, setOrdem] = useState("razao");
  const [desc, setDesc] = useState(false);

  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [editando, setEditando] = useState<Cliente | null>(null);
  const [excluir, setExcluir] = useState<Cliente[] | null>(null);
  const [importando, setImportando] = useState(false);
  const [ajuda, setAjuda] = useState(false);

  const carregar = useCallback(async () => {
    try {
      const r = await cl<{ clientes: Cliente[]; representantes: Representante[] }>("listar");
      setClientes(r.clientes);
      setReps(r.representantes);
      setErroCarga(null);
      return r.clientes;
    } catch (e) {
      setErroCarga(e);
      return null;
    }
  }, []);

  // Recarrega ao voltar para a tela (a Lixeira pode ter restaurado algo).
  useEffect(() => {
    if (ativo) carregar();
  }, [ativo, carregar]);

  const limparFiltros = () => {
    setBusca("");
    setSituacao("todos");
    setRepFiltro(null);
    setEmDobro(false);
  };

  // Filtros pedidos pelo Início (lista em mod.rs).
  useEffect(() => {
    if (filtro === "importar") {
      setAba("clientes");
      setImportando(true);
    } else if (filtro === "representantes-incompletos") {
      setAba("representantes");
      setIncompletos(true);
    } else if (filtro === "documento-em-dobro") {
      setAba("clientes");
      limparFiltros();
      setEmDobro(true);
    }
  }, [pedido, filtro]);

  const passa = useCallback(
    (c: Cliente) =>
      (situacao === "todos" || c.ativo === (situacao === "ativos")) &&
      (!repFiltro || c.representante_id === repFiltro.id) &&
      (!emDobro || c.documento_em_dobro) &&
      casa(camposPesquisa(c), busca),
    [situacao, repFiltro, emDobro, busca],
  );

  const visiveis = useMemo(() => {
    const k = ORDENS[ordem].chave;
    return (clientes ?? []).filter(passa).sort((a, b) => k(a).localeCompare(k(b), "pt-BR", { numeric: true, sensitivity: "base" }) * (desc ? -1 : 1));
  }, [clientes, passa, ordem, desc]);

  const escolhidos = visiveis.filter((c) => sel.has(c.id));
  const atual = escolhidos.length === 1 ? escolhidos[0] : null;
  const umSo = atual ? undefined : "Selecione um cliente na lista";
  const algum = escolhidos.length ? undefined : "Selecione um cliente na lista";
  const desativar = escolhidos.length === 0 || escolhidos.some((c) => c.ativo);

  // ——— Ações ———
  const novo = async (razao = "") => {
    try {
      const n = await cl<Cliente>("novo");
      setEditando({ ...n, razao_social: razao });
    } catch (e) {
      avisarErro(e);
    }
  };

  /** Recarrega, escolhe o cliente e rola até ele, limpando filtros que o escondiam. */
  const mostrar = async (id: number) => {
    const lista = await carregar();
    const c = lista?.find((x) => x.id === id);
    const limpou = !!c && !passa(c);
    if (limpou) limparFiltros();
    setAba("clientes");
    setSel(new Set([id]));
    requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector(".cl-lista .is-selecionada")?.scrollIntoView({ block: "nearest" })));
    return { c, limpou };
  };

  const salvo = async (s: Salvo, c: Cliente) => {
    setEditando(null);
    const { limpou } = await mostrar(s.id);
    atualizarInicio();
    let texto = `Cliente ${s.codigo} salvo.`;
    if (limpou) texto += " Filtros limpos para mostrar o registro.";
    if (c.id === 0 && s.codigo !== c.codigo) texto += ` O código ${c.codigo} foi usado por outro cadastro enquanto você preenchia; este ficou com ${s.codigo}.`;
    if (s.comissoes_nome_antigo > 0) texto += ` Há ${plural(s.comissoes_nome_antigo, "comissão", "comissões")} com o nome antigo. Elas não mudam sozinhas.`;
    avisar(texto, s.comissoes_nome_antigo > 0 ? { acoes: [{ rotulo: "Ver comissões", aoClicar: () => abrir("comissoes") }] } : undefined);
  };

  const mudarAtivo = async (lista: Cliente[], ativo: boolean) => {
    const ids = lista.filter((c) => c.ativo !== ativo).map((c) => c.id);
    if (!ids.length) return;
    try {
      await cl("ativar", { ids, ativo });
      await carregar();
      const texto = ids.length === 1 ? `Cliente ${ativo ? "reativado" : "desativado"}.` : `${ids.length} clientes ${ativo ? "reativados" : "desativados"}.`;
      avisar(texto, { desfazer: async () => { await cl("ativar", { ids, ativo: !ativo }); await carregar(); } });
    } catch (e) {
      avisarErro(e);
    }
  };

  const confirmarExclusao = async () => {
    if (!excluir) return;
    const lista = excluir;
    const ids = lista.map((c) => c.id);
    setExcluir(null);
    try {
      await excluirParaLixeira("clientes", ids);
      setSel(new Set());
      await carregar();
      atualizarInicio();
      avisar(lista.length === 1 ? `Cliente ${lista[0].codigo} excluído.` : `${lista.length} clientes excluídos.`, {
        desfazer: async () => { await restaurarDaLixeira("clientes", ids); await carregar(); atualizarInicio(); },
      });
    } catch (e) {
      avisarErro(e);
    }
  };

  const gerarFicha = async (c: Cliente) => {
    try {
      const caminho = await cl<string>("gerar_ficha", { id: c.id });
      avisar(`Ficha de ${c.razao_social} pronta.`, {
        acoes: [
          { rotulo: "Abrir", aoClicar: () => abrirArquivo(caminho).catch(avisarErro) },
          { rotulo: "Imprimir", aoClicar: () => cl("imprimir", { caminho }).then(() => avisar("Ficha enviada para a impressora."), (e) => avisarErro(e)) },
          { rotulo: "Mostrar na pasta", dica: caminho, aoClicar: () => mostrarNaPasta(caminho).catch(avisarErro) },
        ],
      });
    } catch (e) {
      avisarErro(e, [{ rotulo: "Tentar de novo", aoClicar: () => gerarFicha(c) }]);
    }
  };

  const copiarCampo = async (texto: string, oQue: string) => {
    try {
      await copiar(texto);
      avisar(`${oQue} copiado.`);
    } catch (e) {
      avisarErro(e);
    }
  };

  const restaurarDono = async (d: Dono) => {
    try {
      await restaurarDaLixeira("clientes", [d.id]);
      setEditando(null);
      const { c } = await mostrar(d.id);
      atualizarInicio();
      avisar(`Cliente ${d.codigo} restaurado.`);
      if (c) setEditando(c);
    } catch (e) {
      avisarErro(e);
    }
  };

  const abrirDono = async (id: number) => {
    const { c } = await mostrar(id);
    setEditando(c ?? null);
  };

  const importado = async (r: Resultado) => {
    setImportando(false);
    await carregar();
    atualizarInicio();
    avisar(r.resumo, {
      // Desfazer manda para a Lixeira o que acabou de entrar (nada é apagado de vez).
      desfazer: async () => {
        if (r.clientes.length) await excluirParaLixeira("clientes", r.clientes);
        if (r.representantes.length) await excluirParaLixeira("representantes", r.representantes);
        await carregar();
        atualizarInicio();
      },
      acoes: r.representantes.length ? [{ rotulo: "Ver representantes", aoClicar: () => { setAba("representantes"); setIncompletos(true); } }] : undefined,
    });
  };

  const verClientesDo = (r: Representante) => {
    limparFiltros();
    setRepFiltro(r);
    setAba("clientes");
  };

  const acoesUm: Acao[] = [
    { rotulo: "Editar", aoClicar: () => atual && setEditando(atual), indisponivel: umSo, atalho: "Enter" },
    { rotulo: "Gerar ficha", aoClicar: () => atual && gerarFicha(atual), indisponivel: umSo, atalho: "Ctrl+P" },
    { rotulo: desativar ? "Desativar" : "Reativar", aoClicar: () => mudarAtivo(escolhidos, !desativar), indisponivel: algum },
  ];
  const acoesMais: Acao[] = [
    {
      rotulo: "Copiar e-mail", aoClicar: () => atual && copiarCampo(email(atual), "E-mail"),
      indisponivel: umSo ?? (atual && !email(atual) ? "Este cliente não tem e-mail" : undefined),
    },
    {
      rotulo: "Copiar telefone", aoClicar: () => atual && copiarCampo(telefone(atual), "Telefone"),
      indisponivel: umSo ?? (atual && !telefone(atual) ? "Este cliente não tem telefone" : undefined),
    },
    { rotulo: "Importar clientes", aoClicar: () => setImportando(true) },
    { rotulo: "Excluir", aoClicar: () => escolhidos.length && setExcluir(escolhidos), indisponivel: algum, perigo: true, atalho: "Delete" },
  ];

  const livre = ativo && !editando && !excluir && !importando && !ajuda;
  useAtalhos(livre && aba === "clientes", {
    "Ctrl+N": () => novo(),
    "Ctrl+P": () => atual && gerarFicha(atual),
  });
  useAtalhos(ativo && !importando, {
    F5: () => carregar(),
    F1: () => setAjuda(true),
  });

  // ——— Tabela ———
  // Título da coluna ordena; clicar de novo inverte (o 'Ordenar por' continua como alternativa).
  const ordenavel = (col: string) => {
    const k = Object.keys(ORDENS).find((o) => ORDENS[o].coluna === col)!;
    return {
      ordem: k === ordem ? (desc ? "descending" : "ascending") : "none",
      aoOrdenar: () => { if (k === ordem) setDesc(!desc); else { setOrdem(k); setDesc(false); } },
    } as const;
  };
  const colunas: Coluna<Cliente>[] = [
    { id: "codigo", titulo: "Código", ...ordenavel("codigo"), largura: "6.5rem", celula: (c) => <Realce texto={c.codigo} consulta={busca} /> },
    {
      id: "razao", titulo: "Razão social", ...ordenavel("razao"),
      celula: (c) => (
        <>
          <Realce texto={c.razao_social} consulta={busca} />
          {c.nome_fantasia && <div className="ink-muted"><Realce texto={c.nome_fantasia} consulta={busca} /></div>}
        </>
      ),
    },
    { id: "doc", titulo: "CPF/CNPJ", largura: "12rem", celula: (c) => <Realce texto={documento(docDe(c))} consulta={busca} /> },
    { id: "cidade", titulo: "Cidade", ...ordenavel("cidade"), largura: "12rem", celula: (c) => <Realce texto={[c.cidade, c.uf].filter(Boolean).join(" / ")} consulta={busca} /> },
    { id: "rep", titulo: "Representante", ...ordenavel("rep"), largura: "11rem", celula: (c) => <Realce texto={nomeRep(c)} consulta={busca} /> },
    {
      id: "situacao", titulo: "Situação", largura: "10rem",
      celula: (c) => (
        <span className="cl-selos">
          {c.ativo ? <Situacao tom="sucesso">Ativo</Situacao> : <Situacao tom="neutro">Inativo</Situacao>}
          {c.documento_em_dobro && <Situacao tom="aviso">CPF/CNPJ em dobro</Situacao>}
        </span>
      ),
    },
  ];

  const vazio = !clientes ? null : clientes.length === 0 ? (
    <EstadoVazio caso="nunca" titulo="Nenhum cliente cadastrado ainda."
      acoes={
        <>
          <Button variant="primary" size="sm" onClick={() => novo()}>Cadastrar cliente</Button>
          <Button variant="soft" size="sm" onClick={() => setImportando(true)}>Trazer clientes do sistema antigo</Button>
        </>
      } />
  ) : situacao === "inativos" && !busca && !repFiltro && !emDobro ? (
    <EstadoVazio caso="em-dia" titulo="Nenhum cliente inativo." acoes={<Button variant="soft" size="sm" onClick={() => setSituacao("todos")}>Ver todos</Button>} />
  ) : (
    <EstadoVazio caso="filtro" titulo={busca ? `Nenhum cliente encontrado para "${busca}".` : "Nenhum cliente com esses filtros."}
      acoes={
        <>
          <Button variant="soft" size="sm" onClick={limparFiltros}>Limpar filtros</Button>
          {busca && <Button variant="soft" size="sm" onClick={() => novo(busca)}>Cadastrar "{busca}" como novo cliente</Button>}
        </>
      } />
  );

  const dados = (c: Cliente): [string, string][] =>
    (
      [
        [c.tipo_cliente === FISICA ? "CPF" : "CNPJ", documento(docDe(c))],
        ["Nome fantasia", c.nome_fantasia],
        ["Inscrição estadual", c.ie],
        ["Inscrição municipal", c.inscricao_municipal],
        ...(c.tipo_cliente === FISICA
          ? ([
              ["RG", c.rg],
              ["Estado civil", c.estado_civil],
              ["Sexo", c.sexo],
              ["Data de nascimento", c.data_nascimento ? isoParaBr(c.data_nascimento) : ""],
              ["Nacionalidade", c.nacionalidade],
              ["Naturalidade", c.naturalidade],
            ] as [string, string][])
          : []),
        ["Endereço", [c.endereco, c.numero, c.complemento].filter(Boolean).join(", ")],
        ["Bairro", c.bairro],
        ["Cidade", [c.cidade, c.uf].filter(Boolean).join(" / ")],
        ["CEP", c.cep.replace(/\D/g, "").length === 8 ? mascara(c.cep, "cep") : c.cep],
        ["Telefone", c.telefone1],
        ["Celular", c.telefone2],
        ["E-mail", c.email1],
        ["Outro e-mail", c.email2],
        ["Site", c.site],
        ["Pessoa de contato", [c.contato, c.contato_email, c.contato_telefone].filter(Boolean).join(" · ")],
        ["Representante", nomeRep(c) || "Sem representante"],
      ] as [string, string][]
    ).filter(([, v]) => v);

  const dialogoAjuda = (
    <Dialogo aberto={ajuda} titulo="Atalhos de Clientes" aoVoltar={() => setAjuda(false)}>
      <dl className="cl-atalhos">
        {ATALHOS.map(([k, o]) => (
          <div key={k}><dt><kbd>{k}</kbd></dt><dd>{o}</dd></div>
        ))}
      </dl>
    </Dialogo>
  );

  if (editando) {
    return (
      <>
        {dialogoAjuda}
          <FormCliente key={`${editando.id}-${editando.codigo}`} inicial={editando} ativo={ativo} representantes={reps}
          recarregarReps={async () => { await carregar(); }} aoSalvo={salvo} aoSair={() => setEditando(null)}
          abrirCliente={abrirDono} restaurarCliente={restaurarDono} gerarFicha={gerarFicha} />
      </>
    );
  }

  return (
    <div>
      <Cabecalho modulo="clientes" abrir={abrir}>
        <Button variant="soft" size="sm" onClick={() => setAjuda(true)} title="F1">Atalhos</Button>
      </Cabecalho>
      <Tabs aria-label="Clientes ou representantes" className="cl-abas" value={aba} onChange={(v) => setAba(v as typeof aba)}
        items={[{ value: "clientes", label: "Clientes" }, { value: "representantes", label: "Representantes" }]} />

      {erroCarga !== null && <MensagemErro erro={erroCarga} acoes={<Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>} />}

      {aba === "representantes" ? (
        <AbaRepresentantes ativo={ativo && !ajuda} lista={reps} incompletos={incompletos} setIncompletos={setIncompletos}
          verClientes={verClientesDo} recarregar={async () => { await carregar(); }} atualizarInicio={atualizarInicio} />
      ) : (
        <>
          <div className="cl-filtros">
            <Pesquisa valor={busca} aoMudar={setBusca} ativo={livre} rotulo="Pesquisar cliente" />
            <Tabs aria-label="Situação" value={situacao} onChange={(v) => setSituacao(v as FiltroSituacao)}
              items={[{ value: "todos", label: "Todos" }, { value: "ativos", label: "Ativos" }, { value: "inativos", label: "Inativos" }]} />
            <div className="cl-ordem">
              <CampoSelecao rotulo="Ordenar por" valor={ordem} aoMudar={setOrdem} opcoes={Object.entries(ORDENS).map(([valor, o]) => ({ valor, rotulo: o.rotulo }))} />
              <IconButton icon={desc ? "chevron-down" : "chevron-up"} label={desc ? "Ordem decrescente (trocar para crescente)" : "Ordem crescente (trocar para decrescente)"}
                onClick={() => setDesc(!desc)} />
            </div>
          </div>
          {(repFiltro || emDobro) && (
            <div className="cl-filtros" role="group" aria-label="Filtros aplicados">
              {repFiltro && (
                <Button variant="soft" size="sm" icon="x" onClick={() => setRepFiltro(null)} aria-label={`Tirar o filtro: representante ${repFiltro.nome}`}>
                  Representante: {repFiltro.nome}
                </Button>
              )}
              {emDobro && (
                <Button variant="soft" size="sm" icon="x" onClick={() => setEmDobro(false)} aria-label="Tirar o filtro: CPF/CNPJ em dobro">CPF/CNPJ em dobro</Button>
              )}
            </div>
          )}
          <BarraAcoes destaque={{ rotulo: "Cadastrar cliente", aoClicar: () => novo(), atalho: "Ctrl+N" }} acoes={acoesUm} mais={acoesMais}
            resumo={clientes ? (escolhidos.length > 1 ? `${plural(escolhidos.length, "selecionado", "selecionados")} de ${plural(visiveis.length, "cliente", "clientes")}` : plural(visiveis.length, "cliente", "clientes")) : undefined} />
          {!clientes && erroCarga === null ? (
            <p role="status">Carregando clientes...</p>
          ) : (
            <div className={atual ? "area-lista cl-lista" : "cl-lista"}>
              <Tabela rotulo="Clientes" colunas={colunas} linhas={visiveis} chave={(c) => c.id} selecionadas={sel} aoSelecionar={setSel} multipla
                nomeLinha={(c) => `${c.codigo} · ${c.razao_social}`} aoAtivar={setEditando} aoExcluir={() => escolhidos.length && setExcluir(escolhidos)}
                aoMenu={(_, p) => setMenu(p)} destaque={(c) => (c.documento_em_dobro ? "aviso" : undefined)} vazio={vazio} />
              {atual && (
                <PainelDetalhe titulo={`${atual.codigo} · ${atual.razao_social}`} aoFechar={() => setSel(new Set())}
                  subtitulo={atual.ativo ? <Situacao tom="sucesso">Ativo</Situacao> : <Situacao tom="neutro">Inativo</Situacao>}
                  acoes={
                    <>
                      <Button variant="soft" size="sm" title="Enter" onClick={() => setEditando(atual)}>Editar</Button>
                      <Button variant="soft" size="sm" title="Ctrl+P" onClick={() => gerarFicha(atual)}>Gerar ficha</Button>
                      <Button variant="soft" size="sm" disabled={!email(atual)} title={email(atual) ? undefined : "Este cliente não tem e-mail"} onClick={() => copiarCampo(email(atual), "E-mail")}>Copiar e-mail</Button>
                      <Button variant="soft" size="sm" disabled={!telefone(atual)} title={telefone(atual) ? undefined : "Este cliente não tem telefone"} onClick={() => copiarCampo(telefone(atual), "Telefone")}>Copiar telefone</Button>
                      <Button variant="soft" size="sm" onClick={() => mudarAtivo([atual], !atual.ativo)}>{atual.ativo ? "Desativar" : "Reativar"}</Button>
                      <Button variant="soft" size="sm" icon="chevron-down" aria-haspopup="menu" aria-keyshortcuts="Shift+F10"
                        onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setMenu({ x: r.left, y: r.bottom + 4 }); }}>Mais</Button>
                    </>
                  }>
                  <ListaDados itens={dados(atual)} />
                </PainelDetalhe>
              )}
            </div>
          )}
          {menu && <Menu acoes={[...acoesUm, ...acoesMais]} posicao={menu} aoFechar={() => setMenu(null)} />}
        </>
      )}

      <Confirmar aberto={!!excluir} perigo={excluir && excluir.length > 1 ? `Excluir ${excluir.length} clientes` : "Excluir cliente"}
        titulo={excluir?.length === 1 ? `Excluir o cliente ${excluir[0].codigo} · ${excluir[0].razao_social}?` : `Excluir ${excluir?.length} clientes?`}
        alternativa={{ rotulo: "Desativar", aoClicar: () => { const l = excluir ?? []; setExcluir(null); mudarAtivo(l, false); } }}
        aoConfirmar={confirmarExclusao} aoVoltar={() => setExcluir(null)}>
        <p>
          {excluir?.length === 1
            ? "Vai para a Lixeira e pode ser restaurado por 30 dias. Se só não trabalha mais com ele, use Desativar."
            : "Vão para a Lixeira e podem ser restaurados por 30 dias. Se só não trabalha mais com eles, use Desativar."}
        </p>
      </Confirmar>

      {importando && <Importar aoVoltar={() => setImportando(false)} aoImportado={importado} />}

      {dialogoAjuda}
    </div>
  );
}
