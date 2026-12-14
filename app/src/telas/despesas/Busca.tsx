import { useEffect, useRef, useState } from "react";
import { Button, ProgressBar } from "../../relevo";
import { Dialogo, Situacao, chamar, erroDe, plural, type Tom } from "../../comum";
import type { Corrigir, Linha, Resultado } from "./tipos";

type Estado = "aguardando" | "buscando" | Resultado;

const PALAVRA: Record<Resultado["tipo"], (r: Resultado) => { texto: string; tom: Tom }> = {
  novas: (r) => ({ texto: plural(r.novas, "conta nova", "contas novas"), tom: "sucesso" }),
  nada: () => ({ texto: "Nada novo", tom: "neutro" }),
  configurar: () => ({ texto: "Precisa configurar", tom: "aviso" }),
  erro: () => ({ texto: "Erro", tom: "perigo" }),
};
const problema = (e: Estado) => typeof e === "object" && (e.tipo === "erro" || e.tipo === "configurar");

/**
 * 'Buscar contas' (spec 6.5): todos os itens desde o início, estado ao vivo com palavra e ícone,
 * 'Parar', problemas no topo com 'Corrigir' e contas sem valor com 'Completar'. Um item por vez;
 * o que já foi gravado fica (regra 15).
 */
export function Busca({ itens, aoFechar, aoCorrigir, aoCompletar }: {
  itens: Linha[];
  aoFechar: (algoNovo: boolean) => void;
  aoCorrigir: (item: Linha, c: Corrigir) => void;
  aoCompletar: (item: Linha, contaId: number) => void;
}) {
  const [estados, setEstados] = useState<Record<number, Estado>>(() => Object.fromEntries(itens.map((i) => [i.id, "aguardando"])));
  const [atual, setAtual] = useState(0);
  const [fim, setFim] = useState<"pronto" | "parado" | null>(null);
  const parar = useRef(false);

  // Um laço só, mesmo com o StrictMode montando duas vezes; fechar a janela para depois do item atual.
  const iniciado = useRef(false);
  useEffect(() => {
    parar.current = false;
    return () => { parar.current = true; };
  }, []);
  useEffect(() => {
    if (iniciado.current) return;
    iniciado.current = true;
    (async () => {
      let n = 0;
      for (const i of itens) {
        if (parar.current) break;
        setAtual(n);
        setEstados((e) => ({ ...e, [i.id]: "buscando" }));
        let r: Resultado;
        try {
          r = await chamar<Resultado>("despesas", "buscar", { id: i.id });
        } catch (x) {
          r = { tipo: "erro", frase: erroDe(x).mensagem, novas: 0, repetidas: 0, completar: [], corrigir: null };
        }
        setEstados((e) => ({ ...e, [i.id]: r }));
        n++;
      }
      setAtual(n);
      setFim(n < itens.length ? "parado" : "pronto");
    })();
  }, [itens]);

  const lista = Object.values(estados);
  const feitos = lista.filter((e) => typeof e === "object").length;
  const novas = lista.reduce((t, e) => t + (typeof e === "object" ? e.novas : 0), 0);
  const atencao = lista.filter(problema).length;
  const ordem = [...itens].sort((a, b) => Number(problema(estados[b.id])) - Number(problema(estados[a.id])));
  const rodando = fim === null;

  const resumo =
    fim === "parado" ? `Busca interrompida. ${feitos} de ${itens.length} itens verificados; as contas encontradas até aqui foram salvas.` :
    fim === "pronto" && novas === 0 && atencao === 0 ? "Tudo em dia: nenhuma conta nova." :
    fim === "pronto" ? `Pronto: ${plural(novas, "conta nova", "contas novas")}.${atencao ? ` ${plural(atencao, "item precisa", "itens precisam")} de atenção (no topo).` : ""}` :
    `Buscando contas: ${Math.min(atual + 1, itens.length)} de ${itens.length} — ${itens[atual]?.nome ?? ""}`;

  return (
    <Dialogo aberto largo titulo="Buscar contas" rotuloVoltar={rodando ? "Parar" : "Fechar"}
      aoVoltar={() => { if (rodando) parar.current = true; else aoFechar(novas > 0); }}>
      <p aria-live="polite">{resumo}</p>
      <ProgressBar value={feitos} max={itens.length} label="Itens verificados" />
      <ul className="desp-busca" aria-label="Itens da busca">
        {ordem.map((i) => {
          const e = estados[i.id];
          const detalhes = typeof e === "object" ? erroDe(e.frase).detalhes : undefined;
          const s = e === "aguardando" ? { texto: "Aguardando", tom: "neutro" as Tom } : e === "buscando" ? { texto: "Buscando", tom: "info" as Tom } : PALAVRA[e.tipo](e);
          return (
            <li key={i.id} className="desp-busca-item">
              <span className="desp-busca-nome">{i.nome}</span>
              <Situacao tom={s.tom} icone={e === "buscando" ? "search" : undefined}>{s.texto}</Situacao>
              {typeof e === "object" && (
                <div className="desp-busca-detalhe">
                  <span className="ink-muted">{e.tipo === "novas" && e.repetidas ? `${e.frase}; ${plural(e.repetidas, "já estava registrada", "já estavam registradas")}.` : erroDe(e.frase).mensagem}</span>
                  {detalhes && <details className="mensagem-erro-detalhes"><summary>Ver detalhes</summary><pre>{detalhes}</pre></details>}
                  {e.corrigir && <Button variant="soft" size="sm" onClick={() => aoCorrigir(i, e.corrigir!)}>Corrigir</Button>}
                  {e.completar.map((id) => (
                    <span key={id} className="desp-linha-botoes">
                      <span>Conta sem valor — completar</span>
                      <Button variant="soft" size="sm" onClick={() => aoCompletar(i, id)}>Completar</Button>
                    </span>
                  ))}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </Dialogo>
  );
}
