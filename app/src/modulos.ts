// Menu do programa (ESPECIFICACAO-UX.md, 3.1). Ordem e atalhos Ctrl+N seguem a Ordem dos módulos do programa antigo.
export type ModuloId = "inicio" | "enviar-notas" | "boletos" | "clientes" | "despesas" | "notas-compra" | "comissoes" | "ajustes";
/** Módulos com dados e despachante próprio no Rust (src-tauri/src/modulos/<id com _>). */
export type ModuloComDados = Exclude<ModuloId, "inicio" | "ajustes">;

export interface Modulo {
  id: ModuloId;
  nome: string;
  atalho: string;
  /** Tecla que, com Ctrl, abre o módulo. */
  tecla: string;
  paraQueServe: string;
}

export const INICIO: Modulo = { id: "inicio", nome: "Início", atalho: "Ctrl+0", tecla: "0", paraQueServe: "O que precisa de atenção hoje." };
export const AJUSTES: Modulo = { id: "ajustes", nome: "Ajustes", atalho: "Ctrl+,", tecla: ",", paraQueServe: "Pastas, conta de envio de e-mail, Lixeira e onde estão os dados." };

export const GRUPOS: { nome: string; modulos: Modulo[] }[] = [
  {
    nome: "Lojão da 7",
    modulos: [
      { id: "enviar-notas", nome: "Enviar notas", atalho: "Ctrl+1", tecla: "1", paraQueServe: "Mandar por e-mail a nota fiscal e o boleto de um cliente da loja, achando o PDF certo sozinho." },
      { id: "boletos", nome: "Boletos", atalho: "Ctrl+2", tecla: "2", paraQueServe: "Acompanhar os boletos emitidos para os clientes: o que vence, o que venceu e o que foi recebido." },
      { id: "despesas", nome: "Despesas", atalho: "Ctrl+4", tecla: "4", paraQueServe: "Lembrar as contas fixas da loja e mostrar o que já chegou, o que falta e o que vence." },
      { id: "notas-compra", nome: "Notas de compra", atalho: "Ctrl+5", tecla: "5", paraQueServe: "Guardar as fotos das notas de compra na pasta do fornecedor, por ano e data." },
    ],
  },
  {
    nome: "MILITARI",
    modulos: [
      { id: "clientes", nome: "Clientes", atalho: "Ctrl+3", tecla: "3", paraQueServe: "Guardar a ficha de cada cliente da MILITARI e gerar a ficha em PDF." },
      { id: "comissoes", nome: "Comissões", atalho: "Ctrl+6", tecla: "6", paraQueServe: "Acompanhar as parcelas de cada venda e pagar a comissão do vendedor no fechamento do mês." },
    ],
  },
];

export const TODOS: Modulo[] = [INICIO, ...GRUPOS.flatMap((g) => g.modulos), AJUSTES];
export const porId = (id: ModuloId) => TODOS.find((m) => m.id === id)!;
