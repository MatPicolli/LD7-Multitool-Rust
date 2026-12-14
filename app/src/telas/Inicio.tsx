import { Alert, Badge, Button, Card, Icon } from "../relevo";
import { GRUPOS, type Modulo, type ModuloId } from "../modulos";
import { MensagemErro, Situacao, dispensarDadosTrazidos, plural, pularPasso, useAvisos, type Passo, type Pendencia } from "../comum";
import type { EstadoInicio } from "../App";

const hoje = new Intl.DateTimeFormat("pt-BR", { weekday: "long", day: "numeric", month: "long" }).format(new Date());

interface Props {
  estado: EstadoInicio;
  verificar: () => void;
  abrir: (id: ModuloId, filtro?: string) => void;
}

export default function Inicio({ estado, verificar, abrir }: Props) {
  const { avisarErro } = useAvisos();
  const dados = estado.tipo === "pronto" ? estado.dados : null;
  const pend = dados?.pendencias ?? [];
  // O cartão mais urgente leva o único destaque da tela (spec 5.10).
  const urgente = (pend.find((p) => p.tom === "perigo") ?? pend[0])?.modulo;

  const depois = (p: Promise<unknown>) => p.then(verificar).catch(avisarErro);

  return (
    <div className="inicio">
      <header className="tela-topo">
        <div>
          <p className="caption">{hoje}</p>
          <h1 className="display">Início</h1>
        </div>
        <Button variant="soft" size="sm" onClick={verificar} disabled={estado.tipo === "verificando"} aria-keyshortcuts="F5">
          Verificar de novo
        </Button>
      </header>

      <div aria-live="polite">
        {estado.tipo === "verificando" && <p className="ink-muted">Verificando…</p>}
        {estado.tipo === "erro" && (
          <MensagemErro erro={estado.erro} acoes={<Button variant="soft" size="sm" onClick={verificar}>Tentar de novo</Button>} />
        )}
        {dados && dados.falhas.length > 0 && (
          <Alert tone="warning" title="Algumas verificações não funcionaram">
            {dados.falhas.join(" · ")}
          </Alert>
        )}
      </div>

      {dados && dados.para_comecar.length > 0 && (
        <ParaComecar passos={dados.para_comecar} abrir={abrir} pular={(id) => depois(pularPasso(id))} />
      )}

      {dados && (dados.avisos.length > 0 || dados.dados_trazidos) && (
        <section className="inicio-secao" aria-labelledby="sec-avisos">
          <h2 id="sec-avisos" className="title">Avisos do programa</h2>
          <Card>
            <ul className="pendencias">
              {dados.dados_trazidos && (
                <li className="pendencia pendencia-info">
                  <Icon name="info" />
                  <span className="pendencia-frase">Seus dados da versão anterior foram trazidos ({dados.dados_trazidos}). O arquivo original continua na pasta antiga.</span>
                  <Button variant="soft" size="sm" onClick={() => depois(dispensarDadosTrazidos())}>Entendi</Button>
                </li>
              )}
              {dados.avisos.map((a, i) => (
                <li key={i} className={"pendencia pendencia-" + a.tom}>
                  <Icon name="alert" label={a.tom === "perigo" ? "Problema" : "Atenção"} />
                  <span className="pendencia-frase">
                    {a.frase}
                    {a.valor && <span className="pendencia-valor caminho-curto" title={a.valor}> · {a.valor}</span>}
                  </span>
                  <Button variant="soft" size="sm" onClick={() => abrir(a.modulo, a.filtro ?? undefined)}>{a.acao}</Button>
                </li>
              ))}
            </ul>
          </Card>
        </section>
      )}

      {GRUPOS.map((g) => (
        <section key={g.nome} className="inicio-secao" aria-labelledby={`sec-${g.nome}`}>
          <h2 id={`sec-${g.nome}`} className="title">{g.nome}</h2>
          <div className="inicio-grade">
            {g.modulos.map((m) => (
              <CartaoModulo key={m.id} modulo={m} estado={estado} destaque={m.id === urgente} pendencias={pend.filter((p) => p.modulo === m.id)} abrir={abrir} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}

function ParaComecar({ passos, abrir, pular }: { passos: Passo[]; abrir: Props["abrir"]; pular: (id: string) => void }) {
  const empresas = [...new Set(passos.map((p) => p.empresa))];
  return (
    <section className="inicio-secao" aria-labelledby="sec-comecar">
      <h2 id="sec-comecar" className="title">Para começar</h2>
      <p className="ink-muted">O que falta configurar. Esta lista some quando tudo estiver feito; dá para trazê-la de volta em Ajustes.</p>
      <div className="inicio-grade">
        {empresas.map((e) => (
          <Card key={e} title={e}>
            <ul className="passos">
              {passos.filter((p) => p.empresa === e).map((p) => (
                <li key={p.id} className="passo">
                  {p.feito ? <Situacao tom="sucesso">Feito</Situacao> : p.pulado ? <Situacao tom="neutro" icone="minus">Pulado</Situacao> : <Situacao tom="aviso">Falta</Situacao>}
                  <span className="passo-frase">{p.frase}</span>
                  {!p.feito && (
                    <span className="passo-acoes">
                      <Button variant="soft" size="sm" onClick={() => abrir(p.modulo, p.filtro ?? undefined)}>{p.acao}</Button>
                      {!p.pulado && <Button variant="soft" size="sm" aria-label={`Pular: ${p.frase}`} onClick={() => pular(p.id)}>Pular</Button>}
                    </span>
                  )}
                </li>
              ))}
            </ul>
          </Card>
        ))}
      </div>
    </section>
  );
}

function CartaoModulo({ modulo, estado, pendencias, destaque, abrir }: { modulo: Modulo; estado: EstadoInicio; pendencias: Pendencia[]; destaque: boolean; abrir: Props["abrir"] }) {
  const verifica = estado.tipo === "pronto" && estado.dados.verificados.includes(modulo.id);
  const semVerificacao = estado.tipo === "pronto" && !verifica;
  const perigo = pendencias.some((p) => p.tom === "perigo");
  const selo = !verifica ? null : pendencias.length === 0 ? (
    <Badge tone="success" icon="check">Em dia</Badge>
  ) : (
    <Badge tone={perigo ? "danger" : "warning"} icon="alert">{plural(pendencias.length, "pendência", "pendências")}</Badge>
  );
  const primeira = pendencias[0];

  return (
    <Card
      title={modulo.nome}
      aside={selo}
      actions={
        <Button
          variant={destaque ? "primary" : "soft"}
          size="sm"
          icon="chevron-right"
          onClick={() => abrir(modulo.id, primeira?.filtro ?? undefined)}
          aria-label={`${primeira?.acao ?? "Abrir"} — ${modulo.nome}`}
        >
          {primeira?.acao ?? "Abrir"}
        </Button>
      }
    >
      {estado.tipo === "verificando" ? (
        <p className="ink-muted">Verificando…</p>
      ) : semVerificacao ? (
        <p className="ink-muted">Ainda sem verificações automáticas.</p>
      ) : pendencias.length === 0 ? (
        <p className="ink-muted">Nada pendente.</p>
      ) : (
        <ul className="pendencias">
          {pendencias.map((p, i) => (
            <li key={i} className={"pendencia pendencia-" + p.tom}>
              <Icon name="alert" label={p.tom === "perigo" ? "Atrasado" : "Atenção"} />
              {p.filtro && pendencias.length > 1 ? (
                <button type="button" className="pendencia-frase pendencia-link" onClick={() => abrir(modulo.id, p.filtro ?? undefined)}>{p.frase}</button>
              ) : (
                <span className="pendencia-frase">{p.frase}</span>
              )}
              {p.valor && <span className="pendencia-valor">{p.valor}</span>}
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}
