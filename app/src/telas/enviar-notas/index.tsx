// Enviar notas (6.1): contatos com a situação da última nota, painel de envio, cadastro e 'Enviados'.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Tabs } from "../../relevo";
import {
  BarraAcoes, Cabecalho, Confirmar, Dialogo, EstadoVazio, ListaDados, Menu, MensagemErro, PainelDetalhe, Pesquisa, Realce, Situacao, Tabela,
  abrirArquivo, escolherPasta, excluirParaLixeira, isoParaBr, lerAjustes, plural, restaurarDaLixeira, salvarAjuste, useAtalhos, useAvisos,
  type Acao, type Chave, type Coluna, type PropsTela,
} from "../../comum";
import ContaEnvio from "./Conta";
import ContatoForm, { type Inicial } from "./ContatoForm";
import Enviados from "./Enviados";
import PainelEnvio from "./PainelEnvio";
import { diaMes, en, juntar, type Conta, type Detalhe, type Envio, type Linha, type Lista, type PastaArquivos, type Rascunho, type SituacaoPasta } from "./tipos";
import "./enviar-notas.css";

type Painel =
  | { modo: "nenhum" }
  | { modo: "detalhe"; id: number }
  | { modo: "envio"; id: number; rascunho?: Rascunho; n: number }
  | { modo: "novo"; inicial: Inicial; n: number };

interface SemContato {
  codigo: string;
  notas: number;
  boletos: number;
}

const VAZIO: Inicial = { codigo: "", nome: "", emails: [] };

export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [aba, setAba] = useState<"contatos" | "enviados">("contatos");
  const [lista, setLista] = useState<Lista | null>(null);
  const [erroLista, setErroLista] = useState<unknown>(null);
  const [conta, setConta] = useState<Conta | null>(null);
  const [pulado, setPulado] = useState(true);
  const [busca, setBusca] = useState("");
  const [ordem, setOrdem] = useState<number[] | null>(null);
  const [so, setSo] = useState<"nao-enviadas" | "repetidos" | null>(null);
  const [sel, setSel] = useState<Set<Chave>>(new Set());
  const [painel, setPainel] = useState<Painel>({ modo: "nenhum" });
  const [versao, setVersao] = useState(0);
  const sujo = useRef(false);
  const [pendente, setPendente] = useState<(() => void) | null>(null);
  const [configurar, setConfigurar] = useState(false);
  const [semContato, setSemContato] = useState<SemContato[] | null>(null);
  const [verSemContato, setVerSemContato] = useState(false);
  const [excluir, setExcluir] = useState<Detalhe | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; linha: Linha } | null>(null);
  const [ajuda, setAjuda] = useState(false);
  const [situacaoEnviados, setSituacaoEnviados] = useState("");

  const carregar = () =>
    Promise.all([en<Lista>("listar"), en<Conta>("conta"), lerAjustes(["enviar_notas_comecar_pulado"])])
      .then(([l, c, a]) => { setLista(l); setConta(c); setPulado(a.enviar_notas_comecar_pulado === "1"); setErroLista(null); })
      .catch(setErroLista);
  // Relê ao voltar para a tela: Boletos e Ajustes mudam contatos, conta e pastas.
  useEffect(() => { if (ativo) carregar(); }, [ativo]);
  useEffect(() => {
    if (lista && !lista.contatos.length) en<SemContato[]>("sem_contato").then(setSemContato).catch(() => {});
  }, [lista]);

  // A pesquisa só ordena e filtra; nunca seleciona sozinha (5.7).
  const pesquisa = useRef(0);
  useEffect(() => {
    const n = ++pesquisa.current;
    if (!busca.trim()) return setOrdem(null);
    en<number[]>("pesquisar", { termo: busca }).then((r) => n === pesquisa.current && setOrdem(r)).catch(avisarErro);
  }, [busca, lista]);

  // P7: trocar de contato com algo não salvo pergunta antes.
  const guardar = (f: () => void) => (sujo.current ? setPendente(() => f) : f());
  const aoSujo = (s: boolean) => { sujo.current = s; };
  const cadastrar = (inicial: Inicial = VAZIO) => guardar(() => { setAba("contatos"); setSel(new Set()); setPainel({ modo: "novo", inicial, n: Date.now() }); });
  const abrirEnvio = (id: number, rascunho?: Rascunho) => guardar(() => { setAba("contatos"); setSel(new Set([id])); setPainel({ modo: "envio", id, rascunho, n: Date.now() }); });
  const mostrar = (id: number) => guardar(() => { setSel(new Set([id])); setPainel({ modo: "detalhe", id }); });
  const abrirSemContato = () => en<SemContato[]>("sem_contato").then((l) => { setSemContato(l); setVerSemContato(true); }).catch(avisarErro);

  useEffect(() => {
    if (filtro === "cadastrar") cadastrar();
    else if (filtro === "nao-enviadas" || filtro === "repetidos") { setAba("contatos"); setBusca(""); setSo(filtro); }
    else if (filtro === "sem-contato") { setAba("contatos"); abrirSemContato(); }
    else if (filtro === "falhas") { setSituacaoEnviados("falhou"); setAba("enviados"); }
    else if (filtro === "enviados") { setSituacaoEnviados(""); setAba("enviados"); }
  }, [filtro, pedido]);

  const pedirExclusao = (id: number) => en<Detalhe>("contato", { id }).then(setExcluir).catch(avisarErro);
  const confirmarExclusao = async () => {
    if (!excluir) return;
    const { id, nome } = excluir;
    setExcluir(null);
    try {
      await excluirParaLixeira("cadastros_email", [id]);
      sujo.current = false;
      setSel(new Set());
      setPainel({ modo: "nenhum" });
      await carregar();
      atualizarInicio();
      avisar(`Contato ${nome} foi para a Lixeira.`, { desfazer: () => restaurarDaLixeira("cadastros_email", [id]).then(carregar).then(atualizarInicio) });
    } catch (e) {
      avisarErro(e);
    }
  };

  const reenviar = (e: Envio) => {
    if (!lista?.contatos.some((c) => c.id === e.contato_id)) return avisarErro("O contato deste envio não está mais cadastrado. Restaure-o na Lixeira (Ajustes) ou envie por outro contato.");
    abrirEnvio(e.contato_id, { para: e.para.split(/;\s*/), assunto: e.assunto, corpo: e.corpo, anexos: e.arquivos, falha_id: e.falhou ? e.id : undefined });
  };

  useAtalhos(ativo, { "Ctrl+N": () => cadastrar(), F5: () => { carregar(); setVersao((v) => v + 1); }, F1: () => setAjuda(true) });

  const contatos = lista?.contatos ?? [];
  const porId = new Map(contatos.map((c) => [c.id, c]));
  let visiveis = ordem ? ordem.map((id) => porId.get(id)).filter((c): c is Linha => !!c) : contatos;
  if (so === "nao-enviadas") visiveis = visiveis.filter((c) => c.nao_enviada);
  if (so === "repetidos") visiveis = visiveis.filter((c) => c.repetido).sort((a, b) => a.codigo.trim().localeCompare(b.codigo.trim()));
  const selecionado = contatos.find((c) => sel.has(c.id)) ?? null;
  const foraDaVista = selecionado && !visiveis.includes(selecionado) ? 1 : 0;
  const limpar = () => { setBusca(""); setSo(null); };

  const acoesContato = (c: Linha | null): Acao[] => [
    { rotulo: "Enviar nota", aoClicar: () => c && abrirEnvio(c.id), indisponivel: c ? undefined : "Escolha um contato na lista", atalho: "Enter" },
    { rotulo: "Editar", aoClicar: () => c && mostrar(c.id), indisponivel: c ? undefined : "Escolha um contato na lista" },
    { rotulo: "Excluir contato", aoClicar: () => c && pedirExclusao(c.id), indisponivel: c ? undefined : "Escolha um contato na lista", perigo: true, atalho: "Delete" },
  ];

  const colunas: Coluna<Linha>[] = [
    { id: "nome", titulo: "Contato", celula: (c) => <Realce texto={c.nome} consulta={busca} /> },
    { id: "codigo", titulo: "Código", largura: "11rem", celula: (c) => (
      <span className="en-linha"><Realce texto={c.codigo} consulta={busca} />{c.repetido && <Situacao tom="aviso">Repetido</Situacao>}</span>
    ) },
    { id: "nota", titulo: "Última nota", largura: "16rem", celula: (c) => situacaoNota(c, lista?.situacao_notas ?? "ok") },
  ];

  const vazio = !contatos.length ? (
    <EstadoVazio caso="nunca" titulo="Nenhum contato cadastrado ainda."
      texto={`Cadastre o primeiro para enviar notas por e-mail.${semContato?.length ? ` Encontramos PDFs de ${plural(semContato.length, "código", "códigos")} nas pastas.` : ""}`}
      acoes={<>
        <Button variant="soft" size="sm" icon="plus" onClick={() => cadastrar()}>Cadastrar contato</Button>
        {!!semContato?.length && <Button variant="soft" size="sm" onClick={abrirSemContato}>Cadastrar a partir deles</Button>}
      </>} />
  ) : busca.trim() ? (
    <EstadoVazio caso="filtro" titulo={`Nenhum contato com "${busca.trim()}".`}
      acoes={<>
        <Button variant="soft" size="sm" onClick={limpar}>Limpar filtros</Button>
        <Button variant="soft" size="sm" onClick={() => cadastrar(/^\d+$/.test(busca.trim()) ? { ...VAZIO, codigo: busca.trim() } : { ...VAZIO, nome: busca.trim() })}>{`Cadastrar "${busca.trim()}"`}</Button>
      </>} />
  ) : (
    <EstadoVazio caso="em-dia" titulo={so === "repetidos" ? "Nenhum código repetido." : "Nenhuma nota esperando envio."}
      acoes={<Button variant="soft" size="sm" onClick={limpar}>Limpar filtros</Button>} />
  );

  const falta = (feito: boolean) => (feito ? <Situacao tom="sucesso">Feito</Situacao> : <Situacao tom="aviso">Falta</Situacao>);
  const mostrarComecar = !pulado && lista && conta && (!conta.configurada || lista.situacao_notas === "nao-escolhida" || !contatos.length);

  return (
    <div>
      <Cabecalho modulo="enviar-notas" abrir={abrir}>
        <Button variant="soft" size="sm" icon="info" aria-keyshortcuts="F1" onClick={() => setAjuda(true)}>Atalhos</Button>
      </Cabecalho>
      <Tabs aria-label="Partes do módulo" className="en-abas" value={aba}
        items={[{ value: "contatos", label: "Contatos" }, { value: "enviados", label: "Enviados" }]}
        onChange={(v) => { setSituacaoEnviados(""); setAba(v as typeof aba); }} />

      {aba === "enviados" ? (
        <Enviados ativo={ativo} situacaoPedida={situacaoEnviados} pedido={pedido} aoReenviar={reenviar} atualizarInicio={atualizarInicio} />
      ) : (
        <>
          {mostrarComecar && (
            <Card title="Para começar" subtitle="Três passos para enviar a primeira nota. Dá para pular e voltar depois."
              actions={<Button variant="soft" size="sm" onClick={() => salvarAjuste("enviar_notas_comecar_pulado", "1").then(() => setPulado(true)).catch(avisarErro)}>Pular</Button>}>
              <ul className="passos">
                <li className="passo">{falta(conta.configurada)}<span>Conta de envio (e-mail e senha)</span>
                  <span className="passo-acoes"><Button variant="soft" size="sm" onClick={() => setConfigurar(true)}>Configurar envio</Button></span></li>
                <li className="passo">{falta(lista.situacao_notas !== "nao-escolhida")}<span>Pastas das notas e dos boletos</span>
                  <span className="passo-acoes"><Button variant="soft" size="sm" onClick={() => abrir("ajustes", "enviar-notas")}>Escolher pastas</Button></span></li>
                <li className="passo">{falta(contatos.length > 0)}<span>Primeiro contato</span>
                  <span className="passo-acoes"><Button variant="soft" size="sm" onClick={() => cadastrar()}>Cadastrar contato</Button></span></li>
              </ul>
            </Card>
          )}
          {lista?.situacao_notas === "nao-escolhida" && contatos.length > 0 && (
            <Alert tone="warning" title="A pasta das notas ainda não foi escolhida.">
              <Button variant="soft" size="sm" onClick={async () => {
                const p = await escolherPasta("Pasta das notas fiscais");
                if (p) en("salvar_pasta", { qual: "notas", caminho: p }).then(carregar).then(atualizarInicio).catch(avisarErro);
              }}>Escolher pasta</Button>
            </Alert>
          )}
          {lista?.situacao_notas === "fora-do-ar" && (
            <Alert tone="danger" title="A pasta das notas não está acessível agora.">
              <p>Confira se o disco ou a rede está conectado.</p>
              <Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>
            </Alert>
          )}
          {erroLista != null && <MensagemErro erro={erroLista} acoes={<Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>} />}

          <div className="en-filtros">
            <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo && aba === "contatos"} rotulo="Pesquisar contato (nome, código ou e-mail)" />
            {so && (
              <span className="en-etiqueta">
                {so === "nao-enviadas" ? "Só notas não enviadas" : "Só códigos repetidos"}
                <button type="button" className="en-etiqueta-tirar" aria-label="Tirar este filtro" onClick={() => setSo(null)}>×</button>
              </span>
            )}
          </div>
          <p className="campo-dica en-dica-pesquisa">Acha por trecho do nome, código ou e-mail, e por letras em sequência: "kest" acha "KEISLI ART ESTOFADOS".</p>
          <BarraAcoes
            destaque={painel.modo === "envio" ? undefined : acoesContato(selecionado)[0]}
            acoes={[{ rotulo: "Cadastrar contato", icone: "plus", atalho: "Ctrl+N", aoClicar: () => cadastrar() }, { rotulo: "Atualizar", atalho: "F5", aoClicar: carregar }]}
            mais={[{ rotulo: "Códigos sem contato", aoClicar: abrirSemContato }, acoesContato(selecionado)[2]]}
            resumo={lista ? `${plural(visiveis.length, "contato", "contatos")}${visiveis.length !== contatos.length ? ` de ${contatos.length}` : ""}` : undefined}
            foraDaVista={foraDaVista} aoMostrarSelecionadas={limpar} />

          {lista && (
            <div className={"area-lista" + (painel.modo === "envio" ? " en-area-envio" : "")}>
              <Tabela rotulo="Contatos" colunas={colunas} linhas={visiveis} chave={(c) => c.id} selecionadas={sel} nomeLinha={(c) => c.nome}
                aoSelecionar={(s) => {
                  const id = [...s][0] as number | undefined;
                  if (id !== undefined && painel.modo !== "nenhum" && painel.modo !== "novo" && painel.id === id) return setSel(s);
                  if (id === undefined) return guardar(() => { setSel(s); setPainel({ modo: "nenhum" }); });
                  mostrar(id);
                }}
                aoAtivar={(c) => abrirEnvio(c.id)} aoExcluir={() => selecionado && pedirExclusao(selecionado.id)} aoMenu={(linha, pos) => setMenu({ ...pos, linha })}
                destaque={(c) => (c.nao_enviada ? "aviso" : undefined)} vazio={vazio} />
              {painel.modo === "novo" && (
                <PainelDetalhe titulo="Cadastrar contato" aoFechar={() => guardar(() => setPainel({ modo: "nenhum" }))}>
                  <ContatoForm key={painel.n} inicial={painel.inicial} aoSujo={aoSujo} aoAbrirOutro={mostrar} aoVoltar={() => setPainel({ modo: "nenhum" })}
                    aoSalvo={(id) => {
                      if (busca || so) { limpar(); avisar("Filtros limpos para mostrar o registro."); }
                      carregar().then(() => { setSel(new Set([id])); setPainel({ modo: "detalhe", id }); });
                      atualizarInicio();
                    }} />
                </PainelDetalhe>
              )}
              {painel.modo === "detalhe" && (
                <DetalheContato key={painel.id} id={painel.id} versao={versao} aoSujo={aoSujo} aoAbrirOutro={mostrar} abrir={abrir}
                  aoEnviar={() => abrirEnvio(painel.id)} aoExcluir={() => pedirExclusao(painel.id)}
                  aoSalvo={() => { carregar(); atualizarInicio(); }} />
              )}
              {painel.modo === "envio" && (
                <PainelEnvio key={painel.n} id={painel.id} rascunho={painel.rascunho} conta={conta} ativo={ativo && aba === "contatos" && !configurar}
                  aoConfigurar={() => setConfigurar(true)} aoEscolherPasta={() => abrir("ajustes", "enviar-notas")} aoEditar={() => mostrar(painel.id)} aoSujo={aoSujo}
                  aoVoltar={() => guardar(() => setPainel({ modo: "detalhe", id: painel.id }))}
                  aoEnviado={(frase) => {
                    setPainel({ modo: "detalhe", id: painel.id });
                    setVersao((v) => v + 1);
                    carregar();
                    atualizarInicio();
                    avisar(frase, { acoes: [{ rotulo: "Ver enviados", aoClicar: () => { setSituacaoEnviados(""); setAba("enviados"); } }] });
                  }} />
              )}
            </div>
          )}
        </>
      )}

      {/* A linha do clique-direito: se havia algo não salvo, a seleção não muda e o menu não pode agir sobre outro contato. */}
      {menu && <Menu acoes={acoesContato(menu.linha)} posicao={menu} aoFechar={() => setMenu(null)} />}

      <Dialogo aberto={configurar} titulo="Configurar envio" largo aoVoltar={() => setConfigurar(false)}>
        <ContaEnvio aoSalvo={(c) => { setConta(c); setConfigurar(false); atualizarInicio(); }} />
      </Dialogo>

      <Confirmar aberto={!!excluir} titulo={excluir ? `Excluir ${excluir.nome} (código ${excluir.codigo})?` : ""} perigo="Excluir contato"
        aoVoltar={() => setExcluir(null)} aoConfirmar={confirmarExclusao}>
        {excluir && (
          <p>
            {excluir.emails.length === 0 ? "Ele vai para a Lixeira e pode ser restaurado" : `Ele e ${excluir.emails.length === 1 ? "o e-mail" : `os ${excluir.emails.length} e-mails`} dele vão para a Lixeira e podem ser restaurados`} por 30 dias. O histórico de envios continua.
            {excluir.boletos_de.length > 0 && ` Ele também deixa de ser sugerido para os boletos de ${juntar(excluir.boletos_de)}.`}
          </p>
        )}
      </Confirmar>

      <Confirmar aberto={!!pendente} titulo="Descartar o que foi feito aqui?" perigo="Descartar alterações" aoVoltar={() => setPendente(null)}
        aoConfirmar={() => { sujo.current = false; const f = pendente; setPendente(null); f?.(); }}>
        <p>O contato ou o envio aberto tem mudanças que ainda não foram salvas nem enviadas. Elas vão se perder.</p>
      </Confirmar>

      <Dialogo aberto={verSemContato} titulo="Códigos com PDF e sem contato" largo aoVoltar={() => setVerSemContato(false)}>
        {!semContato?.length ? (
          <p>Todos os códigos das pastas já têm contato.</p>
        ) : (
          <>
            <p className="ink-muted">Códigos encontrados nos nomes dos PDFs ('Cliente-NNNN') das pastas das notas e dos boletos.</p>
            <ul className="en-sem-contato">
              {semContato.map((s) => (
                <li key={s.codigo} className="en-linha">
                  <span>Código {s.codigo} · {plural(s.notas, "nota", "notas")} e {plural(s.boletos, "boleto", "boletos")}</span>
                  <Button variant="soft" size="sm" aria-label={`Cadastrar o código ${s.codigo}`} onClick={() => { setVerSemContato(false); cadastrar({ ...VAZIO, codigo: s.codigo }); }}>Cadastrar</Button>
                </li>
              ))}
            </ul>
          </>
        )}
      </Dialogo>

      <Dialogo aberto={ajuda} titulo="Atalhos de Enviar notas" aoVoltar={() => setAjuda(false)}>
        <ListaDados itens={[
          ["Ctrl+F", "Pesquisar contato (Esc limpa)"],
          ["Setas e Enter", "Escolher o contato e abrir o envio"],
          ["Ctrl+Enter", "Enviar, com o painel de envio aberto"],
          ["Ctrl+N", "Cadastrar contato"],
          ["Ctrl+S ou F8", "Salvar o contato"],
          ["Esc", "Voltar"],
          ["Delete", "Excluir o contato escolhido"],
          ["Shift+F10", "Mais ações do contato"],
          ["F5", "Atualizar a lista e os arquivos"],
          ["Ctrl+Z", "Desfazer, enquanto o aviso estiver na tela"],
        ]} />
      </Dialogo>
    </div>
  );
}

function situacaoNota(c: Linha, pasta: SituacaoPasta) {
  if (pasta !== "ok") return <span className="ink-muted">—</span>;
  if (!c.nota) return <Situacao tom="neutro">Nenhuma nota</Situacao>;
  if (c.enviada_em) return <Situacao tom="sucesso">{`Enviada em ${diaMes(c.enviada_em)}`}</Situacao>;
  if (c.nao_enviada) return <Situacao tom="aviso">{`Nota de ${diaMes(c.nota.data)} · não enviada`}</Situacao>;
  return <Situacao tom="neutro">{`Nota de ${diaMes(c.nota.data)}`}</Situacao>;
}

/** Painel do contato escolhido: o que foi enviado, os arquivos achados e o formulário já aberto (6.1, Corrigir contato). */
function DetalheContato({ id, versao, aoSujo, aoAbrirOutro, aoEnviar, aoExcluir, aoSalvo, abrir }: {
  id: number;
  versao: number;
  aoSujo: (s: boolean) => void;
  aoAbrirOutro: (id: number) => void;
  aoEnviar: () => void;
  aoExcluir: () => void;
  aoSalvo: () => void;
  abrir: PropsTela["abrir"];
}) {
  const [d, setD] = useState<Detalhe | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [v, setV] = useState(0);
  const ler = () => en<Detalhe>("contato", { id }).then((x) => { setD(x); setErro(null); }).catch(setErro);
  useEffect(() => { ler(); }, [id, versao, v]);

  if (erro != null) return <PainelDetalhe titulo="Contato"><MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={ler}>Tentar de novo</Button>} /></PainelDetalhe>;
  if (!d) return <PainelDetalhe titulo="Contato"><p className="ink-muted" role="status">Carregando...</p></PainelDetalhe>;

  const arquivo = (p: PastaArquivos, tipo: "Nota" | "Boleto") => {
    if (p.situacao === "nao-escolhida") return (
      <span className="en-linha"><Situacao tom="aviso">Pasta ainda não escolhida</Situacao>
        <Button variant="soft" size="sm" onClick={() => abrir("ajustes", "enviar-notas")}>Escolher pasta</Button></span>
    );
    if (p.situacao === "fora-do-ar") return (
      <span className="en-linha"><Situacao tom="perigo">A pasta não está acessível agora</Situacao>
        <Button variant="soft" size="sm" onClick={ler}>Tentar de novo</Button></span>
    );
    const a = p.arquivos[0];
    if (!a) return (
      <span className="en-linha"><Situacao tom="neutro">{`Nenhum${tipo === "Nota" ? "a nota" : " boleto"} com o código ${d.codigo}`}</Situacao>
        <Button variant="soft" size="sm" onClick={() => document.querySelector<HTMLInputElement>(".en-detalhe form input")?.focus()}>Conferir código</Button></span>
    );
    return (
      <span className="en-linha"><span title={a.nome}>{`${tipo} de ${isoParaBr(a.data)}`}</span>
        <Button variant="soft" size="sm" title={a.caminho} aria-label={`Ver ${a.nome}`} onClick={() => abrirArquivo(a.caminho).catch(setErro)}>Ver</Button></span>
    );
  };

  return (
    <div className="en-detalhe">
      <PainelDetalhe titulo={d.nome} subtitulo={`Código ${d.codigo}`}
        acoes={<BarraAcoes acoes={[{ rotulo: "Enviar nota", aoClicar: aoEnviar, atalho: "Enter" }]} mais={[{ rotulo: "Excluir contato", aoClicar: aoExcluir, perigo: true }]} />}>
        <ListaDados itens={[
          ["Último envio", d.ultimo_envio ? `${isoParaBr(d.ultimo_envio.quando)}${d.ultimo_envio.nomes.length ? ` · ${d.ultimo_envio.nomes.join(", ")}` : ""}` : "Nenhum envio registrado"],
          ["Nota mais recente", arquivo(d.notas, "Nota")],
          ["Boleto mais recente", arquivo(d.boletos, "Boleto")],
          ...(d.boletos_de.length ? [["Usado também para boletos de", d.boletos_de.join(", ")] as [string, string]] : []),
        ]} />
        <ContatoForm key={`${d.id}-${d.codigo}-${d.nome}-${d.emails.join()}-${v}`} inicial={{ id: d.id, codigo: d.codigo, nome: d.nome, emails: d.emails }}
          aoSujo={aoSujo} aoAbrirOutro={aoAbrirOutro} aoVoltar={() => setV((x) => x + 1)}
          aoSalvo={() => { setV((x) => x + 1); aoSalvo(); }} />
      </PainelDetalhe>
    </div>
  );
}
