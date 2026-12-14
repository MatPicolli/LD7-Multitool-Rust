import { useEffect, useRef } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button } from "./relevo";

export type DadosAnteriores = { pasta: string; arquivo: string; alterado_em: string };

/**
 * Primeira execução (spec 3.3, passo 1): não há dados.db na pasta do programa, mas há o da versão anterior.
 * Nada é criado nem copiado antes da escolha. Mostra a pasta para a pessoa notar se pôs o programa no lugar errado.
 */
export default function PrimeiraExecucao({ dados, escolher }: { dados: DadosAnteriores; escolher: (trazer: boolean) => void }) {
  const titulo = useRef<HTMLHeadingElement>(null);
  // Foco no título, não num botão: um Enter distraído não decide por ninguém.
  useEffect(() => titulo.current?.focus(), []);
  return (
    <section className="abrindo" aria-labelledby="primeira-titulo">
      <h1 id="primeira-titulo" ref={titulo} tabIndex={-1} className="title">Encontramos dados de uma versão anterior</h1>
      <p>Última alteração em {dados.alterado_em || "data desconhecida"}. Usar esses dados?</p>
      <dl>
        <dt className="ink-muted">O programa procura os dados nesta pasta, e não há dados nela</dt>
        <dd className="caminho-curto">{dados.pasta}</dd>
        <dt className="ink-muted">Dados da versão anterior</dt>
        <dd className="caminho-curto">{dados.arquivo}</dd>
      </dl>
      <p className="ink-muted">Se esta não é a pasta onde o programa costuma ficar, feche e mova o programa para a pasta certa. 'Usar dados anteriores' copia os dados para esta pasta e o original continua onde está.</p>
      <div className="painel-acoes" style={{ marginTop: "var(--space-6)" }}>
        <Button variant="primary" onClick={() => escolher(true)}>Usar dados anteriores</Button>
        <Button variant="soft" onClick={() => escolher(false)}>Começar do zero</Button>
        <Button variant="soft" onClick={() => getCurrentWindow().close()}>Fechar</Button>
      </div>
    </section>
  );
}
