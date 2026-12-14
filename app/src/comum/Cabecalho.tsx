import { Button } from "../relevo";
import { porId, type ModuloId } from "../modulos";

/** Topo de toda tela de módulo: nome, para que serve e o botão 'Ajustes' (ícone + texto, spec 3.4). */
export function Cabecalho({ modulo, abrir, children }: { modulo: ModuloId; abrir: (id: ModuloId, filtro?: string) => void; children?: React.ReactNode }) {
  const m = porId(modulo);
  return (
    <header className="tela-topo">
      <div>
        <h1 className="display">{m.nome}</h1>
        <p className="ink-muted">{m.paraQueServe}</p>
      </div>
      <div className="tela-topo-acoes">
        {children}
        <Button variant="soft" size="sm" icon="settings" onClick={() => abrir("ajustes", modulo)}>Ajustes</Button>
      </div>
    </header>
  );
}
