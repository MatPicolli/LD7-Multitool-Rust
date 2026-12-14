// Ajustes de Boletos: a pasta dos boletos (uma só, a mesma do Enviar notas), a pasta das notas e o texto do e-mail.
import { useEffect, useRef, useState } from "react";
import { Button, Card } from "../../relevo";
import { CampoAreaTexto, CampoPasta, CampoTexto, Confirmar, MensagemErro, isoParaBr, hojeIso, reais, salvarAjuste, useAvisos, type PropsAjustes } from "../../comum";
import { boletos, fraseProcura, type Pastas, type Procura } from "./tipos";

interface Modelo {
  assunto: string;
  corpo: string;
  assunto_padrao: string;
  corpo_padrao: string;
}

// Regra 25: só estes três códigos; no banco continuam com chaves.
const ETIQUETAS: [string, string][] = [["{nome}", "nome do cliente"], ["{valor}", "valor"], ["{vencimento}", "vencimento"]];
const EXEMPLO: Record<string, string> = { "{nome}": "Maria Souza", "{valor}": reais("1325.41"), "{vencimento}": isoParaBr(hojeIso()) };
const previa = (t: string) => ETIQUETAS.reduce((s, [e]) => s.split(e).join(EXEMPLO[e]), t);

export default function AjustesModulo({ atualizarInicio }: PropsAjustes) {
  const { avisar, avisarErro } = useAvisos();
  const [pastas, setPastas] = useState<Pastas | null>(null);
  const [boletosPasta, setBoletosPasta] = useState("");
  const [notas, setNotas] = useState("");
  const [erroPastas, setErroPastas] = useState<unknown>(null);
  const [modelo, setModelo] = useState<Modelo | null>(null);
  const [assunto, setAssunto] = useState("");
  const [corpo, setCorpo] = useState("");
  const [onde, setOnde] = useState<"assunto" | "corpo">("corpo");
  const [restaurar, setRestaurar] = useState(false);
  const corpoRef = useRef<HTMLDivElement>(null);

  async function carregar() {
    try {
      const [p, m] = await Promise.all([boletos<Pastas>("pastas"), boletos<Modelo>("modelo")]);
      setPastas(p);
      setBoletosPasta(p.boletos);
      setNotas(p.notas);
      setModelo(m);
      setAssunto(m.assunto);
      setCorpo(m.corpo);
    } catch (e) {
      setErroPastas(e);
    }
  }
  useEffect(() => { carregar(); }, []);

  async function salvarPastas(boletosNova = boletosPasta) {
    setErroPastas(null);
    try {
      const mudouNotas = notas !== pastas?.notas;
      // Só grava a dos boletos se mudou: com duas pastas antigas e nenhuma escolhida, salvar as notas não escolhe por ninguém.
      await boletos("salvar_pastas", { boletos: boletosNova !== pastas?.boletos ? boletosNova : null, notas });
      await carregar();
      atualizarInicio();
      avisar("Pastas salvas.");
      if (mudouNotas && notas) {
        const r = await boletos<Procura>("procurar_notas");
        avisar(fraseProcura(r));
      }
    } catch (e) {
      setErroPastas(e);
    }
  }

  async function salvarTexto(a = assunto, c = corpo) {
    try {
      await salvarAjuste("boletos_assunto_modelo", a);
      await salvarAjuste("boletos_corpo_modelo", c);
      setModelo((m) => m && { ...m, assunto: a, corpo: c });
      avisar("Texto do e-mail salvo.");
    } catch (e) {
      avisarErro(e);
    }
  }

  function inserir(etiqueta: string) {
    // Insere onde o cursor estava; sem cursor, no fim.
    const campo = (onde === "corpo" ? corpoRef.current?.querySelector("textarea") : document.getElementById("boletos-assunto")?.querySelector("input")) as HTMLInputElement | HTMLTextAreaElement | null | undefined;
    const texto = onde === "corpo" ? corpo : assunto;
    const ini = campo?.selectionStart ?? texto.length;
    const fim = campo?.selectionEnd ?? texto.length;
    const novo = texto.slice(0, ini) + etiqueta + texto.slice(fim);
    if (onde === "corpo") setCorpo(novo); else setAssunto(novo);
    requestAnimationFrame(() => { campo?.focus(); campo?.setSelectionRange(ini + etiqueta.length, ini + etiqueta.length); });
  }

  const pastasMudaram = pastas !== null && (boletosPasta !== pastas.boletos || notas !== pastas.notas);
  const textoMudou = modelo !== null && (assunto !== modelo.assunto || corpo !== modelo.corpo);
  const ehPadrao = modelo !== null && assunto === modelo.assunto_padrao && corpo === modelo.corpo_padrao;

  return (
    <div className="ajustes-grade">
      <Card title="Pastas" subtitle="A pasta dos boletos é a mesma usada em Enviar notas para mandar o boleto.">
        {pastas?.conflito && (
          <div className="boletos-conflito" role="group" aria-label="Escolher a pasta dos boletos">
            <p>Há duas pastas de boletos salvas. Agora é uma só: escolha qual usar.</p>
            <Button variant="soft" size="sm" title={pastas.conflito[0]} onClick={() => salvarPastas(pastas.conflito![0])}>Usar a da importação: {pastas.conflito[0]}</Button>
            <Button variant="soft" size="sm" title={pastas.conflito[1]} onClick={() => salvarPastas(pastas.conflito![1])}>Usar a do Enviar notas: {pastas.conflito[1]}</Button>
          </div>
        )}
        <CampoPasta rotulo="Pasta dos boletos" valor={boletosPasta} aoMudar={setBoletosPasta} dica="De onde vêm os PDFs para importar. O programa antigo também passa a usar esta pasta." />
        <CampoPasta rotulo="Pasta das notas fiscais" valor={notas} aoMudar={setNotas} dica="Usada para ligar cada boleto à sua nota. É a mesma do Enviar notas." />
        {erroPastas !== null && <MensagemErro erro={erroPastas} />}
        <div className="painel-acoes">
          <Button variant="primary" size="sm" disabled={!pastasMudaram} title={pastasMudaram ? undefined : "Nada mudou"} onClick={() => salvarPastas()}>Salvar pastas</Button>
          {pastasMudaram && <Button variant="soft" size="sm" onClick={() => { setBoletosPasta(pastas!.boletos); setNotas(pastas!.notas); }}>Desfazer mudanças</Button>}
        </div>
      </Card>

      <Card title="Texto do e-mail do boleto" subtitle="Usado ao enviar um boleto. Dá para mudar a cada envio em 'Ver mensagem'.">
        <div id="boletos-assunto" onFocus={() => setOnde("assunto")}>
          <CampoTexto rotulo="Assunto" valor={assunto} aoMudar={setAssunto} />
        </div>
        <div ref={corpoRef} onFocus={() => setOnde("corpo")}>
          <CampoAreaTexto rotulo="Mensagem" valor={corpo} aoMudar={setCorpo} linhas={6} />
        </div>
        <div className="boletos-inserir" role="group" aria-label={`Inserir no ${onde === "corpo" ? "texto da mensagem" : "assunto"}`}>
          {ETIQUETAS.map(([e, r]) => (
            <Button key={e} variant="soft" size="sm" title={`No envio, vira o ${r} de cada boleto`} onMouseDown={(ev) => ev.preventDefault()} onClick={() => inserir(e)}>Inserir {r}</Button>
          ))}
        </div>
        <details className="boletos-mensagem">
          <summary>Ver prévia</summary>
          <p><strong>{previa(assunto)}</strong></p>
          <p className="boletos-previa">{previa(corpo)}</p>
        </details>
        <div className="painel-acoes">
          <Button variant="primary" size="sm" disabled={!textoMudou} title={textoMudou ? undefined : "Nada mudou"} onClick={() => salvarTexto()}>Salvar texto</Button>
          {modelo && !ehPadrao && (
            <Button variant="soft" size="sm" onClick={() => setRestaurar(true)}>Restaurar texto padrão</Button>
          )}
        </div>
      </Card>
      <Confirmar aberto={restaurar} titulo="Restaurar o texto padrão do e-mail do boleto?" perigo="Restaurar texto padrão" aoVoltar={() => setRestaurar(false)}
        aoConfirmar={() => { setRestaurar(false); if (modelo) { setAssunto(modelo.assunto_padrao); setCorpo(modelo.corpo_padrao); salvarTexto(modelo.assunto_padrao, modelo.corpo_padrao); } }}>
        <p>O assunto e a mensagem que você escreveu são trocados pelo texto padrão.</p>
      </Confirmar>
    </div>
  );
}
