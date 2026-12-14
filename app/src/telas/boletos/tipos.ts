// Formas que o despachante "boletos" devolve (src-tauri/src/modulos/boletos).
import { chamar, plural, type Tom } from "../../comum";

export interface Boleto {
  id: number;
  nome: string;
  /** Texto invariante ("1325.41"). */
  valor: string;
  /** ISO 'yyyy-MM-dd'. */
  validade: string;
  nosso_numero: string;
  nfe_referente: string;
  /** 0 A receber · 1 Recebido · 2 Cancelado · 3 Protestado (regra 1). */
  estado: number;
  caminho_arquivo: string;
  caminho_nfe: string;
  pagina: number | null;
  recebido_em: string;
  enviado_em: string;
  /** "nome,valor,vencimento": o que a leitura do PDF não achou. */
  nao_lidos: string;
  nfe_manual: boolean;
}

export interface Linha extends Boleto {
  situacao: string;
  tom: Tom;
  alerta: boolean;
  vencido: boolean;
  existe_pdf: boolean;
  existe_nfe: boolean;
  /** Sem PDF ou PDF apagado (pasta fora do ar não conta). */
  sem_pdf: boolean;
  parcela: string;
  conferir: boolean;
  busca: string[];
}

export interface Pastas {
  boletos: string;
  notas: string;
  /** [pasta da importação, pasta do Enviar notas] quando as duas chaves antigas divergem. */
  conflito: [string, string] | null;
}

export interface Lista {
  boletos: Linha[];
  hoje: string;
  conta_configurada: boolean;
  pastas: Pastas;
}

export interface Candidato {
  nome: string;
  valor: string;
  validade: string;
  nosso_numero: string;
  nfe_referente: string;
  caminho_arquivo: string;
  pagina: number | null;
  parcela: string;
  nao_lidos: string;
  duplicata: string;
}

export interface Procura {
  ligados: number;
  sem_numero: number;
  sem_nota_na_pasta: number;
  ids_sem_nota: number[];
  pasta_configurada: boolean;
}

export const ESTADOS = ["A receber", "Recebido", "Cancelado", "Protestado"];

export const NOVO: Boleto = {
  id: 0, nome: "", valor: "", validade: "", nosso_numero: "", nfe_referente: "", estado: 0, caminho_arquivo: "",
  caminho_nfe: "", pagina: null, recebido_em: "", enviado_em: "", nao_lidos: "", nfe_manual: false,
};

export const nomeArquivo = (caminho: string) => caminho.split(/[\\/]/).pop() ?? "";
export const pastaDe = (caminho: string) => caminho.slice(0, Math.max(caminho.lastIndexOf("\\"), caminho.lastIndexOf("/")));

export const boletos = <T>(acao: string, args: Record<string, unknown> = {}) => chamar<T>("boletos", acao, args);

/** 'Enviado em 09/12 às 10:42' a partir de 'yyyy-MM-dd HH:mm'. */
export function enviadoEm(v: string): string {
  const m = /^\d{4}-(\d{2})-(\d{2}) (\d{2}:\d{2})/.exec(v);
  return m ? `${m[2]}/${m[1]} às ${m[3]}` : "";
}

/** '3 boletos ligados. 5 continuam sem nota: 2 sem número de nota, 3 sem nota com o mesmo número na pasta.' */
export function fraseProcura(r: Procura): string {
  const ligados = r.ligados ? `Notas ligadas a ${plural(r.ligados, "boleto", "boletos")}.` : "Nenhuma nota nova ligada.";
  const resto = r.sem_numero + r.sem_nota_na_pasta;
  if (!resto) return ligados;
  const motivos = [
    r.sem_numero && plural(r.sem_numero, "sem número de nota", "sem número de nota"),
    r.sem_nota_na_pasta && `${r.sem_nota_na_pasta} sem nota com o mesmo número na pasta`,
  ].filter(Boolean).join(", ");
  return `${ligados} ${plural(resto, "continua", "continuam")} sem nota: ${motivos}.`;
}
