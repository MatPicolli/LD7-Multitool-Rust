// Tipos que o Rust devolve (src-tauri/src/modulos/enviar_notas) e pequenas ajudas de texto do módulo.
import { chamar, isoParaBr } from "../../comum";

export const en = <T,>(acao: string, args: Record<string, unknown> = {}) => chamar<T>("enviar-notas", acao, args);

export type SituacaoPasta = "nao-escolhida" | "fora-do-ar" | "conflito" | "ok";

export interface Arquivo {
  caminho: string;
  nome: string;
  /** ISO: data do nome '(dd-mm-aaaa)' ou, sem ela, a de criação. */
  data: string;
}

export interface Linha {
  id: number;
  codigo: string;
  nome: string;
  emails: string[];
  nota: Arquivo | null;
  enviada_em: string | null;
  nao_enviada: boolean;
  repetido: boolean;
}

export interface Lista {
  contatos: Linha[];
  situacao_notas: SituacaoPasta;
}

export interface PastaArquivos {
  situacao: SituacaoPasta;
  arquivos: Arquivo[];
}

export interface Detalhe {
  id: number;
  codigo: string;
  nome: string;
  emails: string[];
  ultimo_envio: { quando: string; nomes: string[] } | null;
  boletos_de: string[];
  notas: PastaArquivos;
  boletos: PastaArquivos;
}

export interface Conta {
  remetente: string;
  servidor: string;
  porta: number;
  ssl: boolean;
  usuario: string;
  senha: "sim" | "ilegivel" | "nao";
  configurada: boolean;
}

export interface Provedor {
  nome: string;
  servidor: string;
  porta: number;
  ssl: boolean;
  senha_de_app: boolean;
}

export interface Envio {
  chave: string;
  id: number;
  falhou: boolean;
  quando: string;
  data: string;
  contato_id: number;
  contato: string;
  para: string;
  assunto: string;
  anexos: number;
  arquivos: string[];
  nomes: string[];
  corpo: string;
  origem: string;
  erro: string;
}

export interface Contagem {
  situacao: SituacaoPasta;
  pdfs: number;
  codigos: number;
  em_subpastas: boolean;
}

/** O que 'Enviar de novo' / 'Tentar de novo' leva ao painel de envio. */
export interface Rascunho {
  para: string[];
  assunto: string;
  corpo: string;
  anexos: string[];
  falha_id?: number;
}

/** '21/07' */
export const diaMes = (iso: string) => isoParaBr(iso).slice(0, 5);

/** "a", "a e b", "a, b e c" */
export function juntar(l: string[]): string {
  return l.length <= 1 ? (l[0] ?? "") : `${l.slice(0, -1).join(", ")} e ${l[l.length - 1]}`;
}

/** Frase do aviso de conclusão pelo {tipo} enviado. */
export function enviado(tipo: string): string {
  return ({ "NF-e": "Nota enviada", "NF-e e Boleto": "Nota e boleto enviados", Boleto: "Boleto enviado" } as Record<string, string>)[tipo] ?? "Documentos enviados";
}

