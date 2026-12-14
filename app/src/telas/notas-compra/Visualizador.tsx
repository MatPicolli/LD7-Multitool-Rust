import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "../../relevo";
import { MensagemErro, chamar, isoParaBr, mostrarNaPasta, useAvisos } from "../../comum";
import type { DataNaFoto, Foto } from "./tipos";

// Regra 10: zoom de 5% a 1000% em passos de 1,15×, centrado no ponteiro; abre ajustado e centralizado.
const MIN = 0.05;
const MAX = 10;
const PASSO = 1.15;

interface Vista {
  z: number;
  x: number;
  y: number;
  giro: number;
}

/** Foto ampliada num painel ao lado da galeria (não modal): o painel 'Nova nota' continua usável. */
export function Visualizador({ fotos, indice, pagina, proximaPagina, aoTrocar, aoMarcar, aoEscolherData, aoFechar }: {
  fotos: Foto[];
  indice: number;
  /** Posição da foto na nota (0 = página 1) ou -1. */
  pagina: (caminho: string) => number;
  /** Página que a foto ganharia se fosse marcada agora. */
  proximaPagina: number;
  aoTrocar: (i: number) => void;
  aoMarcar: (caminho: string) => void;
  /** Data clicada na foto (ISO): vai para 'Data da nota'. */
  aoEscolherData: (iso: string) => void;
  aoFechar: () => void;
}) {
  const { avisarErro } = useAvisos();
  const foto = fotos[indice];
  const [url, setUrl] = useState<string | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [v, setV] = useState<Vista>({ z: 1, x: 0, y: 0, giro: 0 });
  const area = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  // Datas que o OCR achou; null enquanto procura.
  const [datasFoto, setDatasFoto] = useState<DataNaFoto[] | null>(null);
  /** Onde o arraste começou e a caixa de data sob o ponteiro (-1 = nenhuma). */
  const arraste = useRef<{ x: number; y: number; x0: number; y0: number; caixa: number } | null>(null);

  useEffect(() => {
    if (!foto) return;
    let vivo = true;
    setUrl(null);
    setErro(null);
    setDatasFoto(null);
    chamar<string>("notas-compra", "imagem", { caminho: foto.caminho })
      .then((u) => vivo && setUrl(u))
      .catch((e) => vivo && setErro(e));
    chamar<DataNaFoto[]>("notas-compra", "datas_na_foto", { caminho: foto.caminho })
      .then((d) => vivo && setDatasFoto(d))
      .catch(() => vivo && setDatasFoto([]));
    return () => { vivo = false; };
  }, [foto?.caminho]);

  useEffect(() => area.current?.focus(), []);

  /** Tamanho da foto já girada (a orientação do celular o WebView aplica sozinho). */
  const tamanho = (giro: number) => {
    const w = img.current?.naturalWidth || 1;
    const h = img.current?.naturalHeight || 1;
    return giro % 180 ? { w: h, h: w } : { w, h };
  };

  const ajustar = useCallback((giro: number) => {
    const c = area.current;
    if (!c) return;
    const t = tamanho(giro);
    const z = Math.min(MAX, Math.max(MIN, Math.min(c.clientWidth / t.w, c.clientHeight / t.h)));
    setV({ z, giro, x: (c.clientWidth - t.w * z) / 2, y: (c.clientHeight - t.h * z) / 2 });
  }, []);

  /** Mantém o ponto da foto sob (px, py) no mesmo lugar da tela. */
  const zoom = useCallback((fator: number, px?: number, py?: number) => {
    const c = area.current;
    if (!c) return;
    setV((a) => {
      const mx = px ?? c.clientWidth / 2;
      const my = py ?? c.clientHeight / 2;
      const z = Math.min(MAX, Math.max(MIN, a.z * fator));
      const ix = (mx - a.x) / a.z;
      const iy = (my - a.y) / a.z;
      return { ...a, z, x: mx - ix * z, y: my - iy * z };
    });
  }, []);

  useEffect(() => {
    // Roda do mouse precisa de ouvinte não passivo para não rolar a tela junto.
    const c = area.current;
    if (!c) return;
    const roda = (e: WheelEvent) => {
      e.preventDefault();
      const r = c.getBoundingClientRect();
      zoom(e.deltaY < 0 ? PASSO : 1 / PASSO, e.clientX - r.left, e.clientY - r.top);
    };
    c.addEventListener("wheel", roda, { passive: false });
    return () => c.removeEventListener("wheel", roda);
  }, [zoom]);

  if (!foto) return null;
  const pos = pagina(foto.caminho);
  const t = tamanho(v.giro);
  const anterior = () => indice > 0 && aoTrocar(indice - 1);
  const proxima = () => indice < fotos.length - 1 && aoTrocar(indice + 1);
  // Para os botões: cada data uma vez, a de emissão primeiro (o Rust já ordena assim).
  const unicas = (datasFoto ?? []).filter((d, i, todas) => todas.findIndex((o) => o.iso === d.iso) === i);

  const tecla = (e: React.KeyboardEvent) => {
    const k = e.key;
    if (k === "+" || k === "=") zoom(PASSO);
    else if (k === "-") zoom(1 / PASSO);
    else if (k === "0") ajustar(v.giro);
    else if (k === "ArrowLeft") anterior();
    else if (k === "ArrowRight") proxima();
    else if (k === "Escape") aoFechar();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return (
    <section className="nc-visor" aria-label={`Ver foto ${foto.nome}`} onKeyDown={tecla}>
      <div className="nc-visor-barra" role="toolbar" aria-label="Ver foto">
        <span className="nc-visor-nome" title={foto.nome}>{foto.nome} · {indice + 1} de {fotos.length}</span>
        <Button variant="soft" size="sm" icon="plus" aria-keyshortcuts="+" onClick={() => zoom(PASSO)}>Aproximar</Button>
        <Button variant="soft" size="sm" icon="minus" aria-keyshortcuts="-" onClick={() => zoom(1 / PASSO)}>Afastar</Button>
        <Button variant="soft" size="sm" aria-keyshortcuts="0" onClick={() => ajustar(v.giro)}>Ajustar</Button>
        <Button variant="soft" size="sm" onClick={() => ajustar((v.giro + 90) % 360)}>Girar</Button>
        <span className="nc-visor-zoom" aria-live="polite">{Math.round(v.z * 100)}%</span>
        <Button variant="soft" size="sm" icon="back" aria-keyshortcuts="ArrowLeft" disabled={indice === 0} onClick={anterior}>Anterior</Button>
        <Button variant="soft" size="sm" icon="chevron-right" iconPosition="end" aria-keyshortcuts="ArrowRight" disabled={indice >= fotos.length - 1} onClick={proxima}>Próxima</Button>
        <Button variant="soft" size="sm" aria-pressed={pos >= 0} onClick={() => aoMarcar(foto.caminho)}>
          {pos >= 0 ? `Tirar da nota (pág. ${pos + 1})` : `Usar como página ${proximaPagina}`}
        </Button>
        <Button variant="soft" size="sm" icon="x" aria-keyshortcuts="Escape" onClick={aoFechar}>Fechar</Button>
      </div>
      <div
        ref={area}
        className="nc-visor-area"
        tabIndex={0}
        aria-label="Foto ampliada. Mais e menos aproximam, zero ajusta, setas trocam de foto, Esc fecha."
        onContextMenu={(e) => { e.preventDefault(); aoFechar(); }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const caixa = (e.target as HTMLElement).closest<HTMLElement>("[data-caixa]");
          arraste.current = { x: e.clientX, y: e.clientY, x0: e.clientX, y0: e.clientY, caixa: caixa ? Number(caixa.dataset.caixa) : -1 };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          const a = arraste.current;
          if (!a) return;
          // Passou de 5 px é arrasto: soltar de volta no mesmo lugar não escolhe a data.
          const caixa = Math.abs(e.clientX - a.x0) + Math.abs(e.clientY - a.y0) < 5 ? a.caixa : -1;
          arraste.current = { ...a, x: e.clientX, y: e.clientY, caixa };
          setV((s) => ({ ...s, x: s.x + e.clientX - a.x, y: s.y + e.clientY - a.y }));
        }}
        onPointerUp={() => {
          const a = arraste.current;
          arraste.current = null;
          // Só clique parado escolhe a data: começar o arraste numa caixa continua sendo arrasto.
          const d = a && datasFoto?.[a.caixa];
          if (d) aoEscolherData(d.iso);
        }}
      >
        {erro ? (
          <div className="nc-visor-erro">
            <MensagemErro
              erro={erro}
              acoes={<>
                <Button variant="soft" size="sm" onClick={() => mostrarNaPasta(foto.caminho).catch(avisarErro)}>Abrir pasta</Button>
                <Button variant="soft" size="sm" onClick={aoFechar}>Fechar</Button>
              </>}
            />
          </div>
        ) : url ? (
          <div
            className="nc-visor-foto"
            style={{
              // Gira em volta do centro e põe o canto do retângulo já girado em (x, y). As caixas das datas
              // vão dentro, em % da foto: acompanham zoom, arrasto e giro sem conta à parte.
              transform: `translate(${v.x + (t.w * v.z) / 2}px, ${v.y + (t.h * v.z) / 2}px) scale(${v.z}) rotate(${v.giro}deg) translate(-50%, -50%)`,
              "--z": v.z,
            } as React.CSSProperties}
          >
            <img
              ref={img}
              src={url}
              alt={`Foto ${foto.nome}`}
              draggable={false}
              onLoad={() => ajustar(0)}
              // A leitura do arquivo dá certo mesmo com a foto estragada; quem descobre é o WebView.
              onError={() => setErro("Não conseguimos mostrar esta foto. Ela pode estar danificada ou ter sido movida.")}
            />
            {/* Só para o mouse; teclado e leitor de tela usam os botões 'Datas na foto' abaixo. */}
            {datasFoto?.map((d, i) => (
              <span
                key={i}
                data-caixa={i}
                aria-hidden="true"
                className={"nc-visor-data" + (d.emissao ? " is-emissao" : "")}
                title={`Usar ${isoParaBr(d.iso)} como data da nota${d.emissao ? " (emissão)" : ""}`}
                style={{ left: `${d.x * 100}%`, top: `${d.y * 100}%`, width: `${d.w * 100}%`, height: `${d.h * 100}%` }}
              />
            ))}
          </div>
        ) : (
          <p className="nc-visor-carregando">Carregando</p>
        )}
      </div>
      <p className="campo-dica">Arraste para mover; role para aproximar. Botão direito ou Esc fecha.</p>
      {url && !erro && (datasFoto === null ? (
        <p className="campo-dica" role="status">Procurando datas na foto…</p>
      ) : unicas.length > 0 && (
        <div className="nc-visor-datas" role="group" aria-label="Datas na foto">
          <span>Datas na foto:</span>
          {unicas.map((d) => (
            <Button key={d.iso} variant="soft" size="sm" onClick={() => aoEscolherData(d.iso)}
              // O nome falado começa pelo texto visível (WCAG 2.5.3), para comando de voz achar o botão.
              aria-label={`${isoParaBr(d.iso)}${d.emissao ? " (emissão)" : ""}: usar como data da nota`}>
              {isoParaBr(d.iso)}{d.emissao ? " (emissão)" : ""}
            </Button>
          ))}
        </div>
      ))}
    </section>
  );
}
