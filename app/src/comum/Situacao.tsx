import { Icon, type IconName } from "../relevo";
import type { Tom } from "./formato";

const ICONE: Record<Tom, IconName> = { perigo: "alert", aviso: "bell", sucesso: "check", neutro: "dot", info: "info" };

/** Situação sempre com palavra e ícone (spec 5.8, P3): <Situacao tom="perigo">Vencido há 5 dias</Situacao>. */
export function Situacao({ tom, icone, children }: { tom: Tom; icone?: IconName; children: React.ReactNode }) {
  return (
    <span className={`situacao situacao-${tom}`}>
      <Icon name={icone ?? ICONE[tom]} />
      <span>{children}</span>
    </span>
  );
}
