import { useEffect, useState } from "react";
import { Button, Card } from "../../relevo";
import {
  CampoCaixa, CampoNumero, CampoPasta, CampoSenha, CampoTexto, MensagemErro, chamar, erroDe, useAvisos, type PropsAjustes,
} from "../../comum";
import { servidorDoEmail, type AjustesDespesas } from "./tipos";

/**
 * Pasta das 2ª vias e e-mail das contas (spec 6.5, 'Pasta e e-mail das contas'). A senha vai pelo
 * despachante (cifrada) e nunca volta para a tela.
 */
export default function AjustesModulo({ atualizarInicio }: PropsAjustes) {
  const { avisar } = useAvisos();
  const [a, setA] = useState<AjustesDespesas | null>(null);
  const [erroLer, setErroLer] = useState<unknown>(null);
  const [senha, setSenha] = useState("");
  const [servidorTocado, setServidorTocado] = useState(false);
  const [erros, setErros] = useState<Record<string, string>>({});
  const [erro, setErro] = useState<unknown>(null);
  const [salvando, setSalvando] = useState<"" | "testando" | "salvando">("");

  const ler = () =>
    chamar<AjustesDespesas>("despesas", "ler_ajustes")
      .then((x) => { setA({ ...x, pasta: x.pasta || x.sugerida }); setServidorTocado(!!x.servidor); setErroLer(null); })
      .catch(setErroLer);
  useEffect(() => { ler(); }, []);

  if (erroLer) return <MensagemErro erro={erroLer} acoes={<Button variant="soft" size="sm" onClick={ler}>Tentar de novo</Button>} />;
  if (!a) return <p className="ink-muted">Carregando…</p>;
  const mudar = (m: Partial<AjustesDespesas>) => { setA({ ...a, ...m }); setErro(null); };

  const salvar = async (testar: boolean) => {
    const e: Record<string, string> = {};
    if (!(a.dias >= 7 && a.dias <= 730)) e.dias = "Escolha de 7 a 730 dias.";
    if (!(a.porta >= 1 && a.porta <= 65535)) e.porta = "A porta vai de 1 a 65535.";
    if (testar && !a.usuario.trim()) e.usuario = "Digite seu e-mail para testar.";
    if (testar && !a.servidor.trim()) e.servidor = "Digite o servidor de e-mail (Avançado).";
    setErros(e);
    if (Object.keys(e).length) return;
    setSalvando(testar ? "testando" : "salvando");
    setErro(null);
    try {
      await chamar("despesas", "salvar_ajustes", { ajustes: a, nova_senha: senha || null, testar });
      setSenha("");
      avisar(testar ? "E-mail testado: a conexão funcionou. Ajustes salvos." : "Ajustes de Despesas salvos.");
      atualizarInicio();
      ler();
    } catch (x) {
      setErro(x);
    } finally {
      setSalvando("");
    }
  };

  const recusou = erro !== null && erroDe(erro).mensagem.startsWith("O provedor recusou");
  const dominio = a.usuario.split("@")[1]?.toLowerCase() ?? "";
  return (
    <div className="desp-ajustes">
      <Card title="Pasta das 2ª vias" subtitle="Onde você salva os PDFs das contas. A busca 'pela pasta' olha aqui, e os PDFs dos e-mails são guardados aqui.">
        <CampoPasta rotulo="Pasta das 2ª vias" valor={a.pasta} aoMudar={(p) => mudar({ pasta: p })}
          dica={a.pasta && a.pasta === a.sugerida ? "É aqui que você salva as 2ª vias? Se não, use Escolher pasta." : undefined} />
      </Card>

      <Card title="E-mail das contas" subtitle="Opcional. Para o programa buscar as contas que chegam por e-mail (só lê a Caixa de Entrada, sem mexer em nada).">
        <div className="formulario">
          <CampoTexto rotulo="Seu e-mail" tipo="email" valor={a.usuario} erro={erros.usuario}
            aoMudar={(v) => mudar({ usuario: v, ...(servidorTocado ? {} : { servidor: servidorDoEmail(v), porta: 993, ssl: true }) })} />
          <CampoSenha rotulo="Senha" valor={senha} guardada={a.senha} aoMudar={setSenha}
            dica={["gmail.com", "outlook.com", "hotmail.com", "live.com"].includes(dominio) ? "No Gmail e no Outlook, use uma senha de app (veja abaixo)." : undefined} />
          <details className="campo-largo desp-avancado">
            <summary>Avançado</summary>
            <div className="formulario">
              <CampoTexto rotulo="Servidor de e-mail (IMAP)" valor={a.servidor} erro={erros.servidor}
                aoMudar={(v) => { setServidorTocado(true); mudar({ servidor: v }); }} />
              <CampoNumero rotulo="Porta" valor={String(a.porta || "")} maximo={5} erro={erros.porta} aoMudar={(v) => mudar({ porta: Number(v) })} />
              <CampoCaixa rotulo="Conexão segura (SSL)" marcado={a.ssl} dica="Desmarcado, usa STARTTLS quando o servidor oferece." aoMudar={(v) => mudar({ ssl: v })} />
              <CampoNumero rotulo="Olhar arquivos e e-mails dos últimos (dias)" valor={String(a.dias || "")} maximo={3} erro={erros.dias}
                dica="De 7 a 730 dias. O normal é 60." aoMudar={(v) => mudar({ dias: Number(v) })} />
            </div>
          </details>
        </div>
      </Card>

      {erro !== null && (
        <MensagemErro erro={erro} preservado="Nada foi salvo." />
      )}
      {recusou && (
        <Card title="Como criar a senha de app">
          <ol className="desp-passos">
            <li>No Gmail: Conta Google, Segurança, Verificação em duas etapas (ligada), Senhas de app.</li>
            <li>No Outlook ou Hotmail: Conta Microsoft, Segurança, Opções de segurança avançadas, Senhas de app.</li>
            <li>Copie a senha criada e cole no campo Senha acima, no lugar da senha normal.</li>
          </ol>
        </Card>
      )}

      <div className="desp-linha-botoes">
        <Button variant="primary" size="sm" disabled={!!salvando} onClick={() => salvar(true)}>{salvando === "testando" ? "Testando…" : "Testar e salvar"}</Button>
        <Button variant="soft" size="sm" disabled={!!salvando} onClick={() => salvar(false)}>Salvar sem testar</Button>
      </div>
      <p className="ink-muted">As senhas ficam guardadas só neste computador e neste usuário do Windows.</p>
    </div>
  );
}
