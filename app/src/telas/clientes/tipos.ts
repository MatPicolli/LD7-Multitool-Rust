// Formas que o despachante `clientes` (src-tauri/src/modulos/clientes) devolve.
import { chamar, chave, documento } from "../../comum";

export interface Cliente {
  id: number;
  codigo: string;
  /** 0 = pessoa física, 1 = empresa */
  tipo_cliente: number;
  ativo: boolean;
  razao_social: string;
  nome_fantasia: string;
  cpf: string;
  cnpj: string;
  ie: string;
  inscricao_municipal: string;
  rg: string;
  estado_civil: string;
  sexo: string;
  data_nascimento: string;
  nacionalidade: string;
  naturalidade: string;
  endereco: string;
  numero: string;
  complemento: string;
  cep: string;
  uf: string;
  cidade: string;
  bairro: string;
  email1: string;
  email2: string;
  telefone1: string;
  telefone2: string;
  site: string;
  contato: string;
  contato_email: string;
  contato_telefone: string;
  representante_id: number | null;
  representante_nome: string;
  representante_na_lixeira: boolean;
  documento_em_dobro: boolean;
}

export interface Representante {
  id: number;
  nome: string;
  email: string;
  telefone1: string;
  telefone2: string;
  clientes: number;
  incompleto: boolean;
}

export interface Dono {
  id: number;
  codigo: string;
  razao_social: string;
  na_lixeira: boolean;
}

export interface Conferencia {
  digitos: string;
  completo: boolean;
  valido: boolean;
  dono: Dono | null;
}

export interface Proposta {
  campo: keyof Cliente;
  rotulo: string;
  valor: string;
}

export interface Consulta {
  rotulos: string[];
  fontes: { nome: string; valores: string[] | null; erro: string | null; tempo_ms: number; propostas: Proposta[] }[];
  consolidado: { valor: string; concordam: number; total: number }[];
  propostas: Proposta[];
  resumo: string;
  alerta: string | null;
}

export interface Endereco {
  endereco: string;
  bairro: string;
  cidade: string;
  uf: string;
  cep: string;
}

export const cl = <T,>(acao: string, args: Record<string, unknown> = {}) => chamar<T>("clientes", acao, args);

export const FISICA = 0;

export const docDe = (c: Cliente) => (c.tipo_cliente === FISICA ? c.cpf : c.cnpj);

/** Representante com '(na Lixeira)' enquanto estiver lá (spec 5.18). */
export const nomeRep = (c: Cliente) => (c.representante_nome ? c.representante_nome + (c.representante_na_lixeira ? " (na Lixeira)" : "") : "");

/** O que a pesquisa olha (spec 6.3: também cidade, representante, e-mails e telefones). */
export const camposPesquisa = (c: Cliente) => [
  c.codigo, c.razao_social, c.nome_fantasia, c.cpf, c.cnpj, documento(c.cpf), documento(c.cnpj), c.cidade, c.uf, nomeRep(c),
  c.email1, c.email2, c.contato_email, c.telefone1, c.telefone2, c.contato_telefone, c.contato,
];

/** Comparação de texto da regra 10 (sem acento, maiúsculas, espaços) para 'igual/diferente'. */
export const mesmoValor = (a: string, b: string) => chave(a) === chave(b);

/** Máscara ao digitar e exibir: CPF 000.000.000-00, CNPJ 00.000.000/0000-00, CEP 00000-000 (corta o excesso). */
export function mascara(texto: string, tipo: "cpf" | "cnpj" | "cep"): string {
  const max = { cpf: 11, cnpj: 14, cep: 8 }[tipo];
  const seps: Record<string, [number, string][]> = {
    cpf: [[3, "."], [6, "."], [9, "-"]],
    cnpj: [[2, "."], [5, "."], [8, "/"], [12, "-"]],
    cep: [[5, "-"]],
  };
  const d = texto.replace(/\D/g, "").slice(0, max);
  let r = "";
  [...d].forEach((c, i) => {
    const s = seps[tipo].find(([p]) => p === i);
    r += (s ? s[1] : "") + c;
  });
  return r;
}

export const UFS = ["AC", "AL", "AP", "AM", "BA", "CE", "DF", "ES", "GO", "MA", "MT", "MS", "MG", "PA", "PB", "PR", "PE", "PI", "RJ", "RN", "RS", "RO", "RR", "SC", "SP", "SE", "TO"];
export const ESTADOS_CIVIS = ["Solteiro(a)", "Casado(a)", "Divorciado(a)", "Viúvo(a)", "União Estável"];
