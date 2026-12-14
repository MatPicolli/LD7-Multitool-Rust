import { useEffect, useId, useRef } from "react";
import { Button } from "../relevo";

/**
 * Janela modal acessível (<dialog> nativo: prende o foco e fecha com Esc).
 * O foco começa em 'Voltar' (spec 5.3); Esc e 'Voltar' chamam `aoVoltar`.
 * Só renderiza quando `aberto`.
 */
export function Dialogo({ aberto, titulo, aoVoltar, acoes, rotuloVoltar = "Voltar", largo, children }: {
  aberto: boolean;
  titulo: string;
  aoVoltar: () => void;
  /** Botões à esquerda de 'Voltar' (alternativa segura, perigo, salvar…). */
  acoes?: React.ReactNode;
  rotuloVoltar?: string;
  largo?: boolean;
  children?: React.ReactNode;
}) {
  const id = useId();
  const caixa = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    if (!aberto) return;
    const anterior = document.activeElement as HTMLElement | null;
    caixa.current?.showModal();
    caixa.current?.querySelector<HTMLButtonElement>(".dialogo-voltar")?.focus();
    return () => anterior?.focus();
  }, [aberto]);

  if (!aberto) return null;
  return (
    <dialog
      ref={caixa}
      className={"dialogo" + (largo ? " dialogo-largo" : "")}
      aria-labelledby={id}
      onCancel={(e) => {
        e.preventDefault();
        aoVoltar();
      }}
    >
      <h2 id={id} className="dialogo-titulo">{titulo}</h2>
      <div className="dialogo-corpo">{children}</div>
      <div className="dialogo-acoes">
        {acoes}
        <Button className="dialogo-voltar" variant="soft" size="sm" onClick={aoVoltar}>{rotuloVoltar}</Button>
      </div>
    </dialog>
  );
}

/**
 * Confirmação destrutiva (spec 5.3): identificação completa + o que se perde + se dá para desfazer
 * em `children`; botão de perigo com verbo e objeto ('Excluir 3 parcelas'); alternativa segura
 * quando houver ('Desativar'); foco inicial em 'Voltar'.
 */
export function Confirmar({ aberto, titulo, perigo, aoConfirmar, alternativa, aoVoltar, ocupado, children }: {
  aberto: boolean;
  titulo: string;
  perigo: string;
  aoConfirmar: () => void;
  alternativa?: { rotulo: string; aoClicar: () => void };
  aoVoltar: () => void;
  /** Desabilita os botões enquanto a ação roda. */
  ocupado?: boolean;
  children?: React.ReactNode;
}) {
  return (
    <Dialogo
      aberto={aberto}
      titulo={titulo}
      aoVoltar={aoVoltar}
      acoes={
        <>
          {alternativa && <Button variant="soft" size="sm" disabled={ocupado} onClick={alternativa.aoClicar}>{alternativa.rotulo}</Button>}
          <Button variant="danger" size="sm" disabled={ocupado} onClick={aoConfirmar}>{perigo}</Button>
        </>
      }
    >
      {children}
    </Dialogo>
  );
}
