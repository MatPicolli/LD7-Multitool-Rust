import { useEffect, useId, useRef, useState } from "react";
import { Button, Checkbox, RadioGroup } from "../../relevo";
import {
  CampoData, CampoSelecao, CampoTexto, Dialogo, Formulario, MensagemErro, Situacao, focarPrimeiroErro, useAtalhos,
} from "../../comum";
import { FormRepresentante } from "./Representantes";
import {
  ESTADOS_CIVIS, FISICA, UFS, cl, mascara, mesmoValor, type Cliente, type Conferencia, type Consulta, type Dono, type Endereco,
  type Proposta, type Representante,
} from "./tipos";

export interface Salvo {
  id: number;
  codigo: string;
  comissoes_nome_antigo: number;
}

const NOVO_REP = "__novo";

/** Campo de texto com sugestões que aceita texto livre (Estado civil). */
function CampoSugestoes({ rotulo, valor, aoMudar, sugestoes }: { rotulo: string; valor: string; aoMudar: (v: string) => void; sugestoes: string[] }) {
  const id = useId();
  return (
    <div className="campo">
      <label htmlFor={id} className="campo-rotulo">{rotulo}</label>
      <span className="rv-field rv-field-outline">
        <input id={id} list={`${id}-l`} value={valor} onChange={(e) => aoMudar(e.target.value)} />
      </span>
      <datalist id={`${id}-l`}>{sugestoes.map((s) => <option key={s} value={s} />)}</datalist>
    </div>
  );
}

/**
 * Cadastrar / editar cliente (spec 6.3). Enter avança de campo; Ctrl+S ou F8 salvam; Esc volta e
 * pergunta se algo mudou. Só razão social é obrigatória (Q-CL2); CPF/CNPJ errado só avisa (Q-CL3);
 * CPF/CNPJ de outro cliente bloqueia (regra 3).
 */
export function FormCliente({ inicial, ativo, representantes, recarregarReps, aoSalvo, aoSair, abrirCliente, restaurarCliente, gerarFicha }: {
  inicial: Cliente;
  ativo: boolean;
  representantes: Representante[];
  recarregarReps: () => Promise<void>;
  aoSalvo: (s: Salvo, c: Cliente) => void;
  aoSair: () => void;
  abrirCliente: (id: number) => void;
  restaurarCliente: (d: Dono) => void;
  gerarFicha: (c: Cliente) => void;
}) {
  const [c, setC] = useState<Cliente>(inicial);
  const [base] = useState(() => JSON.stringify(inicial));
  const sujo = JSON.stringify(c) !== base;
  const novo = c.id === 0;
  const pf = c.tipo_cliente === FISICA;
  const doc = pf ? c.cpf : c.cnpj;
  const nomeDoc = pf ? "CPF" : "CNPJ";

  const [erroRazao, setErroRazao] = useState<string | null>(null);
  const [erroData, setErroData] = useState<string | null>(null);
  const [conf, setConf] = useState<Conferencia | null>(null);
  const [erroSalvar, setErroSalvar] = useState<unknown>(null);
  const [salvando, setSalvando] = useState(false);
  const [pedirTipo, setPedirTipo] = useState<number | null>(null);
  const [pedirDescarte, setPedirDescarte] = useState<(() => void) | null>(null);
  const [repNovo, setRepNovo] = useState(false);

  // CNPJ: busca com 'Parar' (a resposta que chega depois de 'Parar' é ignorada).
  const pedidoCnpj = useRef(0);
  const [buscandoCnpj, setBuscandoCnpj] = useState(false);
  const [erroCnpj, setErroCnpj] = useState<unknown>(null);
  const [consulta, setConsulta] = useState<Consulta | null>(null);
  const [propostas, setPropostas] = useState<Proposta[]>([]);
  const [soFonte, setSoFonte] = useState<string | null>(null);
  const [marcados, setMarcados] = useState<Set<string>>(new Set());
  const [verFontes, setVerFontes] = useState(false);

  // CEP
  const [buscandoCep, setBuscandoCep] = useState(false);
  const [erroCep, setErroCep] = useState<unknown>(null);
  const [trocaCep, setTrocaCep] = useState<Endereco | null>(null);
  const caixaNumero = useRef<HTMLDivElement>(null);
  const caixaDoc = useRef<HTMLDivElement>(null);
  const caixa = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (ativo) requestAnimationFrame(() => caixa.current?.querySelector<HTMLElement>("input:not([type=radio]):not([readonly])")?.focus());
  }, [ativo]);

  const mudar = <K extends keyof Cliente>(k: K, v: Cliente[K]) => setC((x) => ({ ...x, [k]: v }));
  const texto = (k: keyof Cliente) => ({ valor: String(c[k] ?? ""), aoMudar: (v: string) => mudar(k, v as never) });

  // ——— CPF / CNPJ ———
  const conferir = async (tipo: number, digitos: string): Promise<Conferencia | null> => {
    if (!digitos) {
      setConf(null);
      return null;
    }
    try {
      const r = await cl<Conferencia>("conferir_documento", { tipo, documento: digitos, ignorar: c.id });
      setConf(r);
      return r;
    } catch {
      return null;
    }
  };

  const mudarDoc = async (v: string) => {
    const max = pf ? 11 : 14;
    const d = v.replace(/\D/g, "").slice(0, max);
    mudar(pf ? "cpf" : "cnpj", d);
    setConf(null);
    if (d.length === max && d !== doc) {
      const r = await conferir(c.tipo_cliente, d);
      // Empresa com CNPJ certo e livre: busca sozinho (spec 6.3, passo 3).
      if (!pf && r?.valido && !r.dono) buscarCnpj(d);
    }
  };

  const avisoDoc = conf && doc
    ? !conf.completo ? `Faltam números no ${nomeDoc}: são ${pf ? 11 : 14}.` : !conf.valido ? `${nomeDoc} inválido. Confira os números.` : undefined
    : undefined;
  const erroDono = conf?.dono
    ? conf.dono.na_lixeira
      ? `Este ${nomeDoc} é do cliente ${conf.dono.codigo}, que está na Lixeira.`
      : `Este ${nomeDoc} já é do cliente ${conf.dono.codigo} · ${conf.dono.razao_social}. Não dá para cadastrar o mesmo ${nomeDoc} duas vezes.`
    : null;

  // Documento antigo pode estar gravado com pontuação: busca pelos dígitos.
  const buscarCnpj = async (d = c.cnpj.replace(/\D/g, "")) => {
    if (d.length !== 14) {
      setConf({ digitos: d, completo: false, valido: false, dono: null });
      return;
    }
    const meu = ++pedidoCnpj.current;
    setBuscandoCnpj(true);
    setErroCnpj(null);
    try {
      const r = await cl<Consulta>("consultar_cnpj", { cnpj: d });
      if (meu !== pedidoCnpj.current) return;
      mostrarPropostas(r, r.propostas, null);
    } catch (e) {
      if (meu === pedidoCnpj.current) setErroCnpj(e);
    } finally {
      if (meu === pedidoCnpj.current) setBuscandoCnpj(false);
    }
  };

  const parar = () => {
    pedidoCnpj.current++;
    setBuscandoCnpj(false);
  };

  // Caixa marcada só quando o atual está vazio ou igual ao encontrado (spec 6.3, passo 5).
  const mostrarPropostas = (r: Consulta, p: Proposta[], fonte: string | null) => {
    setConsulta(r);
    setPropostas(p);
    setSoFonte(fonte);
    setMarcados(new Set(p.filter((x) => !String(c[x.campo] ?? "").trim() || mesmoValor(String(c[x.campo]), x.valor)).map((x) => x.campo)));
  };

  const usarDados = () => {
    setC((x) => {
      const n = { ...x };
      propostas.filter((p) => marcados.has(p.campo)).forEach((p) => {
        (n as Record<string, unknown>)[p.campo] = p.campo === "cep" ? mascara(p.valor, "cep") : p.valor;
      });
      return n;
    });
    setConsulta(null);
  };

  // ——— CEP ———
  const buscarCep = async (cep = c.cep) => {
    if (cep.replace(/\D/g, "").length !== 8) {
      setErroCep("CEP incompleto: digite os 8 números.");
      return;
    }
    setBuscandoCep(true);
    setErroCep(null);
    try {
      const e = await cl<Endereco>("consultar_cep", { cep });
      const troca = (atual: string, novo: string) => atual.trim() !== "" && !mesmoValor(atual, novo);
      if (troca(c.endereco, e.endereco) || troca(c.bairro, e.bairro)) setTrocaCep(e);
      else aplicarCep(e, true);
    } catch (e) {
      setErroCep(e);
    } finally {
      setBuscandoCep(false);
    }
  };

  // Regra 12: não mexe em número nem complemento.
  const aplicarCep = (e: Endereco, ruaEBairro: boolean) => {
    setC((x) => ({ ...x, cep: e.cep, uf: e.uf, cidade: e.cidade, ...(ruaEBairro ? { endereco: e.endereco, bairro: e.bairro } : {}) }));
    setTrocaCep(null);
    requestAnimationFrame(() => caixaNumero.current?.querySelector("input")?.focus());
  };

  // ——— Tipo ———
  const trocarTipo = (v: string) => {
    const t = Number(v);
    if (t === c.tipo_cliente) return;
    if (doc) setPedirTipo(t);
    else aplicarTipo(t);
  };
  const aplicarTipo = (t: number) => {
    setC((x) => ({ ...x, tipo_cliente: t, cpf: "", cnpj: "" }));
    setConf(null);
    setConsulta(null);
    setErroCnpj(null);
    setErroData(null);
    setPedirTipo(null);
  };

  // ——— Salvar / sair ———
  const salvar = async () => {
    if (salvando) return;
    const razao = c.razao_social.trim() ? null : pf ? "Preencha o nome completo para salvar." : "Preencha a razão social para salvar.";
    setErroRazao(razao);
    const r = await conferir(c.tipo_cliente, doc);
    if (razao || r?.dono || erroData) {
      focarPrimeiroErro(caixa.current ?? document);
      return;
    }
    setSalvando(true);
    setErroSalvar(null);
    try {
      aoSalvo(await cl<Salvo>("salvar", { cliente: c }), c);
    } catch (e) {
      setErroSalvar(e);
    } finally {
      setSalvando(false);
    }
  };

  /** Sai do formulário; com alterações, pergunta antes (spec 6.3, passo 8). */
  const sair = (depois: () => void = aoSair) => {
    if (sujo) setPedirDescarte(() => depois);
    else depois();
  };

  useAtalhos(ativo && !repNovo && !pedirDescarte, { "Ctrl+P": () => !novo && !sujo && gerarFicha(c) });

  const opcoesRep = [
    ...representantes.map((r) => ({ valor: String(r.id), rotulo: r.nome })),
    ...(c.representante_id && !representantes.some((r) => r.id === c.representante_id)
      ? [{ valor: String(c.representante_id), rotulo: `${inicial.representante_nome}${inicial.representante_na_lixeira ? " (na Lixeira)" : ""}` }]
      : []),
    { valor: NOVO_REP, rotulo: "Cadastrar representante..." },
  ];
  const opcoesUf = [...UFS, ...(c.uf && !UFS.includes(c.uf) ? [c.uf] : [])].map((u) => ({ valor: u, rotulo: u }));
  const propostasVisiveis = propostas.filter((p) => p.valor.trim() || String(c[p.campo] ?? "").trim());

  return (
    <div className="cl-form" ref={caixa}>
      <header className="tela-topo">
        <div>
          <h1 className="display">{novo ? `Novo cliente · ${c.codigo}` : `${c.codigo} · ${inicial.razao_social}`}</h1>
          <p className="ink-muted cl-selo">
            {novo ? "O código é criado pelo programa e não muda depois." : <Situacao tom={c.ativo ? "sucesso" : "neutro"}>{c.ativo ? "Ativo" : "Inativo"}</Situacao>}
          </p>
        </div>
      </header>

      <Formulario rotulo={novo ? "Novo cliente" : `Cliente ${c.codigo}`} aoSalvar={salvar} aoVoltar={() => sair()}>
        <fieldset className="cl-grupo">
          <legend className="cl-legenda">Cliente</legend>
          <div className="cl-grade">
            <div className="campo-largo">
              <RadioGroup label="É empresa ou pessoa física?" value={String(c.tipo_cliente)} onChange={trocarTipo}
                options={[{ value: "1", label: "Empresa (CNPJ)" }, { value: "0", label: "Pessoa física (CPF)" }]} />
            </div>
            <div className="cl-doc" ref={caixaDoc}>
              <CampoTexto rotulo={nomeDoc} valor={mascara(doc, pf ? "cpf" : "cnpj")} aoMudar={mudarDoc} erro={erroDono} dica={avisoDoc}
                placeholder={pf ? "000.000.000-00" : "00.000.000/0000-00"} aoSair={() => conferir(c.tipo_cliente, doc)} />
              {!pf && (
                <Button variant="soft" size="sm" icon="search" disabled={buscandoCnpj} onClick={() => buscarCnpj()}>Buscar CNPJ</Button>
              )}
            </div>
            {conf?.dono && (
              <div className="campo-largo cl-acoes-linha">
                {conf.dono.na_lixeira
                  ? <Button variant="soft" size="sm" onClick={() => sair(() => restaurarCliente(conf.dono!))}>Restaurar</Button>
                  : <Button variant="soft" size="sm" onClick={() => sair(() => abrirCliente(conf.dono!.id))}>Abrir {conf.dono.codigo}</Button>}
                <Button variant="soft" size="sm" onClick={() => caixaDoc.current?.querySelector("input")?.focus()}>Voltar e corrigir</Button>
              </div>
            )}
            {buscandoCnpj && (
              <div className="campo-largo cl-acoes-linha" role="status">
                <span>Buscando dados da empresa...</span>
                <Button variant="soft" size="sm" onClick={parar}>Parar</Button>
              </div>
            )}
            {erroCnpj !== null && (
              <div className="campo-largo">
                <MensagemErro erro={erroCnpj} preservado="Preencha à mão; dá para buscar depois."
                  acoes={<Button variant="soft" size="sm" onClick={() => buscarCnpj()}>Tentar de novo</Button>} />
              </div>
            )}
            {consulta && (
              <section className="campo-largo cl-encontrados" aria-label="Dados encontrados">
                <h3 className="cl-sub">Dados encontrados{soFonte ? ` · só ${soFonte}` : ""}</h3>
                <p className="ink-muted">{consulta.resumo}</p>
                {consulta.alerta && <Situacao tom="perigo">{consulta.alerta}</Situacao>}
                <table className="cl-tabela-simples">
                  <thead>
                    <tr><th scope="col">Usar</th><th scope="col">Campo</th><th scope="col">Atual</th><th scope="col">Encontrado</th></tr>
                  </thead>
                  <tbody>
                    {propostasVisiveis.map((p) => {
                      const atual = String(c[p.campo] ?? "");
                      const igual = mesmoValor(atual, p.valor);
                      return (
                        <tr key={p.campo}>
                          <td>
                            <Checkbox aria-label={`Usar ${p.rotulo}`} checked={marcados.has(p.campo)}
                              onChange={(e) => {
                                const s = new Set(marcados);
                                if (e.target.checked) s.add(p.campo);
                                else s.delete(p.campo);
                                setMarcados(s);
                              }} />
                          </td>
                          <th scope="row">{p.rotulo}</th>
                          <td>{atual || <span className="ink-muted">(vazio)</span>}</td>
                          <td>{p.valor || <span className="ink-muted">(vazio)</span>}{atual && !igual && <span className="ink-muted"> · diferente</span>}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                <div className="cl-acoes-linha">
                  <Button variant="soft" size="sm" onClick={usarDados} disabled={marcados.size === 0}>Usar dados</Button>
                  <Button variant="soft" size="sm" onClick={() => setVerFontes(true)}>Ver fontes</Button>
                  <Button variant="soft" size="sm" onClick={() => setConsulta(null)}>Fechar</Button>
                </div>
              </section>
            )}
            <CampoTexto rotulo={pf ? "Nome completo" : "Razão social"} obrigatorio erro={erroRazao} {...texto("razao_social")}
              aoSair={() => setErroRazao(c.razao_social.trim() ? null : pf ? "Preencha o nome completo para salvar." : "Preencha a razão social para salvar.")} />
            <CampoTexto rotulo="Nome fantasia" {...texto("nome_fantasia")} />
            <CampoTexto rotulo="Inscrição estadual" {...texto("ie")} />
            <CampoTexto rotulo="Inscrição municipal" {...texto("inscricao_municipal")} />
          </div>
        </fieldset>

        {pf && (
          <fieldset className="cl-grupo">
            <legend className="cl-legenda">Dados pessoais</legend>
            <div className="cl-grade">
              <CampoTexto rotulo="RG" {...texto("rg")} />
              <CampoSugestoes rotulo="Estado civil" valor={c.estado_civil} aoMudar={(v) => mudar("estado_civil", v)} sugestoes={ESTADOS_CIVIS} />
              <CampoSelecao rotulo="Sexo" valor={c.sexo} aoMudar={(v) => mudar("sexo", v)} vazio="Não informado"
                opcoes={[{ valor: "Masculino", rotulo: "Masculino" }, { valor: "Feminino", rotulo: "Feminino" }]} />
              <CampoData rotulo="Data de nascimento" valor={c.data_nascimento} erro={erroData} dica="Pode ficar em branco."
                aoMudar={(v) => {
                  setErroData(v === null ? "Digite a data como dd/mm/aaaa ou deixe em branco." : null);
                  if (v !== null) mudar("data_nascimento", v);
                }} />
              <CampoTexto rotulo="Nacionalidade" {...texto("nacionalidade")} />
              <CampoTexto rotulo="Naturalidade" {...texto("naturalidade")} />
            </div>
          </fieldset>
        )}

        <fieldset className="cl-grupo">
          <legend className="cl-legenda">Endereço</legend>
          <div className="cl-grade">
            <div className="cl-doc">
              <CampoTexto rotulo="CEP" valor={mascara(c.cep, "cep")} placeholder="00000-000"
                aoMudar={(v) => {
                  const m = mascara(v, "cep");
                  mudar("cep", m);
                  // Ao completar 8 números, busca sozinho (spec 6.3, Endereço passo 2).
                  if (m.replace(/\D/g, "").length === 8 && m !== mascara(c.cep, "cep")) buscarCep(m);
                }} />
              <Button variant="soft" size="sm" icon="search" disabled={buscandoCep} onClick={() => buscarCep()}>Buscar CEP</Button>
            </div>
            {buscandoCep && <p className="campo-largo" role="status">Buscando endereço...</p>}
            {erroCep !== null && (
              <div className="campo-largo">
                <MensagemErro erro={erroCep} acoes={<Button variant="soft" size="sm" onClick={() => buscarCep()}>Tentar de novo</Button>} />
              </div>
            )}
            <CampoTexto rotulo="Endereço" {...texto("endereco")} />
            <div ref={caixaNumero}><CampoTexto rotulo="Número" {...texto("numero")} /></div>
            <CampoTexto rotulo="Complemento" {...texto("complemento")} />
            <CampoTexto rotulo="Bairro" {...texto("bairro")} />
            <CampoSelecao rotulo="Estado" valor={c.uf} aoMudar={(v) => mudar("uf", v)} opcoes={opcoesUf} vazio="" />
            <CampoTexto rotulo="Cidade" {...texto("cidade")} />
          </div>
        </fieldset>

        <fieldset className="cl-grupo">
          <legend className="cl-legenda">Contato</legend>
          <div className="cl-grade">
            <CampoTexto rotulo="Telefone" tipo="tel" {...texto("telefone1")} />
            <CampoTexto rotulo="Celular" tipo="tel" {...texto("telefone2")} />
            <CampoTexto rotulo="Site" {...texto("site")} />
            <CampoTexto rotulo="E-mail" tipo="email" {...texto("email1")} />
            <CampoTexto rotulo="Outro e-mail" tipo="email" {...texto("email2")} />
          </div>
        </fieldset>

        <fieldset className="cl-grupo">
          <legend className="cl-legenda">Pessoa de contato</legend>
          <div className="cl-grade">
            <CampoTexto rotulo="Nome" {...texto("contato")} />
            <CampoTexto rotulo="E-mail" tipo="email" {...texto("contato_email")} />
            <CampoTexto rotulo="Telefone" tipo="tel" {...texto("contato_telefone")} />
          </div>
        </fieldset>

        <fieldset className="cl-grupo">
          <legend className="cl-legenda">Representante</legend>
          <div className="cl-grade">
            <CampoSelecao rotulo="Representante" valor={c.representante_id ? String(c.representante_id) : ""} vazio="Sem representante" opcoes={opcoesRep}
              aoMudar={(v) => (v === NOVO_REP ? setRepNovo(true) : mudar("representante_id", v ? Number(v) : null))} />
          </div>
        </fieldset>

        <div className="campo-largo cl-rodape">
          {erroSalvar !== null && <MensagemErro erro={erroSalvar} preservado="O que você digitou foi mantido." />}
          <div className="cl-acoes-linha">
            <Button variant="primary" size="sm" title="Ctrl+S ou F8" aria-keyshortcuts="Control+S F8" disabled={salvando} onClick={salvar}>Salvar</Button>
            {!novo && (
              <Button variant="soft" size="sm" disabled={sujo} title={sujo ? "Salve as alterações antes de gerar a ficha" : "Ctrl+P"} onClick={() => gerarFicha(c)}>Gerar ficha</Button>
            )}
            <Button variant="soft" size="sm" title="Esc" onClick={() => sair()}>Voltar</Button>
            {!novo && sujo && <span className="ink-muted">Salve as alterações antes de gerar a ficha.</span>}
          </div>
        </div>
      </Formulario>

      {verFontes && consulta && (
        <Dialogo aberto largo titulo="Dados de cada serviço" aoVoltar={() => setVerFontes(false)}>
          <p className="ink-muted">O programa consulta 4 serviços e usa o resultado mais comum em cada campo.</p>
          <div className="cl-rolagem">
            <table className="cl-tabela-simples">
              <thead>
                <tr>
                  <th scope="col">Campo</th>
                  {consulta.fontes.map((f) => (
                    <th key={f.nome} scope="col">
                      {f.nome}
                      <span className="cl-fonte-info">{f.valores ? `${f.tempo_ms} ms` : `${f.erro} (${f.tempo_ms} ms)`}</span>
                      {f.valores && (
                        <Button variant="soft" size="sm" aria-label={`Usar só ${f.nome}`} onClick={() => { mostrarPropostas(consulta, f.propostas, f.nome); setVerFontes(false); }}>Usar só esta fonte</Button>
                      )}
                    </th>
                  ))}
                  <th scope="col">Resultado mais comum</th>
                  <th scope="col">Iguais</th>
                </tr>
              </thead>
              <tbody>
                {consulta.rotulos.map((rotulo, i) => (
                  <tr key={rotulo}>
                    <th scope="row">{rotulo}</th>
                    {consulta.fontes.map((f) => {
                      const v = f.valores?.[i] ?? "";
                      const diferente = v.trim() !== "" && !mesmoValor(v, consulta.consolidado[i].valor);
                      return <td key={f.nome}>{v}{diferente && <strong> (diferente)</strong>}</td>;
                    })}
                    <td><strong>{consulta.consolidado[i].valor}</strong></td>
                    <td>{consulta.consolidado[i].total ? `${consulta.consolidado[i].concordam} de ${consulta.consolidado[i].total}` : "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Dialogo>
      )}

      <Dialogo aberto={!!trocaCep} titulo="Trocar o endereço?" rotuloVoltar="Manter o atual" aoVoltar={() => trocaCep && aplicarCep(trocaCep, false)}
        acoes={<Button variant="soft" size="sm" onClick={() => trocaCep && aplicarCep(trocaCep, true)}>Trocar</Button>}>
        {trocaCep && c.endereco.trim() && !mesmoValor(c.endereco, trocaCep.endereco) && <p>Trocar "{c.endereco}" por "{trocaCep.endereco}"?</p>}
        {trocaCep && c.bairro.trim() && !mesmoValor(c.bairro, trocaCep.bairro) && <p>Trocar o bairro "{c.bairro}" por "{trocaCep.bairro}"?</p>}
        <p className="ink-muted">Cidade, estado e CEP são preenchidos de qualquer forma. Número e complemento não mudam.</p>
      </Dialogo>

      <Dialogo aberto={pedirTipo !== null} titulo={pedirTipo === FISICA ? "Trocar para pessoa física?" : "Trocar para empresa?"} aoVoltar={() => setPedirTipo(null)}
        acoes={<Button variant="danger" size="sm" onClick={() => pedirTipo !== null && aplicarTipo(pedirTipo)}>{pedirTipo === FISICA ? "Trocar para pessoa física" : "Trocar para empresa"}</Button>}>
        <p>O {nomeDoc} digitado será apagado.</p>
      </Dialogo>

      <Dialogo aberto={!!pedirDescarte} titulo="Descartar as alterações deste cliente?" rotuloVoltar="Continuar editando" aoVoltar={() => setPedirDescarte(null)}
        acoes={<Button variant="danger" size="sm" onClick={() => { const f = pedirDescarte; setPedirDescarte(null); f?.(); }}>Descartar</Button>}>
        <p>O que você mudou desde que abriu a ficha não será salvo.</p>
      </Dialogo>

      {repNovo && (
        <FormRepresentante inicial={null} lista={representantes} aoVoltar={() => setRepNovo(false)}
          aoSalvo={async (id) => {
            setRepNovo(false);
            await recarregarReps();
            mudar("representante_id", id);
          }} />
      )}
    </div>
  );
}
