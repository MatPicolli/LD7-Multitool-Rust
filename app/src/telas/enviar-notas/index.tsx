import { Alert } from "../../relevo";
import { Cabecalho, type PropsTela } from "../../comum";

// Tela do módulo. Recebe o filtro pedido pelo Início (ver PADROES.md, "Filtros de abertura").
export default function Tela({ abrir }: PropsTela) {
  return (
    <div>
      <Cabecalho modulo="enviar-notas" abrir={abrir} />
      <Alert tone="info" title="Esta tela ainda vai ser construída">
        Por enquanto, use o programa antigo para este módulo.
      </Alert>
    </div>
  );
}
