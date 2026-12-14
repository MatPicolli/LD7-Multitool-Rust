// Ponte com o Rust. Todo módulo fala com o próprio despachante por `chamar`; o resto aqui é comum.
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import type { ModuloComDados, ModuloId } from "../modulos";

/** Chama `modulos::<m>::<m>(acao, args)` no Rust. O erro já vem em português (ver `erroDe`). */
export function chamar<T>(modulo: ModuloComDados, acao: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>(modulo.replace("-", "_"), { acao, args });
}

export interface Erro {
  /** Frase para a pessoa (spec 5.1). */
  mensagem: string;
  /** Texto técnico para 'Ver detalhes'. */
  detalhes?: string;
}

/** O Rust manda "frase\n---\ndetalhes" (comum/erro.rs); isto separa as duas partes. */
export function erroDe(e: unknown): Erro {
  const texto = e instanceof Error ? e.message : typeof e === "string" ? e : JSON.stringify(e);
  const [mensagem, ...resto] = texto.split("\n---\n");
  return { mensagem, detalhes: resto.length ? resto.join("\n---\n") : undefined };
}

export const registrarErro = (texto: string) => invoke<void>("registrar_erro", { texto }).catch(() => {});

// ——— Ajustes (tabela `configuracoes`; senhas NÃO passam por aqui) ———
export const lerAjustes = (chaves: string[]) => invoke<Record<string, string>>("config_ler", { chaves });
export const salvarAjuste = (chave: string, valor: string) => invoke<void>("config_salvar", { chave, valor });

// ——— Arquivos, pastas e sites ———
/** Abre um arquivo (ou uma pasta) com o programa padrão do Windows. */
export const abrirArquivo = (caminho: string) => invoke<void>("abrir_caminho", { caminho });
/** 'Abrir pasta': abre o Explorer com o arquivo selecionado. */
export const mostrarNaPasta = (caminho: string) => invoke<void>("mostrar_na_pasta", { caminho });
export const abrirSite = (url: string) => invoke<void>("abrir_url", { url });
export const pastaExiste = (caminho: string) => invoke<boolean>("pasta_existe", { caminho });

export async function escolherPasta(titulo: string, atual?: string): Promise<string | null> {
  const r = await open({ directory: true, title: titulo, defaultPath: atual || undefined });
  return typeof r === "string" ? r : null;
}

export interface FiltroArquivo {
  nome: string;
  extensoes: string[];
}

export async function escolherArquivos(titulo: string, filtros: FiltroArquivo[], varios = false): Promise<string[]> {
  const r = await open({ title: titulo, multiple: varios, filters: filtros.map((f) => ({ name: f.nome, extensions: f.extensoes })) });
  return r === null ? [] : Array.isArray(r) ? r : [r];
}

export async function escolherOndeSalvar(titulo: string, nomeSugerido: string, filtros: FiltroArquivo[]): Promise<string | null> {
  return save({ title: titulo, defaultPath: nomeSugerido, filters: filtros.map((f) => ({ name: f.nome, extensions: f.extensoes })) });
}

/** Copia texto comum (linha digitável, CNPJ). Senha: use o despachante do módulo (some em 30 s). */
export async function copiar(texto: string): Promise<void> {
  try {
    await writeText(texto);
  } catch (e) {
    throw `Não deu para copiar agora. Tente de novo em alguns segundos.\n---\n${String(e)}`;
  }
}

// ——— Lixeira (spec 5.18) ———
export type TabelaLixeira =
  | "cadastros_email" | "cadastro_email_destinatarios" | "boletos" | "clientes"
  | "representantes" | "comissoes" | "despesas" | "despesas_lancamentos";

export interface ItemLixeira {
  tabela: TabelaLixeira;
  id: number;
  o_que: string;
  de_onde: string;
  modulo: ModuloId;
  quando: string;
  dias_restantes: number;
  valor: string | null;
  junto: string | null;
}

/** Excluir = mandar para a Lixeira (os filhos vão junto). Ofereça 'Desfazer' com `restaurarDaLixeira`. */
export const excluirParaLixeira = (tabela: TabelaLixeira, ids: number[]) => invoke<string>("lixeira_excluir", { tabela, ids });
export const restaurarDaLixeira = (tabela: TabelaLixeira, ids: number[]) => invoke<void>("lixeira_restaurar", { tabela, ids });
export const listarLixeira = () => invoke<ItemLixeira[]>("lixeira_listar");
export const excluirAgora = (tabela: TabelaLixeira, id: number) => invoke<void>("lixeira_excluir_agora", { tabela, id });
export const esvaziarLixeira = () => invoke<void>("lixeira_esvaziar");

// ——— Programa e Início ———
export interface Pendencia {
  modulo: ModuloId;
  frase: string;
  valor: string | null;
  tom: "perigo" | "aviso";
  acao: string;
  filtro: string | null;
}

export interface Passo {
  id: string;
  empresa: string;
  frase: string;
  feito: boolean;
  pulado: boolean;
  acao: string;
  modulo: ModuloId;
  filtro: string | null;
}

export interface Inicio {
  pendencias: Pendencia[];
  avisos: Pendencia[];
  falhas: string[];
  verificados: ModuloId[];
  para_comecar: Passo[];
  dados_trazidos: string | null;
  lixeira: number;
}

export const abrirPrograma = () => invoke<{ caminho: string }>("abrir_programa");
export const pendenciasInicio = () => invoke<Inicio>("pendencias_inicio");
export const pularPasso = (id: string) => invoke<void>("pular_passo", { id });
export const retomarParaComecar = () => invoke<void>("retomar_para_comecar");
export const dispensarDadosTrazidos = () => invoke<void>("dispensar_dados_trazidos");
export const caminhoDados = () => invoke<string>("caminho_dados");
export const caminhoRegistro = () => invoke<string | null>("caminho_registro");
