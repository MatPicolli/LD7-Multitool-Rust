// Importar PDFs (spec 6.2 'Importar PDFs'): lê a pasta, mostra o que foi lido para conferir e grava tudo de uma vez.
import { useEffect, useRef, useState } from "react";
import { Button, ProgressBar } from "../../relevo";
import {
  BarraAcoes, EstadoVazio, MensagemErro, Situacao, brParaIso, escolherPasta, isoParaBr, lerDinheiro, mostrarNaPasta, numero, pastaExiste, plural, useAtalhos,
} from "../../comum";
import { boletos, nomeArquivo, type Candidato, type Pastas } from "./tipos";

interface Item extends Candidato {
  marcado: boolean;
  /** Texto digitado nas colunas de valor e vencimento (validado ao importar). */
  valorTexto: string;
  vencTexto: string;
}

export interface Resultado {
  ids: number[];
  com_nota: number;
  conferir: number;
}

const FALTA: Record<string, string> = { nome: "cliente", valor: "valor", vencimento: "vencimento" };

function item(c: Candidato): Item {
  // Leitura incompleta ou possível duplicata vêm desmarcadas (spec 6.2 passos 3 e 4).
  return { ...c, marcado: !c.nao_lidos && !c.duplicata, valorTexto: c.valor ? numero(c.valor) : "", vencTexto: isoParaBr(c.validade) };
}

export default function Importar({ ativo, reimportar, iniciais, aoVoltar, aoImportado, aoEscolherPasta }: {
  ativo: boolean;
  reimportar: boolean;
  /** Candidatos já lidos (PDF com várias parcelas escolhido em 'Lançar boleto'). */
  iniciais: Candidato[] | null;
  aoVoltar: () => void;
  aoImportado: (r: Resultado, itens: number) => void;
  /** Abre Ajustes › Boletos para escolher entre as duas pastas antigas (regra 14). */
  aoEscolherPasta: () => void;
}) {
  const [pastas, setPastas] = useState<Pastas | null>(null);
  const [fase, setFase] = useState<"pasta" | "sem-pasta" | "conflito" | "pasta-sumiu" | "lendo" | "nada" | "conferir">(iniciais ? "conferir" : "pasta");
  const [itens, setItens] = useState<Item[]>(iniciais?.map(item) ?? []);
  const [lidos, setLidos] = useState({ feitos: 0, total: 0, arquivos: 0, jaImportados: 0 });
  const [erro, setErro] = useState<unknown>(null);
  const [gravando, setGravando] = useState(false);
  const parar = useRef(false);

  async function comecar() {
    setErro(null);
    try {
      const p = await boletos<Pastas>("pastas");
      setPastas(p);
      if (p.conflito) return setFase("conflito");
      if (!p.boletos) return setFase("sem-pasta");
      const a = await boletos<{ pasta: string; arquivos: string[]; ja_importados: number }>("arquivos", { reimportar });
      if (!a.arquivos.length && !(await pastaOk(p.boletos))) return setFase("pasta-sumiu");
      setLidos({ feitos: 0, total: a.arquivos.length, arquivos: 0, jaImportados: a.ja_importados });
      if (!a.arquivos.length) return setFase("nada");
      setFase("lendo");
      parar.current = false;
      const novos: Item[] = [];
      let arquivos = 0;
      // Um PDF por vez: dá para mostrar o progresso e parar no meio.
      for (const [i, caminho] of a.arquivos.entries()) {
        if (parar.current) break;
        const c = await boletos<Candidato[]>("ler_pdf", { caminho, faltando: reimportar });
        if (c.length) arquivos++;
        novos.push(...c.map(item));
        setLidos((l) => ({ ...l, feitos: i + 1 }));
      }
      setItens(novos);
      setLidos((l) => ({ ...l, arquivos }));
      setFase(novos.length ? "conferir" : "nada");
    } catch (e) {
      setErro(e);
    }
  }

  const pastaOk = (p: string) => pastaExiste(p).catch(() => false);

  useEffect(() => {
    if (!iniciais) comecar();
  }, []);
  // A tela fica montada: ao voltar de Ajustes com a pasta escolhida, confere de novo (regra 14).
  useEffect(() => { if (ativo && fase === "conflito") comecar(); }, [ativo]);

  async function escolher() {
    const p = await escolherPasta("De qual pasta vêm os PDFs dos boletos?", pastas?.boletos);
    if (!p) return;
    try {
      await boletos("salvar_pastas", { boletos: p, notas: null });
      comecar();
    } catch (e) {
      setErro(e);
    }
  }

  const mudar = (i: number, m: Partial<Item>, lido?: string) =>
    setItens((l) => l.map((x, j) => (j === i ? { ...x, ...m, nao_lidos: lido ? x.nao_lidos.split(",").filter((c) => c && c !== lido).join(",") : x.nao_lidos } : x)));

  const marcados = itens.filter((x) => x.marcado);
  const invalido = (x: Item) => !x.nome.trim() || (x.valorTexto.trim() !== "" && lerDinheiro(x.valorTexto) === null) || (x.vencTexto.trim() !== "" && !brParaIso(x.vencTexto));

  async function importar() {
    const ruim = marcados.find(invalido);
    if (ruim) return setErro(`Confira o boleto de ${nomeArquivo(ruim.caminho_arquivo)}: cliente, valor (ex.: 1.325,41) e vencimento (dd/mm/aaaa). Nada foi importado.`);
    setGravando(true);
    setErro(null);
    try {
      const candidatos = marcados.map(({ marcado: _m, valorTexto, vencTexto, ...c }) => {
        const valor = lerDinheiro(valorTexto) ?? "";
        const validade = brParaIso(vencTexto) ?? "";
        // Campo apagado na conferência volta a ser 'não lido': senão entraria vencendo hoje sem aviso (regra 11).
        const nl = new Set(c.nao_lidos.split(",").filter(Boolean));
        if (!valor) nl.add("valor");
        if (!validade) nl.add("vencimento");
        return { ...c, valor, validade, nao_lidos: [...nl].join(",") };
      });
      const r = await boletos<Resultado>("importar", { candidatos });
      aoImportado(r, marcados.length);
    } catch (e) {
      setErro(e);
    } finally {
      setGravando(false);
    }
  }

  useAtalhos(ativo && fase === "conferir", { "Ctrl+Enter": () => { if (marcados.length && !gravando) importar(); } });

  const titulo = reimportar ? "Reimportar páginas que faltam" : "Importar PDFs";
  const topo = (
    <div className="boletos-importar-topo">
      <h2 className="boletos-importar-titulo">{titulo}</h2>
      {pastas?.boletos && (
        <p className="ink-muted">
          Pasta: <span title={pastas.boletos}>{nomeArquivo(pastas.boletos) || pastas.boletos}</span>{" "}
          <Button variant="soft" size="sm" onClick={escolher}>Trocar</Button>
        </p>
      )}
      <Button variant="soft" size="sm" onClick={() => { parar.current = true; aoVoltar(); }}>Voltar à lista</Button>
    </div>
  );

  if (fase === "sem-pasta")
    return <>{topo}<EstadoVazio caso="configurar" titulo="De qual pasta vêm os PDFs dos boletos?" texto="É a mesma pasta usada em Enviar notas para mandar o boleto."
      acoes={<Button variant="primary" size="sm" onClick={escolher}>Escolher pasta</Button>} />{erro !== null && <MensagemErro erro={erro} />}</>;
  if (fase === "conflito")
    return <>{topo}<EstadoVazio caso="configurar" titulo="Há duas pastas de boletos da versão anterior. Escolha qual usar."
      texto={`Agora é uma pasta só, para enviar e para importar. Importação: ${pastas?.conflito?.[0]}. Enviar notas: ${pastas?.conflito?.[1]}.`}
      acoes={<Button variant="primary" size="sm" onClick={aoEscolherPasta}>Escolher pasta</Button>} /></>;
  if (fase === "pasta-sumiu")
    return <>{topo}<EstadoVazio caso="fora-do-ar" titulo={`A pasta ${pastas?.boletos} não foi encontrada.`} texto="Pode ter sido renomeada ou estar num disco desconectado."
      acoes={<><Button variant="soft" size="sm" onClick={escolher}>Escolher outra pasta</Button><Button variant="soft" size="sm" onClick={comecar}>Tentar de novo</Button></>} /></>;
  if (fase === "nada")
    return <>{topo}<EstadoVazio caso="em-dia"
      titulo={reimportar ? "Nenhuma página faltando nos PDFs já importados." : `Nenhum PDF novo em ${nomeArquivo(pastas?.boletos ?? "")}.`}
      texto={reimportar ? undefined : `${lidos.jaImportados === 1 ? "O PDF dessa pasta já foi importado" : `Os ${lidos.jaImportados} PDFs dessa pasta já foram importados`}.`}
      acoes={<>
        <Button variant="soft" size="sm" onClick={escolher}>Trocar pasta</Button>
        {pastas?.boletos && <Button variant="soft" size="sm" title={pastas.boletos} onClick={() => mostrarNaPasta(pastas.boletos).catch(setErro)}>Abrir pasta</Button>}
      </>} /></>;
  if (fase === "pasta" || fase === "lendo")
    return (
      <>
        {topo}
        {erro !== null ? <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={comecar}>Tentar de novo</Button>} /> : (
          <div className="boletos-progresso" aria-live="polite">
            <p>{lidos.total ? `Lendo ${lidos.feitos} de ${plural(lidos.total, "PDF", "PDFs")}` : "Procurando PDFs na pasta…"}</p>
            {lidos.total > 0 && <ProgressBar value={lidos.feitos} max={lidos.total} label="Leitura dos PDFs" />}
            <Button variant="soft" size="sm" onClick={() => (parar.current = true)}>Parar</Button>
          </div>
        )}
      </>
    );

  return (
    <>
      {topo}
      <p aria-live="polite">
        {iniciais
          ? `${plural(itens.length, "boleto", "boletos")} neste PDF. Confira e corrija o que faltar antes de importar.`
          : `${plural(lidos.arquivos, "PDF novo", "PDFs novos")} com ${plural(itens.length, "boleto", "boletos")}. Confira e corrija o que faltar antes de importar.`}
        {lidos.feitos < lidos.total && ` A leitura parou em ${lidos.feitos} de ${lidos.total}.`}
      </p>
      <BarraAcoes
        destaque={{ rotulo: `Importar ${plural(marcados.length, "boleto", "boletos")}`, aoClicar: importar, atalho: "Ctrl+Enter",
          indisponivel: gravando ? "Gravando…" : marcados.length ? undefined : "Marque os boletos que quer importar." }}
        acoes={[
          { rotulo: "Marcar todos", aoClicar: () => setItens((l) => l.map((x) => ({ ...x, marcado: true }))) },
          { rotulo: "Desmarcar todos", aoClicar: () => setItens((l) => l.map((x) => ({ ...x, marcado: false }))) },
        ]}
      />
      {erro !== null && <MensagemErro erro={erro} preservado="Nada foi importado. O que você corrigiu continua aqui." />}
      <div className="tabela-caixa">
        <table className="tabela boletos-tabela-importar" aria-label="Boletos lidos dos PDFs">
          <colgroup>
            <col style={{ width: "3rem" }} /><col /><col style={{ width: "9rem" }} /><col style={{ width: "8.5rem" }} />
            <col style={{ width: "8rem" }} /><col style={{ width: "6rem" }} /><col style={{ width: "5.5rem" }} /><col style={{ width: "12rem" }} /><col style={{ width: "14rem" }} />
          </colgroup>
          <thead>
            <tr>
              <th scope="col" className="tabela-marca"><span className="boletos-oculto">Importar</span></th>
              <th scope="col">Cliente</th><th scope="col" className="alinhar-fim">Valor</th><th scope="col">Vencimento</th>
              <th scope="col">Nosso número</th><th scope="col">Nota</th><th scope="col">Parcela</th><th scope="col">Arquivo</th><th scope="col">Leitura</th>
            </tr>
          </thead>
          <tbody>
            {itens.map((x, i) => {
              const nome = `boleto ${i + 1} (${nomeArquivo(x.caminho_arquivo)})`;
              const falta = x.nao_lidos.split(",").filter(Boolean).map((c) => FALTA[c]);
              return (
                <tr key={`${x.caminho_arquivo}-${x.pagina}-${i}`} className={"tabela-linha" + (x.marcado ? "" : " boletos-desmarcada")}>
                  <td className="tabela-marca">
                    <input type="checkbox" aria-label={`Importar ${nome}`} checked={x.marcado} onChange={(e) => mudar(i, { marcado: e.target.checked })} />
                  </td>
                  <td><input className="boletos-celula" aria-label={`Cliente do ${nome}`} value={x.nome} onChange={(e) => mudar(i, { nome: e.target.value }, "nome")} /></td>
                  <td><input className="boletos-celula alinhar-fim" inputMode="decimal" aria-label={`Valor do ${nome}`} value={x.valorTexto}
                    onChange={(e) => mudar(i, { valorTexto: e.target.value }, "valor")} /></td>
                  <td><input className="boletos-celula" inputMode="numeric" placeholder="dd/mm/aaaa" aria-label={`Vencimento do ${nome}`} value={x.vencTexto}
                    onChange={(e) => mudar(i, { vencTexto: e.target.value }, "vencimento")} /></td>
                  <td><input className="boletos-celula" aria-label={`Nosso número do ${nome}`} value={x.nosso_numero} onChange={(e) => mudar(i, { nosso_numero: e.target.value })} /></td>
                  <td><input className="boletos-celula" aria-label={`Nota do ${nome}`} value={x.nfe_referente} onChange={(e) => mudar(i, { nfe_referente: e.target.value })} /></td>
                  <td>{x.parcela}</td>
                  <td title={x.caminho_arquivo}>{nomeArquivo(x.caminho_arquivo)}</td>
                  <td>
                    {x.duplicata ? <Situacao tom="aviso">{x.duplicata}</Situacao>
                      : falta.length ? <Situacao tom="aviso">Falta: {falta.join(", ")}</Situacao>
                      : <Situacao tom="sucesso">Pronto</Situacao>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </>
  );
}
