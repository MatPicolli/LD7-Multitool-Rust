// Painel de envio (6.1): Para com caixas, anexos com Ver/Trocar/Tirar, texto pelo modelo e o resumo no botão.
import { useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Alert, Button, Checkbox } from "../../relevo";
import {
  CampoAreaTexto, CampoSelecao, CampoTexto, MensagemErro, PainelDetalhe, Situacao, abrirArquivo, escolherArquivos, escolherPasta, isoParaBr, plural, useAtalhos,
} from "../../comum";
import { diaMes, en, enviado, juntar, type Arquivo, type Conta, type Detalhe, type Rascunho, type SituacaoPasta } from "./tipos";

interface Item {
  arquivo: Arquivo;
  marcado: boolean;
  /** Proteção do código: o PDF é de outro código e vem desmarcado. */
  outro_codigo?: string | null;
}

interface Info extends Arquivo {
  outro_codigo: string | null;
}

export default function PainelEnvio({ id, rascunho, conta, ativo, aoConfigurar, aoEscolherPasta, aoEditar, aoEnviado, aoVoltar, aoSujo }: {
  id: number;
  rascunho?: Rascunho;
  conta: Conta | null;
  ativo: boolean;
  aoConfigurar: () => void;
  /** Abre Ajustes › Enviar notas, onde as duas pastas antigas dos boletos aparecem para a escolha. */
  aoEscolherPasta: () => void;
  aoEditar: () => void;
  aoEnviado: (frase: string) => void;
  aoVoltar: () => void;
  aoSujo: (sujo: boolean) => void;
}) {
  const [d, setD] = useState<Detalhe | null>(null);
  const [erroCarga, setErroCarga] = useState<unknown>(null);
  const [para, setPara] = useState<Set<string>>(new Set());
  const [nota, setNota] = useState<Item | null>(null);
  const [boleto, setBoleto] = useState<Item | null>(null);
  const [avulsos, setAvulsos] = useState<Item[]>([]);
  const [trocando, setTrocando] = useState<"nota" | "boleto" | null>(null);
  const [assunto, setAssunto] = useState("");
  const [corpo, setCorpo] = useState("");
  const [tipo, setTipo] = useState("NF-e");
  const [editado, setEditado] = useState(!!rascunho);
  const [doModelo, setDoModelo] = useState<{ assunto: string; corpo: string } | null>(null);
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<unknown>(null);
  /** Anexos do envio repetido que não estão mais no disco (5.12: arquivo que sumiu fica visível). */
  const [sumidos, setSumidos] = useState<string[]>([]);
  const editadoRef = useRef(editado);
  editadoRef.current = editado;

  // Nota mais recente; boleto marcado só se tiver a mesma data da nota (6.1, nota e boleto juntos).
  // Devolve os caminhos que viraram nota e boleto (o resto do rascunho entra como avulso).
  const sugerir = (det: Detalhe, anexos?: string[]) => {
    const [ns, bs] = [det.notas.arquivos, det.boletos.arquivos];
    const n = anexos ? ns.find((a) => anexos.includes(a.caminho)) : ns[0];
    setNota(n ? { arquivo: n, marcado: true } : ns[0] ? { arquivo: ns[0], marcado: false } : null);
    const b = anexos ? bs.find((a) => anexos.includes(a.caminho)) : n && bs.find((a) => a.data === n.data);
    setBoleto(b ? { arquivo: b, marcado: true } : bs[0] ? { arquivo: bs[0], marcado: false } : null);
    return [n?.caminho, b?.caminho];
  };

  const carregar = async (soPastas = false) => {
    setErroCarga(null);
    try {
      const det = await en<Detalhe>("contato", { id });
      setD(det);
      if (soPastas) return void sugerir(det);
      const r = rascunho;
      const marcados = r ? det.emails.filter((e) => r.para.includes(e)) : [];
      setPara(new Set(marcados.length ? marcados : det.emails));
      const usados = sugerir(det, r?.anexos);
      if (r) {
        setAssunto(r.assunto);
        setCorpo(r.corpo);
        const resto = r.anexos.filter((a) => !usados.includes(a));
        const achados = await adicionar(resto, det.codigo);
        setSumidos(resto.filter((a) => !achados.includes(a)));
      }
    } catch (e) {
      setErroCarga(e);
    }
  };
  useEffect(() => { carregar(); }, [id, rascunho]);
  // A tela fica montada: ao voltar de Ajustes com a pasta escolhida, procura o boleto de novo (regra 14).
  useEffect(() => { if (ativo && d?.boletos.situacao === "conflito") carregar(true); }, [ativo]);

  const algumAvulso = avulsos.some((a) => a.marcado);
  useEffect(() => {
    if (!d) return;
    en<{ tipo: string; assunto: string; corpo: string }>("aplicar_modelo", { nome: d.nome, codigo: d.codigo, nota: !!nota?.marcado, boleto: !!boleto?.marcado, avulsos: algumAvulso })
      .then((m) => {
        setTipo(m.tipo);
        // Mudar os anexos só reescreve o texto se a pessoa ainda não mexeu nele.
        if (editadoRef.current) setDoModelo(m);
        else { setAssunto(m.assunto); setCorpo(m.corpo); setDoModelo(null); }
      })
      .catch(setErro);
  }, [d, nota?.marcado, boleto?.marcado, algumAvulso]);

  useEffect(() => aoSujo(editado || avulsos.length > 0), [editado, avulsos.length]);
  useEffect(() => () => aoSujo(false), []);

  /** Devolve os caminhos que existem no disco (os que sumiram não entram). */
  async function adicionar(caminhos: string[], codigo = d?.codigo ?? ""): Promise<string[]> {
    const ja = [nota, boleto, ...avulsos].map((i) => i?.arquivo.caminho);
    const novos = caminhos.filter((c, i) => !ja.includes(c) && caminhos.indexOf(c) === i);
    if (!novos.length) return [];
    const info = await en<Info[]>("info_arquivos", { caminhos: novos, codigo });
    setAvulsos((l) => [...l, ...info.map((i) => ({ arquivo: i, marcado: !i.outro_codigo, outro_codigo: i.outro_codigo }))]);
    return info.map((i) => i.caminho);
  }
  const escolher = async () => adicionar(await escolherArquivos("Adicionar arquivo", [], true)).catch(setErro);

  // Arrastar e soltar arquivos do Explorer enquanto o painel está aberto.
  useEffect(() => {
    if (!ativo || !d) return;
    let fim = false;
    let parar: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((ev) => { if (ev.payload.type === "drop") adicionar(ev.payload.paths).catch(setErro); })
      .then((f) => (fim ? f() : (parar = f)));
    return () => { fim = true; parar?.(); };
  }, [ativo, d, nota, boleto, avulsos]);

  const escolherPastaDe = async (qual: "notas" | "boletos") => {
    const p = await escolherPasta(qual === "notas" ? "Pasta das notas fiscais" : "Pasta dos boletos");
    if (p) await en("salvar_pasta", { qual, caminho: p }).then(() => carregar(true)).catch(setErro);
  };

  const listaPara = d?.emails.filter((e) => para.has(e)) ?? [];
  const anexos = [nota, boleto, ...avulsos].filter((i): i is Item => !!i?.marcado).map((i) => i.arquivo.caminho);
  const senhaFalta = conta?.senha === "ilegivel" && !!conta.usuario;
  const motivo = !d ? "Carregando o contato" :
    !conta?.configurada ? "Configure o envio antes de enviar." :
    senhaFalta ? "Digite de novo a senha da conta de envio." :
    d.emails.length === 0 ? "Este contato não tem e-mail cadastrado." :
    listaPara.length === 0 ? "Marque pelo menos um e-mail em Para." :
    anexos.length === 0 ? `Nenhum arquivo para anexar.${d.notas.situacao === "ok" && !d.notas.arquivos.length ? ` Não achamos nota com o código ${d.codigo} na pasta das notas.` : ""}` :
    null;

  const enviar = async () => {
    if (motivo || enviando || !d) return;
    setEnviando(true);
    setErro(null);
    try {
      await en("enviar", { pedido: { contato_id: d.id, para: listaPara, assunto, corpo, anexos, falha_id: rascunho?.falha_id ?? null } });
      aoSujo(false);
      aoEnviado(`${enviado(tipo)} para ${juntar(listaPara)}.`);
    } catch (e) {
      setErro(e);
    } finally {
      setEnviando(false);
    }
  };
  useAtalhos(ativo, {
    "Ctrl+Enter": enviar,
    // Esc numa janela aberta por cima é dela; durante o envio, Voltar fica bloqueado.
    Escape: () => { if (!enviando && !document.querySelector("dialog[open]")) aoVoltar(); },
  });

  const rotulo = `Enviar para ${plural(listaPara.length, "e-mail", "e-mails")}, ${plural(anexos.length, "anexo", "anexos")}`;
  if (erroCarga) return <PainelDetalhe titulo="Enviar nota" aoFechar={aoVoltar}><MensagemErro erro={erroCarga} acoes={<Button variant="soft" size="sm" onClick={() => carregar()}>Tentar de novo</Button>} /></PainelDetalhe>;
  if (!d) return <PainelDetalhe titulo="Enviar nota"><p className="ink-muted" role="status">Carregando...</p></PainelDetalhe>;

  const linha = (qual: "nota" | "boleto", item: Item | null, set: (i: Item | null) => void, situacao: SituacaoPasta, lista: Arquivo[]) => {
    const nomeTipo = qual === "nota" ? "Nota" : "Boleto";
    const pasta = qual === "nota" ? "A pasta das notas" : "A pasta dos boletos";
    if (!item) {
      return (
        <li className="en-anexo">
          <span className="en-anexo-titulo">{qual === "nota" ? "Nota fiscal" : "Boleto"}</span>
          {situacao === "nao-escolhida" ? (
            <span className="en-linha"><Situacao tom="aviso">{`${pasta} ainda não foi escolhida.`}</Situacao>
              <Button variant="soft" size="sm" onClick={() => escolherPastaDe(qual === "nota" ? "notas" : "boletos")}>Escolher pasta</Button></span>
          ) : situacao === "conflito" ? (
            <span className="en-linha"><Situacao tom="aviso">Há duas pastas de boletos da versão anterior. Escolha qual usar.</Situacao>
              <Button variant="soft" size="sm" onClick={aoEscolherPasta}>Escolher pasta</Button></span>
          ) : situacao === "fora-do-ar" ? (
            <span className="en-linha"><Situacao tom="perigo">{`${pasta} não está acessível agora.`}</Situacao>
              <Button variant="soft" size="sm" onClick={() => carregar(true)}>Tentar de novo</Button></span>
          ) : (
            <span className="en-linha"><Situacao tom="aviso">{qual === "nota" ? `Nenhuma nota com o código ${d.codigo} na pasta das notas.` : `Nenhum boleto deste contato na pasta dos boletos. O nome do arquivo precisa ter "Cliente-${d.codigo}".`}</Situacao>
              <Button variant="soft" size="sm" onClick={escolher}>Adicionar arquivo</Button></span>
          )}
        </li>
      );
    }
    const a = item.arquivo;
    const outraData = qual === "boleto" && nota && a.data !== nota.arquivo.data;
    return (
      <li className="en-anexo">
        <Checkbox label={`${qual === "nota" ? "Nota fiscal" : "Boleto"} — ${nomeTipo} de ${isoParaBr(a.data)}`} checked={item.marcado} onChange={(e) => set({ ...item, marcado: e.target.checked })} />
        <span className="en-linha">
          <Button variant="soft" size="sm" title={a.caminho} aria-label={`Ver ${a.nome}`} onClick={() => abrirArquivo(a.caminho).catch(setErro)}>Ver</Button>
          {lista.length > 1 && <Button variant="soft" size="sm" aria-expanded={trocando === qual} onClick={() => setTrocando(trocando === qual ? null : qual)}>Trocar</Button>}
        </span>
        {outraData && <Situacao tom="aviso">{`Boleto de ${diaMes(a.data)}, nota de ${diaMes(nota!.arquivo.data)}`}</Situacao>}
        {trocando === qual && (
          <CampoSelecao rotulo={`Trocar ${nomeTipo.toLowerCase()}`} valor={a.caminho} dica="Do mais recente ao mais antigo, pela data no nome do arquivo."
            opcoes={lista.map((x) => ({ valor: x.caminho, rotulo: `${nomeTipo} de ${isoParaBr(x.data)} · ${x.nome}` }))}
            aoMudar={(c) => { set({ arquivo: lista.find((x) => x.caminho === c)!, marcado: true }); setTrocando(null); }} />
        )}
      </li>
    );
  };

  return (
    <PainelDetalhe titulo={`Enviar para ${d.nome}`} subtitulo={`Código ${d.codigo}`} aoFechar={enviando ? undefined : aoVoltar}
      acoes={
        <>
          <Button variant="primary" size="sm" icon="upload" iconPosition="end" disabled={!!motivo || enviando} title={motivo ?? undefined} aria-keyshortcuts="Control+Enter" onClick={enviar}>
            {enviando ? "Enviando..." : rotulo}
          </Button>
          <Button variant="soft" size="sm" disabled={enviando} aria-keyshortcuts="Escape" onClick={aoVoltar}>Voltar</Button>
          {motivo && d && <p className="campo-dica en-motivo"><Situacao tom="aviso">{motivo}</Situacao></p>}
        </>
      }>
      {!conta?.configurada && (
        <Alert tone="warning" title="O envio de e-mails ainda não foi configurado.">
          <p>Informe o e-mail e a senha da conta que vai enviar.</p>
          <Button variant="soft" size="sm" onClick={aoConfigurar}>Configurar envio</Button>
        </Alert>
      )}
      {conta?.configurada && senhaFalta && (
        <Alert tone="warning" title="A senha do e-mail foi salva em outro computador ou usuário do Windows e precisa ser digitada de novo.">
          <Button variant="soft" size="sm" onClick={aoConfigurar}>Digitar senha</Button>
        </Alert>
      )}

      <fieldset className="en-grupo">
        <legend className="campo-rotulo">Para</legend>
        {d.emails.length === 0 ? (
          <span className="en-linha"><Situacao tom="aviso">Este contato não tem e-mail cadastrado.</Situacao><Button variant="soft" size="sm" onClick={aoEditar}>Adicionar e-mail</Button></span>
        ) : (
          d.emails.map((e) => (
            <Checkbox key={e} label={e} checked={para.has(e)} onChange={(ev) => setPara((s) => { const n = new Set(s); if (ev.target.checked) n.add(e); else n.delete(e); return n; })} />
          ))
        )}
        <p className="campo-dica">Todos os marcados recebem o mesmo e-mail.</p>
      </fieldset>

      <fieldset className="en-grupo">
        <legend className="campo-rotulo">Anexos</legend>
        <ul className="en-anexos">
          {linha("nota", nota, setNota, d.notas.situacao, d.notas.arquivos)}
          {linha("boleto", boleto, setBoleto, d.boletos.situacao, d.boletos.arquivos)}
          {avulsos.map((it, i) => (
            <li key={it.arquivo.caminho} className="en-anexo">
              <Checkbox label={it.arquivo.nome} checked={it.marcado} onChange={(e) => setAvulsos((l) => l.map((x, j) => (j === i ? { ...x, marcado: e.target.checked } : x)))} />
              <span className="en-linha">
                <Button variant="soft" size="sm" title={it.arquivo.caminho} aria-label={`Ver ${it.arquivo.nome}`} onClick={() => abrirArquivo(it.arquivo.caminho).catch(setErro)}>Ver</Button>
                <Button variant="soft" size="sm" aria-label={`Tirar ${it.arquivo.nome}`} onClick={() => setAvulsos((l) => l.filter((_, j) => j !== i))}>Tirar</Button>
              </span>
              {it.outro_codigo && <Situacao tom="perigo">{`Este PDF é do código ${it.outro_codigo}`}</Situacao>}
            </li>
          ))}
        </ul>
        {sumidos.map((s) => (
          <span key={s} className="en-linha" title={s}>
            <Situacao tom="aviso">{`PDF não encontrado na pasta: ${s.split(/[\\/]/).pop()}`}</Situacao>
            <Button variant="soft" size="sm" onClick={() => { setSumidos((l) => l.filter((x) => x !== s)); escolher(); }}>Procurar arquivo</Button>
          </span>
        ))}
        <div className="en-soltar">
          {!avulsos.length && <p className="ink-muted">Arraste arquivos aqui ou clique em Adicionar arquivo.</p>}
          <Button variant="soft" size="sm" icon="plus" onClick={escolher}>Adicionar arquivo</Button>
        </div>
      </fieldset>

      <details className="en-mensagem">
        <summary>Ver mensagem</summary>
        <CampoTexto rotulo="Assunto" valor={assunto} aoMudar={(v) => { setAssunto(v); setEditado(true); }} />
        <CampoAreaTexto rotulo="Mensagem" linhas={6} valor={corpo} aoMudar={(v) => { setCorpo(v); setEditado(true); }} />
        {editado && doModelo && (doModelo.assunto !== assunto || doModelo.corpo.replace(/\r\n/g, "\n") !== corpo.replace(/\r\n/g, "\n")) && (
          <Button variant="soft" size="sm" onClick={() => { setAssunto(doModelo.assunto); setCorpo(doModelo.corpo); setEditado(false); }}>Atualizar texto pelo modelo</Button>
        )}
      </details>
      {!editado && <p className="campo-dica">Assunto: {assunto}</p>}

      {erro != null && (
        <MensagemErro erro={erro} preservado="O rascunho foi mantido."
          acoes={<>
            <Button variant="soft" size="sm" onClick={enviar} disabled={!!motivo || enviando}>Tentar de novo</Button>
            {/senha/i.test(String(erro)) && <Button variant="soft" size="sm" onClick={aoConfigurar}>Corrigir senha</Button>}
            {/endereço/i.test(String(erro)) && <Button variant="soft" size="sm" onClick={aoEditar}>Editar contato</Button>}
            {/não está mais na pasta/.test(String(erro)) && <Button variant="soft" size="sm" onClick={() => carregar(true)}>Atualizar arquivos</Button>}
          </>} />
      )}
    </PainelDetalhe>
  );
}
