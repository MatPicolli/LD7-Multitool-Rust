import { useEffect, useState } from "react";
import { Button, Card, Tabs } from "../relevo";
import { AJUSTES, GRUPOS, type ModuloComDados } from "../modulos";
import { abrirArquivo, caminhoDados, caminhoRegistro, CampoSelecao, mostrarNaPasta, retomarParaComecar, useAvisos, type PropsTela } from "../comum";
import { aplicarTamanho, TAMANHOS, tamanhoAtual } from "../tamanho";
import { TELAS } from ".";
import Lixeira from "./Lixeira";

const MODULOS = GRUPOS.flatMap((g) => g.modulos) as { id: ModuloComDados; nome: string }[];
type Secao = "geral" | "lixeira" | ModuloComDados;

/** Ajustes: Geral, Lixeira e a seção de cada módulo. O filtro de abertura escolhe a seção ("lixeira", "boletos"…). */
export default function Ajustes({ filtro, pedido, abrir, atualizarInicio }: PropsTela) {
  const [secao, setSecao] = useState<Secao>("geral");
  useEffect(() => {
    if (filtro === "lixeira" || filtro === "geral" || MODULOS.some((m) => m.id === filtro)) setSecao(filtro as Secao);
  }, [filtro, pedido]);

  const itens = [{ value: "geral", label: "Geral" }, ...MODULOS.map((m) => ({ value: m.id, label: m.nome })), { value: "lixeira", label: "Lixeira" }];
  const SecaoModulo = secao in TELAS ? TELAS[secao as ModuloComDados].Ajustes : null;

  return (
    <div>
      <header className="tela-topo">
        <div>
          <h1 className="display">Ajustes</h1>
          <p className="ink-muted">{AJUSTES.paraQueServe}</p>
        </div>
      </header>
      <Tabs items={itens} value={secao} onChange={(v) => setSecao(v as Secao)} aria-label="Seções dos ajustes" className="ajustes-abas" />
      <section className="ajustes-secao" aria-label={itens.find((i) => i.value === secao)?.label}>
        {secao === "geral" ? (
          <Geral atualizarInicio={atualizarInicio} abrirInicio={() => abrir("inicio")} />
        ) : secao === "lixeira" ? (
          <Lixeira atualizarInicio={atualizarInicio} />
        ) : (
          SecaoModulo && <SecaoModulo abrir={abrir} atualizarInicio={atualizarInicio} />
        )}
      </section>
    </div>
  );
}

function Geral({ atualizarInicio, abrirInicio }: { atualizarInicio: () => void; abrirInicio: () => void }) {
  const { avisar, avisarErro } = useAvisos();
  const [caminho, setCaminho] = useState("…");
  const [registro, setRegistro] = useState<string | null>(null);
  const [tamanho, setTamanho] = useState(tamanhoAtual);
  useEffect(() => {
    caminhoDados().then(setCaminho).catch((e) => setCaminho(String(e)));
    caminhoRegistro().then(setRegistro).catch(() => {});
  }, []);

  return (
    <div className="ajustes-grade">
      <Card title="Tamanho da tela" subtitle="Diminua se tudo parecer grande demais, por exemplo com o Windows em 150%. Vale só para este computador.">
        <CampoSelecao rotulo="Tamanho" valor={String(tamanho)} opcoes={TAMANHOS.map((t) => ({ valor: String(t), rotulo: t === 100 ? "100% (padrão)" : `${t}%` }))}
          aoMudar={(v) => { setTamanho(Number(v)); aplicarTamanho(Number(v)); }} />
      </Card>
      <Card
        title="Onde estão os dados"
        subtitle="Todos os cadastros ficam neste arquivo. Copiar a pasta do programa leva tudo junto."
        actions={<Button variant="soft" size="sm" onClick={() => mostrarNaPasta(caminho).catch(avisarErro)}>Abrir pasta</Button>}
      >
        <p className="caminho">{caminho}</p>
      </Card>
      <Card
        title="Registro de erros"
        subtitle="Detalhes técnicos dos erros, para quem for ajudar. Fica ao lado do arquivo de dados."
        actions={registro ? <Button variant="soft" size="sm" onClick={() => abrirArquivo(registro).catch(avisarErro)}>Abrir registro</Button> : undefined}
      >
        <p className="ink-muted">{registro ? "Há erros registrados." : "Nenhum erro registrado."}</p>
      </Card>
      <Card
        title="Para começar"
        subtitle="A lista do Início com o que falta configurar."
        actions={
          <Button variant="soft" size="sm" onClick={() => retomarParaComecar().then(() => { atualizarInicio(); avisar("A lista Para começar voltou ao Início.", { acoes: [{ rotulo: "Ver no Início", aoClicar: abrirInicio }] }); }).catch(avisarErro)}>
            Mostrar de novo
          </Button>
        }
      />
    </div>
  );
}
