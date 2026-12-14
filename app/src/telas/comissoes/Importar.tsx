import { useEffect, useState } from "react";
import { Button, Checkbox, Tabs } from "../../relevo";
import { Dialogo, MensagemErro, Situacao, chamar, escolherArquivos, isoParaBr, plural, reais, useAvisos } from "../../comum";
import { pct, rotuloParcela } from "./tipos";

interface InfoAba {
  nome: string;
  problema: string | null;
  linhas: number;
  novas: number;
  ano: number | null;
}

interface LinhaPrevia {
  aba: string;
  linha: number;
  importar: boolean;
  motivo: string;
  cliente: string;
  nota_fiscal: string;
  numero_boleto: string;
  parcela: string;
  vencimento: string;
  valor_parcela: string;
  comissao: string;
  paga: boolean;
  data_pagamento: string;
}

interface Previa {
  abas: InfoAba[];
  selecionadas: string[];
  linhas: LinhaPrevia[];
  novas: number;
  resumo_nao: string;
}

// shortcut: a prévia mostra as primeiras 500 linhas; paginar se planilhas maiores ficarem lentas.
const MOSTRAR = 500;

/** 'Importar planilha' (spec 6.4, regras 19 a 22): abas pré-selecionadas, prévia com motivo e 'Importar'. */
export function Importar({ aberto, percentualPadrao, aoVoltar, aoImportar }: {
  aberto: boolean;
  percentualPadrao: string;
  aoVoltar: () => void;
  aoImportar: (ids: number[]) => void;
}) {
  const { avisar, avisarErro } = useAvisos();
  const [caminho, setCaminho] = useState("");
  const [previa, setPrevia] = useState<Previa | null>(null);
  const [ver, setVer] = useState("sim");
  const [erro, setErro] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState(false);

  useEffect(() => {
    if (!aberto) return;
    setCaminho("");
    setPrevia(null);
    setErro(null);
  }, [aberto]);

  const ler = async (arquivo: string, abas?: string[]) => {
    setOcupado(true);
    setErro(null);
    try {
      setPrevia(await chamar<Previa>("comissoes", "planilha", abas ? { caminho: arquivo, abas } : { caminho: arquivo }));
    } catch (e) {
      setPrevia(null);
      setErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const escolher = async () => {
    const [arquivo] = await escolherArquivos("Escolher planilha de comissões", [{ nome: "Planilha do Excel", extensoes: ["xlsx"] }]);
    if (!arquivo) return;
    setCaminho(arquivo);
    ler(arquivo);
  };

  const alternarAba = (nome: string) => {
    if (!previa) return;
    const s = previa.selecionadas.includes(nome) ? previa.selecionadas.filter((a) => a !== nome) : [...previa.selecionadas, nome];
    ler(caminho, s);
  };

  const importar = async () => {
    if (!previa) return;
    setOcupado(true);
    try {
      const r = await chamar<{ ids: number[]; mensagem: string }>("comissoes", "importar", { caminho, abas: previa.selecionadas });
      aoImportar(r.ids);
      avisar(r.mensagem, r.ids.length ? { desfazer: () => chamar("comissoes", "desfazer_importacao", { ids: r.ids }).then(() => aoImportar([])) } : undefined);
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const linhas = previa?.linhas.filter((l) => l.importar === (ver === "sim")) ?? [];
  const naoImportadas = (previa?.linhas.length ?? 0) - (previa?.novas ?? 0);

  return (
    <Dialogo aberto={aberto} titulo="Importar planilha" aoVoltar={aoVoltar} largo
      acoes={previa && (
        <Button variant="primary" size="sm" disabled={ocupado || previa.novas === 0} onClick={importar}>
          {previa.novas ? `Importar ${plural(previa.novas, "parcela", "parcelas")}` : "Importar"}
        </Button>
      )}>
      <p>Traz o histórico da planilha "Comissão" do Excel (.xlsx), aba por aba, sem duplicar o que já está no programa.</p>
      <div className="comissoes-linha-acoes">
        <Button variant={caminho ? "soft" : "primary"} size="sm" icon="upload" disabled={ocupado} onClick={escolher}>
          {caminho ? "Escolher outra planilha" : "Escolher planilha"}
        </Button>
        {caminho && <span className="caminho caminho-curto">{caminho}</span>}
      </div>
      <p className="ink-muted">Comissão das linhas sem percentual: {pct(percentualPadrao)} (o padrão em Ajustes).</p>
      {erro !== null && <MensagemErro erro={erro} acoes={caminho ? <Button variant="soft" size="sm" onClick={() => ler(caminho)}>Tentar de novo</Button> : undefined} />}

      {previa && (
        <>
          <fieldset className="campo">
            <legend className="campo-rotulo">Abas para importar</legend>
            {previa.abas.map((a) => (
              <Checkbox key={a.nome} checked={previa.selecionadas.includes(a.nome)} disabled={!!a.problema || ocupado} onChange={() => alternarAba(a.nome)}
                label={
                  a.problema ? `${a.nome} — ${a.problema}` :
                  a.novas === 0 ? `${a.nome} — Todas as ${a.linhas} parcelas desta aba já estão no programa.` :
                  `${a.nome} — ${plural(a.novas, "nova", "novas")}`
                } />
            ))}
          </fieldset>
          {previa.selecionadas.length > 0 && (
            <>
              <Tabs aria-label="Prévia da importação" value={ver} onChange={setVer}
                items={[{ value: "sim", label: `Serão importadas (${previa.novas})` }, { value: "nao", label: `Não serão importadas (${naoImportadas})` }]} />
              {ver === "nao" && previa.resumo_nao && <p>{previa.resumo_nao}.</p>}
              <div className="comissoes-previa">
                <table className="tabela" aria-label={ver === "sim" ? "Serão importadas" : "Não serão importadas"}>
                  <thead>
                    <tr>
                      <th scope="col">Aba</th><th scope="col">Linha</th><th scope="col">Cliente</th><th scope="col">NF</th><th scope="col">Parcela</th>
                      <th scope="col">Vencimento</th><th scope="col" className="alinhar-fim">Valor</th><th scope="col" className="alinhar-fim">Comissão</th>
                      <th scope="col">{ver === "sim" ? "Situação" : "Motivo"}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {linhas.slice(0, MOSTRAR).map((l) => (
                      <tr key={`${l.aba}-${l.linha}`}>
                        <td>{l.aba}</td><td>{l.linha}</td><td>{l.cliente}</td><td>{l.nota_fiscal}</td><td>{rotuloParcela(l.parcela)}</td>
                        <td>{isoParaBr(l.vencimento)}</td><td className="alinhar-fim">{reais(l.valor_parcela)}</td><td className="alinhar-fim">{reais(l.comissao)}</td>
                        <td>
                          {ver === "nao" ? l.motivo :
                            l.paga && l.data_pagamento ? <Situacao tom="sucesso">Paga ao vendedor em {isoParaBr(l.data_pagamento)}</Situacao> :
                            l.paga ? <Situacao tom="info">Recebida</Situacao> : <Situacao tom="neutro">A receber</Situacao>}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              {linhas.length > MOSTRAR && <p className="ink-muted">Mostrando {MOSTRAR} de {linhas.length} linhas, na ordem de vencimento.</p>}
            </>
          )}
        </>
      )}
    </Dialogo>
  );
}
