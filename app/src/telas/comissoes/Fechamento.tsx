import { useEffect, useState } from "react";
import { Alert, Button, Tabs } from "../../relevo";
import {
  CampoData, Confirmar, Dialogo, EstadoVazio, MensagemErro, Situacao,
  abrirArquivo, chamar, copiar, hojeIso, isoParaBr, mostrarNaPasta, plural, reais, useAvisos,
} from "../../comum";
import { comissaoDe, rotuloParcela, type Parcela } from "./tipos";

type Candidata = Parcela & { anterior: boolean };

interface Previa {
  de: string;
  ate: string;
  ultimo_ate: string | null;
  ultimo_pagamento: string | null;
  primeiro: boolean;
  parcelas: Candidata[];
}

interface Registrado {
  id: number;
  data_pagamento: string;
  de: string;
  ate: string;
  ids: number[];
  total: string;
  caminho_pdf: string;
}

interface Fechamentos {
  registrados: Registrado[];
  por_data: { data: string; quantidade: number; total: string }[];
}

type Passo = "conferir" | "pagar" | "entregar";

/** Assistente 'Fechar mês' (spec 6.4): Conferir, Pagar, Entregar; e a área 'Fechamentos'. */
export function Fechamento({ aberto, aoVoltar, aoMudar }: { aberto: boolean; aoVoltar: () => void; aoMudar: () => void }) {
  const { avisar, avisarErro } = useAvisos();
  const [aba, setAba] = useState("fechar");
  const [previa, setPrevia] = useState<Previa | null>(null);
  const [marcadas, setMarcadas] = useState<Set<number>>(new Set());
  const [periodo, setPeriodo] = useState<{ de: string; ate: string } | null>(null);
  const [passo, setPasso] = useState<Passo>("conferir");
  const [data, setData] = useState("");
  const [erroData, setErroData] = useState("");
  const [confirmar, setConfirmar] = useState(false);
  const [antigas, setAntigas] = useState<"" | "data" | "confirmar">("");
  const [registrado, setRegistrado] = useState<{ id: number; total: string; n: number; data: string } | null>(null);
  const [fechamentos, setFechamentos] = useState<Fechamentos | null>(null);
  const [desfazer, setDesfazer] = useState<Registrado | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState(false);
  const [verAntes, setVerAntes] = useState(false);

  const carregar = async (p?: { de: string; ate: string }) => {
    setErro(null);
    try {
      const r = await chamar<Previa>("comissoes", "fechamento", p ?? {});
      setPrevia(r);
      setMarcadas(new Set(r.parcelas.filter((c) => c.paga).map((c) => c.id)));
    } catch (e) {
      setErro(e);
    }
  };
  const carregarFechamentos = () => chamar<Fechamentos>("comissoes", "fechamentos").then(setFechamentos).catch(setErro);

  useEffect(() => {
    if (!aberto) return;
    setAba("fechar");
    setPasso("conferir");
    setPeriodo(null);
    setData("");
    setRegistrado(null);
    carregar();
    carregarFechamentos();
  }, [aberto]);

  const todas = previa?.parcelas ?? [];
  const grupos: [string, Candidata[], string?][] = [
    ["Recebidas — entram", todas.filter((c) => c.paga && !c.anterior)],
    ["Recebidas de meses anteriores", todas.filter((c) => c.paga && c.anterior), "De período anterior"],
    ["A receber deste período", todas.filter((c) => !c.paga && !c.anterior)],
  ];
  const aReceberAntes = todas.filter((c) => !c.paga && c.anterior);
  const escolhidas = todas.filter((c) => marcadas.has(c.id));
  const total = comissaoDe(escolhidas);
  const aReceberMarcadas = escolhidas.filter((c) => !c.paga).length;

  const alternar = (id: number) => {
    const s = new Set(marcadas);
    if (s.has(id)) s.delete(id);
    else s.add(id);
    setMarcadas(s);
  };

  const registrar = async () => {
    setOcupado(true);
    try {
      const id = await chamar<number>("comissoes", "registrar_fechamento", { ids: [...marcadas], data, de: previa!.de, ate: previa!.ate });
      setRegistrado({ id, total, n: escolhidas.length, data });
      setConfirmar(false);
      setPasso("entregar");
      aoMudar();
      carregarFechamentos();
    } catch (e) {
      setConfirmar(false);
      setErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const marcarAntigas = async () => {
    const ids = todas.filter((c) => c.paga && c.anterior).map((c) => c.id);
    setOcupado(true);
    try {
      const feitas = await chamar<number[]>("comissoes", "pagar_vendedor", { ids, data });
      avisar(`${plural(feitas.length, "parcela antiga marcada", "parcelas antigas marcadas")} como paga ao vendedor em ${isoParaBr(data)}.`);
      setAntigas("");
      setData("");
      aoMudar();
      carregar(periodo ?? undefined);
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const pdf = (id: number) => chamar<string>("comissoes", "pdf_fechamento", { id });
  const abrirPdf = async (id: number) => {
    let caminho = "";
    try {
      caminho = await pdf(id);
      await abrirArquivo(caminho);
    } catch (e) {
      if (caminho) avisarErro("O PDF foi salvo, mas não há programa para abri-lo neste computador.", [{ rotulo: "Abrir pasta", aoClicar: () => mostrarNaPasta(caminho) }]);
      else avisarErro(e);
    }
  };
  const abrirPasta = async (id: number) => {
    try {
      await mostrarNaPasta(await pdf(id));
    } catch (e) {
      avisarErro(e);
    }
  };
  const pdfMarcadas = async () => {
    let caminho = "";
    try {
      caminho = await chamar<string>("comissoes", "pdf_fechamento", { ids: [...marcadas], de: previa!.de, ate: previa!.ate });
      await abrirArquivo(caminho);
    } catch (e) {
      if (caminho) avisarErro("O PDF foi salvo, mas não há programa para abri-lo neste computador.", [{ rotulo: "Abrir pasta", aoClicar: () => mostrarNaPasta(caminho) }]);
      else avisarErro(e);
    }
  };
  const copiarTabela = async (ids: number[]) => {
    try {
      await copiar(await chamar<string>("comissoes", "copiar_fechamento", { ids }));
      avisar("Tabela copiada. Cole no Excel ou no WhatsApp.");
    } catch (e) {
      avisarErro(e);
    }
  };

  const desfazerFechamento = async () => {
    if (!desfazer) return;
    setOcupado(true);
    try {
      await chamar("comissoes", "desfazer_fechamento", { id: desfazer.id });
      avisar(`Fechamento de ${isoParaBr(desfazer.data_pagamento)} desfeito. As parcelas continuam recebidas e voltam para o próximo fechamento.`);
      setDesfazer(null);
      aoMudar();
      carregarFechamentos();
      carregar(periodo ?? undefined);
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const tabela = (l: Candidata[], rotulo: string, marca?: string) => (
    <table className="tabela" aria-label={rotulo}>
      <thead>
        <tr>
          <th scope="col" className="tabela-marca" aria-label="Pagar" />
          <th scope="col" style={{ width: "4rem" }}>Nº</th><th scope="col">Cliente</th><th scope="col">NF</th><th scope="col">Parcela</th>
          <th scope="col">Vencimento</th><th scope="col" className="alinhar-fim">Comissão</th>
        </tr>
      </thead>
      <tbody>
        {l.map((c) => (
          <tr key={c.id} className="tabela-linha">
            <td className="tabela-marca">
              <input type="checkbox" checked={marcadas.has(c.id)} onChange={() => alternar(c.id)}
                aria-label={`Pagar parcela ${rotuloParcela(c.parcela)} de ${c.cliente}, comissão ${reais(c.comissao)}`} />
            </td>
            <td>{c.numero}</td><td>{c.cliente}</td><td>{c.nota_fiscal}</td><td>{rotuloParcela(c.parcela)}</td>
            <td>{isoParaBr(c.vencimento)} {marca && <Situacao tom="info">{marca}</Situacao>}</td>
            <td className="alinhar-fim">{reais(c.comissao)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );

  const ateTexto = previa ? (previa.ate === hojeIso() ? "hoje" : isoParaBr(previa.ate)) : "";
  const mudarPeriodo = () => setPeriodo({ de: previa?.de ?? "", ate: previa?.ate ?? "" });

  const conferir = previa && (
    <>
      {previa.primeiro && todas.some((c) => c.paga && c.anterior) && (
        <Alert tone="info" title="Este é o seu primeiro fechamento no programa.">
          Confira se as parcelas antigas já foram pagas ao vendedor.{" "}
          <Button variant="soft" size="sm" onClick={() => { setData(""); setAntigas("data"); }}>Marcar antigas como já pagas</Button>
        </Alert>
      )}
      <p>
        Comissões recebidas com vencimento de {isoParaBr(previa.de)} até {ateTexto}
        {previa.ultimo_ate && <> (o último fechamento cobriu até {isoParaBr(previa.ultimo_ate)})</>}.{" "}
        <Button variant="soft" size="sm" onClick={mudarPeriodo}>Mudar período</Button>
      </p>
      {periodo && (
        <div className="comissoes-linha-acoes">
          <CampoData rotulo="De" valor={periodo.de} aoMudar={(de) => setPeriodo({ ...periodo, de: de ?? "" })} />
          <CampoData rotulo="Até" valor={periodo.ate} sugerirHoje aoMudar={(ate) => setPeriodo({ ...periodo, ate: ate ?? "" })} />
          <Button variant="soft" size="sm" disabled={!periodo.de || !periodo.ate} onClick={() => carregar(periodo)}>Aplicar período</Button>
        </div>
      )}
      {grupos.every(([, l]) => l.length === 0) ? (
        <EstadoVazio caso="em-dia" titulo="Nada a pagar ao vendedor neste período."
          texto={previa.ultimo_pagamento ? `Último pagamento em ${isoParaBr(previa.ultimo_pagamento)}.` : undefined}
          acoes={<Button variant="soft" size="sm" onClick={mudarPeriodo}>Mudar período</Button>} />
      ) : (
        grupos.map(([titulo, l, marca]) => l.length > 0 && (
          <section key={titulo}>
            <h3 className="comissoes-grupo">{titulo} ({l.length})</h3>
            {tabela(l, titulo, marca)}
          </section>
        ))
      )}
      {aReceberAntes.length > 0 && (
        <details open={verAntes} onToggle={(e) => setVerAntes(e.currentTarget.open)}>
          <summary className="comissoes-grupo">A receber de meses anteriores ({aReceberAntes.length})</summary>
          {tabela(aReceberAntes, "A receber de meses anteriores")}
        </details>
      )}
      {todas.length > 0 && (
        <div className="comissoes-linha-acoes">
          {/* Como o antigo: marca todas as que estão à vista (as a receber antigas só com a lista aberta). */}
          <Button variant="soft" size="sm"
            onClick={() => setMarcadas(new Set([...marcadas, ...[...grupos.flatMap(([, l]) => l), ...(verAntes ? aReceberAntes : [])].map((c) => c.id)]))}>Marcar todas</Button>
          <Button variant="soft" size="sm" disabled={!marcadas.size} onClick={() => setMarcadas(new Set())}>Desmarcar todas</Button>
          <Button variant="soft" size="sm" disabled={!marcadas.size} onClick={pdfMarcadas}>Gerar PDF</Button>
          <Button variant="soft" size="sm" disabled={!marcadas.size} onClick={() => copiarTabela([...marcadas])}>Copiar tabela</Button>
        </div>
      )}
      <p className="comissoes-total-fixo" aria-live="polite">
        Total a pagar: {reais(total)} · {plural(escolhidas.length, "parcela", "parcelas")}
        {aReceberMarcadas > 0 && <span className="ink-muted"> · Ao registrar, {aReceberMarcadas === 1 ? "a parcela a receber marcada também será marcada como recebida" : `as ${aReceberMarcadas} parcelas a receber marcadas também serão marcadas como recebidas`}.</span>}
      </p>
    </>
  );

  const acoesFechar =
    passo === "conferir" ? (
      <Button variant="primary" size="sm" disabled={!escolhidas.length} onClick={() => setPasso("pagar")}>Continuar</Button>
    ) : passo === "pagar" ? (
      <>
        <Button variant="soft" size="sm" onClick={() => setPasso("conferir")}>Conferir de novo</Button>
        <Button variant="primary" size="sm" onClick={() => {
          if (!data) return setErroData("Digite a data do pagamento ao vendedor.");
          setConfirmar(true);
        }}>Registrar pagamento</Button>
      </>
    ) : null;

  return (
    <Dialogo aberto={aberto} titulo="Fechar mês" aoVoltar={aoVoltar} largo rotuloVoltar={passo === "entregar" ? "Concluir" : "Voltar"}
      acoes={aba === "fechar" ? acoesFechar : undefined}>
      <Tabs aria-label="Fechar mês ou ver fechamentos" value={aba} onChange={setAba}
        items={[{ value: "fechar", label: "Fechar mês" }, { value: "fechamentos", label: "Fechamentos" }]} />
      {erro !== null && <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={() => carregar(periodo ?? undefined)}>Tentar de novo</Button>} />}

      {aba === "fechar" && (
        <>
          <p className="ink-muted" aria-live="polite">
            Passo {passo === "conferir" ? 1 : passo === "pagar" ? 2 : 3} de 3: {passo === "conferir" ? "Conferir" : passo === "pagar" ? "Pagar" : "Entregar"}
          </p>
          {passo === "conferir" && conferir}
          {passo === "pagar" && (
            <>
              <p>Total a pagar: {reais(total)} · {plural(escolhidas.length, "parcela", "parcelas")}</p>
              <CampoData rotulo="Data do pagamento" obrigatorio valor={data} erro={erroData}
                aoMudar={(x) => { setData(x ?? ""); setErroData(x === null ? "Digite uma data no formato dd/mm/aaaa." : ""); }} />
            </>
          )}
          {passo === "entregar" && registrado && (
            <>
              <p>Pagamento de {reais(registrado.total)} registrado em {isoParaBr(registrado.data)} ({plural(registrado.n, "parcela", "parcelas")}).</p>
              <div className="comissoes-linha-acoes">
                <Button variant="soft" size="sm" onClick={() => abrirPdf(registrado.id)}>Abrir PDF</Button>
                <Button variant="soft" size="sm" onClick={() => copiarTabela(escolhidas.map((c) => c.id))}>Copiar tabela</Button>
                <Button variant="soft" size="sm" onClick={() => abrirPasta(registrado.id)}>Abrir pasta</Button>
              </div>
            </>
          )}
        </>
      )}

      {aba === "fechamentos" && fechamentos && (
        <>
          {fechamentos.registrados.length === 0 ? (
            <p className="ink-muted">Nenhum fechamento registrado neste programa ainda.</p>
          ) : (
            <table className="tabela" aria-label="Fechamentos registrados">
              <thead>
                <tr><th scope="col">Pago em</th><th scope="col">Período</th><th scope="col">Parcelas</th><th scope="col" className="alinhar-fim">Total</th><th scope="col">Ações</th></tr>
              </thead>
              <tbody>
                {fechamentos.registrados.map((f) => (
                  <tr key={f.id}>
                    <td>{isoParaBr(f.data_pagamento)}</td><td>{isoParaBr(f.de)} a {isoParaBr(f.ate)}</td><td>{f.ids.length}</td>
                    <td className="alinhar-fim">{reais(f.total)}</td>
                    <td className="comissoes-linha-acoes">
                      <Button variant="soft" size="sm" onClick={() => abrirPdf(f.id)}>Reabrir PDF</Button>
                      <Button variant="soft" size="sm" onClick={() => copiarTabela(f.ids)}>Copiar tabela</Button>
                      <Button variant="soft" size="sm" onClick={() => setDesfazer(f)}>Desfazer fechamento</Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {fechamentos.por_data.length > 0 && (
            <>
              <h3 className="comissoes-grupo">Pagamentos por data</h3>
              <p className="ink-muted">Pagamentos feitos antes dos fechamentos registrados, só para consulta.</p>
              <table className="tabela" aria-label="Pagamentos por data">
                <thead><tr><th scope="col">Pago em</th><th scope="col">Parcelas</th><th scope="col" className="alinhar-fim">Total</th></tr></thead>
                <tbody>
                  {fechamentos.por_data.map((d) => (
                    <tr key={d.data}><td>{isoParaBr(d.data)}</td><td>{d.quantidade}</td><td className="alinhar-fim">{reais(d.total)}</td></tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </>
      )}

      <Confirmar aberto={confirmar} titulo={`Registrar o pagamento de ${reais(total)} ao vendedor em ${isoParaBr(data)}?`} perigo="Registrar pagamento"
        ocupado={ocupado} aoConfirmar={registrar} aoVoltar={() => setConfirmar(false)}>
        <p>{plural(escolhidas.length, "parcela recebe", "parcelas recebem")} a data {isoParaBr(data)}{aReceberMarcadas > 0 ? `; ${plural(aReceberMarcadas, "estava", "estavam")} a receber e passa${aReceberMarcadas > 1 ? "m" : ""} a Recebida${aReceberMarcadas > 1 ? "s" : ""}` : ""}.</p>
        <p>Dá para desfazer depois em 'Fechamentos'.</p>
      </Confirmar>

      <Dialogo aberto={antigas === "data"} titulo="Marcar antigas como já pagas" aoVoltar={() => setAntigas("")}
        acoes={<Button variant="primary" size="sm" disabled={!data} onClick={() => setAntigas("confirmar")}>Continuar</Button>}>
        <p>As parcelas recebidas de meses anteriores ficam como pagas ao vendedor nesta data e saem do fechamento.</p>
        <CampoData rotulo="Data em que o vendedor recebeu" obrigatorio valor={data} aoMudar={(x) => setData(x ?? "")} />
      </Dialogo>
      <Confirmar aberto={antigas === "confirmar"} ocupado={ocupado} perigo="Marcar como pagas" aoConfirmar={marcarAntigas} aoVoltar={() => setAntigas("")}
        titulo={`Marcar ${plural(grupos[1][1].length, "parcela antiga", "parcelas antigas")} (${reais(comissaoDe(grupos[1][1]))}) como paga${grupos[1][1].length > 1 ? "s" : ""} ao vendedor em ${isoParaBr(data)}?`}>
        <p>Elas deixam de aparecer no fechamento. Dá para desfazer pela lista, com 'Desfazer pagamento'.</p>
      </Confirmar>

      <Confirmar aberto={!!desfazer} ocupado={ocupado} perigo="Desfazer fechamento" aoConfirmar={desfazerFechamento} aoVoltar={() => setDesfazer(null)}
        titulo={desfazer ? `Desfazer o fechamento de ${isoParaBr(desfazer.data_pagamento)} (${reais(desfazer.total)}, ${plural(desfazer.ids.length, "parcela", "parcelas")})?` : ""}>
        <p>A data do pagamento será apagada. As parcelas continuam Recebidas e voltam para o próximo fechamento.</p>
      </Confirmar>
    </Dialogo>
  );
}
