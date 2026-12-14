// Dinheiro, datas, plural e pesquisa — as mesmas regras de src-tauri/src/comum (dinheiro.rs,
// datas.rs, texto.rs). Dinheiro chega do Rust em texto invariante ("1325.41"): nunca use
// float para somar; use `somar`.

// ——— Dinheiro ———
const CASAS = 6;
const ESCALA = 10n ** BigInt(CASAS);

/** "1325.41" → inteiro com 6 casas. Texto estranho vale 0 (como no banco). */
function inteiro(v: string): bigint {
  const m = /^\s*(-?)(\d*)(?:\.(\d*))?\s*$/.exec(v);
  if (!m || (!m[2] && !m[3])) return 0n;
  const n = BigInt(m[2] || "0") * ESCALA + BigInt((m[3] || "").slice(0, CASAS).padEnd(CASAS, "0"));
  return m[1] ? -n : n;
}

function invariante(n: bigint): string {
  const neg = n < 0n;
  const a = neg ? -n : n;
  const frac = (a % ESCALA).toString().padStart(CASAS, "0").replace(/0+$/, "");
  return `${neg ? "-" : ""}${a / ESCALA}${frac ? "." + frac : ""}`;
}

/** Soma exata de valores em texto invariante. */
export function somar(valores: string[]): string {
  return invariante(valores.reduce((t, v) => t + inteiro(v), 0n));
}

/** "1.234,56" (sem "R$"), arredondado só aqui (meio para longe do zero). */
export function numero(v: string): string {
  const n = inteiro(v);
  const neg = n < 0n;
  const passo = ESCALA / 100n;
  const centavos = ((neg ? -n : n) + passo / 2n) / passo;
  const reais = (centavos / 100n).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  return `${neg && centavos > 0n ? "-" : ""}${reais},${(centavos % 100n).toString().padStart(2, "0")}`;
}

/** "R$ 1.234,56" (negativo: "-R$ 12,50"). */
export function reais(v: string): string {
  const t = numero(v);
  return t.startsWith("-") ? `-R$ ${t.slice(1)}` : `R$ ${t}`;
}

/** O que se digita em pt-BR ("R$ 1.234,56", "1234,56", "1234.56", "1.234") → "1234.56". `null` se não for valor; "" se vazio. */
export function lerDinheiro(texto: string): string | null {
  const limpo = texto.replace("R$", "").replace(/[\s\u00a0]/g, "");
  if (!limpo) return "";
  const neg = limpo.startsWith("-");
  const corpo = neg ? limpo.slice(1) : limpo;
  if (!corpo || !/^[\d.,]+$/.test(corpo)) return null;
  let normal: string;
  if (corpo.includes(",")) {
    if (corpo.split(",").length > 2) return null;
    normal = corpo.replace(/\./g, "").replace(",", ".");
  } else {
    const partes = corpo.split(".");
    normal = partes.length > 2 || (partes.length === 2 && partes[1].length === 3) ? corpo.replace(/\./g, "") : corpo;
  }
  if (!/^\d*(\.\d+)?$/.test(normal) || normal === "" || normal === ".") return null;
  return invariante(inteiro(normal) * (neg ? -1n : 1n));
}

// ——— Datas (banco 'yyyy-MM-dd', tela 'dd/mm/aaaa') ———
export function hojeIso(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function isoParaBr(iso: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim());
  return m ? `${m[3]}/${m[2]}/${m[1]}` : "";
}

/** dd/MM/yyyy, d/M/yyyy, dd/MM/yy, d/M/yy ou yyyy-MM-dd → ISO; `null` se não for data. Ano com 2 dígitos: até 49 = 20xx. */
export function brParaIso(texto: string): string | null {
  const t = texto.trim();
  let a: number, m: number, d: number;
  const iso = /^(\d{4})-(\d{2})-(\d{2})$/.exec(t);
  const br = /^(\d{1,2})\/(\d{1,2})\/(\d{2}|\d{4})$/.exec(t);
  if (iso) [a, m, d] = [+iso[1], +iso[2], +iso[3]];
  else if (br) {
    [d, m, a] = [+br[1], +br[2], +br[3]];
    if (br[3].length === 2) a += a <= 49 ? 2000 : 1900;
  } else return null;
  const data = new Date(Date.UTC(a, m - 1, d));
  if (data.getUTCFullYear() !== a || data.getUTCMonth() !== m - 1 || data.getUTCDate() !== d) return null;
  return `${a}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
}

/**
 * Põe as barras enquanto a pessoa digita: "02052026" e "2/5/2026" viram "02/05/2026".
 * Barra digitada depois de um dígito só completa com zero. Texto ISO colado passa intacto.
 */
export function mascararData(texto: string): string {
  if (/^\d{4}-/.test(texto.trim())) return texto;
  const seg = [""];
  for (const c of texto) {
    const i = seg.length - 1;
    if (/\d/.test(c)) {
      if (i < 2 && seg[i].length === 2) seg.push(c);
      else if (seg[i].length < (i < 2 ? 2 : 4)) seg[i] += c;
    } else if (seg[i] !== "" && i < 2) {
      if (seg[i].length === 1) seg[i] = "0" + seg[i];
      seg.push("");
    }
  }
  return seg.join("/");
}

/** Dias de `de` até `ate` (ISO). */
export function diasEntre(de: string, ate: string): number {
  const ms = (s: string) => Date.UTC(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8, 10));
  return Math.round((ms(ate) - ms(de)) / 86_400_000);
}

export type Tom = "perigo" | "aviso" | "sucesso" | "neutro" | "info";

/** Situação de prazo (spec 5.8): 'Vence hoje', 'Vence em 2 dias', 'Vencido há 5 dias'. */
export function prazo(vencimento: string, opcoes: { feminino?: boolean; avisoDias?: number; hoje?: string } = {}): { texto: string; tom: Tom } {
  const dias = diasEntre(opcoes.hoje ?? hojeIso(), vencimento);
  if (dias < 0) return { texto: `${opcoes.feminino ? "Vencida" : "Vencido"} há ${plural(-dias, "dia", "dias")}`, tom: "perigo" };
  if (dias === 0) return { texto: "Vence hoje", tom: "aviso" };
  return { texto: `Vence em ${plural(dias, "dia", "dias")}`, tom: dias <= (opcoes.avisoDias ?? 0) ? "aviso" : "neutro" };
}

// ——— Texto ———
/** "1 boleto", "3 boletos". */
export function plural(n: number, um: string, varios: string): string {
  return `${n} ${n === 1 ? um : varios}`;
}

/** CPF (11 dígitos) ou CNPJ (14) com máscara; outro tamanho volta como está. */
export function documento(digitos: string): string {
  const d = digitos.replace(/\D/g, "");
  if (d.length === 11) return d.replace(/(\d{3})(\d{3})(\d{3})(\d{2})/, "$1.$2.$3-$4");
  if (d.length === 14) return d.replace(/(\d{2})(\d{3})(\d{3})(\d{4})(\d{2})/, "$1.$2.$3/$4-$5");
  return digitos;
}

/** Chave de pesquisa: minúsculas, sem acentos, só letras e dígitos ("12.345.678/0001-90" → "12345678000190"). */
export function chave(texto: string): string {
  return texto.normalize("NFD").replace(/[^\p{L}\p{N}]/gu, "").toLowerCase();
}

/** Cada palavra da consulta aparece em algum campo (spec 5.7). Igual a `casa` de texto.rs. */
export function casa(campos: (string | null | undefined)[], consulta: string): boolean {
  const alvo = campos.map((c) => chave(c ?? "")).join(" ");
  return consulta.split(/\s+/).map(chave).filter(Boolean).every((t) => alvo.includes(t));
}
