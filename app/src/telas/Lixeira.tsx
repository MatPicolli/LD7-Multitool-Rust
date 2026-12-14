import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "../relevo";
import { porId } from "../modulos";
import {
  BarraAcoes, Confirmar, EstadoVazio, Menu, MensagemErro, Situacao, Tabela, esvaziarLixeira, excluirAgora, listarLixeira,
  plural, restaurarDaLixeira, useAvisos, type Chave, type Coluna, type ItemLixeira,
} from "../comum";

const chaveDe = (i: ItemLixeira) => `${i.tabela}:${i.id}`;

/** Lixeira (spec 5.18): o que é, de onde veio, quando foi excluído, quantos dias faltam; 'Restaurar' e 'Excluir agora'. */
export default function Lixeira({ atualizarInicio }: { atualizarInicio: () => void }) {
  const { avisar, avisarErro } = useAvisos();
  const [itens, setItens] = useState<ItemLixeira[] | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [selecao, setSelecao] = useState<Set<Chave>>(new Set());
  const [confirmar, setConfirmar] = useState<"excluir" | "esvaziar" | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);

  const carregar = useCallback(() => {
    listarLixeira().then((l) => { setItens(l); setErro(null); }).catch(setErro);
  }, []);
  useEffect(carregar, [carregar]);

  const escolhidos = (itens ?? []).filter((i) => selecao.has(chaveDe(i)));
  const depois = () => { setSelecao(new Set()); carregar(); atualizarInicio(); };

  const restaurar = async () => {
    try {
      // Agrupa por tabela: uma chamada restaura todos daquela tabela com os filhos que foram junto.
      const porTabela = new Map<ItemLixeira["tabela"], number[]>();
      escolhidos.forEach((i) => porTabela.set(i.tabela, [...(porTabela.get(i.tabela) ?? []), i.id]));
      for (const [t, ids] of porTabela) await restaurarDaLixeira(t, ids);
      avisar(escolhidos.length === 1 ? `${escolhidos[0].o_que} foi restaurado.` : `${plural(escolhidos.length, "item restaurado", "itens restaurados")}.`);
      depois();
    } catch (e) {
      avisarErro(e);
    }
  };

  const apagar = async () => {
    setOcupado(true);
    try {
      if (confirmar === "esvaziar") await esvaziarLixeira();
      else for (const i of escolhidos) await excluirAgora(i.tabela, i.id);
      avisar(confirmar === "esvaziar" ? "A Lixeira foi esvaziada." : `${plural(escolhidos.length, "item excluído", "itens excluídos")} de vez.`);
      depois();
    } catch (e) {
      avisarErro(e);
    } finally {
      setOcupado(false);
      setConfirmar(null);
    }
  };

  const nada = escolhidos.length === 0 ? "Escolha um item na lista" : undefined;
  const acoesMenu = [
    { rotulo: "Restaurar", aoClicar: restaurar, indisponivel: nada },
    { rotulo: "Excluir agora", aoClicar: () => setConfirmar("excluir"), indisponivel: nada, perigo: true },
  ];

  const colunas: Coluna<ItemLixeira>[] = [
    { id: "o-que", titulo: "O que é", celula: (i) => <>{i.o_que}{i.junto && <span className="ink-muted"> · {i.junto}</span>}</> },
    { id: "de-onde", titulo: "De onde", largura: "14rem", celula: (i) => `${porId(i.modulo).nome} · ${i.de_onde}` },
    { id: "valor", titulo: "Valor", largura: "9rem", alinhar: "fim", celula: (i) => i.valor ?? "" },
    { id: "quando", titulo: "Excluído em", largura: "11rem", celula: (i) => i.quando },
    {
      id: "prazo", titulo: "Apagado em", largura: "10rem",
      celula: (i) => <Situacao tom={i.dias_restantes <= 3 ? "aviso" : "neutro"}>{i.dias_restantes <= 0 ? "Hoje" : plural(i.dias_restantes, "dia", "dias")}</Situacao>,
    },
  ];

  if (erro) return <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={carregar}>Tentar de novo</Button>} />;
  if (!itens) return <p className="ink-muted">Carregando…</p>;

  return (
    <div>
      <p className="ink-muted">O que você exclui fica aqui por 30 dias e depois é apagado de vez. PDFs e fotos nunca são apagados.</p>
      <p className="ink-muted lixeira-explica">
        Antes dessa limpeza, o programa guarda uma cópia dos dados.{" "}
        <Button variant="soft" size="sm" onClick={() => invoke("lixeira_abrir_copias").catch(avisarErro)}>Abrir pasta das cópias</Button>
      </p>
      <BarraAcoes
        acoes={[{ rotulo: "Restaurar", aoClicar: restaurar, indisponivel: nada }, { rotulo: "Excluir agora", aoClicar: () => setConfirmar("excluir"), indisponivel: nada, perigo: true }]}
        mais={itens.length ? [{ rotulo: "Esvaziar a Lixeira", aoClicar: () => setConfirmar("esvaziar"), perigo: true }] : []}
        resumo={escolhidos.length ? plural(escolhidos.length, "selecionado", "selecionados") : undefined}
      />
      <Tabela
        rotulo="Itens na Lixeira"
        colunas={colunas}
        linhas={itens}
        chave={chaveDe}
        selecionadas={selecao}
        aoSelecionar={setSelecao}
        multipla
        nomeLinha={(i) => i.o_que}
        aoExcluir={() => escolhidos.length && setConfirmar("excluir")}
        aoMenu={(_, p) => setMenu(p)}
        vazio={<EstadoVazio caso="em-dia" titulo="A Lixeira está vazia" texto="O que você excluir nos módulos aparece aqui por 30 dias." />}
      />
      {menu && <Menu acoes={acoesMenu} posicao={menu} aoFechar={() => setMenu(null)} />}
      <Confirmar
        aberto={confirmar !== null}
        titulo={confirmar === "esvaziar" ? "Esvaziar a Lixeira?" : escolhidos.length === 1 ? `Excluir de vez ${escolhidos[0].o_que}?` : `Excluir de vez ${plural(escolhidos.length, "item", "itens")}?`}
        perigo={confirmar === "esvaziar" ? "Esvaziar a Lixeira" : escolhidos.length === 1 ? "Excluir agora" : `Excluir ${plural(escolhidos.length, "item", "itens")}`}
        ocupado={ocupado}
        aoConfirmar={apagar}
        aoVoltar={() => setConfirmar(null)}
      >
        <p>
          {confirmar === "esvaziar"
            ? `${plural(itens.length, "item vai ser apagado", "itens vão ser apagados")} de vez, junto com o que foi excluído com eles.`
            : "O que foi excluído junto também é apagado de vez."}{" "}
          Isso não pode ser desfeito. PDFs e fotos continuam nas pastas.
        </p>
      </Confirmar>
    </div>
  );
}
