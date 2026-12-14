import { diasEntre, hojeIso, isoParaBr, numero, plural, reais, somar, type Tom } from "../../comum";

/** Uma linha de `comissoes` como o Rust manda (modulos/comissoes/mod.rs, `Parcela`). */
export interface Parcela {
  id: number;
  /** Nº: posição na ordem de vencimento de todas as parcelas (regra 2). */
  numero: number;
  nota_fiscal: string;
  numero_boleto: string;
  cliente: string;
  ref_pedido: string;
  valor_nf: string;
  vencimento: string;
  parcela: string;
  valor_parcela: string;
  percentual: string;
  paga: boolean;
  data_pagamento: string;
  venda_id: number | null;
  /** Cheia, sem arredondar (regra 3). */
  comissao: string;
}

export interface Venda {
  cliente: string;
  nota_fiscal: string;
  ref_pedido: string;
  valor_nf: string;
  quantidade: number;
  primeiro_vencimento: string;
  intervalo: number;
  primeiro_boleto: string;
  percentual: string;
}

export interface Gerada {
  parcela: string;
  numero_boleto: string;
  vencimento: string;
  valor_parcela: string;
  comissao: string;
}

export const comissaoDe = (l: Parcela[]) => somar(l.map((p) => p.comissao));

/** Situação da tabela de vocabulário (spec 6.4), com 'Vence em N dias' até 7 dias. */
export function situacao(p: Parcela, hoje = hojeIso()): { texto: string; tom: Tom } {
  if (p.paga && p.data_pagamento) return { texto: `Paga ao vendedor em ${isoParaBr(p.data_pagamento)}`, tom: "sucesso" };
  if (p.paga) return { texto: "Recebida", tom: "info" };
  if (!p.vencimento) return { texto: "A receber", tom: "neutro" };
  const dias = diasEntre(hoje, p.vencimento);
  if (dias < 0) return { texto: `Vencida há ${plural(-dias, "dia", "dias")}`, tom: "perigo" };
  if (dias === 0) return { texto: "Vence hoje", tom: "aviso" };
  if (dias <= 7) return { texto: `Vence em ${plural(dias, "dia", "dias")}`, tom: "aviso" };
  return { texto: "A receber", tom: "neutro" };
}

/** 'UNICA' → 'À vista'; '01/13' → '1 de 13' (só na tela, regra 6). */
export function rotuloParcela(p: string): string {
  if (p.trim().toUpperCase() === "UNICA") return "À vista";
  const m = /^(\d+)\/(\d+)$/.exec(p.trim());
  return m ? `${+m[1]} de ${+m[2]}` : p;
}

/** Filtro 'Situação' (regra 15 e spec 6.4, Acompanhar 3). */
export const SITUACOES = [
  { valor: "", rotulo: "Todas" },
  { valor: "a-receber", rotulo: "A receber" },
  { valor: "recebidas", rotulo: "Recebidas" },
  { valor: "vencidas", rotulo: "Vencidas" },
  { valor: "vencendo", rotulo: "Vencem em 7 dias" },
  { valor: "a-pagar-vendedor", rotulo: "Recebida (a pagar ao vendedor)" },
  { valor: "pagas", rotulo: "Paga ao vendedor" },
];

export function naSituacao(p: Parcela, filtro: string, hoje = hojeIso()): boolean {
  switch (filtro) {
    case "a-receber": return !p.paga;
    case "recebidas": return p.paga;
    case "vencidas": return !p.paga && p.vencimento < hoje;
    case "vencendo": return !p.paga && p.vencimento >= hoje && diasEntre(hoje, p.vencimento) <= 7;
    case "a-pagar-vendedor": return p.paga && !p.data_pagamento;
    case "pagas": return !!p.data_pagamento;
    default: return true;
  }
}

/** Regra 16: o que a pesquisa enxerga (inclui as palavras antigas Pago / Não pago). */
export function camposDaPesquisa(p: Parcela): string[] {
  const valor = p.valor_parcela.includes(".") || p.valor_parcela === "" ? p.valor_parcela : `${p.valor_parcela}.00`;
  return [
    p.nota_fiscal, p.numero_boleto, p.cliente, p.ref_pedido, p.parcela, rotuloParcela(p.parcela),
    situacao(p).texto, p.paga ? "Pago" : "Não pago",
    numero(p.valor_nf), numero(p.valor_parcela), valor,
    isoParaBr(p.vencimento), isoParaBr(p.data_pagamento),
  ];
}

/** '3 parcelas · comissão R$ 412,30'. */
export const resumoParcelas = (l: Parcela[], um = "parcela", varios = "parcelas") => `${plural(l.length, um, varios)} · comissão ${reais(comissaoDe(l))}`;

/** 'ARMEIRO (NF 23)' ou '2 clientes'. */
export function deQuem(l: Parcela[]): string {
  const nomes = [...new Set(l.map((p) => p.cliente))];
  if (nomes.length !== 1) return plural(nomes.length, "cliente", "clientes");
  const nfs = [...new Set(l.map((p) => p.nota_fiscal).filter(Boolean))];
  return nfs.length === 1 ? `${nomes[0]} (NF ${nfs[0]})` : nomes[0];
}

/** Estado gravado antes de uma ação, para o 'Desfazer'. */
export const estados = (l: Parcela[]) => l.map((p) => ({ id: p.id, paga: p.paga, data_pagamento: p.data_pagamento }));

export const INTERVALOS = [
  { valor: "30", rotulo: "30 dias" },
  { valor: "28", rotulo: "28 dias" },
  { valor: "21", rotulo: "21 dias" },
  { valor: "15", rotulo: "15 dias" },
  { valor: "14", rotulo: "14 dias" },
  { valor: "7", rotulo: "7 dias" },
  { valor: "0", rotulo: "Mensal (mesmo dia do mês)" },
];

/** valor × percentual / 100 exato, em texto invariante (regra 3), para mostrar enquanto se edita. */
export function comissaoDeValor(valor: string, percentual: string): string {
  const ler = (t: string): [bigint, number] => {
    const [i, f = ""] = t.split(".");
    return [BigInt((i || "0") + f), f.length];
  };
  const [a, ca] = ler(valor);
  const [b, cb] = ler(percentual);
  const casas = ca + cb + 2;
  const t = (a * b).toString().padStart(casas + 1, "0");
  return `${t.slice(0, -casas)}.${t.slice(-casas)}`;
}

/** '10' / '12.5' → '10%' / '12,5%'. */
export const pct = (p: string) => `${p.replace(".", ",")}%`;
