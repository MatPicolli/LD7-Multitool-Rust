import { useEffect, useRef, useState } from "react";
import { Button } from "../../relevo";
import {
  CampoAreaTexto, CampoCaixa, CampoNumero, CampoSelecao, CampoSenha, CampoTexto, Confirmar, Dialogo, Formulario, MensagemErro,
  chamar, documento, erroDe, escolherArquivos, focarPrimeiroErro, isoParaBr, numero, plural,
} from "../../comum";
import { FORMAS, METODOS, type Item } from "./tipos";

interface EmailExemplo {
  de: string;
  assunto: string;
  data: string;
  anexos: string[];
}

interface Achada {
  valor: string;
  vencimento: string;
  ja_registrada: boolean;
}

/** Palavras da máscara ('*celesc*haras*.pdf' → 'celesc, haras'). */
const palavrasDe = (mascara: string) => mascara.replace(/\.pdf$/i, "").split("*").map((p) => p.trim()).filter(Boolean).join(", ");
const mascaraDe = (palavras: string) => {
  const p = palavras.split(",").map((x) => x.trim()).filter(Boolean);
  return p.length ? `*${p.join("*")}*` : "";
};

/**
 * Cadastrar/editar item (spec 6.5): uma página com 'Item', 'Como a conta chega' (dois níveis),
 * 'Acesso ao site' e 'Como tirar a 2ª via'. `foco` leva ao campo que o 'Corrigir' da busca apontou.
 */
export function FormItem({ inicial, senhaGuardada, foco, aoVoltar, aoSalvo, abrirAjustes }: {
  inicial: Item;
  senhaGuardada: "sim" | "ilegivel" | "nao";
  foco?: string;
  aoVoltar: () => void;
  aoSalvo: (id: number, nome: string) => void;
  abrirAjustes: () => void;
}) {
  const [i, setI] = useState<Item>(inicial);
  const [senha, setSenha] = useState("");
  const [varia, setVaria] = useState(inicial.dia_vencimento === 0);
  const [dia, setDia] = useState(inicial.dia_vencimento ? String(inicial.dia_vencimento) : "");
  const [erros, setErros] = useState<Record<string, string>>({});
  const [erro, setErro] = useState<unknown>(null);
  const [salvando, setSalvando] = useState(false);
  const [arquivos, setArquivos] = useState<{ lista: string[] } | { erro: string } | null>(null);
  const [emails, setEmails] = useState<EmailExemplo[] | null>(null);
  const [erroEmails, setErroEmails] = useState<unknown>(null);
  const [teste, setTeste] = useState<{ texto: string } | { erro: unknown } | null>(null);
  const [testando, setTestando] = useState(false);
  const [descartar, setDescartar] = useState<(() => void) | null>(null);
  const corpo = useRef<HTMLDivElement>(null);
  const mudar = (m: Partial<Item>) => { setI((x) => ({ ...x, ...m })); setTeste(null); };

  useEffect(() => {
    if (!foco) return;
    requestAnimationFrame(() => corpo.current?.querySelector<HTMLElement>(`[data-foco="${foco}"]`)?.querySelector<HTMLElement>("input, select, textarea, button")?.focus());
  }, [foco]);

  // 'Encontrados agora na pasta' acompanha a máscara.
  useEffect(() => {
    if (i.metodo !== 1 || !i.padrao_arquivo.trim()) { setArquivos(null); return; }
    let vivo = true;
    const t = setTimeout(() => {
      chamar<string[]>("despesas", "arquivos", { mascara: i.padrao_arquivo })
        .then((lista) => vivo && setArquivos({ lista }))
        .catch((e) => vivo && setArquivos({ erro: erroDe(e).mensagem }));
    }, 300);
    return () => { vivo = false; clearTimeout(t); };
  }, [i.metodo, i.padrao_arquivo]);

  const pdfExemplo = async () => {
    const [c] = await escolherArquivos("Escolha uma 2ª via deste item", [{ nome: "PDF", extensoes: ["pdf"] }]);
    if (!c) return;
    const nome = c.split(/[\\/]/).pop()!.replace(/\.pdf$/i, "");
    // Só palavras com letras (datas e números mudam a cada mês).
    const palavras = nome.split(/[^\p{L}]+/u).filter((p) => p.length >= 3).slice(0, 2).map((p) => p.toLowerCase());
    mudar({ padrao_arquivo: palavras.length ? `*${palavras.join("*")}*` : `*${nome.toLowerCase()}*` });
  };

  const verEmails = async () => {
    setErroEmails(null);
    setEmails([]);
    try {
      setEmails(await chamar<EmailExemplo[]>("despesas", "emails_exemplo"));
    } catch (e) {
      setEmails(null);
      setErroEmails(e);
    }
  };

  const validar = () => {
    const e: Record<string, string> = {};
    if (!i.nome.trim()) e.nome = "Dê um nome ao item, por exemplo: Luz — Loja.";
    if (!varia && (dia === "" || +dia < 1 || +dia > 31)) e.dia = "Digite um dia de 1 a 31, ou marque 'Varia'.";
    setErros(e);
    return Object.keys(e).length === 0;
  };
  const montado = (): Item => ({ ...i, dia_vencimento: varia ? 0 : Number(dia) || 0, documento: i.documento.replace(/\D/g, "") });
  // Spec 4.2: Esc e 'Voltar' só perguntam se algo mudou de fato.
  const retrato = JSON.stringify([montado(), senha]);
  const [base] = useState(retrato);
  const sair = (depois: () => void = aoVoltar) => (retrato !== base ? setDescartar(() => depois) : depois());

  const salvar = async () => {
    if (salvando) return;
    if (!validar()) { if (corpo.current) focarPrimeiroErro(corpo.current); return; }
    setSalvando(true);
    setErro(null);
    try {
      const id = await chamar<number>("despesas", "salvar_item", { item: montado(), nova_senha: senha || null });
      aoSalvo(id, i.nome.trim());
    } catch (e) {
      const m = erroDe(e).mensagem;
      if (m.startsWith("O roteiro")) { setErros({ roteiro: m }); if (corpo.current) focarPrimeiroErro(corpo.current); }
      else if (m.startsWith("Dê um nome")) { setErros({ nome: m }); if (corpo.current) focarPrimeiroErro(corpo.current); }
      else setErro(e);
    } finally {
      setSalvando(false);
    }
  };

  const testar = async () => {
    setTestando(true);
    setTeste(null);
    try {
      const r = await chamar<Achada[]>("despesas", "testar_busca", { item: montado(), nova_senha: senha || null });
      const desc = r.slice(0, 3).map((a) => `R$ ${numero(a.valor)}, vence ${isoParaBr(a.vencimento).slice(0, 5)}${a.ja_registrada ? " (já registrada)" : ""}`).join("; ");
      setTeste({ texto: r.length ? `Achei ${plural(r.length, "conta", "contas")}: ${desc}${r.length > 3 ? "…" : "."}` : "Nenhuma conta encontrada agora. Confira o filtro e tente de novo." });
    } catch (e) {
      setTeste({ erro: e });
    } finally {
      setTestando(false);
    }
  };

  const titulo = inicial.id ? `Editar ${inicial.nome}` : "Cadastrar item";
  return (
    <>
      <Dialogo aberto largo titulo={titulo} aoVoltar={() => sair()}
        acoes={<Button variant="primary" size="sm" disabled={salvando} aria-keyshortcuts="Control+S F8" title="Ctrl+S ou F8" onClick={salvar}>Salvar</Button>}>
        <div ref={corpo} className="desp-form">
          <Formulario rotulo={titulo} aoSalvar={salvar} aoVoltar={() => sair()}>
            <h3 className="desp-secao campo-largo">Item</h3>
            <CampoTexto rotulo="Nome" obrigatorio valor={i.nome} erro={erros.nome} autoFocus={!foco}
              aoMudar={(v) => mudar({ nome: v })} aoSair={() => setErros((e) => ({ ...e, nome: i.nome.trim() ? "" : "Dê um nome ao item, por exemplo: Luz — Loja." }))} />
            <CampoTexto rotulo="Empresa" valor={i.fornecedor} aoMudar={(v) => mudar({ fornecedor: v })} />
            <div className="campo">
              <CampoNumero rotulo="Vence todo dia" valor={varia ? "" : dia} maximo={2} desabilitado={varia} erro={erros.dia} aoMudar={setDia} />
              <CampoCaixa rotulo="Varia" marcado={varia} aoMudar={(v) => { setVaria(v); setErros((e) => ({ ...e, dia: "" })); }} />
            </div>

            <h3 className="desp-secao campo-largo">Como a conta chega</h3>
            <CampoSelecao rotulo="Como a conta chega?" valor={String(i.forma)} aoMudar={(v) => mudar({ forma: +v })}
              opcoes={FORMAS.map((f, n) => ({ valor: String(n), rotulo: f }))} />
            <div className="campo" data-foco="metodo">
              <CampoSelecao rotulo="O programa busca sozinho?" valor={String(i.metodo)} aoMudar={(v) => mudar({ metodo: +v })}
                opcoes={METODOS.map((f, n) => ({ valor: String(n), rotulo: f }))} />
            </div>

            {i.metodo === 1 && (
              <>
                <div className="campo-largo desp-linha-botoes" data-foco="pdf-exemplo">
                  <Button variant="soft" size="sm" onClick={pdfExemplo}>Escolher um PDF de exemplo</Button>
                  <span className="ink-muted">O programa propõe as palavras do nome do arquivo.</span>
                </div>
                <CampoTexto rotulo="Arquivos cujo nome contém" valor={palavrasDe(i.padrao_arquivo)} placeholder="celesc, haras"
                  dica="Separe as palavras por vírgula." aoMudar={(v) => mudar({ padrao_arquivo: mascaraDe(v) })} />
                <details className="campo-largo desp-avancado">
                  <summary>Avançado</summary>
                  <CampoTexto rotulo="Máscara do arquivo" valor={i.padrao_arquivo} dica="* vale qualquer texto; sem extensão, vale .pdf."
                    aoMudar={(v) => mudar({ padrao_arquivo: v })} />
                </details>
                {arquivos && (
                  <div className="campo-largo" aria-live="polite">
                    {"erro" in arquivos ? (
                      <p className="campo-erro">{arquivos.erro} <Button variant="soft" size="sm" onClick={() => sair(abrirAjustes)}>Escolher pasta</Button></p>
                    ) : (
                      <>
                        <p className="campo-rotulo">Encontrados agora na pasta: {plural(arquivos.lista.length, "arquivo", "arquivos")}</p>
                        {arquivos.lista.length > 0 && <ul className="desp-lista-curta">{arquivos.lista.slice(-6).reverse().map((a) => <li key={a}>{a}</li>)}</ul>}
                      </>
                    )}
                  </div>
                )}
              </>
            )}

            {i.metodo === 2 && (
              <>
                <p className="campo-largo ink-muted">Os PDFs dos e-mails são guardados na pasta das 2ª vias.</p>
                <div className="campo-largo desp-linha-botoes" data-foco="email-exemplo">
                  <Button variant="soft" size="sm" onClick={verEmails}>Escolher um e-mail de exemplo</Button>
                </div>
                {erroEmails !== null && (
                  <div className="campo-largo">
                    <MensagemErro erro={erroEmails} acoes={<Button variant="soft" size="sm" onClick={() => sair(abrirAjustes)}>Configurar e-mail</Button>} />
                  </div>
                )}
                {emails && (
                  <div className="campo-largo">
                    {emails.length === 0 ? <p className="ink-muted" aria-live="polite">Procurando e-mails com PDF…</p> : (
                      <ul className="desp-emails" aria-label="E-mails recentes com PDF">
                        {emails.map((m, n) => (
                          <li key={n}>
                            <button type="button" className="desp-email" onClick={() => { mudar({ email_remetente: m.de, email_assunto: m.assunto }); setEmails(null); }}>
                              <strong>{m.assunto || "(sem assunto)"}</strong>
                              <span className="ink-muted">{m.de} · {m.data} · {m.anexos.join(", ")}</span>
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
                <CampoTexto rotulo="Remetente contém" valor={i.email_remetente} aoMudar={(v) => mudar({ email_remetente: v })} />
                <CampoTexto rotulo="Assunto contém" valor={i.email_assunto} aoMudar={(v) => mudar({ email_assunto: v })} />
              </>
            )}

            {i.metodo === 3 && (
              <div className="campo-largo" data-foco="roteiro">
                <CampoAreaTexto rotulo="Roteiro de consulta (JSON)" linhas={8} valor={i.config_http} erro={erros.roteiro}
                  dica={<>Para sites difíceis, prefira &quot;pela pasta&quot;: baixe a 2ª via no site e o programa lê o PDF. Marcadores: {"{login}"}, {"{senha}"}, {"{identificador}"}, {"{documento}"}, {"{ano}"}, {"{mes}"}.</>}
                  aoMudar={(v) => { mudar({ config_http: v }); setErros((e) => ({ ...e, roteiro: "" })); }} />
              </div>
            )}

            {i.metodo !== 0 && (
              <div className="campo-largo">
                <div className="desp-linha-botoes">
                  <Button variant="soft" size="sm" disabled={testando} onClick={testar}>{i.metodo === 3 ? "Testar roteiro" : "Testar busca"}</Button>
                  {testando && <span className="ink-muted" aria-live="polite">Testando…</span>}
                </div>
                {teste && ("texto" in teste ? <p aria-live="polite">{teste.texto}</p> : <MensagemErro erro={teste.erro} />)}
              </div>
            )}

            <h3 className="desp-secao campo-largo">Acesso ao site</h3>
            <CampoTexto rotulo="Site" valor={i.url_portal} placeholder="https://" aoMudar={(v) => mudar({ url_portal: v })} />
            <CampoTexto rotulo="Código da conta" valor={i.identificador} dica="Unidade consumidora, número do cliente ou do contrato." aoMudar={(v) => mudar({ identificador: v })} />
            <CampoTexto rotulo="CPF/CNPJ" valor={documento(i.documento)} aoMudar={(v) => mudar({ documento: v.replace(/\D/g, "").slice(0, 14) })} />
            <CampoTexto rotulo="Login" valor={i.login} aoMudar={(v) => mudar({ login: v })} />
            <div className="campo" data-foco="senha">
              <CampoSenha rotulo="Senha" valor={senha} guardada={senhaGuardada} aoMudar={setSenha} />
            </div>

            <h3 className="desp-secao campo-largo">Como tirar a 2ª via</h3>
            <CampoAreaTexto rotulo="Passo a passo" valor={i.observacoes} dica="Enter pula linha; Ctrl+S salva." aoMudar={(v) => mudar({ observacoes: v })} />
            <CampoCaixa rotulo="Item ativo" marcado={i.ativo} dica="Itens inativos não são buscados nem contados como pendentes." aoMudar={(v) => mudar({ ativo: v })} />
          </Formulario>
          {erro !== null && <MensagemErro erro={erro} preservado="O que você digitou continua aqui." />}
        </div>
      </Dialogo>
      <Confirmar aberto={!!descartar} titulo={inicial.id ? "Descartar as alterações deste item?" : "Descartar o que foi digitado?"} perigo="Descartar alterações"
        aoConfirmar={() => { const f = descartar; setDescartar(null); f?.(); }} aoVoltar={() => setDescartar(null)}>
        <p>O que você digitou ainda não foi salvo e vai se perder.</p>
      </Confirmar>
    </>
  );
}
