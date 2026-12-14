import { useEffect, useState } from "react";
import { Alert, Button, RadioGroup } from "../../relevo";
import { CampoNumero, CampoTexto, Dialogo, MensagemErro, abrirArquivo, chamar, lerAjustes, mostrarNaPasta, useAvisos } from "../../comum";
import type { Parcela } from "./tipos";

export const TITULO_PADRAO = "NOVA MILITARI";

/** 'Imprimir tabela' (spec 6.4 e regra 23): o que imprimir, título, linhas em branco; 'Imprimir' ou 'Salvar PDF'. */
export function Imprimir({ aberto, exibidas, todas, ano, anoFiltrado, aoVoltar }: {
  aberto: boolean;
  exibidas: Parcela[];
  todas: Parcela[];
  /** Ano do filtro, ou o mais recente. */
  ano: string;
  /** O filtro de ano está ligado: o título das exibidas leva o ano, como no programa antigo. */
  anoFiltrado: boolean;
  aoVoltar: () => void;
}) {
  const { avisar, avisarErro } = useAvisos();
  const [oque, setOque] = useState("exibidas");
  const [padrao, setPadrao] = useState(TITULO_PADRAO);
  const [titulo, setTitulo] = useState(TITULO_PADRAO);
  const [linhas, setLinhas] = useState("50");
  const [erro, setErro] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState(false);

  useEffect(() => {
    if (!aberto) return;
    setOque("exibidas");
    setErro(null);
    lerAjustes(["comissoes_linhas_em_branco", "comissoes_titulo_impressao"]).then((a) => {
      const t = a.comissoes_titulo_impressao?.trim() || TITULO_PADRAO;
      setPadrao(t);
      setTitulo(anoFiltrado ? `${t} (${ano})` : t);
      setLinhas(a.comissoes_linhas_em_branco?.trim() || "50");
    }).catch(() => {});
  }, [aberto]);

  const doAno = todas.filter((p) => p.vencimento.startsWith(ano));
  const escolhidas = oque === "exibidas" ? exibidas : oque === "ano" ? doAno : todas;
  const n = escolhidas.length;
  const brancas = Number(linhas) || 0;
  const linhasOk = linhas !== "" && brancas <= 1000;

  const mudarOque = (v: string) => {
    setOque(v);
    setTitulo(v === "ano" || (v === "exibidas" && anoFiltrado) ? `${padrao} (${ano})` : padrao);
  };

  const gerar = async (mandar: boolean) => {
    setOcupado(true);
    setErro(null);
    try {
      const caminho = await chamar<string>("comissoes", "imprimir", { ids: escolhidas.map((p) => p.id), titulo, linhas: brancas, mandar });
      aoVoltar();
      const acoes = [{ rotulo: "Abrir pasta", aoClicar: () => mostrarNaPasta(caminho) }];
      if (mandar) avisar("Tabela enviada para a impressora padrão.", { acoes });
      else avisar("PDF da tabela salvo.", { acoes: [{ rotulo: "Abrir PDF", aoClicar: () => abrirArquivo(caminho).catch(() => avisarErro("O PDF foi salvo, mas não há programa para abri-lo neste computador.", acoes)) }, ...acoes] });
    } catch (e) {
      setErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const numeracao =
    n === 0 ? `Folha só com ${brancas} linhas em branco.` :
    brancas === 0 ? `Numeração da folha: 1 a ${n}.` :
    `Numeração da folha: 1 a ${n}, depois ${n + 1} a ${n + brancas} em branco.`;

  return (
    <Dialogo aberto={aberto} titulo="Imprimir tabela" aoVoltar={aoVoltar}
      acoes={
        <>
          <Button variant="soft" size="sm" disabled={ocupado || !linhasOk || (n === 0 && brancas === 0)} onClick={() => gerar(false)}>Salvar PDF</Button>
          <Button variant="primary" size="sm" disabled={ocupado || !linhasOk || (n === 0 && brancas === 0)} onClick={() => gerar(true)}>Imprimir</Button>
        </>
      }>
      <RadioGroup label="O que imprimir" name="comissoes-imprimir" value={oque} onChange={mudarOque}
        options={[
          { value: "exibidas", label: `Exibidas agora: ${exibidas.length}` },
          { value: "ano", label: `Ano ${ano}: ${doAno.length}` },
          { value: "todas", label: `Todas: ${todas.length}` },
        ]} />
      <CampoTexto rotulo="Título" valor={titulo} aoMudar={setTitulo} />
      <CampoNumero rotulo="Linhas para preencher à mão" valor={linhas} maximo={4} aoMudar={setLinhas}
        erro={linhasOk ? undefined : "Digite de 0 a 1000 linhas."} />
      {n === 0 ? <Alert tone="info" title="Nenhuma parcela no filtro atual. Imprimir só a folha em branco?" /> : null}
      <p>{numeracao}</p>
      <p className="ink-muted">A4 deitado, com os títulos da planilha. O PDF fica na pasta Comissoes_Impressao, ao lado dos dados.</p>
      {erro !== null && <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={() => gerar(false)}>Tentar de novo</Button>} />}
    </Dialogo>
  );
}
