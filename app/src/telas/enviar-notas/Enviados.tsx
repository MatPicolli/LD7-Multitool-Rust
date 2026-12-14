// Aba 'Enviados' (6.1): histórico com pesquisa e filtros, inclui os envios dos Boletos e as falhas.
import { useEffect, useState } from "react";
import { Button } from "../../relevo";
import {
  CampoData, CampoSelecao, EstadoVazio, ListaDados, Menu, PainelDetalhe, Pesquisa, Realce, Situacao, Tabela, plural, useAvisos, type Acao, type Chave, type Coluna,
} from "../../comum";
import { en, type Envio } from "./tipos";

const VEIO_DE: Record<string, string> = { notas: "Notas", boletos: "Boletos" };
const PASSO = 100;

export default function Enviados({ ativo, situacaoPedida, pedido, aoReenviar, atualizarInicio }: {
  ativo: boolean;
  /** "falhou" quando o Início pede as falhas. */
  situacaoPedida: string;
  pedido: number;
  aoReenviar: (e: Envio) => void;
  atualizarInicio: () => void;
}) {
  const { avisar, avisarErro } = useAvisos();
  const [termo, setTermo] = useState("");
  const [de, setDe] = useState("");
  const [ate, setAte] = useState("");
  const [origem, setOrigem] = useState("");
  const [situacao, setSituacao] = useState(situacaoPedida);
  const [limite, setLimite] = useState(PASSO);
  const [dados, setDados] = useState<{ itens: Envio[]; total: number } | null>(null);
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);

  useEffect(() => setSituacao(situacaoPedida), [situacaoPedida, pedido]);
  const ler = () => en<{ itens: Envio[]; total: number }>("enviados", { filtro: { termo, de, ate, origem, situacao, limite } }).then(setDados).catch(avisarErro);
  useEffect(() => { ler(); }, [termo, de, ate, origem, situacao, limite, ativo]);

  const filtrando = !!(termo || de || ate || origem || situacao);
  const limpar = () => { setTermo(""); setDe(""); setAte(""); setOrigem(""); setSituacao(""); };
  const atual = dados?.itens.find((e) => sel.has(e.chave)) ?? null;

  const semDados = (e: Envio) => (e.contato_id && e.arquivos.length ? undefined : "Este registro não guardou o contato e os arquivos. Envie pelo contato na aba Contatos.");
  const acoes = (e: Envio | null): Acao[] => (e ? [
    { rotulo: e.falhou ? "Tentar de novo" : "Enviar de novo", aoClicar: () => aoReenviar(e), indisponivel: semDados(e) },
    ...(e.falhou ? [{
      rotulo: "Dispensar falha", aoClicar: () => en("dispensar_falha", { id: e.id }).then(() => { ler(); atualizarInicio(); avisar("Falha dispensada. Ela sai da lista e do Início."); }).catch(avisarErro),
    }] : []),
  ] : []);

  const colunas: Coluna<Envio>[] = [
    { id: "quando", titulo: "Data", largura: "9.5rem", celula: (e) => e.quando },
    { id: "contato", titulo: "Contato", celula: (e) => (e.contato ? <Realce texto={e.contato} consulta={termo} /> : <span className="ink-muted">—</span>) },
    { id: "para", titulo: "Para", celula: (e) => <span title={e.para}><Realce texto={e.para} consulta={termo} /></span> },
    { id: "assunto", titulo: "Assunto", celula: (e) => <span title={e.assunto}>{e.assunto}</span> },
    { id: "anexos", titulo: "Anexos", celula: (e) => (e.nomes.length ? <span title={e.nomes.join("\n")}><Realce texto={e.nomes.join(", ")} consulta={termo} /></span> : plural(e.anexos, "anexo", "anexos")) },
    { id: "origem", titulo: "Veio de", largura: "6.5rem", celula: (e) => VEIO_DE[e.origem] ?? "—" },
    { id: "situacao", titulo: "Situação", largura: "8rem", celula: (e) => (e.falhou ? <Situacao tom="perigo">Falhou</Situacao> : <Situacao tom="sucesso">Enviado</Situacao>) },
  ];

  return (
    <>
      <div className="en-filtros">
        <Pesquisa valor={termo} aoMudar={setTermo} ativo={ativo} rotulo="Pesquisar por contato, e-mail ou arquivo" />
        <CampoData rotulo="De" valor={de} aoMudar={(v) => v !== null && setDe(v)} />
        <CampoData rotulo="Até" valor={ate} aoMudar={(v) => v !== null && setAte(v)} />
        <CampoSelecao rotulo="Veio de" valor={origem} aoMudar={setOrigem} vazio="Todos" opcoes={[{ valor: "notas", rotulo: "Notas" }, { valor: "boletos", rotulo: "Boletos" }]} />
        <CampoSelecao rotulo="Situação" valor={situacao} aoMudar={setSituacao} vazio="Todas" opcoes={[{ valor: "falhou", rotulo: "Só as que falharam" }]} />
        {filtrando && <Button variant="soft" size="sm" onClick={limpar}>Limpar filtros</Button>}
      </div>
      {dados && (
        <div className="area-lista">
          <div>
            <Tabela rotulo="E-mails enviados" colunas={colunas} linhas={dados.itens} chave={(e) => e.chave} selecionadas={sel} aoSelecionar={setSel}
              aoAtivar={(e) => !semDados(e) && aoReenviar(e)} aoMenu={(_, pos) => setMenu(pos)}
              destaque={(e) => (e.falhou ? "perigo" : undefined)}
              vazio={filtrando
                ? <EstadoVazio caso="filtro" titulo={termo ? `Nenhum envio para "${termo}".` : "Nenhum envio com estes filtros."} acoes={<Button variant="soft" size="sm" onClick={limpar}>Limpar filtros</Button>} />
                : <EstadoVazio caso="nunca" titulo="Nenhum e-mail enviado ainda." texto="Os envios daqui e do módulo Boletos aparecem aqui." />} />
            {dados.itens.length < dados.total && (
              <div className="en-linha en-mais">
                <span className="ink-muted">Mostrando {dados.itens.length} de {dados.total}.</span>
                <Button variant="soft" size="sm" onClick={() => setLimite((l) => l + PASSO)}>Carregar mais</Button>
              </div>
            )}
          </div>
          {atual && (
            <PainelDetalhe titulo={atual.assunto || "(sem assunto)"} subtitulo={atual.quando}
              acoes={acoes(atual).map((a) => <Button key={a.rotulo} variant="soft" size="sm" disabled={!!a.indisponivel} title={a.indisponivel} onClick={a.aoClicar}>{a.rotulo}</Button>)}>
              <ListaDados itens={[
                ["Situação", atual.falhou ? <Situacao tom="perigo">Falhou</Situacao> : <Situacao tom="sucesso">Enviado</Situacao>],
                ...(atual.falhou ? [["Motivo", atual.erro] as [string, string]] : []),
                ["Contato", atual.contato || "Não registrado"],
                ["Para", atual.para],
                ["Anexos", atual.nomes.length ? <ul className="en-lista-simples">{atual.nomes.map((n) => <li key={n}>{n}</li>)}</ul> : plural(atual.anexos, "anexo", "anexos")],
                ["Veio de", VEIO_DE[atual.origem] ?? ""],
              ]} />
              {semDados(atual) && <p className="campo-dica">{semDados(atual)}</p>}
            </PainelDetalhe>
          )}
        </div>
      )}
      {menu && atual && <Menu acoes={acoes(atual)} posicao={menu} aoFechar={() => setMenu(null)} />}
    </>
  );
}
