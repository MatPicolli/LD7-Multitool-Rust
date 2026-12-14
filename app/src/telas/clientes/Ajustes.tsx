import { useEffect, useState } from "react";
import { Button } from "../../relevo";
import { MensagemErro, mostrarNaPasta, abrirArquivo, type PropsAjustes } from "../../comum";
import { cl } from "./tipos";

// Ajustes de Clientes (spec 6.3, Configurações): o resto é automático (fontes de CNPJ, tempos, formato do CSV).
export default function AjustesModulo({ abrir }: PropsAjustes) {
  const [pasta, setPasta] = useState<string | null>(null);
  const [erro, setErro] = useState<unknown>(null);

  useEffect(() => {
    cl<string>("pasta_fichas").then(setPasta, setErro);
  }, []);

  return (
    <div className="cl-ajustes">
      <h3 className="cl-sub">Pasta das fichas</h3>
      <p className="ink-muted">As fichas em PDF ficam em uma pasta 'Fichas_Cadastrais' ao lado dos dados do programa.</p>
      {pasta && <p><code>{pasta}</code></p>}
      {erro !== null && <MensagemErro erro={erro} />}
      <div className="cl-acoes-linha">
        <Button variant="soft" size="sm" disabled={!pasta} onClick={() => pasta && abrirArquivo(pasta).catch(setErro)}>Abrir pasta</Button>
        <Button variant="soft" size="sm" disabled={!pasta} onClick={() => pasta && mostrarNaPasta(pasta).catch(setErro)}>Mostrar no Explorer</Button>
      </div>
      <h3 className="cl-sub">Importar clientes</h3>
      <p className="ink-muted">Para trazer clientes de uma planilha (CSV), use 'Mais › Importar clientes' na tela de Clientes.</p>
      <div className="cl-acoes-linha">
        <Button variant="soft" size="sm" onClick={() => abrir("clientes", "importar")}>Importar clientes</Button>
      </div>
    </div>
  );
}
