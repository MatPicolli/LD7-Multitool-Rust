//! Enviar boleto por e-mail (EnviarBoletoForm.cs, ModeloEmailBoleto.cs, PreferenciaCadastroRepository.cs).
//! Usa a conta de envio do Enviar notas e o histórico dela. Regras 21 a 25 de 6.2.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::{Boleto, buscar};
use crate::comum::{config, datas, dinheiro, email};
use crate::modulos::enviar_notas::envio::{self, Registro};

pub const ASSUNTO_PADRAO: &str = "Boleto — {nome} (venc. {vencimento})";
pub const CORPO_PADRAO: &str = "Olá,\r\n\r\nSegue em anexo o boleto.\r\n\r\nAtenciosamente.";

#[derive(Serialize, Debug, PartialEq)]
pub struct Modelo {
    pub assunto: String,
    pub corpo: String,
    pub assunto_padrao: &'static str,
    pub corpo_padrao: &'static str,
}

/// Regra 25: vazio no banco = o texto padrão.
pub fn modelo(con: &Connection) -> Modelo {
    let ou = |chave, padrao: &str| Some(config::obter(con, chave)).filter(|v| !v.is_empty()).unwrap_or_else(|| padrao.to_string());
    Modelo {
        assunto: ou("boletos_assunto_modelo", ASSUNTO_PADRAO),
        corpo: ou("boletos_corpo_modelo", CORPO_PADRAO),
        assunto_padrao: ASSUNTO_PADRAO,
        corpo_padrao: CORPO_PADRAO,
    }
}

/// Regra 25: {nome}, {valor} em reais ('R$ 1.325,41') e {vencimento} 'dd/MM/aaaa'; troca literal.
pub fn aplicar(modelo: &str, b: &Boleto) -> String {
    modelo
        .replace("{nome}", &b.nome)
        .replace("{valor}", &dinheiro::formatar(dinheiro::ler_banco(&b.valor)))
        .replace("{vencimento}", &datas::iso_para_br(&b.validade))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Contato {
    pub id: i64,
    pub codigo: String,
    pub nome: String,
    /// Na ordem em que foram cadastrados.
    pub emails: Vec<String>,
}

/// Contatos do Enviar notas que têm e-mail (fora da Lixeira, e-mails também).
pub fn contatos(con: &Connection) -> Result<Vec<Contato>, String> {
    let mut st = con
        .prepare(
            "SELECT c.id, trim(c.codigo), c.nome, d.email FROM cadastros_email c
             JOIN cadastro_email_destinatarios d ON d.cadastro_id = c.id AND d.excluido_em = ''
             WHERE c.excluido_em = '' ORDER BY c.nome, c.id, d.id",
        )
        .map_err(|e| e.to_string())?;
    let linhas: Vec<(i64, String, String, String)> =
        st.query_map([], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?))).and_then(Iterator::collect).map_err(|e| e.to_string())?;
    let mut r: Vec<Contato> = Vec::new();
    for (id, codigo, nome, e) in linhas {
        match r.last_mut() {
            Some(c) if c.id == id => c.emails.push(e),
            _ => r.push(Contato { id, codigo, nome, emails: vec![e] }),
        }
    }
    Ok(r)
}

/// Regra 23: o contato lembrado pelo nome do boleto (sem maiúsculas). Contato apagado, na Lixeira
/// ou sem e-mail = nenhum.
pub fn lembrado(con: &Connection, nome: &str, contatos: &[Contato]) -> Result<Option<i64>, String> {
    if nome.trim().is_empty() {
        return Ok(None);
    }
    let id: Option<i64> = con
        .query_row("SELECT cadastro_id FROM preferencia_cadastro_boleto WHERE nome = ?1", [nome], |l| l.get(0))
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(id.filter(|id| contatos.iter().any(|c| c.id == *id)))
}

#[derive(Serialize, Debug)]
pub struct Preparo {
    pub conta_configurada: bool,
    pub contatos: Vec<Contato>,
    pub lembrado: Option<i64>,
    pub assunto: String,
    pub corpo: String,
    /// Nome do PDF do boleto, se existir no disco.
    pub pdf: Option<String>,
    /// Nome do PDF ligado que não está mais na pasta.
    pub pdf_sumido: Option<String>,
    pub nota: Option<String>,
}

fn nome_do_arquivo(caminho: &str) -> String {
    Path::new(caminho).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn existe(caminho: &str) -> bool {
    !caminho.is_empty() && Path::new(caminho).is_file()
}

pub fn preparar(con: &Connection, id: i64) -> Result<Preparo, String> {
    let b = buscar(con, id)?;
    let contatos = contatos(con)?;
    let m = modelo(con);
    Ok(Preparo {
        conta_configurada: email::ContaEnvio::carregar(con).configurada(),
        lembrado: lembrado(con, &b.nome, &contatos)?,
        contatos,
        assunto: aplicar(&m.assunto, &b),
        corpo: aplicar(&m.corpo, &b),
        pdf: existe(&b.caminho_arquivo).then(|| nome_do_arquivo(&b.caminho_arquivo)),
        pdf_sumido: (!b.caminho_arquivo.is_empty() && !existe(&b.caminho_arquivo)).then(|| nome_do_arquivo(&b.caminho_arquivo)),
        nota: existe(&b.caminho_nfe).then(|| nome_do_arquivo(&b.caminho_nfe)),
    })
}

/// Regra 24: e-mail validado e sem repetir. Regra 8 do 6.1: um e-mail só, todos em 'Para'.
pub fn destinatarios(para: &[String]) -> Result<Vec<String>, String> {
    let mut r: Vec<String> = Vec::new();
    for e in para.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        if e.parse::<lettre::Address>().is_err() {
            return Err(format!("\"{e}\" parece incompleto. Confira se tem @ e o domínio. Nada foi enviado."));
        }
        if !r.iter().any(|x| x.eq_ignore_ascii_case(e)) {
            r.push(e.to_string());
        }
    }
    if r.is_empty() {
        return Err("Escolha para quem enviar. Nada foi enviado.".into());
    }
    Ok(r)
}

/// Regra 22: o PDF do boleto vai se existir no disco; a nota vai se marcada. Sem o PDF do boleto,
/// só com o pedido explícito 'Enviar sem o boleto' (Q-B6).
pub fn anexos(b: &Boleto, anexar_nota: bool, sem_boleto: bool) -> Result<Vec<PathBuf>, String> {
    let mut r = Vec::new();
    if existe(&b.caminho_arquivo) {
        r.push(PathBuf::from(&b.caminho_arquivo));
    } else if !sem_boleto {
        return Err("Este boleto não tem o PDF, então o cliente não receberia o boleto. Nada foi enviado.".into());
    }
    if anexar_nota {
        if !existe(&b.caminho_nfe) {
            return Err(format!("A nota {} não está mais na pasta. Nada foi enviado.", nome_do_arquivo(&b.caminho_nfe)));
        }
        r.push(PathBuf::from(&b.caminho_nfe));
    }
    Ok(r)
}

#[derive(Deserialize, Debug)]
pub struct Pedido {
    pub id: i64,
    pub para: Vec<String>,
    pub assunto: String,
    pub corpo: String,
    #[serde(default)]
    pub anexar_nota: bool,
    #[serde(default)]
    pub sem_boleto: bool,
    /// Contato escolhido na tela (para lembrar da próxima vez).
    #[serde(default)]
    pub contato_id: Option<i64>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Enviado {
    pub para: Vec<String>,
    pub enviado_em: String,
}

/// Depois do envio que deu certo: histórico do Enviar notas (regra 21), 'Enviado em' no boleto e a
/// lembrança do contato (regra 23: só se um contato foi escolhido e ainda tem e-mail no 'Para').
pub fn registrar(con: &Connection, b: &Boleto, r: &Registro) -> Result<String, String> {
    envio::registrar_envio(con, r)?;
    let agora = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    con.execute("UPDATE boletos SET enviado_em = ?1 WHERE id = ?2", rusqlite::params![agora, b.id]).map_err(|e| e.to_string())?;
    let contato = contatos(con)?.into_iter().find(|c| c.id == r.contato_id);
    if let Some(c) = contato.filter(|c| !b.nome.trim().is_empty() && c.emails.iter().any(|e| r.para.iter().any(|p| p.eq_ignore_ascii_case(e)))) {
        con.execute(
            "INSERT INTO preferencia_cadastro_boleto (nome, cadastro_id) VALUES (?1, ?2)
             ON CONFLICT(nome) DO UPDATE SET cadastro_id = excluded.cadastro_id",
            rusqlite::params![b.nome, c.id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(agora)
}

pub fn enviar(con: &Connection, p: Pedido) -> Result<Enviado, String> {
    let b = buscar(con, p.id)?;
    let conta = email::ContaEnvio::carregar(con);
    if !conta.configurada() {
        return Err("O e-mail de envio ainda não foi configurado. Nada foi enviado.".into());
    }
    let para = destinatarios(&p.para)?;
    let anexos = anexos(&b, p.anexar_nota, p.sem_boleto)?;
    let arquivos: Vec<String> = anexos.iter().map(|a| a.display().to_string()).collect();
    let contatos = contatos(con)?;
    let contato = p.contato_id.and_then(|id| contatos.iter().find(|c| c.id == id));
    // Mesmo histórico do Enviar notas (6.1 regra 11): aparece em Enviados com 'Veio de: Boletos'.
    let r = Registro {
        contato_id: contato.map_or(0, |c| c.id),
        contato: contato.map_or("", |c| c.nome.as_str()),
        para: &para,
        assunto: &p.assunto,
        corpo: &p.corpo,
        arquivos: &arquivos,
        origem: "boletos",
    };
    if let Err(e) = email::enviar(&conta, &para, &p.assunto, &p.corpo, &anexos) {
        let frase = e.split(crate::comum::erro::SEPARADOR).next().unwrap_or(&e);
        envio::registrar_falha(con, &r, frase)?;
        return Err(e);
    }
    let enviado_em = registrar(con, &b, &r)
        .map_err(|e| crate::comum::erro::com_detalhes("O boleto foi enviado, mas não consegui anotar o envio no histórico.", &e))?;
    Ok(Enviado { para, enviado_em })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{db, modulos::boletos::testes::boleto};

    #[test]
    fn regra_25_texto_padrao_e_campos() {
        let con = db::banco_de_teste();
        let b = boleto("ACME LTDA", "1325.41", "2026-12-10", 0);
        let m = modelo(&con);
        assert_eq!(aplicar(&m.assunto, &b), "Boleto — ACME LTDA (venc. 10/12/2026)");
        assert_eq!(aplicar(&m.corpo, &b), "Olá,\r\n\r\nSegue em anexo o boleto.\r\n\r\nAtenciosamente.");
        config::definir(&con, "boletos_assunto_modelo", "{nome} {valor} {nome}").unwrap();
        assert_eq!(aplicar(&modelo(&con).assunto, &b), "ACME LTDA R$ 1.325,41 ACME LTDA");
        config::definir(&con, "boletos_assunto_modelo", "").unwrap();
        assert_eq!(modelo(&con).assunto, ASSUNTO_PADRAO);
    }

    #[test]
    fn regra_24_emails_validados_e_sem_repetir() {
        let para = |l: &[&str]| destinatarios(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(para(&[" a@x.com ", "b@x.com.br", "A@X.com", ""]).unwrap(), vec!["a@x.com", "b@x.com.br"]);
        assert_eq!(para(&["fulano@"]).unwrap_err(), "\"fulano@\" parece incompleto. Confira se tem @ e o domínio. Nada foi enviado.");
        assert!(para(&["sem arroba"]).is_err());
        assert!(para(&[]).unwrap_err().starts_with("Escolha para quem enviar"));
    }

    #[test]
    fn regra_22_anexos() {
        let pasta = std::env::temp_dir().join(format!("ld7-boletos-anexos-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let (pdf, nota) = (pasta.join("boleto.pdf"), pasta.join("nota.pdf"));
        std::fs::write(&pdf, b"x").unwrap();
        std::fs::write(&nota, b"x").unwrap();
        let b = Boleto { caminho_arquivo: pdf.display().to_string(), caminho_nfe: nota.display().to_string(), ..boleto("A", "1", "2026-01-01", 0) };
        assert_eq!(anexos(&b, true, false).unwrap(), vec![pdf.clone(), nota.clone()]);
        assert_eq!(anexos(&b, false, false).unwrap(), vec![pdf.clone()]);
        // Sem o PDF do boleto: só pelo 'Enviar sem o boleto'.
        let sem = Boleto { caminho_arquivo: pasta.join("sumiu.pdf").display().to_string(), ..b.clone() };
        assert!(anexos(&sem, true, false).unwrap_err().starts_with("Este boleto não tem o PDF"));
        assert_eq!(anexos(&sem, true, true).unwrap(), vec![nota.clone()]);
        assert!(anexos(&sem, false, true).unwrap().is_empty());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn regras_21_e_23_historico_enviado_em_e_lembranca() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO cadastros_email (id, codigo, nome) VALUES (1, ' 5551 ', 'ACME'), (2, '9', 'Sem email'), (3, '7', 'Lixeira');
             INSERT INTO cadastro_email_destinatarios (cadastro_id, email) VALUES (1, 'b@x.com'), (1, 'a@x.com'), (3, 'c@x.com');
             UPDATE cadastros_email SET excluido_em = 'x' WHERE id = 3;
             INSERT INTO boletos (nome, valor, validade) VALUES ('ACME Ltda', '1', '2026-01-01');",
        )
        .unwrap();
        let c = contatos(&con).unwrap();
        assert_eq!(c, vec![Contato { id: 1, codigo: "5551".into(), nome: "ACME".into(), emails: vec!["b@x.com".into(), "a@x.com".into()] }]);

        let b = buscar(&con, 1).unwrap();
        // Contato escolhido mas todos os e-mails dele tirados: não lembra.
        let registrar = |para: &[&str], n: usize, contato: Option<i64>| {
            let para: Vec<String> = para.iter().map(|s| s.to_string()).collect();
            let arquivos = vec!["boleto.pdf".to_string(); n];
            let r = Registro { contato_id: contato.unwrap_or(0), contato: "", para: &para, assunto: "Assunto", corpo: "", arquivos: &arquivos, origem: "boletos" };
            registrar(&con, &b, &r)
        };
        registrar(&["z@y.com"], 1, Some(1)).unwrap();
        assert_eq!(lembrado(&con, "acme ltda", &c).unwrap(), None);
        // Sem contato escolhido: não lembra.
        registrar(&["a@x.com"], 1, None).unwrap();
        assert_eq!(lembrado(&con, "acme ltda", &c).unwrap(), None);
        let quando = registrar(&["a@x.com", "z@y.com"], 2, Some(1)).unwrap();
        // Chave = nome do boleto sem maiúsculas.
        assert_eq!(lembrado(&con, "ACME LTDA", &c).unwrap(), Some(1));
        assert_eq!(buscar(&con, 1).unwrap().enviado_em, quando);
        let (para, anexos, origem): (String, i64, String) = con
            .query_row("SELECT para, anexos, origem FROM historico_email ORDER BY id DESC LIMIT 1", [], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?)))
            .unwrap();
        assert_eq!((para.as_str(), anexos, origem.as_str()), ("a@x.com; z@y.com", 2, "boletos"));
        // Contato que foi para a Lixeira: a lembrança não traz nada.
        con.execute("UPDATE cadastros_email SET excluido_em = 'x' WHERE id = 1", []).unwrap();
        assert_eq!(lembrado(&con, "ACME LTDA", &contatos(&con).unwrap()).unwrap(), None);
    }

    #[test]
    fn enviar_sem_conta_nao_envia_nada() {
        let con = db::banco_de_teste();
        con.execute("INSERT INTO boletos (nome, valor, validade) VALUES ('A', '1', '2026-01-01')", []).unwrap();
        let p = Pedido { id: 1, para: vec!["a@x.com".into()], assunto: "a".into(), corpo: "b".into(), anexar_nota: false, sem_boleto: true, contato_id: None };
        assert!(enviar(&con, p).unwrap_err().starts_with("O e-mail de envio ainda não foi configurado"));
        let n: i64 = con.query_row("SELECT COUNT(*) FROM historico_email", [], |l| l.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
