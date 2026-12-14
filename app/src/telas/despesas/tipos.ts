// Formas do que vem de `modulos/despesas/mod.rs` (valores em texto invariante, datas ISO).
import { diasEntre, hojeIso, plural, type Tom } from "../../comum";

export interface Item {
  id: number;
  nome: string;
  fornecedor: string;
  /** 0 Pelo site, 1 Por e-mail, 2 Alguém traz, 3 Por telefone. */
  forma: number;
  /** 0 Não (eu lanço), 1 Pasta, 2 E-mail, 3 Site. */
  metodo: number;
  url_portal: string;
  identificador: string;
  documento: string;
  login: string;
  dia_vencimento: number;
  padrao_arquivo: string;
  email_remetente: string;
  email_assunto: string;
  config_http: string;
  observacoes: string;
  ativo: boolean;
  ordem: number;
}

export interface Conta {
  id: number;
  despesa_id: number;
  competencia: string;
  vencimento: string;
  valor: string;
  linha_digitavel: string;
  /** 0 A pagar, 1 Paga, 2 Cancelada. */
  situacao: number;
  caminho_arquivo: string;
  /** 0 à mão, 1 pasta, 2 e-mail, 3 site. */
  origem: number;
  coletado_em: string;
  mes: string;
  completar: boolean;
}

export interface Corrigir {
  onde: "item" | "ajustes";
  botao: string;
}

export interface Linha extends Item {
  senha: "sim" | "ilegivel" | "nao";
  contas: Conta[];
  a_pagar: number;
  vencidas: number;
  vencendo: number;
  completar: number;
  falta: boolean;
  parada: string | null;
  corrigir: Corrigir | null;
  situacao: { texto: string; tom: Tom };
  vencimento_sugerido: string;
  pesquisa: string;
  busca_em: string;
  busca_resultado: string;
  busca_erro: boolean;
  pasta_anexos: string | null;
}

export interface Resultado {
  tipo: "novas" | "nada" | "configurar" | "erro";
  frase: string;
  novas: number;
  repetidas: number;
  completar: number[];
  corrigir: Corrigir | null;
}

export interface Lido {
  valor: string | null;
  vencimento: string | null;
  linha: string;
  competencia: string | null;
}

export interface AjustesDespesas {
  pasta: string;
  sugerida: string;
  dias: number;
  servidor: string;
  porta: number;
  ssl: boolean;
  usuario: string;
  senha: "sim" | "ilegivel" | "nao";
}

export const FORMAS = ["Pelo site", "Por e-mail", "Alguém traz", "Por telefone"];
export const METODOS = ["Não, eu lanço", "Sim, pela pasta onde salvo as 2ª vias", "Sim, pelo e-mail das contas", "Sim, consultando o site (avançado)"];
export const SITUACOES = ["A pagar", "Paga", "Cancelada"];
export const ORIGENS = ["à mão", "pasta", "e-mail", "site"];

/** 'Por e-mail, busca sozinho' / 'Pelo site, você lança' / 'Alguém traz'. */
export function comoChega(i: Item): string {
  const forma = FORMAS[i.forma] ?? FORMAS[0];
  if (i.metodo) return `${forma}, busca sozinho`;
  return i.forma <= 1 ? `${forma}, você lança` : forma;
}

/** Situação de uma conta, com palavra (regra 7: alerta até hoje + 3 dias). */
export function situacaoConta(c: Conta): { texto: string; tom: Tom } {
  if (c.situacao === 1) return { texto: "Paga", tom: "sucesso" };
  if (c.situacao === 2) return { texto: "Cancelada", tom: "neutro" };
  const dias = diasEntre(hojeIso(), c.vencimento);
  if (dias < 0) return { texto: `Vencida há ${plural(-dias, "dia", "dias")}`, tom: "perigo" };
  if (dias === 0) return { texto: "Vence hoje", tom: "aviso" };
  if (dias <= 3) return { texto: `Vence em ${plural(dias, "dia", "dias")}`, tom: "aviso" };
  if (c.completar) return { texto: "Precisa completar", tom: "aviso" };
  return { texto: "A pagar", tom: "neutro" };
}

/**
 * Mês da conta sugerido pelo vencimento: até o dia 10, o mês anterior (regra 3, Q-D1).
 * Mesma regra de `competencia_de` em src-tauri/src/modulos/despesas/coleta.rs — mudou uma, mude a outra.
 */
export function mesSugerido(vencimento: string): string {
  const [a, m, d] = vencimento.split("-").map(Number);
  if (!a || !m || !d) return "";
  const data = d <= 10 ? new Date(a, m - 2, 1) : new Date(a, m - 1, 1);
  return `${data.getFullYear()}-${String(data.getMonth() + 1).padStart(2, "0")}`;
}

/** Servidor de entrada pelo domínio do e-mail (spec 6.5, Ajustes). */
export function servidorDoEmail(email: string): string {
  const dominio = email.split("@")[1]?.trim().toLowerCase() ?? "";
  if (!dominio) return "";
  if (dominio === "gmail.com" || dominio === "googlemail.com") return "imap.gmail.com";
  if (["outlook.com", "hotmail.com", "live.com", "msn.com", "outlook.com.br", "hotmail.com.br"].includes(dominio)) return "outlook.office365.com";
  if (dominio.startsWith("yahoo.")) return "imap.mail.yahoo.com";
  if (dominio === "uol.com.br") return "imap.uol.com.br";
  if (dominio === "bol.com.br") return "imap.bol.com.br";
  if (dominio === "terra.com.br") return "imap.terra.com.br";
  return `imap.${dominio}`;
}
