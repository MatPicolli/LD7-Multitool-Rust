import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Tabs } from "../../relevo";
import {
  BarraAcoes, CampoTexto, Confirmar, Dialogo, EstadoVazio, Formulario, Menu, MensagemErro, Pesquisa, Realce, Situacao, Tabela,
  casa, excluirParaLixeira, focarPrimeiroErro, plural, restaurarDaLixeira, useAtalhos, useAvisos, type Acao, type Chave, type Coluna,
} from "../../comum";
import { cl, type Representante } from "./tipos";

const VAZIO: Representante = { id: 0, nome: "", email: "", telefone1: "", telefone2: "", clientes: 0, incompleto: true };

/** Mini-formulário do representante (aba Representantes e 'Cadastrar representante...' no cliente). */
export function FormRepresentante({ inicial, lista, aoSalvo, aoVoltar }: {
  inicial: Representante | null;
  lista: Representante[];
  aoSalvo: (id: number, nome: string) => void;
  aoVoltar: () => void;
}) {
  const [r, setR] = useState<Representante>(inicial ?? VAZIO);
  const [erro, setErro] = useState<string | null>(null);
  const [repetido, setRepetido] = useState(false);
  const [falha, setFalha] = useState<unknown>(null);
  const [descartar, setDescartar] = useState(false);
  // Spec 4.2: Esc e 'Voltar' só perguntam se algo mudou de fato.
  const [base] = useState(() => JSON.stringify(inicial ?? VAZIO));
  const voltar = () => (JSON.stringify(r) !== base ? setDescartar(true) : aoVoltar());
  const caixa = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // O diálogo põe o foco em 'Voltar'; aqui o foco vai para o nome, que é o que se digita.
    requestAnimationFrame(() => caixa.current?.querySelector("input")?.focus());
  }, []);

  const salvar = async (mesmoAssim = false) => {
    const nome = r.nome.trim();
    if (!nome) {
      setErro("Preencha o nome para salvar.");
      focarPrimeiroErro(caixa.current ?? document);
      return;
    }
    if (!mesmoAssim && lista.some((x) => x.id !== r.id && x.nome.trim().toLowerCase() === nome.toLowerCase())) {
      setRepetido(true);
      return;
    }
    try {
      aoSalvo(await cl<number>("salvar_representante", { representante: r }), nome);
    } catch (e) {
      setFalha(e);
    }
  };

  const campo = (k: keyof Representante) => ({ valor: String(r[k]), aoMudar: (v: string) => { setR({ ...r, [k]: v }); setRepetido(false); } });

  return (
    <>
      <Dialogo aberto titulo={inicial ? `Editar ${inicial.nome}` : "Cadastrar representante"} aoVoltar={voltar}
        acoes={<Button variant="primary" size="sm" title="Ctrl+S ou F8" onClick={() => salvar()}>Salvar</Button>}>
        <div ref={caixa}>
          <Formulario rotulo="Representante" aoSalvar={() => salvar()} aoVoltar={voltar}>
            <CampoTexto rotulo="Nome" obrigatorio erro={erro} {...campo("nome")} aoSair={() => setErro(r.nome.trim() ? null : "Preencha o nome para salvar.")} />
            <CampoTexto rotulo="E-mail" tipo="email" {...campo("email")} />
            <CampoTexto rotulo="Telefone" tipo="tel" {...campo("telefone1")} />
            <CampoTexto rotulo="Outro telefone" tipo="tel" {...campo("telefone2")} />
          </Formulario>
        </div>
        {repetido && (
          <Alert tone="warning" title="Já existe um representante com esse nome. Salvar mesmo assim?">
            <Button variant="soft" size="sm" onClick={() => salvar(true)}>Salvar mesmo assim</Button>
          </Alert>
        )}
        {falha !== null && <MensagemErro erro={falha} preservado="O que você digitou foi mantido." />}
      </Dialogo>
      <Confirmar aberto={descartar} titulo={inicial ? "Descartar as alterações deste representante?" : "Descartar o que foi digitado?"} perigo="Descartar alterações"
        aoConfirmar={() => { setDescartar(false); aoVoltar(); }} aoVoltar={() => setDescartar(false)}>
        <p>O que você digitou ainda não foi salvo e vai se perder.</p>
      </Confirmar>
    </>
  );
}

/** Aba 'Representantes' (spec 6.3): lista, selo 'Incompleto', quantos clientes (clicável) e Lixeira. */
export function AbaRepresentantes({ ativo, lista, incompletos, setIncompletos, verClientes, recarregar, atualizarInicio }: {
  ativo: boolean;
  lista: Representante[];
  incompletos: boolean;
  setIncompletos: (v: boolean) => void;
  verClientes: (r: Representante) => void;
  recarregar: () => Promise<void>;
  atualizarInicio: () => void;
}) {
  const { avisar, avisarErro } = useAvisos();
  const [busca, setBusca] = useState("");
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [editar, setEditar] = useState<Representante | null | "novo">(null);
  const [excluir, setExcluir] = useState<Representante | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);

  const visiveis = useMemo(
    () => lista.filter((r) => (!incompletos || r.incompleto) && casa([r.nome, r.email, r.telefone1, r.telefone2], busca)),
    [lista, incompletos, busca],
  );
  const atual = lista.find((r) => sel.has(r.id)) ?? null;
  const nada = atual ? undefined : "Escolha um representante na lista";

  useAtalhos(ativo && !editar && !excluir, { "Ctrl+N": () => setEditar("novo") });

  const confirmarExclusao = async () => {
    if (!excluir) return;
    const r = excluir;
    setExcluir(null);
    try {
      await excluirParaLixeira("representantes", [r.id]);
      setSel(new Set());
      await recarregar();
      atualizarInicio();
      avisar(`Representante ${r.nome} excluído.`, {
        desfazer: async () => { await restaurarDaLixeira("representantes", [r.id]); await recarregar(); atualizarInicio(); },
      });
    } catch (e) {
      avisarErro(e);
    }
  };

  const acoes: Acao[] = [
    { rotulo: "Editar", aoClicar: () => atual && setEditar(atual), indisponivel: nada },
    { rotulo: "Ver clientes", aoClicar: () => atual && verClientes(atual), indisponivel: nada },
    { rotulo: "Excluir", aoClicar: () => atual && setExcluir(atual), indisponivel: nada, perigo: true, atalho: "Delete" },
  ];

  const colunas: Coluna<Representante>[] = [
    { id: "nome", titulo: "Nome", celula: (r) => <Realce texto={r.nome} consulta={busca} /> },
    { id: "email", titulo: "E-mail", celula: (r) => <Realce texto={r.email} consulta={busca} /> },
    { id: "tel1", titulo: "Telefone", largura: "11rem", celula: (r) => <Realce texto={r.telefone1} consulta={busca} /> },
    { id: "tel2", titulo: "Outro telefone", largura: "11rem", celula: (r) => <Realce texto={r.telefone2} consulta={busca} /> },
    {
      id: "clientes", titulo: "Clientes", largura: "9rem", alinhar: "fim",
      celula: (r) => r.clientes > 0
        ? <button type="button" className="cl-link" onClick={(e) => { e.stopPropagation(); verClientes(r); }}>{plural(r.clientes, "cliente", "clientes")}</button>
        : "0 clientes",
    },
    { id: "situacao", titulo: "Situação", largura: "10rem", celula: (r) => (r.incompleto ? <Situacao tom="aviso">Incompleto</Situacao> : "") },
  ];

  const vazio = lista.length === 0 ? (
    <EstadoVazio caso="nunca" titulo="Nenhum representante cadastrado." acoes={<Button variant="primary" size="sm" onClick={() => setEditar("novo")}>Cadastrar representante</Button>} />
  ) : incompletos && !busca ? (
    <EstadoVazio caso="em-dia" titulo="Todos os representantes têm e-mail ou telefone." acoes={<Button variant="soft" size="sm" onClick={() => setIncompletos(false)}>Ver todos</Button>} />
  ) : (
    <EstadoVazio caso="filtro" titulo={`Nenhum representante encontrado para "${busca}".`}
      acoes={<Button variant="soft" size="sm" onClick={() => { setBusca(""); setIncompletos(false); }}>Limpar filtros</Button>} />
  );

  return (
    <div>
      <div className="cl-filtros">
        <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo} rotulo="Pesquisar representante" />
        <Tabs aria-label="Mostrar" value={incompletos ? "incompletos" : "todos"} onChange={(v) => setIncompletos(v === "incompletos")}
          items={[{ value: "todos", label: "Todos" }, { value: "incompletos", label: "Incompletos" }]} />
      </div>
      <BarraAcoes destaque={{ rotulo: "Cadastrar representante", aoClicar: () => setEditar("novo"), atalho: "Ctrl+N" }} acoes={acoes}
        resumo={plural(visiveis.length, "representante", "representantes")} />
      <Tabela rotulo="Representantes" colunas={colunas} linhas={visiveis} chave={(r) => r.id} selecionadas={sel} aoSelecionar={setSel}
        nomeLinha={(r) => r.nome} aoAtivar={setEditar} aoExcluir={() => atual && setExcluir(atual)} aoMenu={(_, p) => setMenu(p)}
        destaque={(r) => (r.incompleto ? "aviso" : undefined)} vazio={vazio} />
      {menu && <Menu acoes={acoes} posicao={menu} aoFechar={() => setMenu(null)} />}
      {editar && (
        <FormRepresentante inicial={editar === "novo" ? null : editar} lista={lista} aoVoltar={() => setEditar(null)}
          aoSalvo={async (id, nome) => {
            setEditar(null);
            await recarregar();
            setSel(new Set([id]));
            atualizarInicio();
            avisar(`Representante ${nome} salvo.`);
          }} />
      )}
      <Confirmar aberto={!!excluir} titulo={`Excluir o representante ${excluir?.nome}?`} perigo="Excluir representante" aoConfirmar={confirmarExclusao} aoVoltar={() => setExcluir(null)}>
        {excluir && excluir.clientes > 0 ? (
          <p>
            Ele vai para a Lixeira por 30 dias; nesse tempo {excluir.clientes === 1 ? "o cliente dele mostra" : `os ${excluir.clientes} clientes dele mostram`} "{excluir.nome} (na Lixeira)".
            Depois do prazo, {excluir.clientes === 1 ? "fica" : "ficam"} sem representante.
          </p>
        ) : (
          <p>Ele vai para a Lixeira e pode ser restaurado por 30 dias.</p>
        )}
      </Confirmar>
    </div>
  );
}
