import { useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent, type ReactNode } from "react";
import { Button, Checkbox } from "../relevo";
import { escolherPasta, mostrarNaPasta, pastaExiste } from "./api";
import { brParaIso, hojeIso, mascararData, isoParaBr, lerDinheiro, numero } from "./formato";

// Validação (spec 5.2): o módulo valida ao sair do campo e ao salvar e passa a frase em `erro`;
// a mensagem fica embaixo do campo, ligada por aria-describedby. Ao salvar com erro, chame
// `focarPrimeiroErro()`.

interface Base {
  rotulo: string;
  /** Mensagem de validação; com ela o campo fica marcado como inválido. */
  erro?: string | null;
  /** Ajuda fixa embaixo do campo (spec 5.14: regra invisível vira frase). */
  dica?: ReactNode;
  /** Escreve 'obrigatório' ao lado do rótulo (só se o módulo de fato valida). */
  obrigatorio?: boolean;
  desabilitado?: boolean;
  /** Ao sair do campo: valide aqui. */
  aoSair?: () => void;
}

/** Rótulo, campo, dica e erro ligados por id. `children` recebe as props de acessibilidade do controle. */
function Campo({ rotulo, erro, dica, obrigatorio, children, largo }: Base & { largo?: boolean; children: (a: { id: string; "aria-describedby"?: string; "aria-invalid"?: boolean }) => ReactNode }) {
  const id = useId();
  const descr = [dica && `${id}-dica`, erro && `${id}-erro`].filter(Boolean).join(" ") || undefined;
  return (
    <div className={"campo" + (erro ? " campo-com-erro" : "") + (largo ? " campo-largo" : "")}>
      <label htmlFor={id} className="campo-rotulo">
        {rotulo}
        {obrigatorio && <span className="campo-obrigatorio"> (obrigatório)</span>}
      </label>
      {children({ id, "aria-describedby": descr, "aria-invalid": erro ? true : undefined })}
      {dica && <p id={`${id}-dica`} className="campo-dica">{dica}</p>}
      {erro && <p id={`${id}-erro`} className="campo-erro">{erro}</p>}
    </div>
  );
}

/** Move o foco para o primeiro campo marcado com erro dentro de `raiz` (padrão: a página). */
export function focarPrimeiroErro(raiz: ParentNode = document) {
  requestAnimationFrame(() => raiz.querySelector<HTMLElement>("[aria-invalid='true']")?.focus());
}

export function CampoTexto({ valor, aoMudar, tipo = "text", maximo, placeholder, autoFocus, ...b }: Base & {
  valor: string;
  aoMudar: (v: string) => void;
  tipo?: "text" | "email" | "tel";
  maximo?: number;
  placeholder?: string;
  autoFocus?: boolean;
}) {
  return (
    <Campo {...b}>
      {(a) => (
        <span className="rv-field rv-field-outline">
          <input {...a} type={tipo} value={valor} maxLength={maximo} placeholder={placeholder} autoFocus={autoFocus} disabled={b.desabilitado}
            onChange={(e) => aoMudar(e.target.value)} onBlur={b.aoSair} />
        </span>
      )}
    </Campo>
  );
}

/**
 * Data opcional em 'dd/mm/aaaa'. `valor` é ISO ('yyyy-MM-dd') ou '' (vazia); `aoMudar` recebe ISO,
 * '' ou null (texto que não é data: mostre o erro). Nunca pré-preenche com hoje (spec 5.13);
 * `sugerirHoje` mostra o botão 'Hoje' e a frase 'Hoje, dd/mm/aaaa. Confira.' quando o valor for hoje.
 */
export function CampoData({ valor, aoMudar, sugerirHoje, ...b }: Base & { valor: string; aoMudar: (iso: string | null) => void; sugerirHoje?: boolean }) {
  const [texto, setTexto] = useState(isoParaBr(valor));
  // O que este campo mandou por último: a volta dele não pode apagar o que a pessoa ainda está
  // digitando ("02/05/20" é data válida; no "202" seguinte a tela recebe vazio e voltava apagando).
  const emitido = useRef<string | null>(null);
  useEffect(() => {
    if (valor === emitido.current) return;
    // Esquece o que mandou: se a de fora voltar a ser igual, ainda precisa aparecer no campo.
    emitido.current = null;
    // Mudança vinda de fora (registro trocado, 'Hoje', data clicada na foto): reflete.
    if (brParaIso(texto) !== valor && !(valor === "" && texto.trim() === "")) setTexto(isoParaBr(valor));
  }, [valor]);
  const hoje = hojeIso();
  const dica = valor === hoje ? `Hoje, ${isoParaBr(hoje)}. Confira.` : b.dica;
  return (
    <Campo {...b} dica={dica}>
      {(a) => (
        <span className="campo-linha">
          <span className="rv-field rv-field-outline campo-data">
            <input {...a} inputMode="numeric" placeholder="dd/mm/aaaa" maxLength={10} value={texto} disabled={b.desabilitado}
              onChange={(e) => {
                // Apagando, o texto fica como a pessoa deixou; digitando, as barras entram sozinhas.
                const novo = e.target.value.length < texto.length ? e.target.value : mascararData(e.target.value);
                setTexto(novo);
                const v = novo.trim() === "" ? "" : brParaIso(novo);
                emitido.current = v ?? "";
                aoMudar(v);
              }}
              onBlur={() => {
                const iso = brParaIso(texto);
                if (iso) setTexto(isoParaBr(iso));
                b.aoSair?.();
              }} />
          </span>
          {sugerirHoje && valor !== hoje && (
            <Button variant="soft" size="sm" disabled={b.desabilitado} onClick={() => { setTexto(isoParaBr(hoje)); aoMudar(hoje); }}>Hoje</Button>
          )}
        </span>
      )}
    </Campo>
  );
}

/**
 * Valor em reais com 'R$', sem setas e sem roda do mouse (spec 5.2). `valor` é texto invariante
 * ('1325.41') ou ''; `aoMudar` recebe invariante, '' ou null (não é valor).
 */
export function CampoDinheiro({ valor, aoMudar, ...b }: Base & { valor: string; aoMudar: (v: string | null) => void }) {
  const [texto, setTexto] = useState(valor ? numero(valor) : "");
  useEffect(() => {
    if (lerDinheiro(texto) !== valor) setTexto(valor ? numero(valor) : "");
  }, [valor]);
  return (
    <Campo {...b}>
      {(a) => (
        <span className="rv-field rv-field-outline campo-dinheiro">
          <span className="rv-field-prefix" aria-hidden="true">R$</span>
          <input {...a} inputMode="decimal" value={texto} disabled={b.desabilitado}
            onChange={(e) => { setTexto(e.target.value); aoMudar(lerDinheiro(e.target.value)); }}
            onBlur={() => {
              const v = lerDinheiro(texto);
              if (v) setTexto(numero(v));
              b.aoSair?.();
            }} />
        </span>
      )}
    </Campo>
  );
}

/** Número inteiro digitado como texto (sem setas). `aoMudar` recebe só os dígitos. */
export function CampoNumero({ valor, aoMudar, maximo, ...b }: Base & { valor: string; aoMudar: (v: string) => void; maximo?: number }) {
  return (
    <Campo {...b}>
      {(a) => (
        <span className="rv-field rv-field-outline campo-numero">
          <input {...a} inputMode="numeric" value={valor} maxLength={maximo} disabled={b.desabilitado}
            onChange={(e) => aoMudar(e.target.value.replace(/\D/g, ""))} onBlur={b.aoSair} />
        </span>
      )}
    </Campo>
  );
}

export interface Opcao {
  valor: string;
  rotulo: string;
}

/** Lista de escolha nativa (teclado e leitor de tela de graça), com a cara dos campos. */
export function CampoSelecao({ valor, aoMudar, opcoes, vazio, ...b }: Base & { valor: string; aoMudar: (v: string) => void; opcoes: Opcao[]; /** Rótulo da opção vazia ('Escolha…'); sem ele não há opção vazia. */ vazio?: string }) {
  return (
    <Campo {...b}>
      {(a) => (
        <span className="rv-field rv-field-outline campo-selecao">
          <select {...a} value={valor} disabled={b.desabilitado} onChange={(e) => aoMudar(e.target.value)} onBlur={b.aoSair}>
            {vazio !== undefined && <option value="">{vazio}</option>}
            {opcoes.map((o) => <option key={o.valor} value={o.valor}>{o.rotulo}</option>)}
          </select>
        </span>
      )}
    </Campo>
  );
}

/** Caixa de seleção real (anunciada). */
export function CampoCaixa({ rotulo, marcado, aoMudar, dica, desabilitado }: { rotulo: string; marcado: boolean; aoMudar: (v: boolean) => void; dica?: ReactNode; desabilitado?: boolean }) {
  const id = useId();
  return (
    <div className="campo">
      <Checkbox label={rotulo} checked={marcado} disabled={desabilitado} aria-describedby={dica ? id : undefined} onChange={(e) => aoMudar(e.target.checked)} />
      {dica && <p id={id} className="campo-dica">{dica}</p>}
    </div>
  );
}

export function CampoAreaTexto({ valor, aoMudar, linhas = 4, ...b }: Base & { valor: string; aoMudar: (v: string) => void; linhas?: number }) {
  return (
    <Campo {...b} largo>
      {(a) => (
        <span className="rv-field rv-field-outline campo-area">
          <textarea {...a} rows={linhas} value={valor} disabled={b.desabilitado} onChange={(e) => aoMudar(e.target.value)} onBlur={b.aoSair} />
        </span>
      )}
    </Campo>
  );
}

/**
 * Senha (spec 5.17). O valor guardado nunca volta para a tela: `guardada` diz se existe
 * ('sim'), se não abre neste computador ('ilegivel') ou se não há ('nao'). `valor` é só o que
 * foi digitado agora; vazio = manter a guardada.
 */
export function CampoSenha({ valor, aoMudar, guardada, ...b }: Base & { valor: string; aoMudar: (v: string) => void; guardada: "sim" | "ilegivel" | "nao" }) {
  const [ver, setVer] = useState(false);
  const situacao =
    guardada === "ilegivel" ? "Senha salva em outro computador. Digite de novo." :
    guardada === "sim" ? "Senha guardada. Deixe em branco para manter." : undefined;
  return (
    <Campo {...b} dica={b.dica ?? situacao} erro={b.erro ?? (guardada === "ilegivel" && !valor ? situacao : undefined)}>
      {(a) => (
        <span className="campo-linha">
          <span className="rv-field rv-field-outline">
            <input {...a} type={ver ? "text" : "password"} autoComplete="new-password" value={valor} disabled={b.desabilitado}
              onChange={(e) => aoMudar(e.target.value)} onBlur={b.aoSair} />
          </span>
          <Button variant="soft" size="sm" aria-pressed={ver} onClick={() => setVer(!ver)}>{ver ? "Esconder" : "Mostrar"}</Button>
        </span>
      )}
    </Campo>
  );
}

/** Pasta escolhida pelo diálogo do Windows: caminho, 'Escolher pasta', 'Abrir pasta' e aviso se ela não existe. */
export function CampoPasta({ valor, aoMudar, tituloDialogo, ...b }: Base & { valor: string; aoMudar: (v: string) => void; tituloDialogo?: string }) {
  const [existe, setExiste] = useState(true);
  useEffect(() => {
    if (valor) pastaExiste(valor).then(setExiste).catch(() => setExiste(false));
  }, [valor]);
  const erro = b.erro ?? (valor && !existe ? "Esta pasta não foi encontrada. Escolha outra ou confira se o disco está conectado." : undefined);
  return (
    <Campo {...b} erro={erro} largo>
      {(a) => (
        <span className="campo-linha">
          <span className="rv-field rv-field-outline campo-caminho">
            <input {...a} readOnly value={valor} placeholder="Nenhuma pasta escolhida" />
          </span>
          <Button variant="soft" size="sm" disabled={b.desabilitado} onClick={async () => {
            const p = await escolherPasta(tituloDialogo ?? b.rotulo, valor);
            if (p) aoMudar(p);
          }}>Escolher pasta</Button>
          {valor && existe && <Button variant="soft" size="sm" title={valor} onClick={() => mostrarNaPasta(valor)}>Abrir pasta</Button>}
        </span>
      )}
    </Campo>
  );
}

/**
 * Formulário com os atalhos da spec 5.15: Ctrl+S ou F8 salvam, Esc volta, Enter num campo de
 * uma linha vai para o próximo campo (no último, salva).
 */
export function Formulario({ aoSalvar, aoVoltar, rotulo, children }: { aoSalvar: () => void; aoVoltar?: () => void; rotulo: string; children: ReactNode }) {
  const tecla = (e: KeyboardEvent<HTMLFormElement>) => {
    if ((e.ctrlKey && e.key.toLowerCase() === "s") || e.key === "F8") {
      e.preventDefault();
      aoSalvar();
    } else if (e.key === "Escape" && aoVoltar) {
      e.preventDefault();
      aoVoltar();
    } else if (e.key === "Enter" && !e.ctrlKey && e.target instanceof HTMLInputElement && e.target.type !== "checkbox") {
      e.preventDefault();
      const campos = [...e.currentTarget.querySelectorAll<HTMLElement>("input:not([readonly]):not([disabled]), select:not([disabled]), textarea:not([disabled])")];
      const i = campos.indexOf(e.target);
      if (i >= 0 && i < campos.length - 1) campos[i + 1].focus();
      else aoSalvar();
    }
  };
  return (
    <form className="formulario" aria-label={rotulo} noValidate onKeyDown={tecla} onSubmit={(e: FormEvent) => { e.preventDefault(); aoSalvar(); }}>
      {children}
    </form>
  );
}
