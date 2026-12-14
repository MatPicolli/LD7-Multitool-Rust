import { Icon } from "../relevo";
import { erroDe, type Erro } from "./api";

/**
 * Mensagem de erro no modelo da spec 5.1: o que aconteceu · o que foi preservado · o que fazer
 * (botões em `acoes`) · 'Ver detalhes' recolhido. Mostre perto do problema, não em janela.
 */
export function MensagemErro({ erro, preservado, acoes }: { erro: unknown; preservado?: string; acoes?: React.ReactNode }) {
  const e: Erro = typeof erro === "object" && erro !== null && "mensagem" in erro ? (erro as Erro) : erroDe(erro);
  return (
    <div className="rv-alert rv-alert-danger mensagem-erro" role="alert">
      <Icon name="alert" className="rv-alert-icon" />
      <div>
        <p className="rv-alert-title">{e.mensagem}</p>
        {preservado && <p className="rv-alert-body">{preservado}</p>}
        {acoes && <div className="mensagem-erro-acoes">{acoes}</div>}
        {e.detalhes && (
          <details className="mensagem-erro-detalhes">
            <summary>Ver detalhes</summary>
            <pre>{e.detalhes}</pre>
          </details>
        )}
      </div>
      <span />
    </div>
  );
}
