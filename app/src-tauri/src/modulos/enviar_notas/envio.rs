//! Conta de envio (assistente 'Configurar envio', compartilhado com Boletos), texto padrão do
//! e-mail, envio e histórico 'Enviados' (6.1, regras 5 a 13).

use std::path::Path;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::comum::{
    config, datas,
    email::{self, ContaEnvio},
    erro::SEPARADOR,
    texto,
};

// ——— E-mails digitados ———

/// Formato de e-mail: o que o envio aceita (lettre) e com ponto no domínio ('joao@gmail' está incompleto).
pub fn email_valido(e: &str) -> bool {
    let e = e.trim();
    let Some((local, dominio)) = e.rsplit_once('@') else { return false };
    !local.is_empty()
        && dominio.contains('.')
        && !dominio.starts_with('.')
        && !dominio.ends_with('.')
        && !dominio.contains("..")
        && e.parse::<lettre::Address>().is_ok()
}

pub fn frase_email_invalido(e: &str) -> String {
    format!("\"{}\" parece incompleto. Um e-mail tem o formato nome@empresa.com.br.", e.trim())
}

/// Vários e-mails colados de uma vez, separados por ';', ',', espaço ou quebra de linha.
/// Repetidos saem; maiúsculas diferenciam (regra 1: 'A@x.com' e 'a@x.com' são dois).
pub fn separar(texto: &str) -> Vec<String> {
    let mut l: Vec<String> = Vec::new();
    for e in texto.split(|c: char| c == ';' || c == ',' || c.is_whitespace()).filter(|e| !e.is_empty()) {
        if !l.iter().any(|x| x == e) {
            l.push(e.to_string());
        }
    }
    l
}

// ——— Conta de envio ———

#[derive(Serialize, Debug, PartialEq)]
pub struct Provedor {
    pub nome: &'static str,
    pub servidor: &'static str,
    pub porta: u16,
    pub ssl: bool,
    /// Gmail e Outlook pedem uma senha de app (passo 2 do assistente).
    pub senha_de_app: bool,
}

/// Reconhece o provedor pelo domínio do e-mail (assistente, passo 1). Login = o próprio e-mail.
pub fn provedor(email: &str) -> Option<Provedor> {
    let dominio = email.trim().rsplit_once('@')?.1.to_lowercase();
    let p = |nome, servidor, senha_de_app| Some(Provedor { nome, servidor, porta: 587, ssl: true, senha_de_app });
    match dominio.as_str() {
        "gmail.com" | "googlemail.com" => p("Gmail", "smtp.gmail.com", true),
        "outlook.com" | "outlook.com.br" | "hotmail.com" | "hotmail.com.br" | "live.com" | "msn.com" => p("Outlook", "smtp-mail.outlook.com", true),
        "yahoo.com" | "yahoo.com.br" => p("Yahoo", "smtp.mail.yahoo.com", false),
        "uol.com.br" => p("UOL", "smtps.uol.com.br", false),
        "bol.com.br" => p("BOL", "smtps.bol.com.br", false),
        "terra.com.br" => p("Terra", "smtp.terra.com.br", false),
        _ => None,
    }
}

/// O que a tela vê da conta. A senha nunca sai daqui: só se há, se abre ou não (5.17).
#[derive(Serialize, Debug)]
pub struct ContaTela {
    pub remetente: String,
    pub servidor: String,
    pub porta: u16,
    pub ssl: bool,
    pub usuario: String,
    /// "sim" | "ilegivel" | "nao"
    pub senha: &'static str,
    pub configurada: bool,
}

pub fn conta_tela(con: &Connection) -> ContaTela {
    let c = ContaEnvio::carregar(con);
    ContaTela {
        senha: if c.senha_ilegivel { "ilegivel" } else if c.senha.is_empty() { "nao" } else { "sim" },
        configurada: c.configurada(),
        remetente: c.remetente,
        servidor: c.servidor,
        porta: c.porta,
        ssl: c.ssl,
        usuario: c.usuario,
    }
}

#[derive(Deserialize)]
pub struct ContaDigitada {
    pub remetente: String,
    pub servidor: String,
    pub porta: u16,
    pub ssl: bool,
    pub usuario: String,
    /// Vazio = manter a guardada.
    pub senha: String,
}

pub const ASSUNTO_TESTE: &str = "Teste de envio — LD7 Multitool";
const CORPO_TESTE: &str = "Se você recebeu este e-mail, a configuração SMTP do LD7 Multitool está funcionando.";

/// 'Testar e salvar' (testar = true) ou 'Salvar sem testar'. O teste manda um e-mail real ao
/// próprio remetente com os valores digitados, antes de salvar (regra 10; assunto do Q-AE9).
/// Falhou o teste: nada é salvo.
pub fn salvar_conta(con: &Connection, d: &ContaDigitada, testar: bool) -> Result<ContaTela, String> {
    if d.remetente.trim().is_empty() {
        return Err("Falta o seu e-mail.".into());
    }
    if !email_valido(&d.remetente) {
        return Err(frase_email_invalido(&d.remetente));
    }
    if d.servidor.trim().is_empty() {
        return Err("Não reconhecemos este provedor. Abra Avançado e informe o servidor que seu provedor indica.".into());
    }
    if d.porta == 0 {
        return Err("A porta precisa ser um número de 1 a 65535.".into());
    }
    let guardada = ContaEnvio::carregar(con);
    let conta = ContaEnvio {
        servidor: d.servidor.trim().into(),
        porta: d.porta,
        ssl: d.ssl,
        usuario: d.usuario.trim().into(),
        senha: if d.senha.is_empty() { guardada.senha.clone() } else { d.senha.clone() },
        senha_ilegivel: false,
        remetente: d.remetente.trim().into(),
    };
    if testar {
        if d.senha.is_empty() && guardada.senha_ilegivel && !conta.usuario.is_empty() {
            return Err("A senha guardada foi salva em outro computador e não abre aqui. Digite a senha de novo. Nada foi salvo.".into());
        }
        email::enviar(&conta, std::slice::from_ref(&conta.remetente), ASSUNTO_TESTE, CORPO_TESTE, &[]).map_err(|e| {
            let (frase, detalhe) = e.split_once(SEPARADOR).unwrap_or((&e, ""));
            let frase = frase.replace("Nada foi enviado.", "").trim_end().to_string();
            let frase = format!("{frase} Nada foi salvo. Corrija e teste de novo, ou use Salvar sem testar.");
            if detalhe.is_empty() { frase } else { format!("{frase}{SEPARADOR}{detalhe}") }
        })?;
    }
    conta.salvar(con, (!d.senha.is_empty()).then_some(d.senha.as_str()))?;
    Ok(conta_tela(con))
}

// ——— Texto padrão (regras 5 e 6) ———

pub const CHAVE_ASSUNTO: &str = "autoemail_assunto_modelo";
pub const CHAVE_CORPO: &str = "autoemail_corpo_modelo";
pub const ASSUNTO_PADRAO: &str = "{tipo} — {cliente}";
pub const CORPO_PADRAO: &str = "Olá,\r\n\r\nSegue(m) em anexo o(s) documento(s).\r\n\r\nAtenciosamente.";

/// Campo vazio no banco = usar o padrão.
pub fn modelo(con: &Connection) -> (String, String) {
    let ou = |v: String, p: &str| if v.is_empty() { p.to_string() } else { v };
    (ou(config::obter(con, CHAVE_ASSUNTO), ASSUNTO_PADRAO), ou(config::obter(con, CHAVE_CORPO), CORPO_PADRAO))
}

/// Substituição literal de {cliente}, {codigo} e {tipo}.
pub fn aplicar(modelo: &str, cliente: &str, codigo: &str, tipo: &str) -> String {
    modelo.replace("{cliente}", cliente).replace("{codigo}", codigo).replace("{tipo}", tipo)
}

/// {tipo} pelo que está marcado (regra 5 e tabela corrigida de 6.1).
pub fn tipo(nota: bool, boleto: bool, avulsos: bool) -> &'static str {
    match (nota, boleto, avulsos) {
        (_, _, true) => "Documentos",
        (true, false, false) => "NF-e",
        (true, true, false) => "NF-e e Boleto",
        (false, true, false) => "Boleto",
        (false, false, false) => "Documentos",
    }
}

// ——— Envio ———

#[derive(Deserialize, Clone)]
pub struct Pedido {
    pub contato_id: i64,
    pub para: Vec<String>,
    pub assunto: String,
    pub corpo: String,
    pub anexos: Vec<String>,
    /// Falha que este envio repete ('Tentar de novo').
    #[serde(default)]
    pub falha_id: Option<i64>,
}

pub struct Registro<'a> {
    pub contato_id: i64,
    pub contato: &'a str,
    pub para: &'a [String],
    pub assunto: &'a str,
    pub corpo: &'a str,
    pub arquivos: &'a [String],
    /// "notas" ou "boletos" ('Veio de').
    pub origem: &'a str,
}

fn agora() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

/// Histórico de enviados (regra 11): as colunas antigas como sempre (data ISO, e-mails unidos por
/// '; ', assunto, quantidade de anexos) e as novas (contato, caminhos, mensagem, origem).
/// Boletos deve gravar por aqui também, com origem "boletos".
pub fn registrar_envio(con: &Connection, r: &Registro) -> Result<(), String> {
    let arquivos = r.arquivos.join("\n");
    con.execute(
        "INSERT INTO historico_email (enviado_em, para, assunto, anexos, contato_id, contato, arquivos, corpo, origem)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![agora(), r.para.join("; "), r.assunto, r.arquivos.len() as i64, r.contato_id, r.contato, arquivos, r.corpo, r.origem],
    )
    .map_err(|e| e.to_string())?;
    // Envio que deu certo resolve as falhas do mesmo e-mail (a pendência 'Envios que falharam' some).
    con.execute(
        "UPDATE enviar_notas_falhas SET resolvida = 1 WHERE resolvida = 0 AND para = ?1 AND arquivos = ?2",
        params![r.para.join("; "), arquivos],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Falhas ficam numa tabela à parte: o programa antigo lê `historico_email` como "enviados".
/// A falha nova substitui as anteriores do mesmo e-mail: tentar 3 vezes não vira 3 pendências.
pub fn registrar_falha(con: &Connection, r: &Registro, erro: &str) -> Result<(), String> {
    con.execute(
        "UPDATE enviar_notas_falhas SET resolvida = 1 WHERE resolvida = 0 AND para = ?1 AND arquivos = ?2",
        params![r.para.join("; "), r.arquivos.join("\n")],
    )
    .map_err(|e| e.to_string())?;
    con.execute(
        "INSERT INTO enviar_notas_falhas (enviado_em, para, assunto, anexos, contato_id, contato, arquivos, corpo, origem, erro)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![agora(), r.para.join("; "), r.assunto, r.arquivos.len() as i64, r.contato_id, r.contato, r.arquivos.join("\n"), r.corpo, r.origem, erro],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Checagens antes de enviar (regras 7, 8 e 9). Nada aqui conta como falha de envio.
fn conferir(conta: &ContaEnvio, p: &Pedido) -> Result<(), String> {
    if !conta.configurada() {
        return Err("O envio de e-mails ainda não foi configurado. Informe o e-mail e a senha da conta que vai enviar. Nada foi enviado.".into());
    }
    if conta.senha_ilegivel && !conta.usuario.trim().is_empty() {
        return Err("A senha do e-mail foi salva em outro computador ou usuário do Windows e precisa ser digitada de novo. Nada foi enviado.".into());
    }
    if p.para.is_empty() {
        return Err("Marque pelo menos um e-mail em Para. Nada foi enviado.".into());
    }
    if p.anexos.is_empty() {
        return Err("Nenhum arquivo para anexar. Escolha pelo menos um arquivo. Nada foi enviado.".into());
    }
    if let Some(falta) = p.anexos.iter().find(|a| !Path::new(a).is_file()) {
        let nome = Path::new(falta).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| falta.clone());
        return Err(format!("O arquivo {nome} não está mais na pasta. Escolha outro arquivo. Nada foi enviado."));
    }
    Ok(())
}

/// Um único e-mail com todos os marcados em 'Para' (regra 8). Grava em Enviados o que deu certo
/// e o que falhou no envio. Bloqueia: rode fora da thread da tela.
pub fn enviar(con: &Connection, p: &Pedido) -> Result<(), String> {
    let conta = ContaEnvio::carregar(con);
    conferir(&conta, p)?;
    let contato: String = con
        .query_row("SELECT nome FROM cadastros_email WHERE id = ?1", [p.contato_id], |r| r.get(0))
        .unwrap_or_default();
    let anexos: Vec<std::path::PathBuf> = p.anexos.iter().map(Into::into).collect();
    let r = Registro { contato_id: p.contato_id, contato: &contato, para: &p.para, assunto: &p.assunto, corpo: &p.corpo, arquivos: &p.anexos, origem: "notas" };
    match email::enviar(&conta, &p.para, &p.assunto, &p.corpo, &anexos) {
        Ok(()) => {
            registrar_envio(con, &r)?;
            if let Some(f) = p.falha_id {
                con.execute("UPDATE enviar_notas_falhas SET resolvida = 1 WHERE id = ?1", [f]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        Err(e) => {
            let frase = e.split(SEPARADOR).next().unwrap_or(&e);
            // 'Tentar de novo' que falha de novo (mesmo com Para ou anexos mudados) troca a falha antiga pela nova.
            if let Some(f) = p.falha_id {
                con.execute("UPDATE enviar_notas_falhas SET resolvida = 1 WHERE id = ?1", [f]).map_err(|e| e.to_string())?;
            }
            registrar_falha(con, &r, frase)?;
            Err(e)
        }
    }
}

// ——— Enviados ———

#[derive(Serialize, Debug)]
pub struct Envio {
    /// "e" (enviado) ou "f" (falhou) + id: chave da linha na tela.
    pub chave: String,
    pub id: i64,
    pub falhou: bool,
    /// 'dd/mm/aaaa hh:mm'
    pub quando: String,
    /// 'yyyy-MM-dd'
    pub data: String,
    pub contato_id: i64,
    pub contato: String,
    pub para: String,
    pub assunto: String,
    pub anexos: i64,
    /// Caminhos completos (vazio nos registros antigos, que não guardavam).
    pub arquivos: Vec<String>,
    pub nomes: Vec<String>,
    pub corpo: String,
    pub origem: String,
    pub erro: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FiltroEnviados {
    pub termo: String,
    /// ISO, inclusivo; vazio = sem limite.
    pub de: String,
    pub ate: String,
    /// "" | "notas" | "boletos"
    pub origem: String,
    /// "" | "falhou"
    pub situacao: String,
    pub limite: usize,
}

#[derive(Serialize)]
pub struct Enviados {
    pub itens: Vec<Envio>,
    /// Quantos casam com o filtro (para 'Carregar mais').
    pub total: usize,
}

pub fn nome_do_caminho(c: &str) -> String {
    Path::new(c).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| c.to_string())
}

/// Mais novo primeiro (regra 11), com as falhas ainda não resolvidas no meio.
pub fn enviados(con: &Connection, f: &FiltroEnviados) -> Result<Enviados, String> {
    let mut st = con
        .prepare(
            "SELECT 'e', id, enviado_em, para, assunto, anexos, contato_id, contato, arquivos, corpo, origem, '' FROM historico_email
             UNION ALL
             SELECT 'f', id, enviado_em, para, assunto, anexos, contato_id, contato, arquivos, corpo, origem, erro FROM enviar_notas_falhas WHERE resolvida = 0
             ORDER BY 3 DESC, 2 DESC",
        )
        .map_err(|e| e.to_string())?;
    let linhas = st
        .query_map([], |r| {
            let tipo: String = r.get(0)?;
            let id: i64 = r.get(1)?;
            let em: String = r.get(2)?;
            let arquivos: String = r.get(8)?;
            let arquivos: Vec<String> = arquivos.lines().filter(|l| !l.is_empty()).map(str::to_string).collect();
            Ok(Envio {
                chave: format!("{tipo}{id}"),
                id,
                falhou: tipo == "f",
                quando: format!("{} {}", datas::iso_para_br(em.get(..10).unwrap_or("")), em.get(11..16).unwrap_or("")).trim().to_string(),
                data: em.get(..10).unwrap_or("").to_string(),
                contato_id: r.get(6)?,
                contato: r.get(7)?,
                para: r.get(3)?,
                assunto: r.get(4)?,
                anexos: r.get(5)?,
                nomes: arquivos.iter().map(|a| nome_do_caminho(a)).collect(),
                arquivos,
                corpo: r.get(9)?,
                origem: r.get(10)?,
                erro: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut itens = Vec::new();
    for l in linhas {
        let e = l.map_err(|e| e.to_string())?;
        let casa = texto::casa(&[&e.contato, &e.para, &e.assunto, &e.nomes.join(" "), &e.quando], &f.termo)
            && (f.de.is_empty() || e.data.as_str() >= f.de.as_str())
            && (f.ate.is_empty() || e.data.as_str() <= f.ate.as_str())
            && (f.origem.is_empty() || e.origem == f.origem)
            && (f.situacao != "falhou" || e.falhou);
        if casa {
            itens.push(e);
        }
    }
    let total = itens.len();
    itens.truncate(if f.limite == 0 { 100 } else { f.limite });
    Ok(Enviados { itens, total })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::db;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Servidor SMTP de mentira em 127.0.0.1 (nunca rede de verdade). Aceita tudo, ou recusa a
    /// senha se `recusar`. Devolve a porta e o que recebeu (comandos e a mensagem).
    pub fn smtp_falso(recusar: bool) -> (u16, Arc<Mutex<String>>) {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = ouvinte.local_addr().unwrap().port();
        let recebido = Arc::new(Mutex::new(String::new()));
        let guarda = recebido.clone();
        std::thread::spawn(move || {
            let (s, _) = ouvinte.accept().unwrap();
            let mut w = s.try_clone().unwrap();
            w.write_all(b"220 falso ESMTP\r\n").unwrap();
            let mut dados = false;
            for linha in BufReader::new(s).lines().map_while(Result::ok) {
                guarda.lock().unwrap().push_str(&format!("{linha}\n"));
                let resposta = if dados {
                    if linha == "." { dados = false; "250 aceito\r\n" } else { continue }
                } else {
                    match linha.get(..4).unwrap_or(&linha).to_uppercase().as_str() {
                        "EHLO" => "250-falso\r\n250 AUTH PLAIN LOGIN\r\n",
                        "AUTH" if recusar => "535 5.7.8 Authentication failed\r\n",
                        "AUTH" => "235 ok\r\n",
                        "DATA" => { dados = true; "354 manda\r\n" }
                        "QUIT" => "221 tchau\r\n",
                        _ => "250 ok\r\n",
                    }
                };
                if w.write_all(resposta.as_bytes()).is_err() {
                    break;
                }
            }
        });
        (porta, recebido)
    }

    pub fn conta_local(con: &Connection, porta: u16) {
        for (c, v) in [("smtp_servidor", "127.0.0.1"), ("smtp_porta", &porta.to_string()), ("smtp_ssl", "0"), ("smtp_usuario", "loja@exemplo.com"), ("smtp_remetente", "loja@exemplo.com")] {
            config::definir(con, c, v).unwrap();
        }
    }

    #[test]
    fn regra_1_formato_e_separacao_de_emails() {
        assert!(email_valido("financeiro@acme.com.br"));
        assert!(email_valido(" a@x.com "));
        assert!(!email_valido("joao@gmail"));
        assert!(!email_valido("sem arroba"));
        assert!(!email_valido("@x.com"));
        assert!(!email_valido("a@.com"));
        assert!(!email_valido("a b@x.com"));
        assert_eq!(separar("a@x.com; b@y.com,c@z.com\nd@w.com  a@x.com A@x.com"), vec!["a@x.com", "b@y.com", "c@z.com", "d@w.com", "A@x.com"]);
        assert_eq!(frase_email_invalido("joao@gmail"), "\"joao@gmail\" parece incompleto. Um e-mail tem o formato nome@empresa.com.br.");
    }

    #[test]
    fn regras_5_e_6_tipo_e_texto_padrao() {
        // As três combinações de hoje ficam idênticas; 'Boleto' e avulso junto são novos.
        assert_eq!(tipo(true, false, false), "NF-e");
        assert_eq!(tipo(true, true, false), "NF-e e Boleto");
        assert_eq!(tipo(false, false, true), "Documentos");
        assert_eq!(tipo(false, true, false), "Boleto");
        assert_eq!(tipo(true, false, true), "Documentos");
        assert_eq!(tipo(true, true, true), "Documentos");
        let con = db::banco_de_teste();
        let (a, c) = modelo(&con);
        assert_eq!((a.as_str(), c.as_str()), (ASSUNTO_PADRAO, CORPO_PADRAO));
        assert_eq!(aplicar(&a, "LOJA EXEMPLO", "5551", "NF-e"), "NF-e — LOJA EXEMPLO");
        assert_eq!(CORPO_PADRAO, "Olá,\r\n\r\nSegue(m) em anexo o(s) documento(s).\r\n\r\nAtenciosamente.");
        config::definir(&con, CHAVE_ASSUNTO, "{tipo} {codigo} {cliente} {tipo}").unwrap();
        assert_eq!(aplicar(&modelo(&con).0, "A", "1", "Boleto"), "Boleto 1 A Boleto");
        // Campo vazio no banco volta ao padrão ('Restaurar texto padrão').
        config::definir(&con, CHAVE_ASSUNTO, "").unwrap();
        assert_eq!(modelo(&con).0, ASSUNTO_PADRAO);
    }

    #[test]
    fn assistente_reconhece_provedor_pelo_dominio() {
        let g = provedor("Loja@Gmail.com").unwrap();
        assert_eq!((g.servidor, g.porta, g.ssl, g.senha_de_app), ("smtp.gmail.com", 587, true, true));
        assert_eq!(provedor("x@hotmail.com").unwrap().nome, "Outlook");
        assert_eq!(provedor("x@live.com").unwrap().servidor, "smtp-mail.outlook.com");
        assert!(!provedor("x@uol.com.br").unwrap().senha_de_app);
        assert!(provedor("x@lojaexemplo.com.br").is_none());
        assert!(provedor("sem arroba").is_none());
    }

    fn digitada(porta: u16, senha: &str) -> ContaDigitada {
        ContaDigitada { remetente: "loja@exemplo.com".into(), servidor: "127.0.0.1".into(), porta, ssl: false, usuario: "loja@exemplo.com".into(), senha: senha.into() }
    }

    #[test]
    fn regra_10_teste_manda_ao_proprio_remetente_e_so_entao_salva() {
        let con = db::banco_de_teste();
        let (porta, recebido) = smtp_falso(false);
        let t = salvar_conta(&con, &digitada(porta, "s3nha"), true).unwrap();
        assert!(t.configurada);
        assert_eq!(t.senha, "sim");
        let r = recebido.lock().unwrap().clone();
        assert!(r.contains("RCPT TO:<loja@exemplo.com>"), "{r}");
        assert!(r.contains("Subject: "), "{r}");
        assert_eq!(ASSUNTO_TESTE, "Teste de envio — LD7 Multitool");
        assert_eq!(ContaEnvio::carregar(&con).senha, "s3nha");
    }

    #[test]
    fn teste_que_falha_nao_salva_nada() {
        let con = db::banco_de_teste();
        let (porta, _) = smtp_falso(true);
        let e = salvar_conta(&con, &digitada(porta, "errada"), true).unwrap_err();
        assert!(e.starts_with("O provedor recusou o e-mail ou a senha"), "{e}");
        assert!(e.contains("Nada foi salvo. Corrija e teste de novo, ou use Salvar sem testar."), "{e}");
        assert_eq!(config::obter(&con, "smtp_servidor"), "");
        assert_eq!(config::obter(&con, "smtp_senha"), "");
    }

    #[test]
    fn regra_12_salvar_sem_senha_nova_nao_apaga_a_guardada_nem_a_ilegivel() {
        let con = db::banco_de_teste();
        salvar_conta(&con, &digitada(587, "s3nha"), false).unwrap();
        let mut d = digitada(465, "");
        d.servidor = "smtp.exemplo.com".into();
        let t = salvar_conta(&con, &d, false).unwrap();
        assert_eq!((t.porta, t.senha), (465, "sim"));
        assert_eq!(ContaEnvio::carregar(&con).senha, "s3nha");
        // Senha de outro computador (não abre aqui): continua guardada como estava.
        config::definir(&con, "smtp_senha", "AQIDBA==").unwrap();
        assert_eq!(conta_tela(&con).senha, "ilegivel");
        salvar_conta(&con, &d, false).unwrap();
        assert_eq!(config::obter(&con, "smtp_senha"), "AQIDBA==");
        assert!(salvar_conta(&con, &d, true).unwrap_err().contains("Digite a senha de novo"));
    }

    #[test]
    fn regra_9_conta_configurada_e_validacoes_do_assistente() {
        let con = db::banco_de_teste();
        let mut d = digitada(587, "");
        d.remetente = " ".into();
        assert_eq!(salvar_conta(&con, &d, false).unwrap_err(), "Falta o seu e-mail.");
        d.remetente = "loja@exemplo".into();
        assert!(salvar_conta(&con, &d, false).unwrap_err().contains("parece incompleto"));
        d.remetente = "loja@exemplo.com".into();
        d.servidor = "".into();
        assert!(salvar_conta(&con, &d, false).unwrap_err().starts_with("Não reconhecemos este provedor"));
        // Usuário vazio = sem autenticação: salva sem senha e a conta fica configurada.
        let mut sem_login = digitada(25, "");
        sem_login.usuario = "".into();
        let t = salvar_conta(&con, &sem_login, false).unwrap();
        assert!(t.configurada);
        assert_eq!((config::obter(&con, "smtp_ssl"), config::obter(&con, "smtp_porta")), ("0".to_string(), "25".to_string()));
    }

    fn pedido(anexos: Vec<String>) -> Pedido {
        Pedido { contato_id: 1, para: vec!["a@acme.com.br".into(), "b@acme.com.br".into()], assunto: "NF-e — ACME".into(), corpo: "Segue.".into(), anexos, falha_id: None }
    }

    #[test]
    fn regras_7_8_9_e_11_envio_unico_com_anexo_vai_para_o_historico() {
        let con = db::banco_de_teste();
        con.execute("INSERT INTO cadastros_email (codigo, nome) VALUES ('5551', 'ACME')", []).unwrap();
        let p = super::super::arquivos::testes::pasta_com("envio", &["DANFE Cliente-5551 (21-07-2026).pdf"]);
        let nota = p.join("DANFE Cliente-5551 (21-07-2026).pdf").display().to_string();

        // Regra 9: sem conta configurada não envia. Regra 7: sem anexo não envia. Anexo sumido também não.
        assert!(enviar(&con, &pedido(vec![nota.clone()])).unwrap_err().starts_with("O envio de e-mails ainda não foi configurado"));
        let (porta, recebido) = smtp_falso(false);
        conta_local(&con, porta);
        assert!(enviar(&con, &pedido(vec![])).unwrap_err().starts_with("Nenhum arquivo para anexar"));
        assert_eq!(
            enviar(&con, &pedido(vec![p.join("sumiu.pdf").display().to_string()])).unwrap_err(),
            "O arquivo sumiu.pdf não está mais na pasta. Escolha outro arquivo. Nada foi enviado."
        );
        let falhas: i64 = con.query_row("SELECT COUNT(*) FROM enviar_notas_falhas", [], |r| r.get(0)).unwrap();
        assert_eq!(falhas, 0, "checagem antes de enviar não é falha de envio");

        enviar(&con, &pedido(vec![nota.clone()])).unwrap();
        // Regra 8: um e-mail só, com os dois em 'Para'.
        let r = recebido.lock().unwrap().clone();
        assert_eq!(r.matches("MAIL FROM").count(), 1);
        assert!(r.contains("RCPT TO:<a@acme.com.br>") && r.contains("RCPT TO:<b@acme.com.br>"));
        assert!(r.contains("To: a@acme.com.br, b@acme.com.br"), "{r}");

        // Regra 11: colunas antigas como sempre e as novas preenchidas.
        let (em, para, assunto, n, contato, origem): (String, String, String, i64, String, String) = con
            .query_row("SELECT enviado_em, para, assunto, anexos, contato, origem FROM historico_email", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .unwrap();
        assert!(chrono::DateTime::parse_from_rfc3339(&em).is_ok(), "{em}");
        assert_eq!((para.as_str(), assunto.as_str(), n, contato.as_str(), origem.as_str()), ("a@acme.com.br; b@acme.com.br", "NF-e — ACME", 1, "ACME", "notas"));
        let l = enviados(&con, &FiltroEnviados { termo: "cliente 5551".into(), ..Default::default() }).unwrap();
        assert_eq!((l.total, l.itens[0].nomes[0].as_str(), l.itens[0].falhou), (1, "DANFE Cliente-5551 (21-07-2026).pdf", false));
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn falha_de_envio_fica_em_enviados_e_some_quando_o_reenvio_da_certo() {
        let con = db::banco_de_teste();
        let p = super::super::arquivos::testes::pasta_com("falha", &["DANFE Cliente-9 (01-08-2026).pdf"]);
        let nota = p.join("DANFE Cliente-9 (01-08-2026).pdf").display().to_string();
        let (porta, _) = smtp_falso(true);
        conta_local(&con, porta);
        let e = enviar(&con, &pedido(vec![nota.clone()])).unwrap_err();
        assert!(e.starts_with("O provedor recusou"));
        let l = enviados(&con, &FiltroEnviados { situacao: "falhou".into(), ..Default::default() }).unwrap();
        assert_eq!(l.total, 1);
        assert!(l.itens[0].falhou && l.itens[0].erro.starts_with("O provedor recusou") && !l.itens[0].erro.contains(SEPARADOR));
        let antigos: i64 = con.query_row("SELECT COUNT(*) FROM historico_email", [], |r| r.get(0)).unwrap();
        assert_eq!(antigos, 0, "o programa antigo não pode ver a falha como enviada");

        // Tentar de novo e falhar outra vez (pelo botão ou enviando de novo) não empilha pendências.
        let (porta, _) = smtp_falso(true);
        conta_local(&con, porta);
        enviar(&con, &Pedido { falha_id: Some(l.itens[0].id), ..pedido(vec![nota.clone()]) }).unwrap_err();
        let (porta, _) = smtp_falso(true);
        conta_local(&con, porta);
        enviar(&con, &pedido(vec![nota.clone()])).unwrap_err();
        let l = enviados(&con, &FiltroEnviados { situacao: "falhou".into(), ..Default::default() }).unwrap();
        assert_eq!(l.total, 1);

        let (porta, _) = smtp_falso(false);
        conta_local(&con, porta);
        enviar(&con, &Pedido { falha_id: Some(l.itens[0].id), ..pedido(vec![nota]) }).unwrap();
        let l = enviados(&con, &FiltroEnviados::default()).unwrap();
        assert_eq!((l.total, l.itens[0].falhou), (1, false));
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn regra_11_enviados_inclui_boletos_e_antigos_mais_novo_primeiro() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO historico_email (enviado_em, para, assunto, anexos) VALUES ('2026-07-21T10:00:00.0000000-03:00', 'a@x.com', 'Antigo', 2);
             INSERT INTO historico_email (enviado_em, para, assunto, anexos, origem) VALUES ('2026-07-22T09:00:00.000000-03:00', 'b@y.com', 'Boleto — B', 1, 'boletos');",
        )
        .unwrap();
        let l = enviados(&con, &FiltroEnviados::default()).unwrap();
        let assuntos: Vec<&str> = l.itens.iter().map(|e| e.assunto.as_str()).collect();
        assert_eq!(assuntos, vec!["Boleto — B", "Antigo"]);
        assert_eq!((l.itens[1].quando.as_str(), l.itens[1].anexos, l.itens[1].nomes.len()), ("21/07/2026 10:00", 2, 0));
        assert_eq!(enviados(&con, &FiltroEnviados { origem: "boletos".into(), ..Default::default() }).unwrap().total, 1);
        assert_eq!(enviados(&con, &FiltroEnviados { de: "2026-07-22".into(), ..Default::default() }).unwrap().total, 1);
        assert_eq!(enviados(&con, &FiltroEnviados { ate: "2026-07-21".into(), ..Default::default() }).unwrap().total, 1);
        assert_eq!(enviados(&con, &FiltroEnviados { limite: 1, ..Default::default() }).unwrap().itens.len(), 1);
    }
}
