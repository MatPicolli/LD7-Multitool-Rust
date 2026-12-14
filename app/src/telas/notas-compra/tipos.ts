// Respostas do despachante `notas_compra` (src-tauri/src/modulos/notas_compra/mod.rs).

/** Chave salva com o caminho da pasta das notas (regra 12). */
export const CHAVE_RAIZ = "notasentrada_pasta_raiz";

/** Nome real da pasta de fotos novas no disco (regra 2); na tela ela se chama 'Fotos novas'. */
export const PASTA_FOTOS_NOVAS = "---------- PARA SEPARAR";

export interface Foto {
  caminho: string;
  nome: string;
  modificado: number;
}

export interface Estado {
  raiz: string;
  situacao: "sem-pasta" | "fora-do-ar" | "sem-fotos-novas" | "pronta";
  fotos: Foto[];
  outros: string[];
  fornecedores: string[];
}

export interface NotaExistente {
  base: string;
  rotulo: string;
  paginas: number;
  primeira: string | null;
  conflito: boolean;
  caminho: string;
}

export interface Previa {
  fornecedor: { nome: string; novo: boolean; trocado: boolean } | null;
  erro_fornecedor: string | null;
  parecidos: string[];
  ano: string;
  notas: NotaExistente[];
}

export type Modo = { tipo: "nova" } | { tipo: "outra" } | { tipo: "juntar"; base: string };

export interface Guardado {
  texto: string;
  destino: string;
  feito: unknown;
  fornecedor: string;
}

/** Fornecedor sugerido pelo CNPJ da página 1 (cnpj.rs): a pasta mais recente e as outras em que já foi guardado. */
export interface Sugestao {
  cnpj: string;
  pasta: string;
  notas: number;
  outras: string[];
}

/** Data achada na foto pelo OCR do Windows (ocr.rs). Retângulo de 0 a 1 da foto como exibida. */
export interface DataNaFoto {
  texto: string;
  iso: string;
  x: number;
  y: number;
  w: number;
  h: number;
  emissao: boolean;
}
