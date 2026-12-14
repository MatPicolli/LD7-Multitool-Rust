// Lançar e corrigir boleto, no painel ao lado da lista (spec 6.2 'Lançar boleto à mão' e 'Corrigir boleto').
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Button } from "../../relevo";
import {
  CampoData, CampoDinheiro, CampoSelecao, CampoTexto, Confirmar, Dialogo, Formulario, MensagemErro, PainelDetalhe,
  abrirArquivo, escolherArquivos, focarPrimeiroErro, isoParaBr, reais, useAvisos, type PropsTela,
} from "../../comum";
import { ESTADOS, boletos, nomeArquivo, type Boleto, type Candidato } from "./tipos";

type Nota = { estado: "sem-numero" } | { estado: "buscando" } | { estado: "achada"; numero: string } | { estado: "nao-achada"; numero: string } | { estado: "sem-pasta" };

const PDF = [{ nome: "PDF", extensoes: ["pdf"] }];

export default function FormBoleto({ inicial, ativo, abrir, aoSalvo, aoVoltar, aoVariosNoPdf }: {
  inicial: Boleto;
  ativo: boolean;
  abrir: PropsTela["abrir"];
  /** Depois de salvar (com o texto do aviso) ou em 'Abrir esse' na duplicata (aviso null). */
  aoSalvo: (id: number, aviso: string | null) => void;
  aoVoltar: () => void;
  /** PDF com várias parcelas: 'Lançar os 3' vai para a conferência da importação. */
  aoVariosNoPdf: (c: Candidato[]) => void;
}) {
  const { avisarErro } = useAvisos();
  const [b, setB] = useState<Boleto>(inicial);
  // Texto que não é valor/data fica só no campo; aqui guardamos qual campo está inválido.
  const [invalidos, setInvalidos] = useState<Set<string>>(new Set());
  const [naoLidos, setNaoLidos] = useState<Set<string>>(new Set(inicial.nao_lidos.split(",").filter(Boolean)));
  const [erros, setErros] = useState<Record<string, string | undefined>>({});
  const [nota, setNota] = useState<Nota | null>(null);
  const [buscado, setBuscado] = useState(inicial.nfe_referente);
  const [erro, setErro] = useState<unknown>(null);
  const [varios, setVarios] = useState<Candidato[] | null>(null);
  const [perguntar, setPerguntar] = useState<"zero" | "descartar" | null>(null);
  const [duplicata, setDuplicata] = useState<Boleto | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const novo = inicial.id === 0;
  const raiz = useRef<HTMLDivElement>(null);

  const mudou = invalidos.size > 0 || JSON.stringify(b) !== JSON.stringify(inicial);
  const muda = (campo: keyof Boleto, v: unknown, lido?: string) => {
    setB((x) => ({ ...x, [campo]: v }));
    if (lido) setNaoLidos((s) => { const n = new Set(s); n.delete(lido); return n; });
  };
  const mudaTexto = (campo: "valor" | "validade" | "recebido_em", v: string | null, lido?: string) => {
    setInvalidos((s) => { const n = new Set(s); if (v === null) n.add(campo); else n.delete(campo); return n; });
    if (v !== null) muda(campo, v, lido);
  };

  // Mostra a nota antes de salvar (spec 6.2 passo 3). Número mudou = procura de novo (a ligação antiga era de outra nota).
  async function procurarNota(numero: string, trocarLigada: boolean) {
    setBuscado(numero);
    if (!numero.trim()) return setNota({ estado: "sem-numero" });
    setNota({ estado: "buscando" });
    try {
      const r = await boletos<{ caminho: string | null; pasta_configurada: boolean; pasta_existe: boolean }>("procurar_nota", { numero });
      if (!r.pasta_configurada || !r.pasta_existe) return setNota({ estado: "sem-pasta" });
      if (r.caminho) {
        // Nota tirada à mão ('Tirar') também é escolha: só volta se a pessoa mudar o número ou pedir 'Procurar de novo'.
        setB((x) => (trocarLigada || (!x.caminho_nfe && !x.nfe_manual) ? { ...x, caminho_nfe: r.caminho!, nfe_manual: false } : x));
        setNota({ estado: "achada", numero });
      } else {
        // A escolha manual nunca é trocada pela busca.
        setB((x) => (x.nfe_manual ? x : { ...x, caminho_nfe: "" }));
        setNota({ estado: "nao-achada", numero });
      }
    } catch (e) {
      setNota(null);
      avisarErro(e);
    }
  }

  useEffect(() => {
    if (!inicial.caminho_nfe) procurarNota(inicial.nfe_referente, false);
  }, []);

  async function lerPdf(caminho: string) {
    setErro(null);
    try {
      const c = await boletos<Candidato[]>("ler_pdf", { caminho });
      if (c.length > 1) return setVarios(c);
      const l = c[0];
      setB((x) => ({ ...x, caminho_arquivo: caminho, nome: l.nome, nosso_numero: l.nosso_numero, nfe_referente: l.nfe_referente, pagina: l.pagina,
        valor: l.valor || x.valor, validade: l.validade || x.validade }));
      setNaoLidos(new Set(l.nao_lidos.split(",").filter(Boolean)));
      procurarNota(l.nfe_referente, !b.nfe_manual);
    } catch (e) {
      setErro(e);
    }
  }

  async function escolherPdf() {
    const [c] = await escolherArquivos("PDF do boleto", PDF);
    if (!c) return;
    if (novo) lerPdf(c);
    else muda("caminho_arquivo", c);
  }

  // Arrastar o PDF para a janela (só no lançamento, com a tela visível).
  useEffect(() => {
    if (!novo || !ativo) return;
    let parar: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        if (e.payload.type === "drop") {
          const pdf = e.payload.paths.find((p) => p.toLowerCase().endsWith(".pdf"));
          if (pdf) lerPdf(pdf);
        }
      })
      .then((f) => (parar = f))
      .catch(() => {});
    return () => parar?.();
  }, [novo, ativo]);

  function validarTudo() {
    const e: Record<string, string | undefined> = {
      nome: b.nome.trim() ? undefined : "Informe o nome do cliente.",
      valor: invalidos.has("valor") ? "Não parece um valor. Use, por exemplo, 1.325,41." : b.valor === "" ? "Informe o valor do boleto." : Number(b.valor) > 1e9 || Number(b.valor) < 0 ? "O valor precisa ficar entre R$ 0,00 e R$ 1.000.000.000,00." : undefined,
      validade: invalidos.has("validade") ? "Data não reconhecida. Use dd/mm/aaaa." : b.validade === "" ? "Informe o vencimento." : undefined,
      recebido: b.estado === 1 && invalidos.has("recebido_em") ? "Data não reconhecida. Use dd/mm/aaaa." : undefined,
    };
    setErros(e);
    return !Object.values(e).some(Boolean);
  }

  async function salvar(confirmouZero = false, forcar = false) {
    if (!validarTudo()) return focarPrimeiroErro(raiz.current ?? document);
    if (!confirmouZero && Number(b.valor) === 0) return setPerguntar("zero");
    setOcupado(true);
    setErro(null);
    try {
      // Salvar um boleto já gravado é a conferência: o que estava 'não lido' deixa de estar.
      const boleto = { ...b, recebido_em: b.estado === 1 ? b.recebido_em : "", nao_lidos: novo ? [...naoLidos].join(",") : "" };
      const r = await boletos<{ id: number; duplicata: Boleto | null }>("salvar", { boleto, forcar });
      if (r.duplicata) setDuplicata(r.duplicata);
      else aoSalvo(r.id, novo ? `Boleto de ${b.nome.trim()} lançado.` : "Boleto salvo.");
    } catch (e) {
      setErro(e);
    } finally {
      setOcupado(false);
    }
  }

  const voltar = () => (mudou ? setPerguntar("descartar") : aoVoltar());
  const naoLido = (campo: string) => (naoLidos.has(campo) ? "Não encontrado no PDF. Preencha." : undefined);

  const linhaNota = () => {
    const ligada = b.caminho_nfe;
    const botoesLigada = (
      <>
        <Button variant="soft" size="sm" title={ligada} onClick={() => abrirArquivo(ligada).catch(avisarErro)}>Abrir</Button>
        <Button variant="soft" size="sm" onClick={escolherNota}>Trocar</Button>
        <Button variant="soft" size="sm" onClick={() => setB((x) => ({ ...x, caminho_nfe: "", nfe_manual: true }))}>Tirar</Button>
      </>
    );
    if (ligada) {
      const texto = nota?.estado === "achada" && !b.nfe_manual ? `Nota ${nota.numero} encontrada: ${nomeArquivo(ligada)}` : `Nota fiscal: ${nomeArquivo(ligada)}`;
      return <Linha texto={texto} botoes={botoesLigada} />;
    }
    if (nota?.estado === "buscando") return <Linha texto="Procurando a nota na pasta de notas…" />;
    if (nota?.estado === "sem-pasta")
      return <Linha texto="Para procurar as notas, escolha a pasta das notas fiscais." botoes={<Button variant="soft" size="sm" onClick={() => abrir("ajustes", "boletos")}>Escolher pasta</Button>} />;
    const escolher = <Button variant="soft" size="sm" onClick={escolherNota}>Escolher nota</Button>;
    if (nota?.estado === "nao-achada")
      return <Linha texto={`Nenhuma nota com o número ${nota.numero} na pasta de notas.`} botoes={<>{escolher}<Button variant="soft" size="sm" onClick={() => { setB((x) => ({ ...x, nfe_manual: false })); procurarNota(b.nfe_referente, true); }}>Procurar de novo</Button></>} />;
    if (b.nfe_manual && b.nfe_referente) return <Linha texto="Nota tirada à mão: a busca automática não liga outra." botoes={escolher} />;
    return <Linha texto="Informe o número da nota fiscal para o programa procurar." botoes={escolher} />;
  };

  async function escolherNota() {
    const [c] = await escolherArquivos("Nota fiscal (PDF)", PDF);
    if (c) setB((x) => ({ ...x, caminho_nfe: c, nfe_manual: true }));
  }

  return (
    <div ref={raiz}>
      <PainelDetalhe titulo={novo ? "Lançar boleto" : b.nome || "Boleto"} subtitulo={novo ? "Escolha o PDF para preencher sozinho, ou preencha à mão." : undefined} aoFechar={voltar}
        acoes={<>
          <Button variant="primary" size="sm" icon="check" disabled={ocupado} aria-keyshortcuts="Control+S" onClick={() => salvar()}>Salvar boleto</Button>
          <Button variant="soft" size="sm" onClick={voltar}>Voltar</Button>
        </>}>
        {novo && !b.caminho_arquivo && (
          <div className="boletos-escolher-pdf">
            <Button variant="soft" size="sm" icon="upload" onClick={escolherPdf}>Escolher PDF</Button>
            <Button variant="soft" size="sm" onClick={() => raiz.current?.querySelector<HTMLInputElement>("input")?.focus()}>Preencher à mão</Button>
            <p className="campo-dica">Ou arraste o PDF do boleto para esta janela.</p>
          </div>
        )}
        {erro !== null && <MensagemErro erro={erro} preservado="O que você digitou foi mantido." />}
        <Formulario rotulo={novo ? "Lançar boleto" : "Corrigir boleto"} aoSalvar={() => salvar()} aoVoltar={voltar}>
          <CampoTexto rotulo="Cliente" obrigatorio valor={b.nome} aoMudar={(v) => muda("nome", v, "nome")} erro={erros.nome}
            dica={naoLido("nome")} aoSair={() => setErros((e) => ({ ...e, nome: b.nome.trim() ? undefined : "Informe o nome do cliente." }))} />
          <CampoDinheiro rotulo="Valor" obrigatorio valor={b.valor} aoMudar={(v) => mudaTexto("valor", v, "valor")}
            erro={erros.valor} dica={naoLido("valor")} />
          <CampoData rotulo="Vencimento" obrigatorio valor={b.validade} aoMudar={(v) => mudaTexto("validade", v, "vencimento")}
            erro={erros.validade} dica={naoLido("vencimento")} />
          <CampoTexto rotulo="Nosso número" valor={b.nosso_numero} aoMudar={(v) => muda("nosso_numero", v)} dica="Número que o banco dá ao boleto, impresso nele." />
          <CampoTexto rotulo="Nº da nota" valor={b.nfe_referente} aoMudar={(v) => muda("nfe_referente", v)}
            aoSair={() => { if (b.nfe_referente.trim() !== buscado.trim()) procurarNota(b.nfe_referente, true); }} />
          <CampoSelecao rotulo="Situação" valor={String(b.estado)} aoMudar={(v) => muda("estado", Number(v))}
            opcoes={ESTADOS.map((r, i) => ({ valor: String(i), rotulo: r }))} dica={b.estado === 0 ? "A receber inclui os protestados." : undefined} />
          {b.estado === 1 && <CampoData rotulo="Recebido em" valor={b.recebido_em} aoMudar={(v) => mudaTexto("recebido_em", v)} sugerirHoje erro={erros.recebido} dica="Opcional." />}
        </Formulario>
        <div className="boletos-anexos">
          <h3 className="boletos-subtitulo">Anexos</h3>
          {b.caminho_arquivo ? (
            <Linha texto={`PDF do boleto: ${nomeArquivo(b.caminho_arquivo)}`} botoes={<>
              <Button variant="soft" size="sm" title={b.caminho_arquivo} onClick={() => abrirArquivo(b.caminho_arquivo).catch(avisarErro)}>Abrir</Button>
              <Button variant="soft" size="sm" onClick={escolherPdf}>Trocar</Button>
            </>} />
          ) : (
            <Linha texto="Este boleto ainda não tem o PDF." botoes={<Button variant="soft" size="sm" onClick={escolherPdf}>Escolher PDF</Button>} />
          )}
          {linhaNota()}
        </div>
      </PainelDetalhe>

      <Dialogo aberto={varios !== null} titulo={`Este PDF tem ${varios?.length ?? 0} boletos. Lançar os ${varios?.length ?? 0}?`} aoVoltar={() => setVarios(null)}
        acoes={<Button variant="soft" size="sm" onClick={() => { const v = varios!; setVarios(null); aoVariosNoPdf(v); }}>Lançar os {varios?.length}</Button>}>
        <p>Cada página com código de barras vira um boleto. Você confere todos antes de gravar.</p>
      </Dialogo>
      <Dialogo aberto={perguntar === "zero"} titulo="Valor está zerado. Salvar assim?" aoVoltar={() => setPerguntar(null)}
        acoes={<Button variant="soft" size="sm" onClick={() => { setPerguntar(null); salvar(true); }}>Salvar assim</Button>}>
        <p>Um boleto com valor zero aparece em 'Precisa conferir' no Início.</p>
      </Dialogo>
      <Confirmar aberto={perguntar === "descartar"} titulo="Descartar as alterações deste boleto?" perigo="Descartar alterações"
        aoConfirmar={() => { setPerguntar(null); aoVoltar(); }} aoVoltar={() => setPerguntar(null)}>
        <p>O que você digitou neste painel se perde.</p>
      </Confirmar>
      <Dialogo aberto={duplicata !== null} titulo="Já existe um boleto igual" aoVoltar={() => setDuplicata(null)}
        acoes={<>
          <Button variant="soft" size="sm" onClick={() => { const d = duplicata!; setDuplicata(null); aoSalvo(d.id, null); }}>Abrir esse</Button>
          <Button variant="soft" size="sm" onClick={() => { setDuplicata(null); salvar(true, true); }}>Salvar mesmo assim</Button>
        </>}>
        {duplicata && <p>{duplicata.nome} · {reais(duplicata.valor)} · vence {isoParaBr(duplicata.validade)}{duplicata.nosso_numero ? ` · nosso número ${duplicata.nosso_numero}` : ""}.</p>}
      </Dialogo>
    </div>
  );
}

function Linha({ texto, botoes }: { texto: string; botoes?: React.ReactNode }) {
  return (
    <div className="boletos-anexo">
      <p>{texto}</p>
      {botoes && <div className="boletos-anexo-botoes">{botoes}</div>}
    </div>
  );
}
