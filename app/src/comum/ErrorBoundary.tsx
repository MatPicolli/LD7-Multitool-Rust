import { Component, type ErrorInfo, type ReactNode } from "react";
import { Button } from "../relevo";
import { copiar, registrarErro } from "./api";
import { MensagemErro } from "./MensagemErro";

/** Tratamento global (spec 5.1 e 6.7): nada de tela branca; o erro vai para o registro ao lado do banco. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { detalhes: string | null }> {
  state = { detalhes: null as string | null };

  static getDerivedStateFromError(e: unknown) {
    return { detalhes: e instanceof Error ? `${e.message}\n${e.stack ?? ""}` : String(e) };
  }

  componentDidCatch(e: unknown, info: ErrorInfo) {
    registrarErro(`Erro na tela: ${e instanceof Error ? e.stack ?? e.message : String(e)}\n${info.componentStack ?? ""}`);
  }

  render() {
    const { detalhes } = this.state;
    if (detalhes === null) return this.props.children;
    return (
      <MensagemErro
        erro={{ mensagem: "Algo não saiu como esperado. O que você já salvou continua salvo.", detalhes }}
        acoes={
          <>
            <Button variant="soft" size="sm" onClick={() => this.setState({ detalhes: null })}>Continuar</Button>
            <Button variant="soft" size="sm" onClick={() => copiar(detalhes).catch(() => {})}>Copiar detalhes</Button>
          </>
        }
      />
    );
  }
}
