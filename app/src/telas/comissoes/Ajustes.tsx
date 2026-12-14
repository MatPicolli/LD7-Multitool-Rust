import { useEffect, useState } from "react";
import { Button } from "../../relevo";
import { CampoNumero, CampoTexto, abrirArquivo, chamar, lerAjustes, lerDinheiro, salvarAjuste, useAvisos, type PropsAjustes } from "../../comum";
import { TITULO_PADRAO } from "./Imprimir";

const PCT = "comissoes_percentual_padrao";
const LINHAS = "comissoes_linhas_em_branco";
const TITULO = "comissoes_titulo_impressao";

/** Ajustes › Comissões: % padrão, impressão e pastas dos PDFs. Grava ao sair de cada campo. */
export default function AjustesModulo(_: PropsAjustes) {
  const { avisar, avisarErro } = useAvisos();
  const [pct, setPct] = useState("10");
  const [linhas, setLinhas] = useState("50");
  const [titulo, setTitulo] = useState(TITULO_PADRAO);
  const [salvos, setSalvos] = useState<Record<string, string>>({});
  const [erros, setErros] = useState<Record<string, string>>({});
  const [pastas, setPastas] = useState<string[]>([]);

  useEffect(() => {
    lerAjustes([PCT, LINHAS, TITULO]).then((a) => {
      const p = a[PCT]?.trim() || "10";
      const l = a[LINHAS]?.trim() || "50";
      const t = a[TITULO]?.trim() || TITULO_PADRAO;
      setPct(p.replace(".", ","));
      setLinhas(l);
      setTitulo(t);
      setSalvos({ [PCT]: p, [LINHAS]: l, [TITULO]: t });
    }).catch(avisarErro);
    chamar<string[]>("comissoes", "pastas").then(setPastas).catch(() => setPastas([]));
  }, []);

  const gravar = async (chave: string, valor: string | null, problema: string, aviso: string) => {
    if (valor === null) return setErros((e) => ({ ...e, [chave]: problema }));
    setErros((e) => ({ ...e, [chave]: "" }));
    if (salvos[chave] === valor) return;
    try {
      await salvarAjuste(chave, valor);
      setSalvos((s) => ({ ...s, [chave]: valor }));
      avisar(aviso);
    } catch (e) {
      avisarErro(e);
    }
  };

  const pctLido = lerDinheiro(pct);
  const pctValido = pctLido && Number(pctLido) > 0 && Number(pctLido) <= 100 ? pctLido : null;
  const linhasValidas = linhas !== "" && Number(linhas) <= 1000 ? String(Number(linhas)) : null;

  return (
    <div className="formulario">
      <CampoTexto rotulo="Comissão padrão (%)" valor={pct} aoMudar={setPct} erro={erros[PCT]}
        dica="Usada nas vendas novas e na importação. Vendas já lançadas mantêm o percentual de quando foram lançadas."
        aoSair={() => gravar(PCT, pctValido, "Digite a comissão em %, maior que 0 e até 100.", `Comissão padrão salva: ${pct}%.`)} />
      <CampoNumero rotulo="Linhas em branco na impressão" valor={linhas} maximo={4} aoMudar={setLinhas} erro={erros[LINHAS]}
        dica="Linhas para preencher à mão no fim da tabela impressa (0 a 1000)."
        aoSair={() => gravar(LINHAS, linhasValidas, "Digite de 0 a 1000 linhas.", "Linhas em branco salvas.")} />
      <CampoTexto rotulo="Título da impressão" valor={titulo} aoMudar={setTitulo} dica="Vai no alto da primeira folha. Dá para mudar na hora de imprimir."
        aoSair={() => gravar(TITULO, titulo.trim() || TITULO_PADRAO, "", "Título da impressão salvo.")} />
      {pastas.length === 2 && (
        <div className="campo campo-largo">
          <span className="campo-rotulo">Pastas dos PDFs</span>
          {[["Tabelas impressas", pastas[0]], ["Fechamentos", pastas[1]]].map(([nome, pasta]) => (
            <span key={nome} className="campo-linha">
              <span>{nome}: <span className="caminho caminho-curto">{pasta}</span></span>
              <Button variant="soft" size="sm" onClick={() => abrirArquivo(pasta).catch(() => avisarErro("Esta pasta ainda não existe. Ela é criada no primeiro PDF."))}>Abrir pasta</Button>
            </span>
          ))}
        </div>
      )}
    </div>
  );
}
