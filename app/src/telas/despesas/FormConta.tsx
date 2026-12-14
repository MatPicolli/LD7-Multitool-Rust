import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Alert, Button } from "../../relevo";
import {
  CampoCaixa, CampoData, CampoDinheiro, CampoSelecao, CampoTexto, Confirmar, Dialogo, Formulario, MensagemErro,
  abrirArquivo, chamar, erroDe, escolherArquivos, focarPrimeiroErro, plural,
} from "../../comum";
import { SITUACOES, mesSugerido, type Conta, type Lido } from "./tipos";

const MESES = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];
const SEM_CODIGO = "Não encontramos o código de barras neste PDF (pode ser uma foto ou uma fatura sem boleto). O arquivo ficou guardado na conta. Digite o valor e o vencimento, ou cole o código de barras.";
const nomeDe = (c: string) => c.split(/[\\/]/).pop() ?? c;

/**
 * Lançar ou editar uma conta (spec 6.5, 'Lançar conta'): PDF arrastado ou escolhido preenche
 * vencimento, valor, código de barras e mês ('Lido do PDF'); colar o código preenche valor e vencimento.
 */
export function FormConta({ inicial, nomeItem, aoVoltar, aoSalvo }: {
  inicial: Conta;
  nomeItem: string;
  aoVoltar: () => void;
  aoSalvo: (texto: string) => void;
}) {
  const novo = inicial.id === 0;
  const [c, setC] = useState<Conta>(inicial);
  const [venc, setVenc] = useState<string | null>(inicial.vencimento);
  const [valor, setValor] = useState<string | null>(novo && inicial.valor === "0" ? "" : inicial.valor);
  const [mesTocado, setMesTocado] = useState(!novo && !!inicial.competencia);
  const [lidos, setLidos] = useState<Set<string>>(new Set());
  const [varios, setVarios] = useState<Lido[] | null>(null);
  const [avisoPdf, setAvisoPdf] = useState("");
  const [erros, setErros] = useState<Record<string, string>>({});
  const [erro, setErro] = useState<unknown>(null);
  const [salvando, setSalvando] = useState(false);
  const [repetida, setRepetida] = useState<string | null>(null);
  const [pedirZero, setPedirZero] = useState(false);
  const [arrastando, setArrastando] = useState(false);
  const [descartar, setDescartar] = useState(false);
  const corpo = useRef<HTMLDivElement>(null);
  const mudar = (m: Partial<Conta>) => setC((x) => ({ ...x, ...m }));

  const competencia = mesTocado ? c.competencia : venc ? mesSugerido(venc) : c.competencia;
  const [anoSel, mesSel] = competencia ? competencia.split("-") : ["", ""];
  const anoAtual = new Date().getFullYear();
  // Spec 4.2: Esc e 'Voltar' só perguntam se algo mudou de fato.
  const retrato = JSON.stringify({ ...c, vencimento: venc, valor, competencia });
  const [base] = useState(retrato);
  const voltar = () => (retrato !== base ? setDescartar(true) : aoVoltar());
  const anos = [...new Set([anoAtual - 3, anoAtual - 2, anoAtual - 1, anoAtual, anoAtual + 1, ...(anoSel ? [+anoSel] : [])])].sort();

  const aplicar = (l: Lido, origem: string) => {
    const novos = new Set<string>();
    if (l.vencimento) { setVenc(l.vencimento); novos.add("vencimento"); }
    if (l.valor) { setValor(l.valor); novos.add("valor"); }
    if (l.linha) { mudar({ linha_digitavel: l.linha }); novos.add("linha"); }
    if (l.competencia && !mesTocado) novos.add("mes");
    setLidos(new Set([...novos].map((n) => `${n}:${origem}`)));
    setErros({});
  };

  const lerPdf = async (caminho: string) => {
    mudar({ caminho_arquivo: caminho });
    setAvisoPdf("");
    setVarios(null);
    try {
      const l = await chamar<Lido[]>("despesas", "ler_pdf", { caminho });
      if (!l.length) setAvisoPdf(SEM_CODIGO);
      else {
        aplicar(l[0], "pdf");
        if (l.length > 1 && novo) setVarios(l);
      }
    } catch {
      setAvisoPdf(SEM_CODIGO);
    }
  };

  // Arrastar o PDF para a janela enquanto o formulário está aberto.
  const lerPdfRef = useRef(lerPdf);
  lerPdfRef.current = lerPdf;
  useEffect(() => {
    let solto: (() => void) | undefined;
    let vivo = true;
    getCurrentWebview().onDragDropEvent((e) => {
      if (e.payload.type === "over" || e.payload.type === "enter") setArrastando(true);
      else if (e.payload.type === "leave") setArrastando(false);
      else if (e.payload.type === "drop") {
        setArrastando(false);
        const pdf = e.payload.paths.find((p) => p.toLowerCase().endsWith(".pdf"));
        if (pdf) lerPdfRef.current(pdf);
      }
    }).then((f) => { if (vivo) solto = f; else f(); }).catch(() => {});
    return () => { vivo = false; solto?.(); };
  }, []);

  const escolherPdf = async () => {
    const [p] = await escolherArquivos("Escolha o PDF da conta", [{ nome: "PDF", extensoes: ["pdf"] }]);
    if (p) lerPdf(p);
  };

  const lerCodigo = async (texto: string) => {
    const d = texto.replace(/\D/g, "");
    if (d.length < 44) return;
    try {
      aplicar(await chamar<Lido>("despesas", "ler_codigo", { texto }), "codigo");
    } catch (e) {
      setErros((x) => ({ ...x, linha: erroDe(e).mensagem }));
    }
  };

  const lancarVarios = async () => {
    if (!varios) return;
    setSalvando(true);
    try {
      const [novas, repetidas] = await chamar<[number, number]>("despesas", "lancar_varias", { despesa_id: c.despesa_id, lidas: varios, caminho: c.caminho_arquivo });
      aoSalvo(`${plural(novas, "conta lançada", "contas lançadas")} em ${nomeItem}${repetidas ? `; ${plural(repetidas, "já estava registrada", "já estavam registradas")}` : ""}.`);
    } catch (e) {
      setErro(e);
    } finally {
      setSalvando(false);
    }
  };

  const validar = () => {
    const e: Record<string, string> = {};
    if (!venc) e.vencimento = "Digite o vencimento como dd/mm/aaaa.";
    if (valor === null || valor === "" || valor.startsWith("-")) e.valor = "Digite o valor em reais, por exemplo 189,90.";
    setErros(e);
    return Object.keys(e).length === 0;
  };

  const gravar = async () => {
    setRepetida(null);
    setSalvando(true);
    setErro(null);
    try {
      await chamar<number>("despesas", "salvar_conta", { conta: { ...c, vencimento: venc, valor, competencia } });
      const mes = competencia ? `${competencia.slice(5)}/${competencia.slice(0, 4)}` : "";
      aoSalvo(novo ? `Conta de ${mes} lançada em ${nomeItem}.` : `Conta de ${mes} salva.`);
    } catch (e) {
      setErro(e);
    } finally {
      setSalvando(false);
    }
  };

  const salvar = async (zeroConfirmado = false) => {
    if (salvando) return;
    setPedirZero(false);
    if (!validar()) { if (corpo.current) focarPrimeiroErro(corpo.current); return; }
    // Spec 5.2: valor zero continua aceito (regra 18), mas pede confirmação.
    if (!zeroConfirmado && /^0*(\.0*)?$/.test(valor ?? "")) { setPedirZero(true); return; }
    if (c.linha_digitavel.trim()) {
      try {
        const em = await chamar<string | null>("despesas", "conta_repetida", { despesa_id: c.despesa_id, linha: c.linha_digitavel, id: c.id });
        if (em) { setRepetida(em); return; }
      } catch (e) {
        setErro(e);
        return;
      }
    }
    gravar();
  };

  const lido = (campo: string) => [...lidos].find((l) => l.startsWith(campo + ":"));
  const dicaLido = (campo: string) => {
    const l = lido(campo);
    return l ? (l.endsWith(":pdf") ? "Lido do PDF. Confira." : "Lido do código de barras. Confira.") : undefined;
  };
  const titulo = novo ? `Lançar conta de ${nomeItem}` : `Editar conta de ${nomeItem}`;

  return (
    <>
      <Dialogo aberto largo titulo={titulo} aoVoltar={voltar}
        acoes={<Button variant="primary" size="sm" disabled={salvando} aria-keyshortcuts="Control+S F8" title="Ctrl+S ou F8" onClick={() => salvar()}>Salvar</Button>}>
        <div ref={corpo} className="desp-form">
          <div className={"desp-soltar" + (arrastando ? " is-arrastando" : "")}>
            {c.caminho_arquivo ? (
              <div className="desp-linha-botoes">
                <span className="caminho caminho-curto" title={c.caminho_arquivo}>{nomeDe(c.caminho_arquivo)}</span>
                <Button variant="soft" size="sm" onClick={() => abrirArquivo(c.caminho_arquivo).catch((e) => setErro(e))}>Abrir PDF</Button>
                <Button variant="soft" size="sm" onClick={escolherPdf}>Trocar PDF</Button>
                <Button variant="soft" size="sm" onClick={() => { mudar({ caminho_arquivo: "" }); setAvisoPdf(""); setVarios(null); }}>Tirar PDF</Button>
              </div>
            ) : (
              <div className="desp-linha-botoes">
                <span>Arraste o PDF aqui ou escolha o arquivo.</span>
                <Button variant="soft" size="sm" autoFocus onClick={escolherPdf}>Escolher PDF</Button>
              </div>
            )}
          </div>
          {avisoPdf && <Alert tone="warning">{avisoPdf}</Alert>}
          {varios && (
            <Alert tone="info" title={`Este PDF tem ${varios.length} boletos. Lançar os ${varios.length}?`}>
              <div className="desp-linha-botoes">
                <Button variant="soft" size="sm" disabled={salvando} onClick={lancarVarios}>Lançar os {varios.length}</Button>
                <Button variant="soft" size="sm" onClick={() => setVarios(null)}>Só o primeiro</Button>
              </div>
            </Alert>
          )}
          <Formulario rotulo={titulo} aoSalvar={() => salvar()} aoVoltar={voltar}>
            <CampoData rotulo="Vencimento" obrigatorio valor={venc ?? ""} erro={erros.vencimento}
              dica={dicaLido("vencimento") ?? (novo && venc === inicial.vencimento ? "Sugerido pelo dia do item. Confira." : undefined)}
              aoMudar={(v) => { setVenc(v); setErros((e) => ({ ...e, vencimento: "" })); }}
              aoSair={() => setErros((e) => ({ ...e, vencimento: venc ? "" : "Digite o vencimento como dd/mm/aaaa." }))} />
            <CampoDinheiro rotulo="Valor" obrigatorio valor={valor ?? ""} erro={erros.valor} dica={dicaLido("valor")}
              aoMudar={(v) => { setValor(v); setErros((e) => ({ ...e, valor: "" })); }}
              aoSair={() => setErros((e) => ({ ...e, valor: valor === null || valor === "" || valor.startsWith("-") ? "Digite o valor em reais, por exemplo 189,90." : "" }))} />
            <div className="campo-largo">
              <CampoTexto rotulo="Código de barras" valor={c.linha_digitavel} erro={erros.linha}
                dica={dicaLido("linha") ?? "Cole a linha digitável: o valor e o vencimento são preenchidos."}
                aoMudar={(v) => { mudar({ linha_digitavel: v }); setErros((e) => ({ ...e, linha: "" })); lerCodigo(v); }} />
            </div>
            <CampoSelecao rotulo="Mês da conta" valor={mesSel} dica={dicaLido("mes") ?? (mesTocado ? undefined : "Até o dia 10, a conta é do mês anterior.")}
              opcoes={MESES.map((m, n) => ({ valor: String(n + 1).padStart(2, "0"), rotulo: m }))} vazio="Escolha"
              aoMudar={(m) => { setMesTocado(true); mudar({ competencia: m ? `${anoSel || anoAtual}-${m}` : "" }); }} />
            <CampoSelecao rotulo="Ano da conta" valor={anoSel} opcoes={anos.map((a) => ({ valor: String(a), rotulo: String(a) }))} vazio="Escolha"
              aoMudar={(a) => { setMesTocado(true); mudar({ competencia: a ? `${a}-${mesSel || "01"}` : "" }); }} />
            <CampoCaixa rotulo="Esta conta já foi paga" marcado={c.situacao === 1} aoMudar={(v) => mudar({ situacao: v ? 1 : 0 })} />
            <details className="campo-largo desp-avancado" open={c.situacao === 2 || undefined}>
              <summary>Mais opções</summary>
              <CampoSelecao rotulo="Situação" valor={String(c.situacao)} opcoes={SITUACOES.map((s, n) => ({ valor: String(n), rotulo: s }))}
                aoMudar={(v) => mudar({ situacao: +v })} />
            </details>
          </Formulario>
          {erro !== null && <MensagemErro erro={erro} preservado="O que você digitou continua aqui." />}
        </div>
      </Dialogo>
      <Dialogo aberto={pedirZero} titulo="Salvar a conta com valor R$ 0,00?" aoVoltar={() => setPedirZero(false)}
        acoes={<Button variant="soft" size="sm" onClick={() => salvar(true)}>Salvar com R$ 0,00</Button>}>
        <p>Se ainda não sabe o valor, salve assim e complete depois.</p>
      </Dialogo>
      <Dialogo aberto={repetida !== null} titulo={`Esta conta já foi lançada em ${repetida ?? ""}. Lançar de novo mesmo assim?`} aoVoltar={() => setRepetida(null)}
        acoes={<Button variant="soft" size="sm" onClick={gravar}>Lançar de novo</Button>}>
        <p>Já existe uma conta de {nomeItem} com o mesmo código de barras.</p>
      </Dialogo>
      <Confirmar aberto={descartar} titulo={novo ? "Descartar o que foi digitado?" : "Descartar as alterações desta conta?"} perigo="Descartar alterações"
        aoConfirmar={() => { setDescartar(false); aoVoltar(); }} aoVoltar={() => setDescartar(false)}>
        <p>O que você digitou ainda não foi salvo e vai se perder.</p>
      </Confirmar>
    </>
  );
}
