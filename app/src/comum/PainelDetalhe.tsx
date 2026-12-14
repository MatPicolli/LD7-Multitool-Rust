import { IconButton } from "../relevo";

/**
 * Painel ao lado da lista com o registro selecionado (spec 5.9: sem janela modal).
 * Monte a tela com <div className="area-lista"> <Tabela/> <PainelDetalhe/> </div>.
 */
export function PainelDetalhe({ titulo, subtitulo, aoFechar, acoes, children }: {
  titulo: string;
  subtitulo?: React.ReactNode;
  aoFechar?: () => void;
  /** Botões do painel; ações destrutivas vão no menu 'Mais', nunca aqui ao lado de 'Editar'. */
  acoes?: React.ReactNode;
  children?: React.ReactNode;
}) {
  return (
    <aside className="painel-detalhe" aria-label={titulo}>
      <header className="painel-topo">
        <div>
          <h2 className="painel-titulo">{titulo}</h2>
          {subtitulo && <p className="ink-muted">{subtitulo}</p>}
        </div>
        {aoFechar && <IconButton icon="x" label="Fechar painel" size="sm" onClick={aoFechar} />}
      </header>
      <div className="painel-corpo">{children}</div>
      {acoes && <footer className="painel-acoes">{acoes}</footer>}
    </aside>
  );
}

/** Rótulo e valor, um embaixo do outro: <ListaDados itens={[["Vencimento", "12/12/2026"], ...]} />. */
export function ListaDados({ itens }: { itens: [string, React.ReactNode][] }) {
  return (
    <dl className="lista-dados">
      {itens.map(([r, v]) => (
        <div key={r}>
          <dt>{r}</dt>
          <dd>{v === "" || v === null || v === undefined ? "—" : v}</dd>
        </div>
      ))}
    </dl>
  );
}
