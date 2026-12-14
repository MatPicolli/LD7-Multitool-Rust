// Enviar boleto por e-mail (spec 6.2 'Enviar boleto'). Usa a conta de envio do Enviar notas.
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Alert, Button, Checkbox } from "../../relevo";
import { CampoAreaTexto, CampoTexto, Confirmar, Dialogo, MensagemErro, casa, escolherArquivos, isoParaBr, plural, reais, type PropsTela } from "../../comum";
import { boletos, type Linha } from "./tipos";

interface Contato {
  id: number;
  codigo: string;
  nome: string;
  emails: string[];
}

interface Preparo {
  conta_configurada: boolean;
  contatos: Contato[];
  lembrado: number | null;
  assunto: string;
  corpo: string;
  pdf: string | null;
  pdf_sumido: string | null;
  nota: string | null;
}

const pareceEmail = (t: string) => /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(t.trim());

export default function Enviar({ boleto, abrir, aoFechar, aoEnviado }: {
  boleto: Linha;
  abrir: PropsTela["abrir"];
  aoFechar: () => void;
  aoEnviado: (para: string[]) => void;
}) {
  const [p, setP] = useState<Preparo | null>(null);
  const [erroCarregar, setErroCarregar] = useState<unknown>(null);
  const [para, setPara] = useState<string[]>([]);
  const [contato, setContato] = useState<Contato | null>(null);
  const [lembrado, setLembrado] = useState<Contato | null>(null);
  const [digitado, setDigitado] = useState("");
  const [erroPara, setErroPara] = useState<string | null>(null);
  const [anexarNota, setAnexarNota] = useState(true);
  const [assunto, setAssunto] = useState("");
  const [corpo, setCorpo] = useState("");
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<unknown>(null);
  // Para, assunto e mensagem como vieram; Esc/Voltar só perguntam se a pessoa mexeu (spec 4.2).
  const [inicial, setInicial] = useState("");
  const [sairDepois, setSairDepois] = useState<(() => void) | null>(null);
  const idSugestoes = useId();
  const campoPara = useRef<HTMLDivElement>(null);

  /** `inicio` false: só os anexos mudaram; o 'Para' e a mensagem que a pessoa mexeu ficam. */
  async function carregar(inicio = true) {
    setErroCarregar(null);
    try {
      const r = await boletos<Preparo>("preparar_envio", { id: boleto.id });
      setP(r);
      if (!inicio) return setAnexarNota(!!r.nota);
      setAssunto(r.assunto);
      setCorpo(r.corpo);
      setAnexarNota(!!r.nota);
      const l = r.contatos.find((c) => c.id === r.lembrado);
      setInicial(JSON.stringify([l?.emails ?? [], r.assunto, r.corpo]));
      // Lembrança (regra 23): traz todos os e-mails do contato usado da última vez.
      if (l) {
        setPara(l.emails);
        setContato(l);
        setLembrado(l);
      }
    } catch (e) {
      setErroCarregar(e);
    }
  }
  useEffect(() => { carregar(); }, [boleto.id]);

  const mudou = p !== null && (digitado.trim() !== "" || JSON.stringify([para, assunto, corpo]) !== inicial);
  const sair = (f: () => void) => (mudou && !enviando ? setSairDepois(() => f) : f());

  // Sem pesquisa nada aparece (e nada vem escolhido sozinho).
  const sugestoes = useMemo(
    () => (digitado.trim() && p ? p.contatos.filter((c) => casa([c.codigo, c.nome, ...c.emails], digitado)).slice(0, 8) : []),
    [digitado, p],
  );

  const incluir = (emails: string[]) => setPara((l) => [...l, ...emails.filter((e) => !l.some((x) => x.toLowerCase() === e.toLowerCase()))]);
  const tirar = (e: string) => setPara((l) => l.filter((x) => x !== e));

  function adicionarDigitado(): string[] | null {
    const t = digitado.trim();
    if (!t) return para;
    if (!pareceEmail(t)) {
      setErroPara(`"${t}" parece incompleto. Confira se tem @ e o domínio.`);
      return null;
    }
    const novo = para.some((x) => x.toLowerCase() === t.toLowerCase()) ? para : [...para, t];
    setPara(novo);
    setDigitado("");
    setErroPara(null);
    return novo;
  }

  function escolherContato(c: Contato) {
    incluir(c.emails);
    setContato(c);
    setDigitado("");
    campoPara.current?.querySelector("input")?.focus();
  }

  async function enviar(semBoleto: boolean) {
    // E-mail válido digitado e não confirmado entra no envio (P7).
    const lista = adicionarDigitado();
    if (!lista || !lista.length || !p) return;
    setEnviando(true);
    setErro(null);
    try {
      // A lembrança só vale se o contato ainda tem e-mail no 'Para' (o Rust confere de novo).
      const contatoId = contato && contato.emails.some((e) => lista.includes(e)) ? contato.id : null;
      const r = await boletos<{ para: string[] }>("enviar", {
        pedido: { id: boleto.id, para: lista, assunto, corpo, anexar_nota: anexarNota && !!p.nota, sem_boleto: semBoleto, contato_id: contatoId },
      });
      aoEnviado(r.para);
    } catch (e) {
      setErro(e);
    } finally {
      setEnviando(false);
    }
  }

  const semPdf = p !== null && !p.pdf;
  const total = para.length + (digitado.trim() && pareceEmail(digitado) ? 1 : 0);
  const motivo = !p?.conta_configurada ? "Configure o e-mail de envio primeiro." : total === 0 ? "Escolha para quem enviar." : semPdf ? "Este boleto está sem o PDF." : undefined;
  const nAnexos = (p?.pdf ? 1 : 0) + (anexarNota && p?.nota ? 1 : 0);

  return (
    <>
    <Dialogo aberto largo titulo="Enviar boleto" aoVoltar={() => sair(aoFechar)}
      acoes={p && (
        <>
          {semPdf && <Button variant="soft" size="sm" disabled={enviando || total === 0 || !p.conta_configurada} onClick={() => enviar(true)}>Enviar sem o boleto</Button>}
          <Button variant="primary" size="sm" disabled={enviando || !!motivo} title={motivo} aria-keyshortcuts="Control+Enter" onClick={() => enviar(false)}>
            {enviando ? "Enviando…" : `Enviar para ${plural(total, "e-mail", "e-mails")}`}
          </Button>
        </>
      )}>
      <div onKeyDown={(e) => { if (e.key === "Enter" && e.ctrlKey) { e.preventDefault(); if (!motivo && !enviando) enviar(false); } }}>
        <p className="boletos-envio-resumo">{boleto.nome} · {reais(boleto.valor)} · vence {isoParaBr(boleto.validade)}</p>
        {erroCarregar !== null && <MensagemErro erro={erroCarregar} acoes={<Button variant="soft" size="sm" onClick={() => carregar()}>Tentar de novo</Button>} />}
        {p && !p.conta_configurada && (
          <Alert tone="warning" title="O e-mail de envio ainda não foi configurado.">
            <Button variant="soft" size="sm" onClick={() => { aoFechar(); abrir("ajustes", "enviar-notas"); }}>Configurar envio</Button>
          </Alert>
        )}
        {p && (
          <div className="boletos-envio">
            <section aria-label="Para">
              {lembrado && para.some((e) => lembrado.emails.includes(e)) && (
                <p className="boletos-lembranca">
                  Usando os e-mails de {lembrado.nome}{lembrado.codigo ? ` (${lembrado.codigo})` : ""}, como na última vez.{" "}
                  <Button variant="soft" size="sm" onClick={() => { setPara((l) => l.filter((e) => !lembrado.emails.includes(e))); setLembrado(null); setContato(null); campoPara.current?.querySelector("input")?.focus(); }}>Trocar</Button>
                </p>
              )}
              {para.length > 0 && (
                <ul className="boletos-etiquetas" aria-label="Vai para">
                  {para.map((e) => (
                    <li key={e} className="boletos-etiqueta">
                      <span>{e}</span>
                      <Button variant="soft" size="sm" aria-label={`Tirar ${e}`} onClick={() => tirar(e)}>Tirar</Button>
                    </li>
                  ))}
                </ul>
              )}
              <div ref={campoPara} onKeyDown={(e) => {
                if (e.key === "Enter" && !e.ctrlKey && e.target instanceof HTMLInputElement) {
                  e.preventDefault();
                  adicionarDigitado();
                } else if (e.key === "ArrowDown" && sugestoes.length) {
                  e.preventDefault();
                  document.getElementById(`${idSugestoes}-0`)?.focus();
                }
              }}>
                <CampoTexto rotulo="Para" valor={digitado} aoMudar={(v) => { setDigitado(v); setErroPara(null); }} erro={erroPara}
                  dica="Digite nome, código ou e-mail. Enter adiciona o e-mail digitado." autoFocus={!lembrado} />
              </div>
              {digitado.trim() && (
                sugestoes.length ? (
                  <ul className="boletos-sugestoes" aria-label="Contatos encontrados">
                    {sugestoes.map((c, i) => (
                      <li key={c.id}>
                        <button id={`${idSugestoes}-${i}`} type="button" className="boletos-sugestao" onClick={() => escolherContato(c)}
                          onKeyDown={(e) => {
                            const alvo = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : null;
                            if (alvo === null) return;
                            e.preventDefault();
                            (document.getElementById(`${idSugestoes}-${alvo}`) ?? campoPara.current?.querySelector("input"))?.focus();
                          }}>
                          <strong>{c.nome}</strong>{c.codigo && <span className="ink-muted"> · {c.codigo}</span>}
                          <span className="ink-muted"> · {c.emails.join(", ")}</span>
                        </button>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p className="campo-dica">
                    {p.contatos.length
                      ? `Nenhum contato com "${digitado.trim()}". Se for um e-mail, pressione Enter para usar.`
                      : "Nenhum contato com e-mail cadastrado. Digite o e-mail ou cadastre em Enviar notas."}
                  </p>
                )
              )}
            </section>

            <section aria-label="Anexos" className="boletos-anexos">
              <h3 className="boletos-subtitulo">Anexos ({nAnexos})</h3>
              {p.pdf ? (
                <p>Boleto: {p.pdf}</p>
              ) : (
                <div className="boletos-anexo">
                  <p>{p.pdf_sumido ? `O PDF ${p.pdf_sumido} não está mais na pasta. ` : ""}Este boleto não tem o PDF, então o cliente não receberia o boleto.</p>
                  <div className="boletos-anexo-botoes">
                    <Button variant="soft" size="sm" onClick={async () => {
                      const [c] = await escolherArquivos("PDF do boleto", [{ nome: "PDF", extensoes: ["pdf"] }]);
                      if (c) { await boletos("trocar_pdf", { id: boleto.id, caminho: c }).catch(setErro); carregar(false); }
                    }}>Escolher PDF</Button>
                  </div>
                </div>
              )}
              {p.nota ? (
                <Checkbox label={`Nota fiscal: ${p.nota}`} checked={anexarNota} onChange={(e) => setAnexarNota(e.target.checked)} />
              ) : (
                <div className="boletos-anexo">
                  <p>Nota fiscal: nenhuma ligada a este boleto.</p>
                  <div className="boletos-anexo-botoes">
                    <Button variant="soft" size="sm" onClick={async () => {
                      const [c] = await escolherArquivos("Nota fiscal (PDF)", [{ nome: "PDF", extensoes: ["pdf"] }]);
                      if (c) { await boletos("trocar_nota", { id: boleto.id, caminho: c }).catch(setErro); carregar(false); }
                    }}>Escolher nota</Button>
                  </div>
                </div>
              )}
            </section>

            <details className="boletos-mensagem">
              <summary>Ver mensagem</summary>
              <CampoTexto rotulo="Assunto" valor={assunto} aoMudar={setAssunto} />
              <CampoAreaTexto rotulo="Mensagem" valor={corpo} aoMudar={setCorpo} linhas={5} />
              <Button variant="soft" size="sm" onClick={() => sair(() => { aoFechar(); abrir("ajustes", "boletos"); })}>Mudar texto padrão</Button>
            </details>

            {erro !== null && (
              <MensagemErro erro={erro} preservado="Nada foi registrado; você pode tentar de novo."
                acoes={<Button variant="soft" size="sm" disabled={enviando} onClick={() => enviar(semPdf)}>Tentar de novo</Button>} />
            )}
            {motivo && p.conta_configurada && <p className="campo-dica" aria-live="polite">{motivo === "Este boleto está sem o PDF." ? "Sem o PDF do boleto, use 'Enviar sem o boleto'." : motivo}</p>}
          </div>
        )}
      </div>
    </Dialogo>
    <Confirmar aberto={sairDepois !== null} titulo="Descartar este envio?" perigo="Descartar envio"
      aoConfirmar={() => { const f = sairDepois; setSairDepois(null); f?.(); }} aoVoltar={() => setSairDepois(null)}>
      <p>O que você mudou em 'Para' e na mensagem se perde. Nada foi enviado.</p>
    </Confirmar>
    </>
  );
}
