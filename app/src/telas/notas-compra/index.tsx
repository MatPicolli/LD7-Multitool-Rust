import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { Button, Card } from "../../relevo";
import {
  Cabecalho, CampoData, abrirArquivo, Confirmar, Dialogo, EstadoVazio, MensagemErro, Pesquisa, Realce, Situacao,
  casa, chamar, documento, erroDe, escolherPasta, focarPrimeiroErro, hojeIso, isoParaBr, mostrarNaPasta, plural,
  salvarAjuste, useAtalhos, useAvisos, type PropsTela,
} from "../../comum";
import { CHAVE_RAIZ, PASTA_FOTOS_NOVAS, type Estado, type Foto, type Guardado, type Modo, type Previa, type Sugestao } from "./tipos";
import { Visualizador } from "./Visualizador";
import "./notas.css";

interface Mini {
  url?: string;
  defeito?: boolean;
  modificado: number;
}

const nomeDe = (caminho: string) => caminho.split(/[\\/]/).pop() ?? caminho;

/** Notas de compra (spec 6.6): marcar as fotos na ordem das páginas e guardar na pasta do fornecedor. */
export default function Tela({ filtro, pedido, ativo, abrir, atualizarInicio, marcarAndamento }: PropsTela) {
  const { avisar, avisarErro } = useAvisos();
  const [est, setEst] = useState<Estado | null>(null);
  const [erroEst, setErroEst] = useState<unknown>(null);
  const [busca, setBusca] = useState("");
  const [soDefeito, setSoDefeito] = useState(false);
  const [marcadas, setMarcadas] = useState<string[]>([]);
  const [minis, setMinis] = useState<Record<string, Mini>>({});
  const [vendo, setVendo] = useState<string | null>(null);
  const [foco, setFoco] = useState(0);
  const [fornecedor, setFornecedor] = useState("");
  // Q-N2: começa com hoje e o aviso 'Confira' (CampoData); "" = vazia, null = texto que não é data.
  const [data, setData] = useState<string | null>(hojeIso());
  const [mostrarErros, setMostrarErros] = useState(false);
  const [dataTocada, setDataTocada] = useState(false);
  const [previa, setPrevia] = useState<Previa | null>(null);
  const [conferindo, setConferindo] = useState(false);
  const [versao, setVersao] = useState(0);
  const [escolha, setEscolha] = useState<Modo | null>(null);
  const [erroGuardar, setErroGuardar] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState(false);
  const [dialogo, setDialogo] = useState<null | "criar" | "desmarcar" | "outros" | { defeito: string }>(null);
  const galeria = useRef<HTMLUListElement>(null);
  const painel = useRef<HTMLElement>(null);
  // A nota em montagem fica guardada ao trocar de módulo; o menu mostra 'em andamento' (6.6).
  const emAndamento = marcadas.length > 0;
  useEffect(() => marcarAndamento(emAndamento), [emAndamento]); // marcarAndamento muda a cada render do App
  const marcadasRef = useRef(marcadas);
  marcadasRef.current = marcadas;
  const minisRef = useRef(minis);
  minisRef.current = minis;
  const ocupadoRef = useRef(false);
  const [sugestao, setSugestao] = useState<Sugestao | null>(null);
  const fornecedorRef = useRef(fornecedor);
  fornecedorRef.current = fornecedor;
  // O que o programa pôs no campo sozinho; digitar ou escolher torna o valor da pessoa.
  const preenchido = useRef<string | null>(null);

  const carregar = useCallback(async () => {
    if (ocupadoRef.current) return;
    try {
      const e = await chamar<Estado>("notas-compra", "estado");
      setErroEst(null);
      setEst(e);
      // 'Atualizar' preserva as fotos marcadas que ainda existem; a que sumiu sai da nota com aviso.
      const existe = new Set(e.fotos.map((f) => f.caminho));
      const sumiram = marcadasRef.current.filter((c) => !existe.has(c));
      if (sumiram.length) {
        marcadasRef.current = marcadasRef.current.filter((c) => existe.has(c));
        setMarcadas(marcadasRef.current);
        avisar(sumiram.length === 1
          ? `A foto ${nomeDe(sumiram[0])} não está mais na pasta. Ela saiu da nota; confira as outras páginas.`
          : `${sumiram.length} fotos não estão mais na pasta e saíram da nota; confira as outras páginas.`);
      }
    } catch (x) {
      setErroEst(x);
    }
  }, [avisar]);

  // A galeria se atualiza sozinha enquanto a tela está aberta (fotos novas aparecem sem 'Atualizar').
  useEffect(() => {
    if (!ativo) return;
    carregar();
    const t = setInterval(carregar, 4000);
    return () => clearInterval(t);
  }, [ativo, carregar]);

  useEffect(() => {
    setSoDefeito(filtro === "defeito");
    if (filtro === "defeito") setBusca("");
  }, [filtro, pedido]);

  // Regra 11: miniaturas em segundo plano (duas por vez), canceladas ao recarregar ou fechar.
  const listaChave = est?.fotos.map((f) => `${f.caminho}|${f.modificado}`).join("\n") ?? "";
  useEffect(() => {
    const fotos = est?.fotos ?? [];
    const existe = new Set(fotos.map((f) => f.caminho));
    setMinis((m) => Object.fromEntries(Object.entries(m).filter(([c]) => existe.has(c))));
    const fila = fotos.filter((f) => minisRef.current[f.caminho]?.modificado !== f.modificado);
    let cancelado = false;
    const trabalhar = async () => {
      for (let f = fila.shift(); f && !cancelado; f = fila.shift()) {
        const foto = f;
        const r = await chamar<string>("notas-compra", "miniatura", { caminho: foto.caminho }).then((url) => ({ url }), () => ({ defeito: true }));
        if (cancelado) return;
        setMinis((m) => ({ ...m, [foto.caminho]: { ...r, modificado: foto.modificado } }));
      }
    };
    trabalhar();
    trabalhar();
    return () => { cancelado = true; };
  }, [listaChave]);

  // Prévia consultando o disco (spec 6.6, passo 7). Nenhuma escolha vem pronta.
  useEffect(() => {
    setEscolha(null);
    if (est?.situacao !== "pronta") return;
    let vivo = true;
    setConferindo(true);
    const t = setTimeout(() => {
      chamar<Previa>("notas-compra", "previa", { fornecedor, data: data ?? "" })
        .then((p) => vivo && setPrevia(p))
        .catch(avisarErro)
        .finally(() => vivo && setConferindo(false));
    }, 250);
    return () => { vivo = false; clearTimeout(t); };
  }, [fornecedor, data, est?.raiz, est?.situacao, versao, avisarErro]);

  // Fornecedor pelo CNPJ da página 1, em segundo plano. Só preenche o campo vazio; nunca guarda nada.
  const primeira = marcadas[0];
  useEffect(() => {
    setSugestao(null);
    // O que o programa preencheu era da página 1 anterior: sai junto. O que a pessoa escolheu fica.
    if (preenchido.current !== null && fornecedorRef.current === preenchido.current) setFornecedor("");
    preenchido.current = null;
    if (!primeira) return;
    let vivo = true;
    chamar<Sugestao | null>("notas-compra", "sugerir", { caminho: primeira })
      .then((s) => {
        if (!vivo || !s) return;
        setSugestao(s);
        if (!fornecedorRef.current.trim()) {
          preenchido.current = s.pasta;
          setFornecedor(s.pasta);
        }
      })
      // A sugestão é só uma ajuda: sem ela a pessoa escolhe como sempre (falha de leitura vai para o registro).
      .catch(() => {});
    return () => { vivo = false; };
  }, [primeira]);

  const fotos = est?.fotos ?? [];
  const visiveis = useMemo(
    () => (est?.fotos ?? []).filter((f) => casa([f.nome], busca) && (!soDefeito || minis[f.caminho]?.defeito)),
    [est, busca, soDefeito, minis],
  );
  const pagina = (c: string) => marcadas.indexOf(c);

  const marcar = (c: string, mesmoComDefeito = false) => {
    if (marcadas.includes(c)) setMarcadas(marcadas.filter((x) => x !== c));
    else if (minis[c]?.defeito && !mesmoComDefeito) setDialogo({ defeito: c });
    else setMarcadas([...marcadas, c]);
  };
  const mover = (i: number, d: number) => {
    const j = i + d;
    if (j < 0 || j >= marcadas.length) return;
    const m = [...marcadas];
    [m[i], m[j]] = [m[j], m[i]];
    setMarcadas(m);
  };
  const desmarcarTodas = () => {
    const antes = marcadas;
    setDialogo(null);
    setMarcadas([]);
    avisar(`${plural(antes.length, "página desmarcada", "páginas desmarcadas")}. As fotos continuam na pasta de fotos novas.`, { desfazer: () => setMarcadas(antes) });
  };

  const focar = (i: number) => {
    const n = Math.max(0, Math.min(visiveis.length - 1, i));
    setFoco(n);
    galeria.current?.querySelectorAll<HTMLElement>(".nc-foto-alvo")[n]?.focus();
  };
  const fechaVisor = () => {
    const i = visiveis.findIndex((f) => f.caminho === vendo);
    setVendo(null);
    requestAnimationFrame(() => i >= 0 && focar(i));
  };
  const teclaFoto = (e: React.KeyboardEvent, i: number, f: Foto) => {
    const itens = galeria.current?.querySelectorAll<HTMLElement>(".nc-foto") ?? [];
    const colunas = Math.max(1, [...itens].filter((x) => x.offsetTop === itens[0]?.offsetTop).length);
    const mapa: Record<string, number> = { ArrowRight: i + 1, ArrowLeft: i - 1, ArrowDown: i + colunas, ArrowUp: i - colunas, Home: 0, End: visiveis.length - 1 };
    if (e.key in mapa) focar(mapa[e.key]);
    else if (e.key === "Enter") setVendo(f.caminho);
    else if (e.key === "Delete" && marcadas.includes(f.caminho)) marcar(f.caminho);
    else return;
    e.preventDefault();
  };

  const nome = previa?.fornecedor?.nome ?? fornecedor.trim();
  const motivo =
    marcadas.length === 0 ? "Marque pelo menos uma foto" :
    !fornecedor.trim() ? "Escolha o fornecedor" :
    previa?.erro_fornecedor ? "Corrija o nome do fornecedor" :
    !data ? "Informe a data da nota" :
    conferindo || !previa?.fornecedor ? "Conferindo a pasta" :
    previa.notas.length && !escolha ? "Escolha se junta à nota existente ou se é outra nota" :
    null;

  const guardar = async () => {
    setDialogo(null);
    setOcupado(true);
    ocupadoRef.current = true;
    setErroGuardar(null);
    try {
      const g = await chamar<Guardado>("notas-compra", "guardar", { fornecedor, data, fotos: marcadas, modo: escolha ?? { tipo: "nova" } });
      marcadasRef.current = [];
      setMarcadas([]);
      setFornecedor("");
      setData(hojeIso());
      setMostrarErros(false);
      setDataTocada(false);
      setVersao((v) => v + 1);
      // A foto aberta foi guardada: fecha o visor (senão ele reabriria sozinho se o Desfazer a devolver).
      setVendo((v) => (v && marcadas.includes(v) ? null : v));
      avisar(g.texto, {
        desfazer: async () => {
          await chamar("notas-compra", "desfazer", { feito: g.feito });
          setVersao((v) => v + 1);
          await carregar();
          atualizarInicio();
          avisar("As fotos voltaram para a pasta de fotos novas.");
        },
        acoes: [{ rotulo: "Abrir pasta", aoClicar: () => mostrarNaPasta(g.destino).catch(avisarErro) }],
      });
      atualizarInicio();
    } catch (e) {
      setErroGuardar(e);
      // O disco pode ter mudado (outra nota guardada na mesma data): a prévia e a escolha são refeitas.
      setVersao((v) => v + 1);
    } finally {
      ocupadoRef.current = false;
      setOcupado(false);
      carregar();
    }
  };
  const pedirGuardar = () => {
    if (ocupado) return;
    if (motivo) {
      setMostrarErros(true);
      if (painel.current) focarPrimeiroErro(painel.current);
      return;
    }
    if (previa?.fornecedor?.novo) setDialogo("criar");
    else guardar();
  };

  useAtalhos(ativo, { F5: () => carregar(), "Ctrl+Enter": pedirGuardar });

  const escolherRaiz = async () => {
    const p = await escolherPasta("Escolha a pasta onde ficam as notas de compra", est?.raiz);
    if (!p) return;
    try {
      const e = await chamar<Estado>("notas-compra", "estado", { raiz: p });
      if (e.situacao === "fora-do-ar") throw "Não encontramos esta pasta. Use Escolher pasta.";
      await salvarAjuste(CHAVE_RAIZ, p);
      setEst(e);
      atualizarInicio();
      if (e.situacao === "pronta") avisar(pronto(e));
    } catch (x) {
      avisarErro(x);
    }
  };
  const criarPastaFotos = async () => {
    try {
      await chamar("notas-compra", "criar_pasta_fotos", { raiz: est!.raiz });
      const e = await chamar<Estado>("notas-compra", "estado");
      setEst(e);
      atualizarInicio();
      avisar(pronto(e));
    } catch (x) {
      avisarErro(x);
    }
  };
  const abrirFotosNovas = () => abrirArquivo(`${est!.raiz}\\${PASTA_FOTOS_NOVAS}`).catch(avisarErro);

  const pronta = est?.situacao === "pronta";
  const indiceVendo = vendo ? visiveis.findIndex((f) => f.caminho === vendo) : -1;

  return (
    <div className="nc">
      <Cabecalho modulo="notas-compra" abrir={abrir}>
        {pronta && <Button variant="soft" size="sm" aria-keyshortcuts="F5" onClick={() => carregar()}>Atualizar</Button>}
        {pronta && <Button variant="soft" size="sm" title="Abre a pasta onde chegam as fotos novas" onClick={abrirFotosNovas}>Abrir pasta</Button>}
      </Cabecalho>

      {erroEst ? (
        <MensagemErro erro={erroEst} acoes={<Button variant="soft" size="sm" onClick={() => carregar()}>Tentar de novo</Button>} />
      ) : !est ? (
        <p className="ink-muted" role="status">Verificando</p>
      ) : est.situacao === "sem-pasta" ? (
        <Card className="nc-primeira" title="Onde ficam as fotos das notas?"
          subtitle="Escolha a pasta que tem as pastas dos fornecedores. As notas são guardadas nela, por fornecedor, ano e data."
          actions={<Button variant="primary" onClick={escolherRaiz}>Escolher pasta</Button>} />
      ) : est.situacao === "fora-do-ar" ? (
        <EstadoVazio caso="fora-do-ar" titulo="A pasta das notas não está acessível agora."
          texto="Verifique se o disco ou a rede está conectado."
          acoes={<>
            <Button variant="soft" size="sm" onClick={() => carregar()}>Tentar de novo</Button>
            <Button variant="soft" size="sm" onClick={escolherRaiz}>Escolher pasta</Button>
          </>} />
      ) : est.situacao === "sem-fotos-novas" ? (
        <EstadoVazio caso="configurar" titulo="Falta a pasta onde chegam as fotos novas."
          texto={`Criar agora? Ela fica dentro da pasta das notas, com o nome "${PASTA_FOTOS_NOVAS}". Coloque nela as fotos das notas que chegarem.`}
          acoes={<Button variant="primary" size="sm" onClick={criarPastaFotos}>Criar pasta</Button>} />
      ) : (
        <div className="nc-area">
          <section className="nc-galeria" aria-label="Fotos novas">
            {vendo && indiceVendo >= 0 ? (
              <Visualizador
                fotos={visiveis}
                indice={indiceVendo}
                pagina={pagina}
                proximaPagina={marcadas.length + 1}
                aoTrocar={(i) => setVendo(visiveis[i].caminho)}
                aoMarcar={(c) => marcar(c)}
                aoEscolherData={(iso) => {
                  setData(iso);
                  avisar(`Data da nota: ${isoParaBr(iso)}.`);
                  // Leva a pessoa ao campo para conferir (o programa sugere, quem decide é ela).
                  requestAnimationFrame(() => {
                    const campo = painel.current?.querySelector<HTMLInputElement>(".campo-data input");
                    campo?.focus();
                    campo?.select();
                  });
                }}
                aoFechar={fechaVisor}
              />
            ) : (
              <>
                <div className="nc-galeria-topo">
                  <Pesquisa valor={busca} aoMudar={setBusca} ativo={ativo} rotulo="Buscar foto" />
                  {soDefeito && (
                    <span className="nc-etiqueta">
                      Só fotos com defeito
                      <Button variant="soft" size="sm" onClick={() => setSoDefeito(false)}>Limpar filtros</Button>
                    </span>
                  )}
                </div>
                <p className="nc-resumo" aria-live="polite">
                  {fotos.length ? `${plural(fotos.length, "foto", "fotos")} para separar.` : ""}
                  {est.outros.length > 0 && (
                    <> {plural(est.outros.length, "arquivo não é foto JPG e não aparece aqui.", "arquivos não são fotos JPG e não aparecem aqui.")}{" "}
                      <Button variant="soft" size="sm" onClick={() => setDialogo("outros")}>Ver quais</Button>
                    </>
                  )}
                </p>
                {fotos.length > 0 && <p className="nc-instrucao">Clique nas fotos na ordem das páginas: primeiro a página 1, depois a 2. Enter ou duplo clique mostra a foto ampliada.</p>}
                {fotos.length === 0 ? (
                  <EstadoVazio caso="em-dia" titulo="Tudo separado." texto="Fotos novas colocadas na pasta aparecem aqui sozinhas."
                    acoes={<Button variant="soft" size="sm" onClick={abrirFotosNovas}>Abrir pasta</Button>} />
                ) : visiveis.length === 0 ? (
                  soDefeito && !busca ? (fotos.some((f) => !minis[f.caminho]) ? <p className="ink-muted" role="status">Verificando as fotos</p> :
                    <EstadoVazio caso="em-dia" titulo="Nenhuma foto com defeito." acoes={<Button variant="soft" size="sm" onClick={() => setSoDefeito(false)}>Mostrar todas</Button>} />
                  ) : (
                    <EstadoVazio caso="filtro" titulo={`Nenhuma foto com "${busca}".`} acoes={<Button variant="soft" size="sm" onClick={() => { setBusca(""); setSoDefeito(false); }}>Limpar busca</Button>} />
                  )
                ) : (
                  <ul ref={galeria} className="nc-fotos" aria-label="Fotos para separar">
                    {visiveis.map((f, i) => {
                      const pos = pagina(f.caminho);
                      const m = minis[f.caminho];
                      return (
                        <li key={f.caminho} className={"nc-foto" + (pos >= 0 ? " is-marcada" : "") + (m?.defeito ? " is-defeito" : "")}>
                          <button
                            type="button"
                            className="nc-foto-alvo"
                            tabIndex={i === Math.min(foco, visiveis.length - 1) ? 0 : -1}
                            aria-pressed={pos >= 0}
                            aria-label={`${f.nome}${pos >= 0 ? `, marcada, página ${pos + 1}` : ""}${m?.defeito ? ", com defeito" : ""}`}
                            aria-keyshortcuts="Space Enter Delete"
                            onFocus={() => setFoco(i)}
                            onClick={() => marcar(f.caminho)}
                            onDoubleClick={() => setVendo(f.caminho)}
                            onContextMenu={(e) => { e.preventDefault(); setVendo(f.caminho); }}
                            onKeyDown={(e) => teclaFoto(e, i, f)}
                          >
                            <span className="nc-foto-quadro">
                              {m?.url ? <img src={m.url} alt="" /> : m?.defeito ? (
                                <Situacao tom="perigo">Com defeito: esta foto não abre.</Situacao>
                              ) : <span className="nc-carregando">Carregando</span>}
                              {pos >= 0 && <span className="nc-selo">Pág. {pos + 1}</span>}
                            </span>
                            <span className="nc-foto-nome"><Realce texto={f.nome} consulta={busca} /></span>
                          </button>
                          <span className="nc-foto-acoes">
                            <Button variant="soft" size="sm" tabIndex={-1} onClick={() => setVendo(f.caminho)}>Ver</Button>
                            {m?.defeito && <Button variant="soft" size="sm" tabIndex={-1} onClick={() => mostrarNaPasta(f.caminho).catch(avisarErro)}>Abrir pasta</Button>}
                          </span>
                        </li>
                      );
                    })}
                  </ul>
                )}
              </>
            )}
          </section>

          {(fotos.length > 0 || marcadas.length > 0) && (
            <aside ref={painel} className="nc-painel" aria-label="Nova nota">
              <h2 className="painel-titulo">Nova nota</h2>
              <Paginas marcadas={marcadas} minis={minis} mover={mover} tirar={marcar} reordenar={setMarcadas} />
              {marcadas.length > 0 && (
                <Button variant="soft" size="sm" onClick={() => (marcadas.length > 2 ? setDialogo("desmarcar") : desmarcarTodas())}>Desmarcar todas</Button>
              )}
              <CampoFornecedor
                valor={fornecedor}
                aoMudar={(v) => { preenchido.current = null; setFornecedor(v); }}
                fornecedores={est.fornecedores}
                previa={previa}
                sugestao={sugestao}
                erro={previa?.erro_fornecedor ?? (mostrarErros && !fornecedor.trim() ? "Escolha o fornecedor da nota." : null)}
              />
              <CampoData rotulo="Data da nota" obrigatorio sugerirHoje valor={data ?? ""} aoMudar={setData} aoSair={() => setDataTocada(true)}
                erro={(mostrarErros || dataTocada) && !data ? (data === null ? "Digite a data como dd/mm/aaaa." : "Informe a data da nota.") : null} />
              <BlocoPrevia previa={previa} data={data} n={marcadas.length} escolha={escolha} aoEscolher={setEscolha} conferindo={conferindo} />
              {erroGuardar ? (
                <MensagemErro erro={erroGuardar} acoes={erroDe(erroGuardar).mensagem.includes("guardada duas vezes") && previa?.notas[0] ? (
                  <Button variant="soft" size="sm" onClick={() => mostrarNaPasta(previa.notas[0].caminho).catch(avisarErro)}>Abrir pasta</Button>
                ) : undefined} />
              ) : null}
              <div className="nc-guardar">
                <Button variant="primary" aria-keyshortcuts="Control+Enter" disabled={!!motivo || ocupado} onClick={pedirGuardar}>
                  {ocupado ? "Guardando" : "Guardar nota"}
                </Button>
                {motivo && <span className="barra-acoes-motivo">{motivo}</span>}
              </div>
            </aside>
          )}
        </div>
      )}

      <Dialogo aberto={dialogo === "criar"} titulo={`Criar o fornecedor "${nome}" e guardar a nota nele?`} aoVoltar={() => setDialogo(null)}
        acoes={<Button variant="primary" size="sm" onClick={guardar}>Criar e guardar</Button>}>
        <p>A pasta do fornecedor vai ser criada dentro da pasta das notas.</p>
        {previa?.fornecedor?.trocado && <p>{trocados(fornecedor, nome)}</p>}
      </Dialogo>
      <Confirmar aberto={dialogo === "desmarcar"} titulo={`Desmarcar as ${marcadas.length} páginas da nota?`} perigo="Desmarcar todas"
        aoConfirmar={desmarcarTodas} aoVoltar={() => setDialogo(null)}>
        A ordem das páginas se perde. As fotos continuam na pasta de fotos novas.
      </Confirmar>
      <Confirmar aberto={typeof dialogo === "object" && dialogo !== null} titulo="Incluir uma foto que não abre?" perigo="Incluir foto"
        aoConfirmar={() => { const c = (dialogo as { defeito: string }).defeito; setDialogo(null); marcar(c, true); }} aoVoltar={() => setDialogo(null)}>
        A foto {typeof dialogo === "object" && dialogo ? nomeDe(dialogo.defeito) : ""} está com defeito: não conseguimos mostrá-la. Ela vai para a nota do jeito que está.
      </Confirmar>
      <Dialogo aberto={dialogo === "outros"} titulo="Arquivos que não são fotos JPG" rotuloVoltar="Fechar" aoVoltar={() => setDialogo(null)}
        acoes={<Button variant="soft" size="sm" onClick={abrirFotosNovas}>Abrir pasta</Button>}>
        <p>Só fotos JPG aparecem para separar. Estes ficam na pasta de fotos novas:</p>
        <ul>{est?.outros.map((o) => <li key={o}>{o}</li>)}</ul>
      </Dialogo>
    </div>
  );
}

function pronto(e: Estado) {
  return `Pronto: ${plural(e.fotos.length, "foto", "fotos")} para separar, ${plural(e.fornecedores.length, "fornecedor encontrado", "fornecedores encontrados")}.`;
}

/** 'O caractere "/" não pode ser usado em nome de pasta; ficou "A_B Comércio".' */
function trocados(digitado: string, ficou: string) {
  const c = [...new Set([...digitado].filter((x) => /[<>:"/\\|?*]/.test(x)))].map((x) => `"${x}"`);
  if (!c.length) return `O nome ficou "${ficou}".`;
  const lista = c.length === 1 ? c[0] : `${c.slice(0, -1).join(", ")} e ${c[c.length - 1]}`;
  return `${c.length === 1 ? `O caractere ${lista} não pode ser usado` : `Os caracteres ${lista} não podem ser usados`} em nome de pasta; ficou "${ficou}".`;
}

/** Páginas da nota em montagem: miniatura, 'Subir', 'Descer', 'Tirar' e arrastar (regra 6). */
function Paginas({ marcadas, minis, mover, tirar, reordenar }: {
  marcadas: string[];
  minis: Record<string, Mini>;
  mover: (i: number, d: number) => void;
  tirar: (c: string) => void;
  reordenar: (m: string[]) => void;
}) {
  const arrastando = useRef<number | null>(null);
  if (!marcadas.length) return <p className="ink-muted">Clique nas fotos na ordem das páginas: primeiro a página 1.</p>;
  return (
    <>
      <p className="nc-contagem" aria-live="polite">{plural(marcadas.length, "página marcada", "páginas marcadas")}</p>
      <ol className="nc-paginas" aria-label="Páginas da nota">
        {marcadas.map((c, i) => (
          <li key={c} className="nc-pagina" tabIndex={0} draggable
            aria-label={`Página ${i + 1}: ${nomeDe(c)}. Delete tira da nota.`}
            onKeyDown={(e) => { if (e.key === "Delete" && e.target === e.currentTarget) { e.preventDefault(); tirar(c); } }}
            onDragStart={() => { arrastando.current = i; }}
            onDragOver={(e) => e.preventDefault()}
            onDrop={(e) => {
              e.preventDefault();
              const de = arrastando.current;
              if (de === null || de === i) return;
              const m = [...marcadas];
              m.splice(i, 0, ...m.splice(de, 1));
              reordenar(m);
            }}>
            <span className="nc-pagina-mini">{minis[c]?.url ? <img src={minis[c].url} alt="" /> : null}</span>
            <span className="nc-pagina-nome"><strong>Pág. {i + 1}</strong> <span className="ink-muted">{nomeDe(c)}</span></span>
            <span className="nc-pagina-acoes">
              <Button variant="soft" size="sm" disabled={i === 0} aria-label={`Subir página ${i + 1}`} onClick={() => mover(i, -1)}>Subir</Button>
              <Button variant="soft" size="sm" disabled={i === marcadas.length - 1} aria-label={`Descer página ${i + 1}`} onClick={() => mover(i, 1)}>Descer</Button>
              <Button variant="soft" size="sm" aria-label={`Tirar página ${i + 1} da nota`} onClick={() => tirar(c)}>Tirar</Button>
            </span>
          </li>
        ))}
      </ol>
      <p className="campo-dica">Tirar não apaga a foto: ela continua na galeria. Arraste para mudar a ordem.</p>
    </>
  );
}

/** Fornecedor: sugestões em lista, sem completar dentro do texto (spec 6.6, passo 5). */
function CampoFornecedor({ valor, aoMudar, fornecedores, previa, sugestao, erro }: {
  valor: string;
  aoMudar: (v: string) => void;
  fornecedores: string[];
  previa: Previa | null;
  sugestao: Sugestao | null;
  erro: string | null;
}) {
  const id = useId();
  const [aberta, setAberta] = useState(false);
  const [ativa, setAtiva] = useState(-1);
  const sugestoes = useMemo(() => fornecedores.filter((f) => casa([f], valor)).slice(0, 8), [fornecedores, valor]);
  const mostrar = aberta && sugestoes.length > 0 && !(sugestoes.length === 1 && sugestoes[0] === valor);
  const escolher = (f: string) => {
    aoMudar(f);
    setAberta(false);
    setAtiva(-1);
  };
  const f = valor.trim() ? previa?.fornecedor : null;
  const dica = !fornecedores.length && !valor.trim()
    ? "Digite o nome do fornecedor; a pasta será criada."
    : f?.trocado ? trocados(valor, f.nome) : undefined;

  return (
    <div className={"campo nc-fornecedor" + (erro ? " campo-com-erro" : "")}>
      <label htmlFor={id} className="campo-rotulo">Fornecedor <span className="campo-obrigatorio">(obrigatório)</span></label>
      <span className="rv-field rv-field-outline">
        <input id={id} role="combobox" aria-expanded={mostrar} aria-controls={`${id}-lista`} aria-autocomplete="list"
          aria-activedescendant={mostrar && ativa >= 0 ? `${id}-${ativa}` : undefined}
          aria-describedby={`${id}-dica`} aria-invalid={erro ? true : undefined} autoComplete="off"
          value={valor}
          onChange={(e) => { aoMudar(e.target.value); setAberta(true); setAtiva(-1); }}
          onFocus={() => setAberta(true)}
          onBlur={() => setAberta(false)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") { setAberta(true); setAtiva(Math.min(sugestoes.length - 1, ativa + 1)); }
            else if (e.key === "ArrowUp") setAtiva(Math.max(-1, ativa - 1));
            else if (e.key === "Enter" && mostrar && ativa >= 0) escolher(sugestoes[ativa]);
            else if (e.key === "Escape" && mostrar) { e.stopPropagation(); setAberta(false); }
            else return;
            e.preventDefault();
          }} />
      </span>
      {mostrar && (
        <ul id={`${id}-lista`} role="listbox" className="nc-sugestoes" aria-label="Fornecedores">
          {sugestoes.map((s, i) => (
            <li key={s} id={`${id}-${i}`} role="option" aria-selected={i === ativa} className={i === ativa ? "is-ativa" : ""}
              onMouseDown={(e) => { e.preventDefault(); escolher(s); }}>
              <Realce texto={s} consulta={valor} />
            </li>
          ))}
        </ul>
      )}
      <div id={`${id}-dica`}>
        {erro ? <p className="campo-erro">{erro}</p> : f?.novo && previa?.parecidos.length ? (
          <p className="campo-dica nc-parecidos">
            Você quis dizer{" "}
            {previa.parecidos.map((p, i) => (
              <span key={p}>{i > 0 && " ou "}<Button variant="soft" size="sm" onClick={() => escolher(p)}>{p}</Button></span>
            ))}
            ? Se não, a pasta "{f.nome}" será criada.
          </p>
        ) : f?.novo ? (
          <p className="campo-dica"><Situacao tom="info" icone="plus">Fornecedor novo: a pasta será criada</Situacao></p>
        ) : null}
        {dica && !erro && <p className="campo-dica">{dica}</p>}
        {sugestao && (
          <p className="campo-dica nc-parecidos" aria-live="polite">
            {mesmo(valor, sugestao.pasta)
              ? `Sugerido pelo CNPJ ${documento(sugestao.cnpj)} · ${plural(sugestao.notas, "nota já guardada", "notas já guardadas")} em ${sugestao.pasta}.`
              : `Esta nota parece ser de ${sugestao.pasta} (CNPJ ${documento(sugestao.cnpj)}).`}
            {[sugestao.pasta, ...sugestao.outras].filter((p) => !mesmo(valor, p)).map((p) => (
              <Button key={p} variant="soft" size="sm" onClick={() => escolher(p)}>Usar {p}</Button>
            ))}
          </p>
        )}
      </div>
    </div>
  );
}

/** Mesmo fornecedor, como o disco do Windows compara (sem maiúsculas). */
const mesmo = (digitado: string, pasta: string) => digitado.trim().toLowerCase() === pasta.toLowerCase();

/** Miniatura avulsa (página 1 de uma nota já guardada). */
function MiniaturaDe({ caminho }: { caminho: string }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let vivo = true;
    chamar<string>("notas-compra", "miniatura", { caminho }).then((u) => vivo && setUrl(u)).catch(() => {});
    return () => { vivo = false; };
  }, [caminho]);
  return <span className="nc-pagina-mini">{url && <img src={url} alt="Página 1 da nota já guardada" />}</span>;
}

/** 'Vai para: ACME LTDA > 2025 > 05/03/2025 (2 páginas)' ou a escolha entre juntar e outra nota (Q-N1). */
function BlocoPrevia({ previa, data, n, escolha, aoEscolher, conferindo }: {
  previa: Previa | null;
  data: string | null;
  n: number;
  escolha: Modo | null;
  aoEscolher: (m: Modo) => void;
  conferindo: boolean;
}) {
  const grupo = useId();
  const f = previa?.fornecedor;
  if (!n || !f || !data || !previa) return null;
  const br = isoParaBr(data);
  if (!previa.notas.length) {
    return <p className="nc-previa" aria-live="polite" aria-busy={conferindo}>Vai para: {f.nome} &gt; {previa.ano} &gt; {br} ({plural(n, "página", "páginas")})</p>;
  }
  const um = previa.notas.length === 1;
  // Regra 13: o menor N a partir de 2 que ainda não existe.
  const livre = [...Array(previa.notas.length + 1).keys()].map((i) => i + 2).find((k) => !previa.notas.some((x) => x.rotulo === `${br} (${k})`));
  const viram = (p: number) => (n === 1 ? `a foto vira a página ${p + 1}` : `as fotos viram as páginas ${p + 1} a ${p + n}`);
  return (
    <fieldset className="nc-previa" aria-busy={conferindo}>
      <legend>
        {um ? `Já existe uma nota desta empresa em ${br} (${plural(previa.notas[0].paginas, "página", "páginas")}).` : `Já existem ${previa.notas.length} notas desta empresa em ${br}.`}
      </legend>
      {previa.notas.map((nota) => (
        <div key={nota.base} className="nc-previa-nota">
          {nota.primeira && <MiniaturaDe caminho={nota.primeira} />}
          <div>
            <label className="nc-opcao">
              <input type="radio" name={grupo} disabled={nota.conflito}
                checked={escolha?.tipo === "juntar" && escolha.base === nota.base}
                onChange={() => aoEscolher({ tipo: "juntar", base: nota.base })} />
              <span>
                {um ? "Juntar à nota existente" : `Juntar à nota de ${nota.rotulo}`}
                <span className="ink-muted"> ({plural(nota.paginas, "página", "páginas")}; {viram(nota.paginas)})</span>
              </span>
            </label>
            {nota.conflito && (
              <MensagemErro
                erro={`A nota de ${f.nome} em ${nota.rotulo} está guardada duas vezes (uma foto solta e uma pasta). Abra a pasta e deixe só uma versão; depois tente de novo.`}
                acoes={<Button variant="soft" size="sm" onClick={() => mostrarNaPasta(nota.caminho)}>Abrir pasta</Button>} />
            )}
          </div>
        </div>
      ))}
      <label className="nc-opcao">
        <input type="radio" name={grupo} checked={escolha?.tipo === "outra"} onChange={() => aoEscolher({ tipo: "outra" })} />
        <span>É outra nota <span className="ink-muted">(vai como {br} ({livre}), {plural(n, "página", "páginas")})</span></span>
      </label>
    </fieldset>
  );
}
