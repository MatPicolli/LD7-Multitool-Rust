import { useEffect, useState } from "react";
import { Button, RadioGroup } from "../../relevo";
import {
  CampoCaixa, CampoData, CampoDinheiro, CampoTexto, Formulario, ListaDados, MensagemErro, PainelDetalhe, Situacao,
  chamar, focarPrimeiroErro, isoParaBr, lerDinheiro, numero, plural, reais,
} from "../../comum";
import { comissaoDeValor, pct, rotuloParcela, situacao, type Parcela } from "./tipos";

export interface MesmaVenda {
  /** true: pelo venda_id; false: sugestão por mesma NF + cliente. */
  por_venda: boolean;
  parcelas: Parcela[];
}

type Edicao = Omit<Parcela, "id" | "numero" | "paga" | "venda_id" | "comissao"> & { situacao: string };

const paraEdicao = (p: Parcela): Edicao => ({
  nota_fiscal: p.nota_fiscal, numero_boleto: p.numero_boleto, cliente: p.cliente, ref_pedido: p.ref_pedido, valor_nf: p.valor_nf,
  vencimento: p.vencimento, parcela: p.parcela, valor_parcela: p.valor_parcela, percentual: p.percentual,
  situacao: p.data_pagamento ? "paga" : p.paga ? "recebida" : "a-receber", data_pagamento: p.data_pagamento,
});

/** Painel da parcela (spec 6.4, Corrigir parcela): dados, 'Editar' e 'Excluir venda inteira'. */
export function Painel({ parcela, mesma, editando, aplicarTodas, setEditando, aoSujo, aoFechar, aoSalvo, aoExcluirVenda }: {
  parcela: Parcela;
  mesma: MesmaVenda | null;
  editando: boolean;
  /** Começa marcado quando 'Editar' veio de várias parcelas da mesma venda. */
  aplicarTodas: boolean;
  setEditando: (v: boolean) => void;
  /** Avisa a tela se há correção não salva (ela pergunta antes de trocar de linha ou fechar). */
  aoSujo: (sujo: boolean) => void;
  aoFechar: () => void;
  aoSalvo: () => void;
  aoExcluirVenda: (l: Parcela[], sugestao: boolean) => void;
}) {
  const [e, setE] = useState<Edicao>(paraEdicao(parcela));
  const [inicio, setInicio] = useState<Edicao>(e);
  const [aplicar, setAplicar] = useState(aplicarTodas);
  const [erros, setErros] = useState<Record<string, string>>({});
  const [erro, setErro] = useState<unknown>(null);
  const [salvando, setSalvando] = useState(false);

  // Pela id: a lista é relida ao voltar para a tela e isso não pode apagar a correção em andamento.
  useEffect(() => {
    const x = paraEdicao(parcela);
    setE(x);
    setInicio(x);
    setAplicar(aplicarTodas);
    setErros({});
    setErro(null);
  }, [parcela.id, editando, aplicarTodas]);
  // A parcela mudou por fora (Marcar recebida, Desfazer...): o que a pessoa não mexeu acompanha, para salvar
  // não devolver o valor antigo; o que ela digitou fica.
  const atual = JSON.stringify(paraEdicao(parcela));
  useEffect(() => {
    const x: Edicao = JSON.parse(atual);
    const k = Object.keys(x) as (keyof Edicao)[];
    setE((a) => Object.fromEntries(k.map((c) => [c, a[c] === inicio[c] ? x[c] : a[c]])) as Edicao);
    setInicio(x);
  }, [atual]);

  const sujo = editando && (aplicar !== aplicarTodas || JSON.stringify(e) !== JSON.stringify(inicio));
  useEffect(() => aoSujo(sujo), [sujo]);
  useEffect(() => () => aoSujo(false), []);

  const outras = mesma && mesma.parcelas.length > 1 ? mesma.parcelas : [];
  const s = situacao(parcela);
  const mudar = (x: Partial<Edicao>) => setE((a) => ({ ...a, ...x }));
  const pctLido = lerDinheiro(e.percentual.replace(".", ","));
  const comissaoCalc = pctLido && e.valor_parcela ? comissaoDeValor(e.valor_parcela, pctLido) : "0";

  const salvar = async () => {
    const x: Record<string, string> = {};
    if (!e.cliente.trim()) x.cliente = "Digite o nome do cliente para salvar.";
    if (!e.valor_parcela || Number(e.valor_parcela) <= 0) x.valor = "O valor da parcela precisa ser maior que zero.";
    if (!e.vencimento) x.vencimento = "Digite o vencimento (dd/mm/aaaa).";
    if (!pctLido || Number(pctLido) < 0 || Number(pctLido) > 100) x.pct = "Digite a comissão em %, de 0 a 100.";
    if (e.situacao === "paga" && !e.data_pagamento) x.data = "Digite a data do pagamento ao vendedor.";
    setErros(x);
    if (Object.keys(x).length) return focarPrimeiroErro();
    setSalvando(true);
    setErro(null);
    try {
      const aplicarIds = aplicar ? outras.map((p) => p.id) : [];
      await chamar("comissoes", "salvar_parcela", { parcela: { ...e, id: parcela.id, percentual: pctLido, aplicar: aplicarIds } });
      aoSujo(false);
      setEditando(false);
      aoSalvo();
    } catch (z) {
      setErro(z);
    } finally {
      setSalvando(false);
    }
  };

  const titulo = `Parcela ${rotuloParcela(parcela.parcela)} de ${parcela.cliente}`;
  if (!editando) {
    return (
      <PainelDetalhe titulo={titulo} subtitulo={`Nº ${parcela.numero}`} aoFechar={aoFechar}
        acoes={<Button variant="soft" size="sm" onClick={() => setEditando(true)}>Editar</Button>}>
        <ListaDados itens={[
          ["Situação", <Situacao tom={s.tom}>{s.texto}</Situacao>],
          ...(parcela.paga && !parcela.data_pagamento ? [["Vendedor", "Vendedor ainda não recebeu"] as [string, string]] : []),
          ["Cliente", parcela.cliente],
          ["Nota fiscal", parcela.nota_fiscal],
          ["Pedido", parcela.ref_pedido],
          ["Valor da NF", reais(parcela.valor_nf)],
          ["Boleto", parcela.numero_boleto],
          ["Vencimento", isoParaBr(parcela.vencimento)],
          ["Valor da parcela", reais(parcela.valor_parcela)],
          ["Comissão", `${reais(parcela.comissao)} (${pct(parcela.percentual)})`],
        ]} />
        {outras.length > 1 && (
          <p>
            <Button variant="soft" size="sm" onClick={() => aoExcluirVenda(outras, !mesma!.por_venda)}>
              Excluir venda inteira ({plural(outras.length, "parcela", "parcelas")})
            </Button>
          </p>
        )}
      </PainelDetalhe>
    );
  }

  return (
    <PainelDetalhe titulo={`Corrigir ${titulo.charAt(0).toLowerCase()}${titulo.slice(1)}`} aoFechar={() => setEditando(false)}
      acoes={
        <>
          <Button variant="primary" size="sm" disabled={salvando} onClick={salvar}>Salvar</Button>
          <Button variant="soft" size="sm" onClick={() => setEditando(false)}>Voltar</Button>
        </>
      }>
      <Formulario rotulo="Corrigir parcela" aoSalvar={salvar} aoVoltar={() => setEditando(false)}>
        <h3 className="comissoes-secao">Dados da venda</h3>
        <CampoTexto rotulo="Cliente" obrigatorio valor={e.cliente} erro={erros.cliente} aoMudar={(cliente) => mudar({ cliente })} />
        <CampoTexto rotulo="Nota fiscal" valor={e.nota_fiscal} aoMudar={(nota_fiscal) => mudar({ nota_fiscal })} />
        <CampoTexto rotulo="Pedido" valor={e.ref_pedido} aoMudar={(ref_pedido) => mudar({ ref_pedido })} />
        <CampoDinheiro rotulo="Valor da NF" valor={e.valor_nf} aoMudar={(v) => mudar({ valor_nf: v ?? "" })} />
        {outras.length > 1 && (
          <div className="campo campo-largo">
            <CampoCaixa marcado={aplicar} aoMudar={setAplicar}
              rotulo={mesma!.por_venda ? `Aplicar a todas as parcelas desta venda (${outras.length})` : `Aplicar às ${outras.length} parcelas com a mesma NF e cliente`}
              dica={mesma!.por_venda ? "Cliente, nota fiscal, pedido e valor da NF." : "Confira a lista: estas parcelas não foram lançadas juntas neste programa."} />
            {aplicar && !mesma!.por_venda && (
              <ul>
                {outras.map((p) => <li key={p.id}>{rotuloParcela(p.parcela)} · vence {isoParaBr(p.vencimento)} · {reais(p.valor_parcela)}</li>)}
              </ul>
            )}
          </div>
        )}
        <h3 className="comissoes-secao">Esta parcela</h3>
        <CampoTexto rotulo="Boleto" valor={e.numero_boleto} aoMudar={(numero_boleto) => mudar({ numero_boleto })} />
        <CampoData rotulo="Vencimento" obrigatorio valor={e.vencimento} erro={erros.vencimento} aoMudar={(v) => mudar({ vencimento: v ?? "" })} />
        <CampoTexto rotulo="Parcela" valor={e.parcela} dica="UNICA ou 01/13, como na planilha." aoMudar={(p) => mudar({ parcela: p })} />
        <CampoDinheiro rotulo="Valor da parcela" obrigatorio valor={e.valor_parcela} erro={erros.valor} aoMudar={(v) => mudar({ valor_parcela: v ?? "" })} />
        <CampoTexto rotulo="Comissão (%)" valor={e.percentual.replace(".", ",")} erro={erros.pct} dica={`Comissão: R$ ${numero(comissaoCalc)}`}
          aoMudar={(percentual) => mudar({ percentual })} />
        <div className="campo campo-largo">
          <RadioGroup label="Situação" name={`situacao-${parcela.id}`} value={e.situacao} onChange={(v) => mudar({ situacao: v })}
            options={[
              { value: "a-receber", label: "A receber" },
              { value: "recebida", label: "Recebida (vai para o fechamento)" },
              { value: "paga", label: "Paga ao vendedor em uma data" },
            ]} />
        </div>
        {e.situacao === "paga" && (
          <CampoData rotulo="Data do pagamento ao vendedor" obrigatorio valor={e.data_pagamento} erro={erros.data} aoMudar={(v) => mudar({ data_pagamento: v ?? "" })} />
        )}
      </Formulario>
      {erro !== null && <MensagemErro erro={erro} preservado="O que você digitou continua aqui." />}
    </PainelDetalhe>
  );
}
