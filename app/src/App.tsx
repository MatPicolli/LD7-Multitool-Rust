import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button, Icon } from "./relevo";
import { AJUSTES, GRUPOS, INICIO, TODOS, porId, type Modulo, type ModuloComDados, type ModuloId } from "./modulos";
import { AvisosProvider, ErrorBoundary, MensagemErro, abrirArquivo, caminhoDados, pendenciasInicio, plural, registrarErro, useAvisos, type Inicio as DadosInicio } from "./comum";
import BarraTitulo from "./BarraTitulo";
import PrimeiraExecucao, { type DadosAnteriores } from "./PrimeiraExecucao";
import Inicio from "./telas/Inicio";
import Ajustes from "./telas/Ajustes";
import { TELAS } from "./telas";
import "./comum/comum.css";
import "./App.css";

export type EstadoInicio = { tipo: "verificando" } | { tipo: "pronto"; dados: DadosInicio } | { tipo: "erro"; erro: unknown };

type Abertura = { tipo: "abrindo" } | { tipo: "pronto" } | { tipo: "perguntar"; dados: DadosAnteriores } | { tipo: "erro"; erro: unknown; pasta: string };

export default function App() {
  return (
    <div className="janela">
      <BarraTitulo titulo="LD7 Multitool" />
      <ErrorBoundary>
        <AvisosProvider>
          <Programa />
        </AvisosProvider>
      </ErrorBoundary>
    </div>
  );
}

/**
 * Prepara o banco (esquema, Lixeira) antes de mostrar qualquer tela. Sem dados.db e com o da versão anterior,
 * pergunta antes (spec 3.3): o casco, e com ele todo comando que usa o banco, só monta depois da escolha.
 */
function Programa() {
  const [abertura, setAbertura] = useState<Abertura>({ tipo: "abrindo" });
  const tentar = useCallback((trazer?: boolean) => {
    setAbertura({ tipo: "abrindo" });
    invoke<{ caminho: string; perguntar: DadosAnteriores | null }>("abrir_programa", { trazer: trazer ?? null })
      .then((r) => setAbertura(r.perguntar ? { tipo: "perguntar", dados: r.perguntar } : { tipo: "pronto" }))
      .catch(async (erro) => setAbertura({ tipo: "erro", erro, pasta: await caminhoDados().catch(() => "") }));
  }, []);
  useEffect(() => tentar(), [tentar]);

  if (abertura.tipo === "abrindo") return <p className="ink-muted abrindo" aria-live="polite">Abrindo…</p>;
  if (abertura.tipo === "perguntar") return <PrimeiraExecucao dados={abertura.dados} escolher={tentar} />;
  if (abertura.tipo === "erro")
    return (
      <div className="abrindo">
        <MensagemErro
          erro={abertura.erro}
          preservado="Nenhum dado foi alterado."
          acoes={
            <>
              <Button variant="soft" size="sm" onClick={() => tentar()}>Tentar de novo</Button>
              {abertura.pasta && <Button variant="soft" size="sm" onClick={() => abrirArquivo(abertura.pasta.replace(/[\\/][^\\/]*$/, ""))}>Abrir pasta</Button>}
            </>
          }
        />
      </div>
    );
  return <Casco />;
}

function Casco() {
  const { avisarErro } = useAvisos();
  const [ativo, setAtivo] = useState<ModuloId>("inicio");
  // Cada módulo é criado uma vez e guarda o estado ao trocar de tela (ESPECIFICACAO-UX.md, 3.1).
  const [visitados, setVisitados] = useState<Set<ModuloId>>(() => new Set(["inicio"]));
  // Filtro pedido ao abrir cada módulo; `pedido` muda a cada abertura para a tela reaplicar.
  const [pedidos, setPedidos] = useState<Partial<Record<ModuloId, { filtro: string | null; pedido: number }>>>({});
  const [inicio, setInicio] = useState<EstadoInicio>({ tipo: "verificando" });
  const [andamento, setAndamento] = useState<ReadonlySet<ModuloId>>(new Set());
  const marcarAndamento = useCallback((id: ModuloId, sim: boolean) => {
    setAndamento((a) => {
      if (a.has(id) === sim) return a;
      const n = new Set(a);
      if (sim) n.add(id);
      else n.delete(id);
      return n;
    });
  }, []);

  const abrir = useCallback((id: ModuloId, filtro?: string) => {
    setAtivo(id);
    setVisitados((v) => (v.has(id) ? v : new Set(v).add(id)));
    setPedidos((p) => ({ ...p, [id]: { filtro: filtro ?? null, pedido: (p[id]?.pedido ?? 0) + 1 } }));
  }, []);

  const verificar = useCallback(() => {
    setInicio((s) => (s.tipo === "pronto" ? s : { tipo: "verificando" }));
    pendenciasInicio()
      .then((dados) => setInicio({ tipo: "pronto", dados }))
      .catch((erro) => setInicio({ tipo: "erro", erro }));
  }, []);

  useEffect(verificar, [verificar]);

  // Erro que escapou de uma ação em segundo plano: aviso + registro, nunca tela branca (spec 5.1, 6.7).
  useEffect(() => {
    const ouvir = (e: PromiseRejectionEvent) => {
      e.preventDefault();
      avisarErro(e.reason);
    };
    const falha = (e: ErrorEvent) => registrarErro(`Erro: ${e.message}\n${e.error?.stack ?? ""}`);
    window.addEventListener("unhandledrejection", ouvir);
    window.addEventListener("error", falha);
    return () => {
      window.removeEventListener("unhandledrejection", ouvir);
      window.removeEventListener("error", falha);
    };
  }, [avisarErro]);

  useEffect(() => {
    const m = porId(ativo);
    getCurrentWindow().setTitle(m.id === "inicio" ? "LD7 Multitool" : `${m.nome} — LD7`).catch(() => {});
  }, [ativo]);

  useEffect(() => {
    const tecla = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && !e.shiftKey) {
        const m = TODOS.find((x) => x.tecla === e.key);
        if (m) { e.preventDefault(); abrir(m.id); }
      } else if (e.key === "F5" && ativo === "inicio") {
        e.preventDefault();
        verificar();
      }
    };
    window.addEventListener("keydown", tecla);
    return () => window.removeEventListener("keydown", tecla);
  }, [abrir, verificar, ativo]);

  const dados = inicio.tipo === "pronto" ? inicio.dados : null;
  const contagem = (id: ModuloId) => (dados ? dados.pendencias.filter((p) => p.modulo === id).length : 0);

  const item = (m: Modulo) => {
    const n = contagem(m.id);
    const atual = m.id === ativo;
    return (
      <li key={m.id}>
        <button
          type="button"
          className={"menu-item" + (atual ? " is-atual" : "")}
          aria-current={atual ? "page" : undefined}
          aria-keyshortcuts={m.atalho.replace("Ctrl+,", "Control+Comma").replace("Ctrl+", "Control+")}
          title={m.atalho}
          onClick={() => abrir(m.id)}
        >
          <span>
            {m.nome}
            {andamento.has(m.id) && <span className="menu-andamento"><Icon name="dot" />em andamento</span>}
          </span>
          {n > 0 && (
            <span className="menu-contagem" aria-label={plural(n, "pendência", "pendências")}>
              {n}
            </span>
          )}
        </button>
      </li>
    );
  };

  const lixeira = dados?.lixeira ?? 0;

  return (
    <div className="casco">
      <nav className="menu" aria-label="Módulos">
        <ul className="menu-lista">{item(INICIO)}</ul>
        {GRUPOS.map((g) => (
          <section key={g.nome} aria-labelledby={`grupo-${g.nome}`}>
            <h2 id={`grupo-${g.nome}`} className="menu-grupo">{g.nome}</h2>
            <ul className="menu-lista">{g.modulos.map(item)}</ul>
          </section>
        ))}
        <ul className="menu-lista menu-rodape">
          {item(AJUSTES)}
          {lixeira > 0 && (
            <li>
              <button type="button" className="menu-item menu-item-pequeno" onClick={() => abrir("ajustes", "lixeira")}>
                <span>Lixeira</span>
                <span className="menu-contagem menu-contagem-neutra" aria-label={plural(lixeira, "item", "itens")}>{lixeira}</span>
              </button>
            </li>
          )}
        </ul>
      </nav>

      <main className="conteudo">
        {TODOS.filter((m) => visitados.has(m.id)).map((m) => {
          const p = pedidos[m.id] ?? { filtro: null, pedido: 0 };
          const props = { filtro: p.filtro, pedido: p.pedido, ativo: m.id === ativo, abrir, atualizarInicio: verificar, marcarAndamento: (sim: boolean) => marcarAndamento(m.id, sim) };
          const Tela = m.id in TELAS ? TELAS[m.id as ModuloComDados].Tela : null;
          return (
            <div key={m.id} hidden={m.id !== ativo} className="tela">
              <ErrorBoundary>
                {m.id === "inicio" ? (
                  <Inicio estado={inicio} verificar={verificar} abrir={abrir} />
                ) : m.id === "ajustes" ? (
                  <Ajustes {...props} />
                ) : (
                  Tela && <Tela {...props} />
                )}
              </ErrorBoundary>
            </div>
          );
        })}
      </main>
    </div>
  );
}
