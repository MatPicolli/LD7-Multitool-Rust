import { getCurrentWebview } from "@tauri-apps/api/webview";

// Guardado no próprio computador, não no dados.db: a escala do Windows (100%, 150%…) é de cada máquina.
const CHAVE = "ld7-tamanho";
export const TAMANHOS = [70, 80, 90, 100, 110, 125];

export const tamanhoAtual = () => {
  const t = Number(localStorage.getItem(CHAVE));
  return TAMANHOS.includes(t) ? t : 100;
};

/** Zoom do próprio WebView: como o zoom do navegador, mantém cliques, arrasto e medidas certos. */
export async function aplicarTamanho(porcento: number) {
  localStorage.setItem(CHAVE, String(porcento));
  try {
    await getCurrentWebview().setZoom(porcento / 100);
  } catch {
    // Fora do Tauri (página no navegador) não há WebView para ajustar.
  }
}
