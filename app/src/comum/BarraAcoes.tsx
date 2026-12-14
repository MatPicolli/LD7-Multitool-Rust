import { useEffect, useRef, useState } from "react";
import { Button, type IconName } from "../relevo";

export interface Acao {
  rotulo: string;
  aoClicar: () => void;
  icone?: IconName;
  /** Motivo de não estar disponível agora ('Escolha um boleto na lista'). Com ele, o botão fica desabilitado e o motivo aparece. */
  indisponivel?: string;
  /** Excluir, Cancelar…: vai para o menu 'Mais', nunca ao lado de 'Abrir' ou 'Editar' (spec 5.9). */
  perigo?: boolean;
  atalho?: string;
}

/**
 * Barra de ações da lista (spec 5.9 e 5.10). `destaque` é a única ação em gradiente da tela.
 * `acoes` são botões neutros; `mais` (e as de perigo) vão no menu 'Mais', que é o mesmo do
 * clique-direito e do Shift+F10: passe a mesma lista para <Menu>.
 * `resumo`: '3 selecionados · R$ 412,30'; `foraDaVista`: quantos selecionados a pesquisa esconde.
 */
export function BarraAcoes({ destaque, acoes = [], mais = [], resumo, foraDaVista = 0, aoMostrarSelecionadas }: {
  destaque?: Acao;
  acoes?: Acao[];
  mais?: Acao[];
  resumo?: string;
  foraDaVista?: number;
  aoMostrarSelecionadas?: () => void;
}) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const botaoMais = useRef<HTMLSpanElement>(null);
  const noMenu = [...acoes.filter((a) => a.perigo), ...mais];
  const motivo = [destaque, ...acoes].find((a) => a?.indisponivel)?.indisponivel;

  const botao = (a: Acao, variante: "primary" | "soft") => (
    <Button key={a.rotulo} variant={variante} size="sm" icon={a.icone} disabled={!!a.indisponivel} title={a.indisponivel ?? a.atalho}
      aria-keyshortcuts={a.atalho?.replace("Ctrl+", "Control+")} onClick={a.aoClicar}>
      {a.rotulo}
    </Button>
  );

  return (
    <div className="barra-acoes" role="toolbar" aria-label="Ações">
      {destaque && botao(destaque, "primary")}
      {acoes.filter((a) => !a.perigo).map((a) => botao(a, "soft"))}
      {noMenu.length > 0 && (
        <span ref={botaoMais}>
          <Button variant="soft" size="sm" icon="chevron-down" aria-haspopup="menu" aria-expanded={!!menu} aria-keyshortcuts="Shift+F10"
            onClick={() => {
              const r = botaoMais.current!.getBoundingClientRect();
              setMenu(menu ? null : { x: r.left, y: r.bottom + 4 });
            }}>
            Mais
          </Button>
        </span>
      )}
      {motivo && <span className="barra-acoes-motivo">{motivo}</span>}
      {(resumo || foraDaVista > 0) && (
        <span className="barra-acoes-resumo" aria-live="polite">
          {resumo}
          {foraDaVista > 0 && <>, {foraDaVista} fora da vista </>}
          {foraDaVista > 0 && aoMostrarSelecionadas && <Button variant="soft" size="sm" onClick={aoMostrarSelecionadas}>Mostrar selecionadas</Button>}
        </span>
      )}
      {menu && <Menu acoes={noMenu} posicao={menu} aoFechar={() => { setMenu(null); botaoMais.current?.querySelector("button")?.focus(); }} />}
    </div>
  );
}

/**
 * Menu de ações (o 'Mais', o clique-direito e o Shift+F10 da lista mostram o mesmo conjunto).
 * Setas, Home/End, Enter e Esc; fecha ao clicar fora.
 */
export function Menu({ acoes, posicao, aoFechar }: { acoes: Acao[]; posicao: { x: number; y: number }; aoFechar: () => void }) {
  const caixa = useRef<HTMLUListElement>(null);
  const itens = () => [...(caixa.current?.querySelectorAll<HTMLButtonElement>("button:not([disabled])") ?? [])];

  useEffect(() => {
    // Ao fechar, o foco volta a quem abriu o menu, se não foi para outro lugar (um diálogo aberto pela ação).
    const antes = document.activeElement as HTMLElement | null;
    return () => { if (document.activeElement === document.body) antes?.focus(); };
  }, []);

  useEffect(() => {
    itens()[0]?.focus();
    const fora = (e: MouseEvent) => { if (!caixa.current?.contains(e.target as Node)) aoFechar(); };
    window.addEventListener("mousedown", fora);
    return () => window.removeEventListener("mousedown", fora);
  }, [aoFechar]);

  const tecla = (e: React.KeyboardEvent) => {
    const l = itens();
    const i = l.indexOf(document.activeElement as HTMLButtonElement);
    const alvo = { ArrowDown: (i + 1) % l.length, ArrowUp: (i - 1 + l.length) % l.length, Home: 0, End: l.length - 1 }[e.key];
    if (alvo !== undefined) {
      e.preventDefault();
      l[alvo]?.focus();
    } else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      e.stopPropagation();
      aoFechar();
    }
  };

  // Mantém o menu dentro da janela.
  const x = Math.min(posicao.x, window.innerWidth - 280);
  const y = Math.min(posicao.y, window.innerHeight - 48 * acoes.length - 16);
  return (
    <ul ref={caixa} role="menu" className="menu-acoes" style={{ left: Math.max(x, 8), top: Math.max(y, 8) }} onKeyDown={tecla}>
      {acoes.map((a) => (
        <li key={a.rotulo} role="none">
          <button type="button" role="menuitem" disabled={!!a.indisponivel} title={a.indisponivel}
            className={"menu-acoes-item" + (a.perigo ? " is-perigo" : "")}
            onClick={() => { aoFechar(); a.aoClicar(); }}>
            <span>{a.rotulo}</span>
            {a.atalho && <span className="menu-acoes-atalho">{a.atalho}</span>}
          </button>
        </li>
      ))}
    </ul>
  );
}
