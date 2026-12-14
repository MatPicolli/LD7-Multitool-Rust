// Ajustes › Enviar notas: conta de envio (compartilhada com Boletos), pastas e texto padrão da nota.
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card } from "../../relevo";
import { CampoPasta, Confirmar, MensagemErro, plural, salvarAjuste, useAvisos, type PropsAjustes } from "../../comum";
import ContaEnvio from "./Conta";
import { en, type Contagem } from "./tipos";
import "./enviar-notas.css";

interface Pastas {
  notas: string;
  boletos: string;
  conflito: [string, string] | null;
  contagem_notas: Contagem;
  contagem_boletos: Contagem;
}

export default function AjustesModulo({ atualizarInicio }: PropsAjustes) {
  return (
    <div className="ajustes-grade en-ajustes">
      <Card title="Conta de envio" subtitle="Usada para enviar notas e boletos.">
        <ContaEnvio aoSalvo={atualizarInicio} />
      </Card>
      <PastasCard atualizarInicio={atualizarInicio} />
      <TextoPadrao />
    </div>
  );
}

function frase(c: Contagem, coisa: "nota" | "boleto") {
  if (c.situacao !== "ok") return null;
  const base = c.pdfs
    ? `Encontramos ${plural(c.pdfs, coisa, coisa + "s")} de ${plural(c.codigos, "cliente", "clientes")} nesta pasta.`
    : 'Nenhum PDF com "Cliente-" no nome aqui. Confira se é a pasta certa.';
  return c.em_subpastas ? `${base} Há PDFs em subpastas; eles não são lidos.` : base;
}

function PastasCard({ atualizarInicio }: { atualizarInicio: () => void }) {
  const { avisarErro } = useAvisos();
  const [p, setP] = useState<Pastas | null>(null);
  const ler = () => en<Pastas>("pastas").then(setP).catch(avisarErro);
  useEffect(() => { ler(); }, []);
  const salvar = (qual: "notas" | "boletos", caminho: string) =>
    en("salvar_pasta", { qual, caminho }).then(() => { ler(); atualizarInicio(); }).catch(avisarErro);

  return (
    <Card title="Pastas" subtitle={'Só a pasta principal é lida. O nome do PDF precisa ter "Cliente-" e o código, como em DANFE Cliente-5551 (21-07-2026).pdf.'}>
      {p && (
        <div className="formulario">
          {p.conflito && (
            <div className="campo-largo">
              <Alert tone="warning" title="Há duas pastas de boletos guardadas pela versão anterior">
                <p>Agora é uma pasta só, para enviar e para importar. Para enviar: {p.conflito[0]}. Para importar: {p.conflito[1]}. Qual usar?</p>
                <div className="en-linha">
                  <Button variant="soft" size="sm" onClick={() => salvar("boletos", p.conflito![0])}>Usar a de enviar</Button>
                  <Button variant="soft" size="sm" onClick={() => salvar("boletos", p.conflito![1])}>Usar a de importar</Button>
                </div>
              </Alert>
            </div>
          )}
          <CampoPasta rotulo="Pasta das notas fiscais" valor={p.notas} aoMudar={(v) => salvar("notas", v)}
            dica={[frase(p.contagem_notas, "nota"), "Usada também em Boletos."].filter(Boolean).join(" ")} />
          <CampoPasta rotulo="Pasta dos boletos" valor={p.boletos} aoMudar={(v) => salvar("boletos", v)}
            dica={[frase(p.contagem_boletos, "boleto"), "A mesma para enviar e para importar boletos.", "O programa antigo também passa a usar esta pasta."].filter(Boolean).join(" ")} />
        </div>
      )}
    </Card>
  );
}

// No banco os campos ficam com chaves ({cliente}); na tela viram etiquetas legíveis.
const ETIQUETAS: [string, string, string][] = [
  ["{cliente}", "«nome do cliente»", "Inserir nome do cliente"],
  ["{codigo}", "«código»", "Inserir código"],
  ["{tipo}", "«tipo de documento»", "Inserir tipo de documento"],
];
const paraTela = (t: string) => ETIQUETAS.reduce((s, [c, e]) => s.split(c).join(e), t.replace(/\r\n/g, "\n"));
const paraBanco = (t: string, corpo: boolean) => {
  const s = ETIQUETAS.reduce((x, [c, e]) => x.split(e).join(c), t);
  return corpo ? s.replace(/\r?\n/g, "\r\n") : s;
};

interface Modelo {
  assunto: string;
  corpo: string;
  assunto_padrao: string;
  corpo_padrao: string;
  exemplo: [string, string] | null;
}

function TextoPadrao() {
  const { avisar, avisarErro } = useAvisos();
  const [m, setM] = useState<Modelo | null>(null);
  const [assunto, setAssunto] = useState("");
  const [corpo, setCorpo] = useState("");
  const [restaurar, setRestaurar] = useState(false);
  const [erro, setErro] = useState<unknown>(null);
  const ultimo = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
  // Só grava o que mudou: passar pelo campo não fixa o texto padrão no banco.
  const lido = useRef<Record<string, string>>({});

  const ler = () =>
    en<Modelo>("modelo").then((x) => {
      setM(x);
      lido.current = { autoemail_assunto_modelo: paraTela(x.assunto || x.assunto_padrao), autoemail_corpo_modelo: paraTela(x.corpo || x.corpo_padrao) };
      setAssunto(lido.current.autoemail_assunto_modelo);
      setCorpo(lido.current.autoemail_corpo_modelo);
    }).catch(setErro);
  useEffect(() => { ler(); }, []);

  const gravar = (chave: string, texto: string, ehCorpo: boolean) => {
    if (lido.current[chave] === texto) return;
    lido.current[chave] = texto;
    salvarAjuste(chave, paraBanco(texto, ehCorpo)).catch(avisarErro);
  };

  const inserir = (etiqueta: string) => {
    // Sem campo escolhido ainda, insere na mensagem (o botão nunca fica sem efeito).
    const el = ultimo.current ?? document.querySelector<HTMLTextAreaElement>("#en-modelo-corpo");
    if (!el) return;
    const [i, f] = [el.selectionStart ?? el.value.length, el.selectionEnd ?? el.value.length];
    const novo = el.value.slice(0, i) + etiqueta + el.value.slice(f);
    const ehCorpo = el.tagName === "TEXTAREA";
    (ehCorpo ? setCorpo : setAssunto)(novo);
    gravar(ehCorpo ? "autoemail_corpo_modelo" : "autoemail_assunto_modelo", novo, ehCorpo);
    requestAnimationFrame(() => { el.focus(); el.setSelectionRange(i + etiqueta.length, i + etiqueta.length); });
  };

  const [nome, codigo] = m?.exemplo ?? ["LOJA EXEMPLO", "5551"];
  const previa = (t: string) => paraBanco(t, false).split("{cliente}").join(nome).split("{codigo}").join(codigo).split("{tipo}").join("NF-e");

  return (
    <Card title="Texto da nota fiscal" subtitle="Assunto e mensagem que vêm preenchidos no envio. Dá para mudar em cada envio."
      actions={<Button variant="soft" size="sm" onClick={() => setRestaurar(true)}>Restaurar texto padrão</Button>}>
      {erro != null && <MensagemErro erro={erro} />}
      <div className="formulario">
        <div className="campo campo-largo">
          <label className="campo-rotulo" htmlFor="en-modelo-assunto">Assunto</label>
          <span className="rv-field rv-field-outline">
            <input id="en-modelo-assunto" value={assunto} onFocus={(e) => (ultimo.current = e.target)} onChange={(e) => setAssunto(e.target.value)}
              onBlur={() => gravar("autoemail_assunto_modelo", assunto, false)} />
          </span>
        </div>
        <div className="campo campo-largo">
          <label className="campo-rotulo" htmlFor="en-modelo-corpo">Mensagem</label>
          <span className="rv-field rv-field-outline campo-area">
            <textarea id="en-modelo-corpo" rows={6} value={corpo} aria-describedby="en-modelo-dica" onFocus={(e) => (ultimo.current = e.target)}
              onChange={(e) => setCorpo(e.target.value)} onBlur={() => gravar("autoemail_corpo_modelo", corpo, true)} />
          </span>
          <p id="en-modelo-dica" className="campo-dica">Enter pula linha. Em branco, vale o texto padrão. Salvo ao sair do campo.</p>
        </div>
        <div className="campo-largo en-linha" role="group" aria-label="Inserir no texto">
          {ETIQUETAS.map(([, e, rotulo]) => (
            // onMouseDown evita tirar o foco do campo antes de saber onde inserir.
            <Button key={e} variant="soft" size="sm" onMouseDown={(ev) => ev.preventDefault()} onClick={() => inserir(e)}>{rotulo}</Button>
          ))}
        </div>
        <div className="campo-largo en-previa" aria-label="Prévia">
          <p className="caption">Prévia com {m?.exemplo ? "um contato cadastrado" : "um exemplo"}</p>
          <p><strong>Assunto:</strong> {previa(assunto)}</p>
          <p className="en-previa-corpo">{previa(corpo)}</p>
        </div>
      </div>
      <Confirmar aberto={restaurar} titulo="Restaurar o texto padrão da nota fiscal?" perigo="Restaurar texto" aoVoltar={() => setRestaurar(false)}
        aoConfirmar={async () => {
          setRestaurar(false);
          await Promise.all([salvarAjuste("autoemail_assunto_modelo", ""), salvarAjuste("autoemail_corpo_modelo", "")]).catch(avisarErro);
          await ler();
          avisar("Texto padrão restaurado.");
        }}>
        <p>O assunto e a mensagem voltam ao texto original do programa. O texto de agora se perde.</p>
      </Confirmar>
    </Card>
  );
}
