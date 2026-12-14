import type { ModuloId } from "../modulos";

/** O que o App passa a toda tela de módulo (src/telas/<modulo>/index.tsx). */
export interface PropsTela {
  /** Filtro pedido por quem abriu o módulo (cartão do Início: "vencidos", "importar"...), ou null. */
  filtro: string | null;
  /** Muda a cada pedido de abertura, mesmo com o mesmo filtro: use como dependência do efeito que aplica o filtro. */
  pedido: number;
  /** A tela está visível. Atalhos de teclado e foco inicial só valem com `ativo`. */
  ativo: boolean;
  abrir: (id: ModuloId, filtro?: string) => void;
  /** Recalcula as pendências do Início e a contagem da Lixeira (chame depois de gravar algo). */
  atualizarInicio: () => void;
  /** Liga ou desliga 'em andamento' no item do menu: trabalho começado e não guardado (spec 6.6). */
  marcarAndamento: (sim: boolean) => void;
}

/** O que a tela Ajustes passa à seção de cada módulo (src/telas/<modulo>/Ajustes.tsx). */
export interface PropsAjustes {
  abrir: (id: ModuloId, filtro?: string) => void;
  atualizarInicio: () => void;
}
