// Cadastrar e corrigir contato (6.1). O e-mail que ficou digitado entra ao salvar (P7).
import { useEffect, useState } from "react";
import { Alert, Button } from "../../relevo";
import { CampoTexto, Confirmar, Formulario, MensagemErro, Situacao, focarPrimeiroErro, plural, restaurarDaLixeira, useAvisos } from "../../comum";
import { en } from "./tipos";

export interface Inicial {
  id?: number;
  codigo: string;
  nome: string;
  emails: string[];
}

interface Codigo {
  outro: { id: number; nome: string } | null;
  na_lixeira: { id: number; nome: string } | null;
  notas: number | null;
  boletos: number | null;
}

type Erros = Partial<Record<"codigo" | "nome" | "emails", string>>;

export default function ContatoForm({ inicial, aoSalvo, aoVoltar, aoAbrirOutro, aoSujo }: {
  inicial: Inicial;
  aoSalvo: (id: number, nome: string) => void;
  aoVoltar?: () => void;
  aoAbrirOutro: (id: number) => void;
  aoSujo: (sujo: boolean) => void;
}) {
  const { avisar } = useAvisos();
  const [codigo, setCodigo] = useState(inicial.codigo);
  const [nome, setNome] = useState(inicial.nome);
  const [emails, setEmails] = useState(inicial.emails);
  const [novo, setNovo] = useState("");
  const [erros, setErros] = useState<Erros>({});
  const [erro, setErro] = useState<unknown>(null);
  const [info, setInfo] = useState<Codigo | null>(null);
  const [antes, setAntes] = useState<Codigo | null>(null);
  const [salvando, setSalvando] = useState(false);
  const [descartar, setDescartar] = useState(false);

  const sujo = codigo !== inicial.codigo || nome !== inicial.nome || novo.trim() !== "" || emails.join("\n") !== inicial.emails.join("\n");
  useEffect(() => aoSujo(sujo), [sujo]);
  useEffect(() => () => aoSujo(false), []);

  const verificar = async (c: string) => {
    if (!c.trim()) return setInfo(null);
    setInfo(await en<Codigo>("verificar_codigo", { codigo: c, id: inicial.id ?? null }));
  };
  useEffect(() => {
    if (inicial.codigo) en<Codigo>("verificar_codigo", { codigo: inicial.codigo, id: inicial.id ?? null }).then((r) => { setAntes(r); setInfo(r); }).catch(() => {});
  }, []);

  const adicionar = async () => {
    if (!novo.trim()) return;
    const r = await en<{ validos: string[]; invalidos: string[] }>("ler_emails", { texto: novo });
    setEmails((l) => [...l, ...r.validos.filter((e) => !l.includes(e))]);
    setNovo(r.invalidos.join(" "));
    setErros((x) => ({ ...x, emails: r.invalidos.length ? `"${r.invalidos[0]}" parece incompleto. Um e-mail tem o formato nome@empresa.com.br.` : undefined }));
  };

  const tirar = (i: number) => {
    const e = emails[i];
    setEmails((l) => l.filter((_, j) => j !== i));
    avisar(`E-mail ${e} tirado da lista. Ele só sai do cadastro ao salvar.`, { desfazer: () => setEmails((l) => [...l.slice(0, i), e, ...l.slice(i)]) });
  };

  const salvar = async () => {
    if (salvando) return;
    setErro(null);
    setSalvando(true);
    try {
      const r = await en<{ id: number | null; erros: Erros }>("salvar_contato", { contato: { id: inicial.id ?? null, codigo, nome, emails, pendente: novo } });
      setErros(r.erros);
      if (r.id == null) return focarPrimeiroErro();
      setNovo("");
      aoSujo(false);
      avisar(`Contato ${nome.trim()} salvo.`);
      aoSalvo(r.id, nome.trim());
    } catch (e) {
      setErro(e);
    } finally {
      setSalvando(false);
    }
  };

  // Restaurar em vez de cadastrar de novo: traz de volta o contato com os e-mails dele.
  const restaurar = (c: { id: number; nome: string }) =>
    restaurarDaLixeira("cadastros_email", [c.id])
      .then(() => { aoSujo(false); avisar(`Contato ${c.nome} restaurado.`); aoSalvo(c.id, c.nome); })
      .catch(setErro);

  const voltar = () => (sujo ? setDescartar(true) : aoVoltar?.());
  const contagem = (c: Codigo) => {
    if (c.notas == null && c.boletos == null) return null;
    const n = (c.notas ?? 0) + (c.boletos ?? 0);
    return n ? `Encontramos ${plural(c.notas ?? 0, "nota", "notas")} e ${plural(c.boletos ?? 0, "boleto", "boletos")} com este código.` : "Nenhum PDF com este código nas pastas.";
  };
  const total = (c: Codigo | null) => (c ? (c.notas ?? 0) + (c.boletos ?? 0) : 0);

  return (
    <>
      <p className="ink-muted en-nota">Lista de e-mails dos clientes da loja. Não é o cadastro de Clientes da MILITARI.</p>
      <Formulario rotulo={inicial.id ? `Contato ${inicial.nome}` : "Cadastrar contato"} aoSalvar={salvar} aoVoltar={aoVoltar ? voltar : undefined}>
        <CampoTexto rotulo="Código do cliente" obrigatorio valor={codigo} aoMudar={setCodigo} erro={erros.codigo} autoFocus={!inicial.id}
          aoSair={() => { if (!codigo.trim()) setErros((x) => ({ ...x, codigo: "Falta o código do cliente." })); else { setErros((x) => ({ ...x, codigo: undefined })); verificar(codigo).catch(setErro); } }}
          dica="O número que aparece no nome do PDF, ex.: DANFE Cliente-5551." />
        <CampoTexto rotulo="Nome" obrigatorio valor={nome} aoMudar={setNome} erro={erros.nome}
          aoSair={() => setErros((x) => ({ ...x, nome: nome.trim() ? undefined : "Falta o nome." }))} />
        {info && codigo.trim() && (
          <div className="campo-largo en-coluna" aria-live="polite">
            {contagem(info) && <Situacao tom={total(info) ? "sucesso" : "aviso"}>{contagem(info)}</Situacao>}
            {inicial.id && antes && codigo.trim() !== inicial.codigo.trim() && (
              <p>Com o código novo, este contato passa a usar {plural(total(info), "PDF", "PDFs")} (antes: {total(antes)}).</p>
            )}
            {info.outro && (
              <Alert tone="warning" title={`Já existe o contato ${codigo.trim()} (${info.outro.nome}).`}>
                <Button variant="soft" size="sm" onClick={() => aoAbrirOutro(info.outro!.id)}>Abrir esse cadastro</Button>
              </Alert>
            )}
            {info.na_lixeira && (
              <Alert tone="warning" title={`Este código é do contato ${info.na_lixeira.nome}, que está na Lixeira.`}>
                {!inicial.id && <Button variant="soft" size="sm" onClick={() => restaurar(info.na_lixeira!)}>Restaurar</Button>}
              </Alert>
            )}
          </div>
        )}
        <fieldset className="campo campo-largo en-emails" aria-describedby={erros.emails ? "en-emails-erro" : undefined}>
          <legend className="campo-rotulo">E-mails <span className="campo-obrigatorio">(obrigatório)</span></legend>
          {emails.map((e, i) => (
            <span key={i} className="campo-linha">
              <span className="rv-field rv-field-outline">
                <input aria-label={`E-mail ${i + 1}`} value={e} onChange={(ev) => setEmails((l) => l.map((x, j) => (j === i ? ev.target.value : x)))} />
              </span>
              <Button variant="soft" size="sm" aria-label={`Tirar ${e}`} onClick={() => tirar(i)}>Tirar</Button>
            </span>
          ))}
          <span className="campo-linha">
            <span className="rv-field rv-field-outline">
              <input aria-label="Adicionar e-mail" placeholder="nome@empresa.com.br" value={novo} aria-invalid={erros.emails ? true : undefined}
                onChange={(e) => setNovo(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Enter" && !e.ctrlKey) { e.preventDefault(); e.stopPropagation(); adicionar().catch(setErro); } }} />
            </span>
            <Button variant="soft" size="sm" icon="plus" onClick={() => adicionar().catch(setErro)}>Adicionar</Button>
          </span>
          <p className="campo-dica">Pode colar vários de uma vez, separados por ponto e vírgula, vírgula, espaço ou linha. Enter adiciona.</p>
          {erros.emails && <p id="en-emails-erro" className="campo-erro">{erros.emails}</p>}
        </fieldset>
        {erro != null && <div className="campo-largo"><MensagemErro erro={erro} preservado="O que você digitou foi mantido." /></div>}
        {(sujo || !inicial.id) && (
          <div className="campo-largo en-linha">
            <Button variant="soft" size="sm" icon="check" disabled={salvando} aria-keyshortcuts="Control+S" onClick={salvar}>{salvando ? "Salvando..." : "Salvar"}</Button>
            {aoVoltar && <Button variant="soft" size="sm" disabled={salvando} aria-keyshortcuts="Escape" onClick={voltar}>Voltar</Button>}
          </div>
        )}
      </Formulario>
      <Confirmar aberto={descartar} titulo="Descartar o que foi digitado?" perigo="Descartar alterações" aoVoltar={() => setDescartar(false)}
        aoConfirmar={() => { setDescartar(false); aoSujo(false); aoVoltar?.(); }}>
        <p>As mudanças neste contato ainda não foram salvas e vão se perder.</p>
      </Confirmar>
    </>
  );
}
