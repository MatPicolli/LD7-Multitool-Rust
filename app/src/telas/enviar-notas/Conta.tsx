// Assistente 'Configurar envio' (6.1): e-mail + senha + 'Testar e salvar'; o técnico fica em 'Avançado'.
// Usado em Ajustes e por cima do painel de envio. A conta é a mesma dos Boletos.
import { useEffect, useRef, useState } from "react";
import { Button } from "../../relevo";
import { CampoNumero, CampoSelecao, CampoSenha, CampoTexto, Formulario, MensagemErro, Situacao, abrirSite, useAvisos } from "../../comum";
import { en, type Conta, type Provedor } from "./tipos";

const AJUDA_SENHA_DE_APP: Record<string, string> = {
  Gmail: "https://support.google.com/accounts/answer/185833?hl=pt-BR",
  Outlook: "https://support.microsoft.com/pt-br/account-billing/como-obter-e-usar-senhas-de-app-5896ed9b-4263-e681-128a-a6f2979a7944",
};

export default function ContaEnvio({ aoSalvo }: { aoSalvo?: (c: Conta) => void }) {
  const { avisar } = useAvisos();
  const [guardada, setGuardada] = useState<Conta | null>(null);
  const [c, setC] = useState({ remetente: "", servidor: "", porta: "587", ssl: true, usuario: "" });
  const [senha, setSenha] = useState("");
  const [provedor, setProvedor] = useState<Provedor | null>(null);
  const [avancado, setAvancado] = useState(false);
  const [erroEmail, setErroEmail] = useState<string | null>(null);
  const [erro, setErro] = useState<unknown>(null);
  const [ocupado, setOcupado] = useState<"testar" | "salvar" | null>(null);

  // O que foi preenchido sozinho pode ser trocado sozinho ao mudar o e-mail; o digitado à mão, nunca.
  const auto = useRef({ servidor: "", usuario: "" });
  const carregar = (t: Conta) => {
    setGuardada(t);
    setC({ remetente: t.remetente, servidor: t.servidor, porta: String(t.porta || 587), ssl: t.ssl, usuario: t.usuario });
    setSenha("");
    auto.current.usuario = t.usuario === t.remetente ? t.usuario : "";
    en<Provedor | null>("provedor", { email: t.remetente }).then((p) => { auto.current.servidor = p?.servidor === t.servidor ? t.servidor : ""; }).catch(() => {});
  };
  useEffect(() => {
    en<Conta>("conta").then(carregar).catch(setErro);
  }, []);
  useEffect(() => {
    if (c.remetente.includes("@")) en<Provedor | null>("provedor", { email: c.remetente }).then(setProvedor).catch(() => setProvedor(null));
  }, [c.remetente]);

  const mudar = (k: keyof typeof c) => (v: string | boolean) => setC((x) => ({ ...x, [k]: v }));

  // Passo 1: reconhece o provedor e preenche o técnico (só se ainda não foi mexido à mão).
  const sairDoEmail = async () => {
    const r = c.remetente.trim();
    if (!r) return setErroEmail("Falta o seu e-mail.");
    const lidos = await en<{ validos: string[]; invalidos: string[] }>("ler_emails", { texto: r });
    if (lidos.invalidos.length || lidos.validos.length !== 1) return setErroEmail(`"${r}" parece incompleto. Um e-mail tem o formato nome@empresa.com.br.`);
    setErroEmail(null);
    const p = await en<Provedor | null>("provedor", { email: r });
    if (p && (!c.servidor || c.servidor === auto.current.servidor)) {
      auto.current.servidor = p.servidor;
      setC((x) => ({ ...x, servidor: p.servidor, porta: String(p.porta), ssl: p.ssl }));
    }
    if (!p && !c.servidor) setAvancado(true);
    if (!c.usuario || c.usuario === auto.current.usuario) {
      auto.current.usuario = r;
      setC((x) => ({ ...x, usuario: r }));
    }
  };

  const salvar = async (testar: boolean) => {
    setErro(null);
    setOcupado(testar ? "testar" : "salvar");
    try {
      // Porta fora de 1–65535 vai como 0 para o Rust responder com a frase da porta.
      const porta = Number(c.porta) > 65535 ? 0 : Number(c.porta) || 0;
      const t = await en<Conta>("salvar_conta", { conta: { ...c, porta, senha }, testar });
      carregar(t);
      avisar(testar ? `Envio configurado. Mandamos um e-mail de teste para ${t.remetente}.` : "Conta de envio salva sem testar. O envio pode falhar se algo estiver errado.");
      aoSalvo?.(t);
    } catch (e) {
      setErro(e);
      if (String(e).startsWith("Não reconhecemos")) setAvancado(true);
    } finally {
      setOcupado(null);
    }
  };

  const desconhecido = c.remetente.includes("@") && !provedor && !c.servidor;
  return (
    <Formulario rotulo="Conta de envio" aoSalvar={() => salvar(true)}>
      <div className="campo-largo en-linha">
        {guardada && (guardada.configurada ? <Situacao tom="sucesso">Configurado</Situacao> : <Situacao tom="aviso">Não configurado</Situacao>)}
        <span className="ink-muted">O e-mail de onde saem as notas e os boletos.</span>
      </div>
      <CampoTexto rotulo="Seu e-mail" tipo="email" valor={c.remetente} aoMudar={(v) => mudar("remetente")(v)} aoSair={sairDoEmail} erro={erroEmail}
        dica={desconhecido ? "Não reconhecemos este provedor. Abra Avançado e informe o servidor que seu provedor indica." : provedor ? `Provedor: ${provedor.nome}.` : undefined} />
      <CampoSenha rotulo="Senha" valor={senha} aoMudar={setSenha} guardada={guardada?.senha ?? "nao"}
        dica={provedor?.senha_de_app ? `No ${provedor.nome} use uma senha de app: uma senha especial que o provedor cria para programas. Não é a senha de entrar no e-mail. Fica guardada só neste computador.` : undefined} />
      {provedor?.senha_de_app && AJUDA_SENHA_DE_APP[provedor.nome] && (
        <div className="campo-largo">
          <Button variant="soft" size="sm" icon="info" onClick={() => abrirSite(AJUDA_SENHA_DE_APP[provedor.nome])}>Como criar uma senha de app</Button>
        </div>
      )}
      <details className="campo-largo en-avancado" open={avancado} onToggle={(e) => setAvancado((e.target as HTMLDetailsElement).open)}>
        <summary>Avançado</summary>
        <div className="formulario">
          <CampoTexto rotulo="Servidor" valor={c.servidor} aoMudar={(v) => mudar("servidor")(v)} dica="Endereço SMTP que o provedor indica." />
          <CampoNumero rotulo="Porta" valor={c.porta} aoMudar={(v) => mudar("porta")(v)} maximo={5} dica="Normalmente 587. Na 465 a conexão segura é direta."
            erro={c.porta && (Number(c.porta) < 1 || Number(c.porta) > 65535) ? "A porta precisa ser um número de 1 a 65535." : null} />
          <CampoSelecao rotulo="Segurança" valor={c.ssl ? "1" : "0"} aoMudar={(v) => mudar("ssl")(v === "1")}
            opcoes={[{ valor: "1", rotulo: "Conexão segura (recomendado)" }, { valor: "0", rotulo: "Nenhuma" }]} />
          <CampoTexto rotulo="Login" valor={c.usuario} aoMudar={(v) => mudar("usuario")(v)} dica="Normalmente o próprio e-mail. Vazio = enviar sem autenticação." />
        </div>
      </details>
      {erro != null && <div className="campo-largo"><MensagemErro erro={erro} /></div>}
      <div className="campo-largo en-linha">
        <Button variant="primary" size="sm" disabled={!!ocupado} aria-keyshortcuts="Control+S" onClick={() => salvar(true)}>
          {ocupado === "testar" ? "Testando..." : "Testar e salvar"}
        </Button>
        <Button variant="soft" size="sm" disabled={!!ocupado} onClick={() => salvar(false)}>Salvar sem testar</Button>
        <span className="ink-muted">Testar manda um e-mail para o seu próprio endereço. Sem testar, o envio pode falhar.</span>
      </div>
    </Formulario>
  );
}
