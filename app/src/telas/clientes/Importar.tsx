import { useState } from "react";
import { Button } from "../../relevo";
import { Dialogo, MensagemErro, Situacao, documento, escolherArquivos, plural, type Tom } from "../../comum";
import { cl } from "./tipos";

interface Previa {
  linhas: { linha: number; codigo: string; razao_social: string; documento: string; representante: string; situacao: string; tom: Tom; importavel: boolean }[];
  importaveis: number;
  representantes_novos: string[];
  resumo: string;
}

export interface Resultado {
  clientes: number[];
  representantes: number[];
  resumo: string;
  /** Volta inteiro no 'Desfazer' para o Rust saber se alguém mexeu nos importados. */
  retratos: string[];
}

const COLUNAS = "código, razão social, nome fantasia, CPF/CNPJ, IE, endereço, CEP, UF, cidade, bairro, e-mail 1, e-mail 2, telefone 1, telefone 2 (vira Celular), contato, e-mail do contato, telefone do contato, representante";

/** 'Mais › Importar clientes' (spec 6.3, Importar clientes): escolher, prévia obrigatória, importar. */
export function Importar({ aoVoltar, aoImportado }: { aoVoltar: () => void; aoImportado: (r: Resultado) => void }) {
  const [caminho, setCaminho] = useState<string | null>(null);
  const [previa, setPrevia] = useState<Previa | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState(false);
  const [ajuda, setAjuda] = useState(false);

  const escolher = async () => {
    const [arq] = await escolherArquivos("Escolher a lista de clientes", [{ nome: "Lista de clientes (CSV)", extensoes: ["csv", "txt"] }]);
    if (!arq) return;
    setCaminho(arq);
    setPrevia(null);
    setErro(null);
    setOcupado(true);
    try {
      setPrevia(await cl<Previa>("ler_importacao", { caminho: arq }));
    } catch (e) {
      setErro(e);
    } finally {
      setOcupado(false);
    }
  };

  const importar = async () => {
    if (!caminho || ocupado) return;
    setOcupado(true);
    setErro(null);
    try {
      aoImportado(await cl<Resultado>("importar", { caminho }));
    } catch (e) {
      setErro(e);
    } finally {
      setOcupado(false);
    }
  };

  return (
    <Dialogo aberto largo titulo="Importar clientes" aoVoltar={aoVoltar}
      acoes={
        <>
          <Button variant="soft" size="sm" disabled={ocupado} onClick={escolher}>{caminho ? "Escolher outro arquivo" : "Escolher arquivo"}</Button>
          {previa && previa.importaveis > 0 && (
            <Button variant="primary" size="sm" disabled={ocupado} onClick={importar}>
              Importar {plural(previa.importaveis, "cliente", "clientes")}
            </Button>
          )}
        </>
      }>
      <p>Escolha um arquivo CSV com a lista de clientes. Antes de gravar, o programa mostra o que vai ser importado. Nenhum cliente já cadastrado é alterado.</p>
      <details open={ajuda} onToggle={(e) => setAjuda(e.currentTarget.open)}>
        <summary>Como deve ser o arquivo?</summary>
        <p>Um arquivo CSV (Excel: 'Salvar como' › 'CSV'), separado por vírgula ou ponto e vírgula. Com linha de títulos, as colunas são achadas pelo nome; sem ela, a ordem é:</p>
        <p className="ink-muted">{COLUNAS}.</p>
        <p>Só a razão social é obrigatória. Código em branco: o programa cria. Representante que não existe é criado só com o nome.</p>
      </details>
      {ocupado && <p role="status">{previa ? "Importando..." : "Lendo o arquivo..."}</p>}
      {erro !== null && (
        <MensagemErro erro={erro} acoes={<Button variant="soft" size="sm" onClick={() => setAjuda(true)}>Como deve ser o arquivo?</Button>} />
      )}
      {previa && (
        <>
          <p><strong>{previa.resumo}</strong></p>
          {previa.representantes_novos.length > 0 && (
            <p>Representantes que serão criados: {previa.representantes_novos.join(", ")}.</p>
          )}
          <div className="cl-rolagem cl-previa">
            <table className="cl-tabela-simples">
              <thead>
                <tr><th scope="col">Linha</th><th scope="col">Código</th><th scope="col">Razão social</th><th scope="col">CPF/CNPJ</th><th scope="col">Representante</th><th scope="col">Situação</th></tr>
              </thead>
              <tbody>
                {previa.linhas.map((l) => (
                  <tr key={l.linha}>
                    <td>{l.linha}</td>
                    <td>{l.codigo}</td>
                    <td>{l.razao_social}</td>
                    <td>{documento(l.documento)}</td>
                    <td>{l.representante}</td>
                    <td><Situacao tom={l.tom}>{l.situacao}</Situacao></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </Dialogo>
  );
}
