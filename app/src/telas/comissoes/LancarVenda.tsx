import { useEffect, useMemo, useState } from "react";
import { Alert, Button } from "../../relevo";
import {
  CampoCaixa, CampoData, CampoDinheiro, CampoNumero, CampoSelecao, CampoTexto, Confirmar, Dialogo, Formulario, MensagemErro,
  casa, chamar, focarPrimeiroErro, hojeIso, isoParaBr, lerDinheiro, numero, plural, reais, somar,
} from "../../comum";
import { INTERVALOS, pct, rotuloParcela, type Gerada, type Parcela, type Venda } from "./tipos";

interface Sugestao {
  nome: string;
  origem: "comissoes" | "clientes";
}

// Q-C9 (cap. 8): o primeiro vencimento começa com hoje e o campo mostra 'Hoje, dd/mm/aaaa. Confira.'
const vazia = (percentual: string): Venda => ({
  cliente: "", nota_fiscal: "", ref_pedido: "", valor_nf: "", quantidade: 1, primeiro_vencimento: hojeIso(), intervalo: 30, primeiro_boleto: "", percentual,
});

/** 'Lançar venda' (spec 6.4): uma coluna na ordem do papel, prévia das parcelas e 'Salvar venda'. */
export function LancarVenda({ aberto, percentualPadrao, aoVoltar, aoSalvar, aoVerParcelas }: {
  aberto: boolean;
  percentualPadrao: string;
  aoVoltar: () => void;
  aoSalvar: (ids: number[], cliente: string) => void;
  aoVerParcelas: (nf: string) => void;
}) {
  const [v, setV] = useState<Venda>(vazia(percentualPadrao));
  const [qtd, setQtd] = useState("1");
  const [valorInvalido, setValorInvalido] = useState(false);
  const [dataInvalida, setDataInvalida] = useState(false);
  const [alterarPct, setAlterarPct] = useState(false);
  const [usarNasProximas, setUsarNasProximas] = useState(false);
  const [erros, setErros] = useState<Record<string, string>>({});
  const [sugestoes, setSugestoes] = useState<Sugestao[]>([]);
  const [nfRepetida, setNfRepetida] = useState<{ parcelas: Parcela[]; clientes: string[] } | null>(null);
  const [previa, setPrevia] = useState<Gerada[] | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [salvando, setSalvando] = useState(false);
  const [descartar, setDescartar] = useState<(() => void) | null>(null);

  useEffect(() => {
    if (!aberto) return;
    setV(vazia(percentualPadrao));
    setQtd("1");
    setValorInvalido(false);
    setDataInvalida(false);
    setAlterarPct(false);
    setUsarNasProximas(false);
    setErros({});
    setNfRepetida(null);
    setErro(null);
    chamar<Sugestao[]>("comissoes", "sugestoes").then(setSugestoes).catch(() => setSugestoes([]));
  }, [aberto, percentualPadrao]);

  const mudar = (campo: Partial<Venda>) => setV((a) => ({ ...a, ...campo }));
  // Spec 4.2: Esc e 'Voltar' só perguntam se algo mudou de fato.
  const sujo = valorInvalido || dataInvalida || usarNasProximas || qtd !== "1" || JSON.stringify(v) !== JSON.stringify(vazia(percentualPadrao));
  const sair = (depois: () => void = aoVoltar) => (sujo ? setDescartar(() => depois) : depois());
  const quantidade = Number(qtd) || 0;
  const pctValido = lerDinheiro(v.percentual);
  const podePrever = !!v.valor_nf && Number(v.valor_nf) > 0 && quantidade >= 1 && quantidade <= 120 && !!v.primeiro_vencimento && !!pctValido;

  // Prévia: o mesmo cálculo que o Rust grava (regras 5 a 8).
  useEffect(() => {
    if (!aberto || !podePrever) {
      setPrevia(null);
      return;
    }
    const venda = { ...v, quantidade, cliente: v.cliente || "-" };
    const t = setTimeout(() => chamar<Gerada[]>("comissoes", "gerar", { venda }).then(setPrevia).catch(() => setPrevia(null)), 150);
    return () => clearTimeout(t);
  }, [aberto, podePrever, v, quantidade]);

  const proximas = useMemo(() => {
    const t = v.cliente.trim();
    if (!t) return [];
    return sugestoes.filter((s) => casa([s.nome], t) && s.nome.toLowerCase() !== t.toLowerCase()).slice(0, 8);
  }, [sugestoes, v.cliente]);

  const validar = (): Record<string, string> => {
    const e: Record<string, string> = {};
    if (!v.cliente.trim()) e.cliente = "Digite o nome do cliente para salvar a venda.";
    if (valorInvalido || !v.valor_nf || Number(v.valor_nf) <= 0) e.valor = "Digite o valor total da nota (maior que zero).";
    if (quantidade < 1 || quantidade > 120) e.quantidade = "Digite de 1 a 120 parcelas.";
    if (dataInvalida || !v.primeiro_vencimento) e.data = "Digite o primeiro vencimento (dd/mm/aaaa).";
    if (!pctValido || Number(pctValido) < 0 || Number(pctValido) > 100) e.pct = "Digite a comissão em %, de 0 a 100.";
    return e;
  };

  const conferirNf = async () => {
    if (!v.nota_fiscal.trim()) return setNfRepetida(null);
    try {
      const r = await chamar<{ parcelas: Parcela[]; clientes: string[] }>("comissoes", "nf_lancada", { nf: v.nota_fiscal });
      setNfRepetida(r.parcelas.length ? r : null);
    } catch {
      setNfRepetida(null);
    }
  };

  const salvar = async () => {
    const e = validar();
    setErros(e);
    if (Object.keys(e).length) {
      if (e.pct) setAlterarPct(true);
      return focarPrimeiroErro();
    }
    setSalvando(true);
    setErro(null);
    try {
      const ids = await chamar<number[]>("comissoes", "lancar_venda", { venda: { ...v, quantidade, percentual: pctValido }, usar_nas_proximas: usarNasProximas });
      aoSalvar(ids, v.cliente.trim());
    } catch (x) {
      setErro(x);
    } finally {
      setSalvando(false);
    }
  };

  const soma = previa ? somar(previa.map((g) => g.valor_parcela)) : "0";
  return (
    <>
      <Dialogo aberto={aberto} titulo="Lançar venda" aoVoltar={() => sair()} largo
        acoes={<Button variant="primary" size="sm" disabled={salvando} aria-keyshortcuts="Control+S" onClick={salvar}>Salvar venda</Button>}>
        <div onKeyDown={(e) => { if (e.ctrlKey && e.key === "Enter") { e.preventDefault(); salvar(); } }}>
          <Formulario rotulo="Venda" aoSalvar={salvar}>
            <div className="campo campo-largo">
              <CampoTexto rotulo="Cliente" obrigatorio autoFocus valor={v.cliente} erro={erros.cliente} aoMudar={(cliente) => mudar({ cliente })}
                aoSair={() => setErros((a) => ({ ...a, cliente: v.cliente.trim() ? "" : a.cliente }))} />
              {proximas.length > 0 && (
                <ul className="comissoes-sugestoes" aria-label="Sugestões de cliente">
                  {proximas.map((s) => (
                    <li key={s.nome}>
                      <button type="button" onClick={() => mudar({ cliente: s.nome })}>
                        {s.nome}{s.origem === "clientes" && <span className="ink-muted"> · do cadastro de Clientes</span>}
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </div>
            <CampoTexto rotulo="Nota fiscal" valor={v.nota_fiscal} aoMudar={(nota_fiscal) => mudar({ nota_fiscal })} aoSair={conferirNf} />
            <CampoTexto rotulo="Pedido" valor={v.ref_pedido} aoMudar={(ref_pedido) => mudar({ ref_pedido })} />
            <CampoDinheiro rotulo="Valor total da nota" obrigatorio valor={v.valor_nf} erro={erros.valor}
              aoMudar={(x) => { setValorInvalido(x === null); mudar({ valor_nf: x ?? "" }); }} />
            <CampoNumero rotulo="Parcelas" valor={qtd} maximo={3} erro={erros.quantidade} dica="1 = à vista. Até 120." aoMudar={setQtd} />
            <CampoData rotulo="Primeiro vencimento" obrigatorio sugerirHoje valor={v.primeiro_vencimento} erro={erros.data}
              aoMudar={(x) => { setDataInvalida(x === null); mudar({ primeiro_vencimento: x ?? "" }); }} />
            <CampoSelecao rotulo="Repetir a cada" valor={String(v.intervalo)} opcoes={INTERVALOS} desabilitado={quantidade <= 1}
              dica={quantidade <= 1 ? "Com 1 parcela não há repetição." : undefined} aoMudar={(x) => mudar({ intervalo: Number(x) })} />
            <CampoTexto rotulo="Primeiro boleto" valor={v.primeiro_boleto} dica="364-6 continua 364-7, 364-8… Outro texto (PIX) se repete."
              aoMudar={(primeiro_boleto) => mudar({ primeiro_boleto })} />
            <div className="campo campo-largo">
              {!alterarPct ? (
                <span className="comissoes-linha-acoes">
                  <span>Comissão de {pct(pctValido || v.percentual)}</span>
                  <Button variant="soft" size="sm" onClick={() => setAlterarPct(true)}>Alterar</Button>
                </span>
              ) : (
                <>
                  <CampoTexto rotulo="Comissão (%)" valor={v.percentual.replace(".", ",")} erro={erros.pct} aoMudar={(percentual) => mudar({ percentual })} />
                  <CampoCaixa rotulo="Usar nas próximas vendas" marcado={usarNasProximas} aoMudar={setUsarNasProximas}
                    dica="Vendas já lançadas mantêm o percentual de quando foram lançadas." />
                </>
              )}
            </div>
          </Formulario>
        </div>

        {nfRepetida && (
          <Alert tone="warning" title={`A NF ${v.nota_fiscal.trim()} já tem ${plural(nfRepetida.parcelas.length, "parcela lançada", "parcelas lançadas")} para ${nfRepetida.clientes.join(", ")}. Lançar de novo?`}>
            <Button variant="soft" size="sm" onClick={() => { const nf = v.nota_fiscal.trim(); sair(() => aoVerParcelas(nf)); }}>Ver parcelas</Button>
          </Alert>
        )}

        <h3 className="comissoes-grupo">Parcelas que serão criadas</h3>
        {!previa ? (
          <p className="ink-muted">Preencha o valor, o número de parcelas e o primeiro vencimento para ver as parcelas.</p>
        ) : (
          <>
            <div className="comissoes-previa">
              <table className="tabela" aria-label="Parcelas que serão criadas">
                <thead>
                  <tr><th scope="col">Parcela</th><th scope="col">Boleto</th><th scope="col">Vencimento</th><th scope="col" className="alinhar-fim">Valor</th><th scope="col" className="alinhar-fim">Comissão</th></tr>
                </thead>
                <tbody>
                  {previa.map((g) => (
                    <tr key={g.parcela + g.vencimento}>
                      <td>{rotuloParcela(g.parcela)}</td><td>{g.numero_boleto}</td><td>{isoParaBr(g.vencimento)}</td>
                      <td className="alinhar-fim">{reais(g.valor_parcela)}</td><td className="alinhar-fim">{reais(g.comissao)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <p>
              Soma das parcelas: {reais(soma)} {numero(soma) === numero(v.valor_nf) && "= valor da nota"}
              {previa.length > 1 && <span className="ink-muted"> · a última parcela leva os centavos que sobram</span>}
            </p>
          </>
        )}
        {erro !== null && <MensagemErro erro={erro} preservado="O que você digitou continua aqui." />}
      </Dialogo>
      <Confirmar aberto={!!descartar} titulo="Descartar o que foi digitado?" perigo="Descartar alterações"
        aoConfirmar={() => { const f = descartar; setDescartar(null); f?.(); }} aoVoltar={() => setDescartar(null)}>
        <p>O que você digitou ainda não foi salvo e vai se perder.</p>
      </Confirmar>
    </>
  );
}
