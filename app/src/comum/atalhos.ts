import { useEffect, useRef } from "react";

const editavel = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName));

function combinacao(e: KeyboardEvent): string {
  const tecla = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && e.key.length > 1 && "Shift", tecla].filter(Boolean).join("+");
}

/**
 * Atalhos da tela enquanto ela está ativa: `useAtalhos(ativo, { "Ctrl+N": cadastrar, "F5": atualizar, "Ctrl+P": imprimir })`.
 * Teclas sem Ctrl/Alt (Delete, letras) não disparam enquanto se digita num campo.
 */
export function useAtalhos(ativo: boolean, atalhos: Record<string, (e: KeyboardEvent) => void>) {
  const ref = useRef(atalhos);
  ref.current = atalhos;
  useEffect(() => {
    if (!ativo) return;
    const ouvir = (e: KeyboardEvent) => {
      const c = combinacao(e);
      const f = ref.current[c];
      if (!f || (editavel(e.target) && !e.ctrlKey && !e.altKey && !/^F\d+$/.test(e.key))) return;
      e.preventDefault();
      f(e);
    };
    window.addEventListener("keydown", ouvir);
    return () => window.removeEventListener("keydown", ouvir);
  }, [ativo]);
}
