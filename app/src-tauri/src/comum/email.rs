//! E-mail: envio SMTP com anexos (conta de envio do programa antigo, chaves `smtp_*`),
//! histórico em `historico_email`, conexão IMAP só de leitura e leitura de anexos.
//! NUNCA testado contra servidor real: os testes usam um servidor de mentira em 127.0.0.1.

use std::{path::PathBuf, time::Duration};

use lettre::{
    Message, SmtpTransport, Transport,
    message::{Attachment, MultiPart, SinglePart, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use rusqlite::Connection;

use super::{config, erro::com_detalhes, segredo};

/// Conta de envio (ConfigSmtp.cs). `smtp_ssl` = "0" desliga a segurança; qualquer outro valor liga.
#[derive(Debug, Clone, Default)]
pub struct ContaEnvio {
    pub servidor: String,
    pub porta: u16,
    pub ssl: bool,
    /// Login; vazio = sem autenticação.
    pub usuario: String,
    pub senha: String,
    /// Havia senha guardada mas ela não abre neste computador (P13).
    pub senha_ilegivel: bool,
    pub remetente: String,
}

impl ContaEnvio {
    pub fn carregar(con: &Connection) -> Self {
        let senha = segredo::revelar_smtp(&config::obter(con, "smtp_senha"));
        ContaEnvio {
            servidor: config::obter(con, "smtp_servidor"),
            porta: config::obter(con, "smtp_porta").trim().parse().unwrap_or(587),
            ssl: config::obter(con, "smtp_ssl") != "0",
            usuario: config::obter(con, "smtp_usuario"),
            senha: senha.texto,
            senha_ilegivel: senha.ilegivel,
            remetente: config::obter(con, "smtp_remetente"),
        }
    }

    pub fn configurada(&self) -> bool {
        !self.servidor.trim().is_empty() && !self.remetente.trim().is_empty()
    }

    /// Grava a conta. A senha só muda se vier uma nova (5.17: salvar outra coisa não apaga a senha).
    pub fn salvar(&self, con: &Connection, nova_senha: Option<&str>) -> Result<(), String> {
        config::definir(con, "smtp_servidor", self.servidor.trim())?;
        config::definir(con, "smtp_porta", &self.porta.to_string())?;
        config::definir(con, "smtp_ssl", if self.ssl { "1" } else { "0" })?;
        config::definir(con, "smtp_usuario", self.usuario.trim())?;
        config::definir(con, "smtp_remetente", self.remetente.trim())?;
        if let Some(s) = nova_senha {
            config::definir(con, "smtp_senha", &segredo::proteger_smtp(s)?)?;
        }
        Ok(())
    }
}

/// Monta a mensagem (texto simples + anexos). Separado de `enviar` para poder testar sem rede.
pub fn montar(conta: &ContaEnvio, para: &[String], assunto: &str, corpo: &str, anexos: &[PathBuf]) -> Result<Message, String> {
    if !conta.configurada() {
        return Err("O envio de e-mail ainda não foi configurado. Nada foi enviado.".into());
    }
    if para.is_empty() {
        return Err("Escolha pelo menos um e-mail para enviar. Nada foi enviado.".into());
    }
    let endereco = |e: &str| {
        e.trim().parse().map_err(|_| format!("O endereço \"{}\" não parece um e-mail. Corrija o cadastro. Nada foi enviado.", e.trim()))
    };
    let mut m = Message::builder().from(endereco(&conta.remetente)?).subject(assunto);
    for p in para {
        m = m.to(endereco(p)?);
    }
    let mut partes = MultiPart::mixed().singlepart(SinglePart::plain(corpo.to_string()));
    for a in anexos {
        let nome = a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let dados = std::fs::read(a).map_err(|e| com_detalhes(&format!("O arquivo \"{nome}\" não foi encontrado. Nada foi enviado."), &e.to_string()))?;
        let tipo = match a.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("pdf") => "application/pdf",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("xml") => "application/xml",
            _ => "application/octet-stream",
        };
        partes = partes.singlepart(Attachment::new(nome).body(dados, ContentType::parse(tipo).unwrap()));
    }
    m.multipart(partes).map_err(|e| com_detalhes("O e-mail não pôde ser montado. Nada foi enviado.", &e.to_string()))
}

/// Envia (bloqueia: chame dentro de `spawn_blocking`). Erros já vêm traduzidos (spec 5.1).
pub fn enviar(conta: &ContaEnvio, para: &[String], assunto: &str, corpo: &str, anexos: &[PathBuf]) -> Result<(), String> {
    let mensagem = montar(conta, para, assunto, corpo, anexos)?;
    let servidor = conta.servidor.trim();
    let construtor = if !conta.ssl {
        // Como o EnableSsl = false do .NET: sem segurança.
        SmtpTransport::builder_dangerous(servidor)
    } else if conta.porta == 465 {
        SmtpTransport::relay(servidor).map_err(|e| traduzir_smtp(&e))?
    } else {
        // Como o EnableSsl = true do .NET: STARTTLS obrigatório.
        SmtpTransport::starttls_relay(servidor).map_err(|e| traduzir_smtp(&e))?
    };
    let mut construtor = construtor.port(conta.porta).timeout(Some(Duration::from_secs(60)));
    if !conta.usuario.trim().is_empty() {
        construtor = construtor.credentials(Credentials::new(conta.usuario.trim().to_string(), conta.senha.clone()));
    }
    construtor.build().send(&mensagem).map(|_| ()).map_err(|e| traduzir_smtp(&e))
}

fn traduzir_smtp(e: &lettre::transport::smtp::Error) -> String {
    let codigo = e.status().map(|c| c.to_string()).unwrap_or_default();
    let frase = if matches!(codigo.as_str(), "530" | "534" | "535") {
        "O provedor recusou o e-mail ou a senha. No Gmail e no Outlook é preciso uma senha de app. Nada foi enviado."
    } else if matches!(codigo.as_str(), "552" | "523") {
        "Os anexos passam do limite do provedor. Envie em partes. Nada foi enviado."
    } else if codigo.starts_with("55") {
        "Um dos endereços foi recusado pelo provedor. Corrija o cadastro. Nada foi enviado."
    } else if e.is_timeout() {
        "Demorou demais e foi interrompido. Nada foi enviado."
    } else if e.is_tls() {
        "A conexão segura com o servidor de e-mail não funcionou. Confira a porta e a segurança em Avançado. Nada foi enviado."
    } else if codigo.is_empty() && !e.is_response() {
        "Sem conexão com a internet, ou o servidor não respondeu. Confira a internet e tente de novo. Nada foi enviado."
    } else {
        "O provedor não aceitou o e-mail. Nada foi enviado."
    };
    com_detalhes(frase, &e.to_string())
}

/// Grava no histórico de enviados (HistoricoEmailRepository.cs; data ISO com fuso, que o DateTime.Parse do antigo lê).
pub fn registrar_envio(con: &Connection, para: &[String], assunto: &str, anexos: usize) -> Result<(), String> {
    let agora = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string();
    con.execute(
        "INSERT INTO historico_email (enviado_em, para, assunto, anexos) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![agora, para.join("; "), assunto, anexos as i64],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Sessão IMAP (bloqueia). `ssl` = TLS desde a conexão; sem `ssl`, STARTTLS quando o servidor
/// oferece, senão texto puro (como o StartTlsWhenAvailable do MailKit em ColetorEmail.cs).
/// Só leia: use `examine` (não `select`) e `BODY.PEEK[]` — o programa nunca altera a caixa.
/// shortcut: sem tempo limite na conexão (o Windows desiste em ~21 s); pôr um se travar na prática.
pub fn abrir_imap(servidor: &str, porta: u16, ssl: bool, usuario: &str, senha: &str) -> Result<imap::Session<imap::Connection>, String> {
    let modo = if ssl { imap::ConnectionMode::Tls } else { imap::ConnectionMode::Auto };
    let cliente = imap::ClientBuilder::new(servidor.trim(), porta).mode(modo).connect().map_err(|e| traduzir_imap(&e))?;
    cliente.login(usuario.trim(), senha).map_err(|(e, _)| traduzir_imap(&e))
}

fn traduzir_imap(e: &imap::Error) -> String {
    let frase = match e {
        imap::Error::No(_) | imap::Error::Bad(_) => "O provedor recusou o e-mail ou a senha. No Gmail e no Outlook é preciso uma senha de app.",
        imap::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut => "Demorou demais e foi interrompido.",
        imap::Error::Io(_) | imap::Error::ConnectionLost => "Sem conexão com a internet, ou o servidor não respondeu. Confira a internet e tente de novo.",
        imap::Error::TlsHandshake(_) | imap::Error::Tls(_) => "A conexão segura com o servidor de e-mail não funcionou. Confira a porta e a segurança em Avançado.",
        _ => "O servidor de e-mail respondeu de um jeito inesperado.",
    };
    com_detalhes(frase, &e.to_string())
}

pub struct Anexo {
    pub nome: String,
    pub dados: Vec<u8>,
}

pub struct MensagemLida {
    pub de: String,
    pub assunto: String,
    /// Texto do corpo (para achar linha digitável escrita no próprio e-mail).
    pub texto: String,
    pub anexos: Vec<Anexo>,
}

/// Lê uma mensagem bruta (RFC 822, como vem do `BODY.PEEK[]`).
pub fn ler_mensagem(bruto: &[u8]) -> Option<MensagemLida> {
    let m = mail_parser::MessageParser::default().parse(bruto)?;
    Some(MensagemLida {
        de: m.from().and_then(|f| f.first()).and_then(|a| a.address()).unwrap_or_default().to_string(),
        assunto: m.subject().unwrap_or_default().to_string(),
        texto: m.text_bodies().collect::<Vec<_>>().join("\n"),
        anexos: m
            .attachments()
            .map(|a| Anexo { nome: a.attachment_name().unwrap_or("anexo").to_string(), dados: a.encoding().decode(a.raw_body()).into_owned() })
            .collect(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn conta(porta: u16) -> ContaEnvio {
        ContaEnvio {
            servidor: "127.0.0.1".into(),
            porta,
            ssl: false,
            usuario: "loja@exemplo.com".into(),
            senha: "errada".into(),
            remetente: "loja@exemplo.com".into(),
            ..Default::default()
        }
    }

    /// Servidor de mentira: responde cada linha recebida com a resposta da primeira regra que casar.
    fn servidor_falso(saudacao: &'static str, regras: &'static [(&'static str, &'static str)]) -> u16 {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (s, _) = ouvinte.accept().unwrap();
            let mut escrita = s.try_clone().unwrap();
            escrita.write_all(saudacao.as_bytes()).unwrap();
            for linha in BufReader::new(s).lines().map_while(Result::ok) {
                let tag = linha.split(' ').next().unwrap_or("");
                if let Some((_, r)) = regras.iter().find(|(chave, _)| linha.to_uppercase().contains(chave))
                    && escrita.write_all(r.replace("{tag}", tag).as_bytes()).is_err()
                {
                    break;
                }
            }
        });
        porta
    }

    #[test]
    fn monta_mensagem_com_anexo_e_valida_antes_de_enviar() {
        let pasta = std::env::temp_dir().join(format!("ld7-teste-email-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let anexo = pasta.join("DANFE Cliente-5551.pdf");
        std::fs::write(&anexo, b"%PDF-1.4 teste").unwrap();
        let para = vec!["financeiro@exemplo.com".to_string()];

        let m = montar(&conta(25), &para, "Nota fiscal", "Segue a nota.", std::slice::from_ref(&anexo)).unwrap();
        let bruto = String::from_utf8(m.formatted()).unwrap();
        assert!(bruto.contains("DANFE Cliente-5551.pdf") && bruto.contains("application/pdf"));
        let lida = ler_mensagem(&m.formatted()).unwrap();
        assert_eq!((lida.assunto.as_str(), lida.anexos.len()), ("Nota fiscal", 1));
        assert_eq!(lida.anexos[0].dados, b"%PDF-1.4 teste");
        assert!(lida.texto.contains("Segue a nota."));

        assert!(montar(&ContaEnvio::default(), &para, "", "", &[]).unwrap_err().starts_with("O envio de e-mail ainda não foi configurado"));
        assert!(montar(&conta(25), &[], "", "", &[]).is_err());
        assert!(montar(&conta(25), &["sem arroba".into()], "", "", &[]).unwrap_err().contains("não parece um e-mail"));
        assert!(montar(&conta(25), &para, "", "", &[pasta.join("sumiu.pdf")]).unwrap_err().starts_with("O arquivo \"sumiu.pdf\" não foi encontrado"));
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn senha_recusada_vira_frase_da_especificacao() {
        let porta = servidor_falso(
            "220 falso ESMTP\r\n",
            &[("EHLO", "250-falso\r\n250 AUTH PLAIN LOGIN\r\n"), ("AUTH", "535 5.7.8 Authentication failed\r\n"), ("QUIT", "221 tchau\r\n")],
        );
        let erro = enviar(&conta(porta), &["a@exemplo.com".into()], "x", "y", &[]).unwrap_err();
        assert!(erro.starts_with("O provedor recusou o e-mail ou a senha"), "{erro}");
        assert!(erro.contains(super::super::erro::SEPARADOR));
    }

    #[test]
    fn imap_sem_tls_disponivel_cai_para_texto_e_traduz_login_recusado() {
        let porta = servidor_falso(
            "* OK falso pronto\r\n",
            &[("CAPABILITY", "* CAPABILITY IMAP4rev1\r\n{tag} OK feito\r\n"), ("LOGIN", "{tag} NO [AUTHENTICATIONFAILED] recusado\r\n")],
        );
        let erro = abrir_imap("127.0.0.1", porta, false, "loja@exemplo.com", "errada").map(|_| ()).unwrap_err();
        assert!(erro.starts_with("O provedor recusou o e-mail ou a senha"), "{erro}");
    }

    #[test]
    fn conta_salva_sem_apagar_a_senha() {
        let con = crate::db::banco_de_teste();
        let mut c = conta(587);
        c.salvar(&con, Some("s3nha")).unwrap();
        assert!(!config::obter(&con, "smtp_senha").is_empty());
        c.servidor = "smtp.exemplo.com".into();
        c.salvar(&con, None).unwrap();
        let lida = ContaEnvio::carregar(&con);
        assert_eq!((lida.servidor.as_str(), lida.senha.as_str(), lida.senha_ilegivel), ("smtp.exemplo.com", "s3nha", false));
        registrar_envio(&con, &["a@b.c".into(), "d@e.f".into()], "Assunto", 2).unwrap();
        let para: String = con.query_row("SELECT para FROM historico_email", [], |r| r.get(0)).unwrap();
        assert_eq!(para, "a@b.c; d@e.f");
    }
}
