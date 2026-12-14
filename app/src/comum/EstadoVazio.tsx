import { Icon, type IconName } from "../relevo";

/** Os cinco casos da spec 5.6. Cada um com uma saída (`acoes`). */
export type CasoVazio = "nunca" | "filtro" | "em-dia" | "configurar" | "fora-do-ar";

const ICONE: Record<CasoVazio, IconName> = { nunca: "plus", filtro: "search", "em-dia": "check", configurar: "settings", "fora-do-ar": "alert" };

export function EstadoVazio({ caso, titulo, texto, acoes }: { caso: CasoVazio; titulo: string; texto?: React.ReactNode; acoes?: React.ReactNode }) {
  return (
    <div className="estado-vazio" role="status">
      <Icon name={ICONE[caso]} className="estado-vazio-icone" />
      <p className="estado-vazio-titulo">{titulo}</p>
      {texto && <p className="ink-muted">{texto}</p>}
      {acoes && <div className="estado-vazio-acoes">{acoes}</div>}
    </div>
  );
}
