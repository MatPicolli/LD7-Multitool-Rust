import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { Button, Icon } from "../relevo";
import { erroDe, registrarErro } from "./api";

interface Acao {
  rotulo: string;
  aoClicar: () => void;
  /** Dica ao parar o mouse (o caminho do arquivo em 'Mostrar na pasta', por exemplo). */
  dica?: string;
}

interface Opcoes {
  /** Mostra 'Desfazer' por ~10 s; Ctrl+Z também desfaz enquanto o aviso estiver na tela (spec 5.4). */
  desfazer?: () => unknown;
  /** Próxima ação ('Abrir', 'Abrir pasta', 'Ver enviados'), spec 5.5. */
  acoes?: Acao[];
}

interface Aviso extends Opcoes {
  id: number;
  texto: string;
  detalhes?: string;
  tom: "sucesso" | "erro";
}

interface Avisos {
  /** Aviso de conclusão, sem modal e sem exclamação: avisar("Boleto de ACME marcado como recebido.", { desfazer }). */
  avisar: (texto: string, opcoes?: Opcoes) => void;
  /** Erro de algo que rodou em segundo plano. Fica até ser fechado; o técnico vai para 'Ver detalhes' e para o registro. */
  avisarErro: (erro: unknown, acoes?: Acao[]) => void;
}

const Contexto = createContext<Avisos | null>(null);

export function useAvisos(): Avisos {
  const c = useContext(Contexto);
  if (!c) throw new Error("useAvisos fora do AvisosProvider");
  return c;
}

const DURACAO = 10_000;

export function AvisosProvider({ children }: { children: React.ReactNode }) {
  const [avisos, setAvisos] = useState<Aviso[]>([]);
  const prox = useRef(1);

  const tirar = useCallback((id: number) => setAvisos((l) => l.filter((a) => a.id !== id)), []);
  const incluir = useCallback((a: Omit<Aviso, "id">) => setAvisos((l) => [...l.slice(-2), { ...a, id: prox.current++ }]), []);

  const avisar = useCallback((texto: string, opcoes: Opcoes = {}) => incluir({ texto, tom: "sucesso", ...opcoes }), [incluir]);
  const avisarErro = useCallback(
    (erro: unknown, acoes?: Acao[]) => {
      const e = erroDe(erro);
      if (e.detalhes) registrarErro(`${e.mensagem}\n${e.detalhes}`);
      incluir({ texto: e.mensagem, detalhes: e.detalhes, tom: "erro", acoes });
    },
    [incluir],
  );

  const desfazer = useCallback(
    async (a: Aviso) => {
      tirar(a.id);
      try {
        await a.desfazer?.();
      } catch (e) {
        avisarErro(e);
      }
    },
    [tirar, avisarErro],
  );

  // Ctrl+Z desfaz o último aviso com 'Desfazer' (fora de campos de texto, onde Ctrl+Z desfaz a digitação).
  useEffect(() => {
    const ouvir = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (!e.ctrlKey || e.key.toLowerCase() !== "z" || ["INPUT", "TEXTAREA"].includes(t.tagName) || t.isContentEditable) return;
      const ultimo = [...avisos].reverse().find((a) => a.desfazer);
      if (ultimo) {
        e.preventDefault();
        desfazer(ultimo);
      }
    };
    window.addEventListener("keydown", ouvir);
    return () => window.removeEventListener("keydown", ouvir);
  }, [avisos, desfazer]);

  const valor = useRef<Avisos>({ avisar, avisarErro });
  valor.current = { avisar, avisarErro };

  return (
    <Contexto.Provider value={valor.current}>
      {children}
      <div className="avisos" aria-live="polite" aria-label="Avisos" role="region">
        {avisos.map((a) => <CaixaAviso key={a.id} aviso={a} tirar={tirar} desfazer={desfazer} />)}
      </div>
    </Contexto.Provider>
  );
}

function CaixaAviso({ aviso, tirar, desfazer }: { aviso: Aviso; tirar: (id: number) => void; desfazer: (a: Aviso) => void }) {
  const [parado, setParado] = useState(false);
  useEffect(() => {
    // Erro fica até fechar; o resto some sozinho, mas não enquanto o mouse ou o foco estão nele.
    if (aviso.tom === "erro" || parado) return;
    const t = setTimeout(() => tirar(aviso.id), DURACAO);
    return () => clearTimeout(t);
  }, [aviso, parado, tirar]);

  return (
    <div
      className={`aviso aviso-${aviso.tom}`}
      role={aviso.tom === "erro" ? "alert" : "status"}
      onMouseEnter={() => setParado(true)}
      onMouseLeave={() => setParado(false)}
      onFocus={() => setParado(true)}
      onBlur={() => setParado(false)}
    >
      <Icon name={aviso.tom === "erro" ? "alert" : "check"} className="aviso-icone" />
      <div className="aviso-corpo">
        <p className="aviso-texto">{aviso.texto}</p>
        {aviso.detalhes && (
          <details>
            <summary>Ver detalhes</summary>
            <pre>{aviso.detalhes}</pre>
          </details>
        )}
        {(aviso.desfazer || aviso.acoes?.length) && (
          <div className="aviso-acoes">
            {aviso.desfazer && <Button variant="soft" size="sm" aria-keyshortcuts="Control+Z" onClick={() => desfazer(aviso)}>Desfazer</Button>}
            {aviso.acoes?.map((x) => (
              <Button key={x.rotulo} variant="soft" size="sm" title={x.dica} onClick={() => { tirar(aviso.id); x.aoClicar(); }}>{x.rotulo}</Button>
            ))}
          </div>
        )}
      </div>
      <button type="button" className="rv-alert-close" aria-label="Fechar aviso" onClick={() => tirar(aviso.id)}>
        <Icon name="x" />
      </button>
    </div>
  );
}
