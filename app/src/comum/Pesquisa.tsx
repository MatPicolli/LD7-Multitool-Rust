import { useEffect, useRef } from "react";
import { SearchField } from "../relevo";
import { chave } from "./formato";

/**
 * Campo 'Pesquisar' do topo da lista (spec 5.7). Filtre com `casa(campos, consulta)` de formato.ts.
 * Com `ativo`, recebe o foco ao abrir a tela e com Ctrl+F; Esc limpa.
 */
export function Pesquisa({ valor, aoMudar, ativo, rotulo = "Pesquisar" }: { valor: string; aoMudar: (v: string) => void; ativo: boolean; rotulo?: string }) {
  const caixa = useRef<HTMLSpanElement>(null);
  const campo = () => caixa.current?.querySelector("input");

  useEffect(() => {
    if (!ativo) return;
    campo()?.focus();
    const ouvir = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        campo()?.focus();
        campo()?.select();
      }
    };
    window.addEventListener("keydown", ouvir);
    return () => window.removeEventListener("keydown", ouvir);
  }, [ativo]);

  return (
    <span ref={caixa} className="pesquisa">
      <SearchField
        placeholder={rotulo}
        aria-keyshortcuts="Control+F"
        value={valor}
        onChange={(e) => aoMudar(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && valor) {
            e.stopPropagation();
            aoMudar("");
          }
        }}
      />
    </span>
  );
}

/** Destaca no texto o trecho que casou com a pesquisa, ignorando acento e maiúsculas. */
export function Realce({ texto, consulta }: { texto: string; consulta: string }) {
  const termos = consulta.split(/\s+/).map(chave).filter(Boolean);
  if (!termos.length || !texto) return <>{texto}</>;
  // Mapa de cada letra "chave" para a posição no texto original, para recortar o trecho certo.
  const pos: number[] = [];
  let normal = "";
  [...texto].forEach((c, i) => {
    const k = chave(c);
    for (const ch of k) {
      normal += ch;
      pos.push(i);
    }
  });
  const marca = new Array(texto.length).fill(false);
  for (const t of termos) {
    let i = normal.indexOf(t);
    while (i >= 0) {
      for (let j = pos[i]; j <= pos[i + t.length - 1]; j++) marca[j] = true;
      i = normal.indexOf(t, i + t.length);
    }
  }
  const partes: { t: string; m: boolean }[] = [];
  [...texto].forEach((c, i) => {
    const ult = partes[partes.length - 1];
    if (ult && ult.m === marca[i]) ult.t += c;
    else partes.push({ t: c, m: marca[i] });
  });
  return <>{partes.map((p, i) => (p.m ? <mark key={i}>{p.t}</mark> : <span key={i}>{p.t}</span>))}</>;
}
