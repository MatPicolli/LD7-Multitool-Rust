import { useId, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";

export type Chave = string | number;

export interface Coluna<T> {
  id: string;
  titulo: string;
  celula: (linha: T) => ReactNode;
  /** Números e valores: "fim". */
  alinhar?: "inicio" | "centro" | "fim";
  /** Largura CSS ("8rem", "20%"). Sem largura, a coluna divide o que sobra. */
  largura?: string;
  /** Título clicável que ordena (seta visível e aria-sort, spec 5.9). O módulo decide a ordem. */
  aoOrdenar?: () => void;
  ordem?: "ascending" | "descending" | "none";
}

export interface PropsTabela<T> {
  /** Nome da lista para o leitor de tela ("Boletos"). */
  rotulo: string;
  colunas: Coluna<T>[];
  /** Já filtradas e na ordem do módulo (a tabela não ordena: só avisa o clique no título, `aoOrdenar`). */
  linhas: T[];
  chave: (linha: T) => Chave;
  /** Seleção controlada pelo módulo (sobrevive a filtros: mostre 'N fora da vista', spec 5.9). */
  selecionadas: ReadonlySet<Chave>;
  aoSelecionar: (selecao: Set<Chave>) => void;
  /** Caixa de seleção por linha, 'Selecionar todos os exibidos', Ctrl/Shift e Ctrl+A. */
  multipla?: boolean;
  /** Nome curto da linha para a caixa de seleção ("Selecionar boleto de ACME"). */
  nomeLinha?: (linha: T) => string;
  /** Enter ou duplo clique: a ação principal da tela (spec 5.9). */
  aoAtivar?: (linha: T) => void;
  /** Clique-direito, Shift+F10 ou tecla Menu: abra o menu 'Mais' com as mesmas ações da barra. */
  aoMenu?: (linha: T, posicao: { x: number; y: number }) => void;
  /** Tecla Delete com a lista em foco. */
  aoExcluir?: () => void;
  /** Linha destacada (vencida, protestada…). Reforço visual: a palavra vai numa coluna Situação. */
  destaque?: (linha: T) => "perigo" | "aviso" | "sucesso" | undefined;
  /** Mostrado quando não há linhas (use <EstadoVazio>). */
  vazio?: ReactNode;
}

/**
 * Lista navegável por teclado (setas, Home/End, PageUp/PageDown, Espaço, Enter, Delete, Shift+F10)
 * e mouse (clique, Ctrl/Shift+clique, duplo clique, clique-direito). A linha em foco tem o anel de foco;
 * a selecionada fica escura (contraste forte mesmo em linha colorida, spec 5.15).
 */
export function Tabela<T>(p: PropsTabela<T>) {
  const base = useId();
  const [cursor, setCursor] = useState<Chave | null>(null);
  const [ancora, setAncora] = useState<Chave | null>(null);

  if (p.linhas.length === 0) return <>{p.vazio}</>;

  const chaves = p.linhas.map(p.chave);
  const atual = cursor !== null && chaves.includes(cursor) ? cursor : chaves[0];
  const idLinha = (c: Chave) => `${base}-l-${String(c)}`;
  const todas = p.multipla && chaves.every((c) => p.selecionadas.has(c));
  const algumas = p.multipla && !todas && chaves.some((c) => p.selecionadas.has(c));

  const focar = (c: Chave) => {
    setCursor(c);
    const el = document.getElementById(idLinha(c));
    el?.focus();
    el?.scrollIntoView({ block: "nearest" });
  };

  const intervalo = (de: Chave, ate: Chave) => {
    const [a, b] = [chaves.indexOf(de), chaves.indexOf(ate)].sort((x, y) => x - y);
    return chaves.slice(Math.max(a, 0), b + 1);
  };

  const alternar = (c: Chave) => {
    const s = new Set(p.selecionadas);
    if (s.has(c)) s.delete(c);
    else s.add(c);
    p.aoSelecionar(s);
    setAncora(c);
  };

  const escolher = (c: Chave, ctrl: boolean, shift: boolean) => {
    if (p.multipla && shift && ancora !== null) p.aoSelecionar(new Set(intervalo(ancora, c)));
    else if (p.multipla && ctrl) alternar(c);
    else {
      p.aoSelecionar(new Set([c]));
      setAncora(c);
    }
  };

  const menu = (linha: T, el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    p.aoMenu?.(linha, { x: r.left + 24, y: r.bottom });
  };

  const tecla = (e: KeyboardEvent) => {
    // Botões e campos dentro da célula tratam as próprias teclas (Enter num link 'Enviar' não abre a linha).
    if ((e.target as HTMLElement).closest("button, input, select, textarea, a")) return;
    const i = Math.max(chaves.indexOf(atual), 0);
    const mover: Record<string, number> = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: chaves.length - 1, PageDown: i + 10, PageUp: i - 10 };
    if (e.key in mover) {
      e.preventDefault();
      const c = chaves[Math.min(Math.max(mover[e.key], 0), chaves.length - 1)];
      focar(c);
      if (!e.ctrlKey) escolher(c, false, e.shiftKey);
    } else if (e.key === " ") {
      e.preventDefault();
      if (p.multipla) alternar(atual);
      else escolher(atual, false, false);
    } else if (e.key === "a" && e.ctrlKey && p.multipla) {
      e.preventDefault();
      p.aoSelecionar(new Set(chaves));
    } else if (e.key === "Enter" && p.aoAtivar) {
      e.preventDefault();
      p.aoAtivar(p.linhas[i]);
    } else if (e.key === "Delete" && p.aoExcluir) {
      e.preventDefault();
      p.aoExcluir();
    } else if ((e.key === "F10" && e.shiftKey) || e.key === "ContextMenu") {
      e.preventDefault();
      if (!p.selecionadas.has(atual)) escolher(atual, false, false);
      menu(p.linhas[i], e.target as HTMLElement);
    }
  };

  const clique = (e: MouseEvent, c: Chave) => {
    setCursor(c);
    escolher(c, e.ctrlKey || e.metaKey, e.shiftKey);
  };

  const direito = (e: MouseEvent, linha: T, c: Chave) => {
    if (!p.aoMenu) return;
    e.preventDefault();
    setCursor(c);
    if (!p.selecionadas.has(c)) escolher(c, false, false);
    p.aoMenu(linha, { x: e.clientX, y: e.clientY });
  };

  return (
    <div className="tabela-caixa">
      <table className="tabela" role="grid" aria-label={p.rotulo} aria-multiselectable={p.multipla || undefined} aria-rowcount={p.linhas.length + 1}>
        <colgroup>
          {p.multipla && <col style={{ width: "3rem" }} />}
          {p.colunas.map((c) => <col key={c.id} style={c.largura ? { width: c.largura } : undefined} />)}
        </colgroup>
        <thead>
          <tr>
            {p.multipla && (
              <th scope="col" className="tabela-marca">
                <input
                  type="checkbox"
                  aria-label="Selecionar todos os exibidos"
                  checked={todas}
                  ref={(el) => { if (el) el.indeterminate = !!algumas; }}
                  onChange={() => {
                    const s = new Set(p.selecionadas);
                    chaves.forEach((c) => (todas ? s.delete(c) : s.add(c)));
                    p.aoSelecionar(s);
                  }}
                />
              </th>
            )}
            {p.colunas.map((c) => (
              <th key={c.id} scope="col" className={`alinhar-${c.alinhar ?? "inicio"}`} aria-sort={c.aoOrdenar ? (c.ordem ?? "none") : undefined}>
                {c.aoOrdenar ? (
                  <button type="button" className="tabela-ordenar" onClick={c.aoOrdenar}>
                    {c.titulo}
                    <span aria-hidden="true">{c.ordem === "ascending" ? " ↑" : c.ordem === "descending" ? " ↓" : ""}</span>
                  </button>
                ) : c.titulo}
              </th>
            ))}
          </tr>
        </thead>
        <tbody onKeyDown={tecla}>
          {p.linhas.map((linha, i) => {
            const c = chaves[i];
            const sel = p.selecionadas.has(c);
            const d = p.destaque?.(linha);
            return (
              <tr
                key={String(c)}
                id={idLinha(c)}
                tabIndex={c === atual ? 0 : -1}
                aria-selected={sel}
                aria-rowindex={i + 2}
                className={"tabela-linha" + (sel ? " is-selecionada" : "") + (d ? ` linha-${d}` : "")}
                onClick={(e) => clique(e, c)}
                onDoubleClick={() => p.aoAtivar?.(linha)}
                onContextMenu={(e) => direito(e, linha, c)}
                onFocus={() => setCursor(c)}
              >
                {p.multipla && (
                  <td className="tabela-marca">
                    <input
                      type="checkbox"
                      tabIndex={-1}
                      aria-label={`Selecionar ${p.nomeLinha?.(linha) ?? "linha " + (i + 1)}`}
                      checked={sel}
                      onClick={(e) => e.stopPropagation()}
                      onChange={() => { setCursor(c); alternar(c); }}
                    />
                  </td>
                )}
                {p.colunas.map((col) => (
                  <td key={col.id} className={`alinhar-${col.alinhar ?? "inicio"}`}>{col.celula(linha)}</td>
                ))}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
