import { useEffect, useState } from "react";
import { Button } from "../../relevo";
import { CampoPasta, Situacao, chamar, lerAjustes, plural, salvarAjuste, useAvisos, type PropsAjustes } from "../../comum";
import { CHAVE_RAIZ, type Estado } from "./tipos";

/** Pasta das notas de compra: gravação automática ao escolher (spec 3.4); pasta preenchida precisa existir. */
export default function AjustesModulo({ atualizarInicio }: PropsAjustes) {
  const { avisar, avisarErro } = useAvisos();
  const [raiz, setRaiz] = useState("");
  const [est, setEst] = useState<Estado | null>(null);

  const conferir = (r: string) => chamar<Estado>("notas-compra", "estado", { raiz: r }).then((e) => { setEst(e); return e; });

  useEffect(() => {
    lerAjustes([CHAVE_RAIZ]).then((a) => { setRaiz(a[CHAVE_RAIZ] ?? ""); return conferir(a[CHAVE_RAIZ] ?? ""); }).catch(avisarErro);
  }, []);

  const salvar = async (novo: string) => {
    const antes = raiz;
    try {
      const e = await conferir(novo);
      setRaiz(novo);
      if (e.situacao === "fora-do-ar") return; // não salva: o campo mostra o problema
      await salvarAjuste(CHAVE_RAIZ, novo);
      atualizarInicio();
      avisar(novo ? "Pasta das notas de compra salva." : "Pasta das notas de compra tirada dos ajustes. Nada foi apagado do disco.", {
        desfazer: async () => {
          await salvarAjuste(CHAVE_RAIZ, antes);
          setRaiz(antes);
          await conferir(antes);
          atualizarInicio();
        },
      });
    } catch (x) {
      avisarErro(x);
    }
  };

  const criar = async () => {
    try {
      await chamar("notas-compra", "criar_pasta_fotos", { raiz });
      await conferir(raiz);
      atualizarInicio();
    } catch (x) {
      avisarErro(x);
    }
  };

  return (
    <div className="ajustes-grade">
      <CampoPasta
        rotulo="Pasta das notas de compra"
        tituloDialogo="Escolha a pasta onde ficam as notas de compra"
        valor={raiz}
        aoMudar={salvar}
        erro={est?.situacao === "fora-do-ar" ? "Não encontramos esta pasta. Use Escolher pasta." : null}
        dica="Dentro dela ficam a pasta onde chegam as fotos novas e uma pasta por fornecedor. Cada nota é guardada por ano e data."
      />
      <div aria-live="polite">
        {est?.situacao === "pronta" && (
          <Situacao tom="sucesso">
            Pasta certa: {plural(est.fotos.length, "foto", "fotos")} para separar, {plural(est.fornecedores.length, "fornecedor", "fornecedores")}.
          </Situacao>
        )}
        {est?.situacao === "sem-fotos-novas" && (
          <p className="campo-linha">
            <Situacao tom="aviso">Falta a pasta de fotos novas.</Situacao>
            <Button variant="soft" size="sm" onClick={criar}>Criar pasta</Button>
          </p>
        )}
      </div>
      {raiz && <p><Button variant="soft" size="sm" onClick={() => salvar("")}>Tirar pasta</Button></p>}
    </div>
  );
}
