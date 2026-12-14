//! Enviar notas (hoje 'Auto-Email'). Regras: docs/ESPECIFICACAO-UX.md, 6.1 e capítulo 8. Guia: app/PADROES.md.
//!
//! Filtros com que a tela abre (vindos do Início):
//! - `cadastrar`: abre o cadastro de contato (Para começar);
//! - `nao-enviadas`: contatos cuja nota mais recente ainda não foi enviada;
//! - `sem-contato`: códigos com PDF nas pastas e sem contato cadastrado;
//! - `falhas`: aba Enviados só com os envios que falharam;
//! - `repetidos`: contatos que dividem o mesmo código.
//!
//! A conta de envio (smtp_*), as pastas e o texto padrão ficam na seção deste módulo em Ajustes.

pub mod arquivos;
pub mod envio;

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Pendencia, arg, desconhecida, json};
use crate::{
    comum::{config, datas, texto},
    db, lixeira,
};
use arquivos::{Arquivo, Situacao};

pub const VERIFICA: bool = true;

/// Data em que esta versão passou a guardar contato e anexos no histórico: só notas a partir
/// dela podem ser dadas como "não enviadas" (antes disso não há como saber).
const REGISTRO_DESDE: &str = "enviar_notas_registro_desde";

pub fn migrar(con: &Connection) -> Result<(), String> {
    for (coluna, tipo) in [
        ("contato_id", "INTEGER NOT NULL DEFAULT 0"),
        ("contato", "TEXT NOT NULL DEFAULT ''"),
        ("arquivos", "TEXT NOT NULL DEFAULT ''"),
        ("corpo", "TEXT NOT NULL DEFAULT ''"),
        ("origem", "TEXT NOT NULL DEFAULT ''"),
    ] {
        db::adicionar_coluna(con, "historico_email", coluna, tipo)?;
    }
    con.execute_batch(
        "CREATE TABLE IF NOT EXISTS enviar_notas_falhas (
             id         INTEGER PRIMARY KEY AUTOINCREMENT,
             enviado_em TEXT NOT NULL,
             para       TEXT NOT NULL,
             assunto    TEXT NOT NULL DEFAULT '',
             anexos     INTEGER NOT NULL DEFAULT 0,
             contato_id INTEGER NOT NULL DEFAULT 0,
             contato    TEXT NOT NULL DEFAULT '',
             arquivos   TEXT NOT NULL DEFAULT '',
             corpo      TEXT NOT NULL DEFAULT '',
             origem     TEXT NOT NULL DEFAULT '',
             erro       TEXT NOT NULL DEFAULT '',
             resolvida  INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS ix_historico_email_contato ON historico_email(contato_id);",
    )
    .map_err(|e| e.to_string())?;
    if config::obter(con, REGISTRO_DESDE).is_empty() {
        config::definir(con, REGISTRO_DESDE, &datas::iso(datas::hoje()))?;
    }
    Ok(())
}

// ——— Pastas (regra 14: a pasta dos boletos é um ajuste só) ———

pub fn pasta_notas(con: &Connection) -> String {
    config::obter(con, "autoemail_pasta_nfe")
}

/// 'Pasta dos boletos': `autoemail_pasta_boletos`, ou `boletos_pasta_pdfs` se só ela estiver preenchida.
/// Se as duas estiverem preenchidas e forem diferentes, devolve "" até a pessoa escolher em Ajustes
/// (regra 14, Q-G1: nunca escolhe sozinha); quem precisa da pasta olha `conflito` para dizer por quê.
pub fn pasta_boletos(con: &Connection) -> String {
    if conflito(con).is_some() {
        return String::new();
    }
    let envio = config::obter(con, "autoemail_pasta_boletos");
    if envio.trim().is_empty() { config::obter(con, "boletos_pasta_pdfs") } else { envio }
}

#[derive(Serialize)]
struct Pastas {
    notas: String,
    boletos: String,
    /// As duas chaves antigas, quando preenchidas e diferentes (Q-G1).
    conflito: Option<(String, String)>,
    contagem_notas: arquivos::Contagem,
    contagem_boletos: arquivos::Contagem,
}

/// (envio, importação) quando as duas chaves antigas apontam pastas diferentes; a mesma pasta
/// escrita com outra caixa ou barra no fim não conta. Boletos usa esta mesma checagem.
pub fn conflito(con: &Connection) -> Option<(String, String)> {
    let (a, b) = (config::obter(con, "autoemail_pasta_boletos"), config::obter(con, "boletos_pasta_pdfs"));
    let chave = |p: &str| p.trim().trim_end_matches(['\\', '/']).to_lowercase();
    (!a.trim().is_empty() && !b.trim().is_empty() && chave(&a) != chave(&b)).then_some((a, b))
}

fn pastas(con: &Connection) -> Pastas {
    let (notas, boletos) = (pasta_notas(con), pasta_boletos(con));
    Pastas { contagem_notas: arquivos::contar(&notas), contagem_boletos: arquivos::contar(&boletos), notas, boletos, conflito: conflito(con) }
}

/// Regra 16: pasta preenchida precisa existir; vazia é aceita. A dos boletos grava as duas chaves
/// antigas (o programa antigo lê as duas).
fn salvar_pasta(con: &Connection, qual: &str, caminho: &str) -> Result<arquivos::Contagem, String> {
    let caminho = caminho.trim();
    if !caminho.is_empty() && !std::path::Path::new(caminho).is_dir() {
        return Err(format!("Não encontramos a pasta \"{caminho}\". Se for uma pasta de rede, confira a conexão."));
    }
    match qual {
        "notas" => config::definir(con, "autoemail_pasta_nfe", caminho)?,
        "boletos" => {
            config::definir(con, "autoemail_pasta_boletos", caminho)?;
            config::definir(con, "boletos_pasta_pdfs", caminho)?;
        }
        _ => return Err(format!("Pasta desconhecida: \"{qual}\".")),
    }
    Ok(arquivos::contar(caminho))
}

#[derive(Serialize, Clone)]
struct PastaArquivos {
    situacao: Situacao,
    arquivos: Vec<Arquivo>,
}

fn pasta_arquivos(todos: &Result<Vec<Arquivo>, Situacao>, codigo: &str) -> PastaArquivos {
    match todos {
        Ok(t) => PastaArquivos { situacao: Situacao::Ok, arquivos: arquivos::do_codigo(t, codigo) },
        Err(s) => PastaArquivos { situacao: s.clone(), arquivos: Vec::new() },
    }
}

// ——— Contatos ———

type Contato = (i64, String, String, Vec<String>);

/// Contatos ativos (fora da Lixeira) com os e-mails na ordem em que foram cadastrados (regra 1).
fn contatos(con: &Connection) -> Result<Vec<Contato>, String> {
    let mut emails: HashMap<i64, Vec<String>> = HashMap::new();
    let mut st = con
        .prepare(
            "SELECT d.cadastro_id, d.email FROM cadastro_email_destinatarios d
             JOIN cadastros_email c ON c.id = d.cadastro_id AND c.excluido_em = ''
             WHERE d.excluido_em = '' ORDER BY d.id",
        )
        .map_err(|e| e.to_string())?;
    for l in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(|e| e.to_string())? {
        let (id, e) = l.map_err(|e| e.to_string())?;
        emails.entry(id).or_default().push(e);
    }
    let mut st = con.prepare("SELECT id, codigo, nome FROM cadastros_email WHERE excluido_em = ''").map_err(|e| e.to_string())?;
    let mut l: Vec<Contato> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<(i64, String, String)>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|(id, c, n)| (id, c, n, emails.remove(&id).unwrap_or_default()))
        .collect();
    // Regra 18: sem pesquisa, ordem alfabética por nome.
    l.sort_by(|a, b| texto::chave(&a.2).cmp(&texto::chave(&b.2)).then(a.2.cmp(&b.2)));
    Ok(l)
}

fn subsequencia(termo: &str, alvo: &str) -> bool {
    let mut t = termo.chars().peekable();
    for c in alvo.chars() {
        if t.peek() == Some(&c) {
            t.next();
        }
    }
    t.peek().is_none()
}

/// Regra 18: código exato > código começa com > nome começa com > nome, código ou e-mail contém >
/// letras do termo em sequência no nome ('kest' acha 'KEISLI ART ESTOFADOS'). Sem acento, maiúsculas nem pontuação.
fn pontuar(codigo: &str, nome: &str, emails: &[String], termo: &str) -> Option<u8> {
    let (c, n) = (texto::chave(codigo), texto::chave(nome));
    if c == termo {
        Some(0)
    } else if c.starts_with(termo) {
        Some(1)
    } else if n.starts_with(termo) {
        Some(2)
    } else if n.contains(termo) || c.contains(termo) || emails.iter().any(|e| texto::chave(e).contains(termo)) {
        Some(3)
    } else if subsequencia(termo, &n) {
        Some(4)
    } else {
        None
    }
}

/// Ids na ordem da pesquisa (empate por nome). Nunca escolhe sozinho: a tela só filtra.
fn pesquisar(con: &Connection, termo: &str) -> Result<Vec<i64>, String> {
    let termo = texto::chave(termo);
    let todos = contatos(con)?;
    if termo.is_empty() {
        return Ok(todos.into_iter().map(|c| c.0).collect());
    }
    // `i` é a posição na ordem alfabética: desempata pelo nome.
    let mut achados: Vec<(u8, usize, i64)> =
        todos.iter().enumerate().filter_map(|(i, (id, c, n, e))| pontuar(c, n, e, &termo).map(|p| (p, i, *id))).collect();
    achados.sort();
    Ok(achados.into_iter().map(|a| a.2).collect())
}

/// Envios com contato registrado: (data ISO, nomes dos anexos em minúsculas), do mais antigo ao mais novo.
type EnviosPorContato = HashMap<i64, Vec<(String, Vec<String>)>>;

fn envios_por_contato(con: &Connection) -> Result<EnviosPorContato, String> {
    let mut m = EnviosPorContato::new();
    let mut st = con
        .prepare("SELECT contato_id, enviado_em, arquivos FROM historico_email WHERE contato_id > 0 ORDER BY enviado_em, id")
        .map_err(|e| e.to_string())?;
    for l in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(|e| e.to_string())? {
        let (id, em, arq) = l.map_err(|e| e.to_string())?;
        let nomes = arq.lines().filter(|a| !a.is_empty()).map(|a| envio::nome_do_caminho(a).to_lowercase()).collect();
        m.entry(id).or_default().push((em.get(..10).unwrap_or("").to_string(), nomes));
    }
    Ok(m)
}

#[derive(Serialize)]
struct Linha {
    id: i64,
    codigo: String,
    nome: String,
    emails: Vec<String>,
    /// Nota mais recente do código na pasta das notas.
    nota: Option<Arquivo>,
    /// Data (ISO) em que essa nota foi enviada a este contato.
    enviada_em: Option<String>,
    /// Nota de depois do início do registro e ainda não enviada: 'Nota de 21/07 · não enviada'.
    nao_enviada: bool,
    /// Outro contato tem o mesmo código.
    repetido: bool,
}

#[derive(Serialize)]
struct Lista {
    contatos: Vec<Linha>,
    situacao_notas: Situacao,
}

fn listar(con: &Connection) -> Result<Lista, String> {
    let todos = arquivos::pdfs(&pasta_notas(con));
    let envios = envios_por_contato(con)?;
    let desde = config::obter(con, REGISTRO_DESDE);
    let lista = contatos(con)?;
    let mut por_codigo: HashMap<String, usize> = HashMap::new();
    for c in &lista {
        *por_codigo.entry(c.1.trim().to_string()).or_insert(0) += 1;
    }
    let contatos = lista
        .into_iter()
        .map(|(id, codigo, nome, emails)| {
            let nota = todos.as_ref().ok().and_then(|t| arquivos::do_codigo(t, &codigo).into_iter().next());
            let enviada_em = nota.as_ref().and_then(|n| {
                let alvo = n.nome.to_lowercase();
                envios.get(&id)?.iter().rev().find(|(_, nomes)| nomes.contains(&alvo)).map(|(d, _)| d.clone())
            });
            let nao_enviada = nota.as_ref().is_some_and(|n| enviada_em.is_none() && !desde.is_empty() && n.data >= desde);
            let repetido = !codigo.trim().is_empty() && por_codigo.get(codigo.trim()).copied().unwrap_or(0) > 1;
            Linha { id, codigo, nome, emails, nota, enviada_em, nao_enviada, repetido }
        })
        .collect();
    Ok(Lista { contatos, situacao_notas: todos.err().unwrap_or(Situacao::Ok) })
}

#[derive(Serialize)]
struct UltimoEnvio {
    quando: String,
    nomes: Vec<String>,
}

#[derive(Serialize)]
struct Detalhe {
    id: i64,
    codigo: String,
    nome: String,
    emails: Vec<String>,
    ultimo_envio: Option<UltimoEnvio>,
    /// Pagadores de boleto que lembram este contato (preferencia_cadastro_boleto, regra 15).
    boletos_de: Vec<String>,
    notas: PastaArquivos,
    boletos: PastaArquivos,
}

fn detalhe(con: &Connection, id: i64) -> Result<Detalhe, String> {
    let (codigo, nome): (String, String) = con
        .query_row("SELECT codigo, nome FROM cadastros_email WHERE id = ?1 AND excluido_em = ''", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| "Este contato não existe mais: pode ter sido excluído. Atualize a lista (F5).".to_string())?;
    let mut st = con
        .prepare("SELECT email FROM cadastro_email_destinatarios WHERE cadastro_id = ?1 AND excluido_em = '' ORDER BY id")
        .map_err(|e| e.to_string())?;
    let emails = st.query_map([id], |r| r.get(0)).and_then(|l| l.collect::<Result<Vec<String>, _>>()).map_err(|e| e.to_string())?;
    let ultimo_envio = con
        .query_row("SELECT enviado_em, arquivos FROM historico_email WHERE contato_id = ?1 ORDER BY enviado_em DESC, id DESC LIMIT 1", [id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .ok()
        .map(|(em, arq)| UltimoEnvio {
            quando: em.get(..10).unwrap_or("").to_string(),
            nomes: arq.lines().filter(|a| !a.is_empty()).map(envio::nome_do_caminho).collect(),
        });
    let mut st = con.prepare("SELECT nome FROM preferencia_cadastro_boleto WHERE cadastro_id = ?1 ORDER BY nome").map_err(|e| e.to_string())?;
    let boletos_de = st.query_map([id], |r| r.get(0)).and_then(|l| l.collect::<Result<Vec<String>, _>>()).map_err(|e| e.to_string())?;
    Ok(Detalhe {
        notas: pasta_arquivos(&arquivos::pdfs(&pasta_notas(con)), &codigo),
        boletos: pasta_arquivos(&if conflito(con).is_some() { Err(Situacao::Conflito) } else { arquivos::pdfs(&pasta_boletos(con)) }, &codigo),
        id,
        codigo,
        nome,
        emails,
        ultimo_envio,
        boletos_de,
    })
}

#[derive(Serialize)]
struct Outro {
    id: i64,
    nome: String,
}

#[derive(Serialize)]
struct Codigo {
    /// Já existe outro contato com este código (Q-AE6: só avisa).
    outro: Option<Outro>,
    /// Sem contato ativo, mas há um na Lixeira com este código (5.18: oferecer 'Restaurar').
    na_lixeira: Option<Outro>,
    /// PDFs com o código em cada pasta; None se a pasta não está disponível.
    notas: Option<usize>,
    boletos: Option<usize>,
}

fn verificar_codigo(con: &Connection, codigo: &str, id: Option<i64>) -> Result<Codigo, String> {
    let codigo = codigo.trim();
    let achar = |lixeira: &str| {
        con.query_row(
            &format!("SELECT id, nome FROM cadastros_email WHERE trim(codigo) = ?1 AND excluido_em {lixeira} '' AND id <> ?2 ORDER BY excluido_em DESC, id LIMIT 1"),
            params![codigo, id.unwrap_or(0)],
            |r| Ok(Outro { id: r.get(0)?, nome: r.get(1)? }),
        )
        .ok()
    };
    let outro = achar("=");
    let na_lixeira = if outro.is_none() { achar("<>") } else { None };
    let contar = |p: String| arquivos::pdfs(&p).ok().map(|t| t.iter().filter(|a| arquivos::e_do_codigo(&a.nome, codigo)).count());
    Ok(Codigo { outro, na_lixeira, notas: contar(pasta_notas(con)), boletos: contar(pasta_boletos(con)) })
}

#[derive(Deserialize)]
struct ContatoDigitado {
    id: Option<i64>,
    codigo: String,
    nome: String,
    emails: Vec<String>,
    /// O que ficou digitado no campo de e-mail sem 'Adicionar' (P7: entra ao salvar, validado).
    #[serde(default)]
    pendente: String,
}

#[derive(Serialize, Default, Debug)]
struct Salvo {
    id: Option<i64>,
    /// Campo → frase (codigo, nome, emails).
    erros: BTreeMap<&'static str, String>,
}

/// Regra 1: código (sem espaços nas pontas) e nome obrigatórios, 1 ou mais e-mails válidos.
/// E-mails tirados vão para a Lixeira (5.18); os mantidos guardam o id, e com ele a ordem.
fn salvar_contato(con: &Connection, d: &ContatoDigitado) -> Result<Salvo, String> {
    let (codigo, nome) = (d.codigo.trim(), d.nome.trim());
    let mut emails: Vec<String> = Vec::new();
    for e in d.emails.iter().chain(std::iter::once(&d.pendente)).flat_map(|t| envio::separar(t)) {
        if !emails.contains(&e) {
            emails.push(e);
        }
    }
    let mut s = Salvo::default();
    if codigo.is_empty() {
        s.erros.insert("codigo", "Falta o código do cliente.".into());
    }
    if nome.is_empty() {
        s.erros.insert("nome", "Falta o nome.".into());
    }
    if let Some(e) = emails.iter().find(|e| !envio::email_valido(e)) {
        s.erros.insert("emails", envio::frase_email_invalido(e));
    } else if emails.is_empty() {
        s.erros.insert("emails", "Falta pelo menos um e-mail para onde mandar as notas.".into());
    }
    if !s.erros.is_empty() {
        return Ok(s);
    }
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let id = match d.id {
        None => {
            tx.execute("INSERT INTO cadastros_email (codigo, nome) VALUES (?1, ?2)", params![codigo, nome]).map_err(|e| e.to_string())?;
            tx.last_insert_rowid()
        }
        Some(id) => {
            let n = tx
                .execute("UPDATE cadastros_email SET codigo = ?1, nome = ?2 WHERE id = ?3 AND excluido_em = ''", params![codigo, nome, id])
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("Este contato foi excluído enquanto você editava. Restaure-o na Lixeira (Ajustes) e salve de novo. O que você digitou foi mantido.".into());
            }
            id
        }
    };
    let atuais: Vec<(i64, String)> = tx
        .prepare("SELECT id, email FROM cadastro_email_destinatarios WHERE cadastro_id = ?1 AND excluido_em = '' ORDER BY id")
        .and_then(|mut st| st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .map_err(|e| e.to_string())?;
    let mut faltam = emails;
    let mut tirados = Vec::new();
    for (eid, e) in atuais {
        match faltam.iter().position(|x| *x == e) {
            Some(i) => {
                faltam.remove(i);
            }
            None => tirados.push(eid),
        }
    }
    if !tirados.is_empty() {
        lixeira::excluir(&tx, "cadastro_email_destinatarios", &tirados)?;
    }
    for e in faltam {
        tx.execute("INSERT INTO cadastro_email_destinatarios (cadastro_id, email) VALUES (?1, ?2)", params![id, e]).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    s.id = Some(id);
    Ok(s)
}

#[derive(Serialize)]
struct EmailsLidos {
    validos: Vec<String>,
    invalidos: Vec<String>,
}

fn ler_emails(texto: &str) -> EmailsLidos {
    let (validos, invalidos) = envio::separar(texto).into_iter().partition(|e| envio::email_valido(e));
    EmailsLidos { validos, invalidos }
}

#[derive(Serialize, Debug, PartialEq)]
struct SemContato {
    codigo: String,
    notas: usize,
    boletos: usize,
}

/// Códigos de 'Cliente-NNNN' nas duas pastas sem contato ativo com esse código.
fn codigos_sem_contato(con: &Connection) -> Result<Vec<SemContato>, String> {
    let ativos: Vec<String> = contatos(con)?.into_iter().map(|c| c.1.trim().to_string()).collect();
    let mut m: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (pasta, nota) in [(pasta_notas(con), true), (pasta_boletos(con), false)] {
        for (c, n) in arquivos::por_codigo(&arquivos::pdfs(&pasta).unwrap_or_default()) {
            let e = m.entry(c).or_default();
            if nota {
                e.0 += n
            } else {
                e.1 += n
            }
        }
    }
    Ok(m.into_iter().filter(|(c, _)| !ativos.contains(c)).map(|(codigo, (notas, boletos))| SemContato { codigo, notas, boletos }).collect())
}

#[derive(Serialize)]
struct InfoArquivo {
    caminho: String,
    nome: String,
    data: String,
    /// O nome traz 'Cliente-NNNN' de outro código (proteção do código: vem desmarcado).
    outro_codigo: Option<String>,
}

fn info_arquivos(caminhos: &[String], codigo: &str) -> Vec<InfoArquivo> {
    caminhos
        .iter()
        .filter_map(|c| arquivos::arquivo(std::path::Path::new(c)))
        .map(|a| InfoArquivo {
            outro_codigo: arquivos::codigo_no_nome(&a.nome).filter(|_| !arquivos::e_do_codigo(&a.nome, codigo)),
            caminho: a.caminho,
            nome: a.nome,
            data: a.data,
        })
        .collect()
}

#[derive(Serialize)]
struct Modelo {
    assunto: String,
    corpo: String,
    assunto_padrao: &'static str,
    corpo_padrao: &'static str,
    /// Contato real (nome, código) para a prévia.
    exemplo: Option<(String, String)>,
}

// ——— Início ———

pub fn pendencias(con: &Connection, _hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let p = |frase: String, tom, acao, filtro: &str| Pendencia { modulo: "enviar-notas", frase, valor: None, tom, acao, filtro: Some(filtro.into()) };
    let mut l = Vec::new();
    let falhas: i64 = con.query_row("SELECT COUNT(*) FROM enviar_notas_falhas WHERE resolvida = 0", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if falhas > 0 {
        l.push(p(texto::plural(falhas, "envio falhou", "envios falharam"), "perigo", "Ver", "falhas"));
    }
    let lista = listar(con)?;
    let novas = lista.contatos.iter().filter(|c| c.nao_enviada).count() as i64;
    if novas > 0 {
        let frase = if novas == 1 { "1 nota nova ainda não enviada".to_string() } else { format!("{novas} notas novas ainda não enviadas") };
        l.push(p(frase, "aviso", "Ver", "nao-enviadas"));
    }
    let sem = codigos_sem_contato(con)?.len() as i64;
    if sem > 0 {
        l.push(p(format!("{} com PDF e sem contato cadastrado", texto::plural(sem, "código", "códigos")), "aviso", "Cadastrar contato", "sem-contato"));
    }
    let mut repetidos: BTreeMap<String, i64> = BTreeMap::new();
    for c in lista.contatos.iter().filter(|c| c.repetido) {
        *repetidos.entry(c.codigo.trim().to_string()).or_insert(0) += 1;
    }
    if repetidos.len() == 1 {
        let (codigo, n) = repetidos.into_iter().next().unwrap_or_default();
        l.push(p(format!("{n} contatos com o código {codigo}"), "aviso", "Ver", "repetidos"));
    } else if repetidos.len() > 1 {
        l.push(p(format!("{} códigos com mais de um contato", repetidos.len()), "aviso", "Ver", "repetidos"));
    }
    Ok(l)
}

// ——— Despachante ———

#[tauri::command]
pub async fn enviar_notas(_app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        "listar" => json(db::no_banco(listar).await?),
        "pesquisar" => {
            let termo: String = arg(&args, "termo")?;
            json(db::no_banco(move |con| pesquisar(con, &termo)).await?)
        }
        "contato" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| detalhe(con, id)).await?)
        }
        "verificar_codigo" => {
            let codigo: String = arg(&args, "codigo")?;
            let id: Option<i64> = arg(&args, "id")?;
            json(db::no_banco(move |con| verificar_codigo(con, &codigo, id)).await?)
        }
        "ler_emails" => json(ler_emails(&arg::<String>(&args, "texto")?)),
        "salvar_contato" => {
            let d: ContatoDigitado = arg(&args, "contato")?;
            json(db::no_banco(move |con| salvar_contato(con, &d)).await?)
        }
        "sem_contato" => json(db::no_banco(codigos_sem_contato).await?),
        "info_arquivos" => {
            let caminhos: Vec<String> = arg(&args, "caminhos")?;
            let codigo: String = arg(&args, "codigo")?;
            json(info_arquivos(&caminhos, &codigo))
        }
        "aplicar_modelo" => {
            let (nome, codigo): (String, String) = (arg(&args, "nome")?, arg(&args, "codigo")?);
            let (nota, boleto, avulsos): (bool, bool, bool) = (arg(&args, "nota")?, arg(&args, "boleto")?, arg(&args, "avulsos")?);
            let tipo = envio::tipo(nota, boleto, avulsos);
            let (a, c) = db::no_banco(|con| Ok(envio::modelo(con))).await?;
            json(serde_json::json!({ "tipo": tipo, "assunto": envio::aplicar(&a, &nome, &codigo, tipo), "corpo": envio::aplicar(&c, &nome, &codigo, tipo) }))
        }
        "modelo" => json(
            db::no_banco(|con| {
                let exemplo = contatos(con)?.into_iter().next().map(|c| (c.2, c.1));
                Ok(Modelo {
                    assunto: config::obter(con, envio::CHAVE_ASSUNTO),
                    corpo: config::obter(con, envio::CHAVE_CORPO),
                    assunto_padrao: envio::ASSUNTO_PADRAO,
                    corpo_padrao: envio::CORPO_PADRAO,
                    exemplo,
                })
            })
            .await?,
        ),
        "enviar" => {
            let p: envio::Pedido = arg(&args, "pedido")?;
            json(db::no_banco(move |con| envio::enviar(con, &p)).await?)
        }
        "enviados" => {
            let f: envio::FiltroEnviados = arg(&args, "filtro")?;
            json(db::no_banco(move |con| envio::enviados(con, &f)).await?)
        }
        "dispensar_falha" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| con.execute("UPDATE enviar_notas_falhas SET resolvida = 1 WHERE id = ?1", [id]).map(|_| ()).map_err(|e| e.to_string())).await?)
        }
        "conta" => json(db::no_banco(|con| Ok(envio::conta_tela(con))).await?),
        "provedor" => json(envio::provedor(&arg::<String>(&args, "email")?)),
        "salvar_conta" => {
            let d: envio::ContaDigitada = arg(&args, "conta")?;
            let testar: bool = arg(&args, "testar")?;
            json(db::no_banco(move |con| envio::salvar_conta(con, &d, testar)).await?)
        }
        "pastas" => json(db::no_banco(|con| Ok(pastas(con))).await?),
        "salvar_pasta" => {
            let (qual, caminho): (String, String) = (arg(&args, "qual")?, arg(&args, "caminho")?);
            json(db::no_banco(move |con| salvar_pasta(con, &qual, &caminho)).await?)
        }
        _ => Err(desconhecida("Enviar notas", &acao)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use arquivos::testes::pasta_com;

    fn digitado(id: Option<i64>, codigo: &str, nome: &str, emails: &[&str], pendente: &str) -> ContatoDigitado {
        ContatoDigitado { id, codigo: codigo.into(), nome: nome.into(), emails: emails.iter().map(|e| e.to_string()).collect(), pendente: pendente.into() }
    }

    fn contato(con: &Connection, codigo: &str, nome: &str, emails: &[&str]) -> i64 {
        salvar_contato(con, &digitado(None, codigo, nome, emails, "")).unwrap().id.unwrap()
    }

    #[test]
    fn migrar_e_idempotente_e_so_acrescenta() {
        let con = db::banco_de_teste();
        migrar(&con).unwrap();
        migrar(&con).unwrap();
        for c in ["contato_id", "contato", "arquivos", "corpo", "origem"] {
            assert!(db::coluna_existe(&con, "historico_email", c).unwrap());
        }
        assert_eq!(config::obter(&con, REGISTRO_DESDE), datas::iso(datas::hoje()));
    }

    #[test]
    fn regra_1_contato_valida_e_guarda_emails_em_ordem() {
        let con = db::banco_de_teste();
        let vazio = salvar_contato(&con, &digitado(None, "  ", "", &[], "")).unwrap();
        assert_eq!(vazio.erros["codigo"], "Falta o código do cliente.");
        assert_eq!(vazio.erros["nome"], "Falta o nome.");
        assert_eq!(vazio.erros["emails"], "Falta pelo menos um e-mail para onde mandar as notas.");
        let ruim = salvar_contato(&con, &digitado(None, "1", "A", &["joao@gmail"], "")).unwrap();
        assert!(ruim.erros["emails"].starts_with("\"joao@gmail\" parece incompleto"));
        assert!(ruim.id.is_none());

        // O e-mail digitado e não adicionado entra ao salvar (P7); colado em lote também.
        let id = salvar_contato(&con, &digitado(None, " 5551 ", " ACME ", &["b@acme.com.br"], "a@acme.com.br; A@acme.com.br, b@acme.com.br")).unwrap().id.unwrap();
        let det = detalhe(&con, id).unwrap();
        assert_eq!((det.codigo.as_str(), det.nome.as_str()), ("5551", "ACME"));
        // Ordem preservada e duplicata barrada diferenciando maiúsculas.
        assert_eq!(det.emails, vec!["b@acme.com.br", "a@acme.com.br", "A@acme.com.br"]);
    }

    #[test]
    fn regra_17_e_lixeira_emails_tirados_e_contato_excluido() {
        let con = db::banco_de_teste();
        let id = contato(&con, "10", "ACME", &["a@acme.com.br", "b@acme.com.br"]);
        let d = digitado(Some(id), "10", "ACME", &["b@acme.com.br", "c@acme.com.br"], "");
        salvar_contato(&con, &d).unwrap();
        assert_eq!(detalhe(&con, id).unwrap().emails, vec!["b@acme.com.br", "c@acme.com.br"]);
        let na_lixeira: i64 = con.query_row("SELECT COUNT(*) FROM cadastro_email_destinatarios WHERE excluido_em <> ''", [], |r| r.get(0)).unwrap();
        assert_eq!(na_lixeira, 1, "tirar um e-mail manda para a Lixeira, não apaga");

        // Excluir o contato leva os e-mails e não mexe no histórico.
        con.execute("INSERT INTO historico_email (enviado_em, para, assunto, anexos, contato_id) VALUES ('2026-07-21T10:00:00-03:00', 'b@acme.com.br', 'x', 1, ?1)", [id]).unwrap();
        // O carimbo da Lixeira tem milissegundos: espera para não coincidir com o do e-mail tirado acima.
        std::thread::sleep(std::time::Duration::from_millis(5));
        lixeira::excluir(&con, "cadastros_email", &[id]).unwrap();
        assert!(listar(&con).unwrap().contatos.is_empty());
        assert!(detalhe(&con, id).is_err());
        assert!(pesquisar(&con, "acme").unwrap().is_empty());
        let hist: i64 = con.query_row("SELECT COUNT(*) FROM historico_email", [], |r| r.get(0)).unwrap();
        assert_eq!(hist, 1);
        // Editar um contato que foi para a Lixeira não grava por cima.
        assert!(salvar_contato(&con, &d).unwrap_err().contains("Lixeira"));
        lixeira::restaurar(&con, "cadastros_email", &[id]).unwrap();
        assert_eq!(detalhe(&con, id).unwrap().emails, vec!["b@acme.com.br", "c@acme.com.br"], "restaurar não traz o e-mail que já estava na Lixeira");
    }

    #[test]
    fn regra_18_ordem_da_pesquisa() {
        let con = db::banco_de_teste();
        let keisli = contato(&con, "300", "KEISLI ART ESTOFADOS", &["vendas@keisli.com.br"]);
        let a555 = contato(&con, "555", "ZÉ DA ESQUINA", &["ze@x.com.br"]);
        let a5551 = contato(&con, "5551", "BETA", &["beta@x.com.br"]);
        let nome555 = contato(&con, "77", "555 MÓVEIS", &["m@x.com.br"]);
        let contem = contato(&con, "88", "LOJA 555", &["l@x.com.br"]);
        let alvaro = contato(&con, "1", "Álvaro", &["financeiro@acme.com.br"]);
        // Código exato > código começa com > nome começa com > nome contém.
        assert_eq!(pesquisar(&con, "555").unwrap(), vec![a555, a5551, nome555, contem]);
        // Letras em sequência, sem acento e sem maiúsculas.
        assert_eq!(pesquisar(&con, "kest").unwrap(), vec![keisli]);
        assert_eq!(pesquisar(&con, "ze da").unwrap(), vec![a555]);
        // E-mail também é pesquisado.
        assert_eq!(pesquisar(&con, "financeiro@acme").unwrap(), vec![alvaro]);
        // Sem pesquisa: alfabética por nome (acento não muda a ordem).
        assert_eq!(pesquisar(&con, "").unwrap(), vec![nome555, alvaro, a5551, keisli, contem, a555]);
        // Empate por nome.
        let b = contato(&con, "9", "LOJA B", &["b@x.com.br"]);
        let a = contato(&con, "8", "LOJA A", &["a@x.com.br"]);
        assert_eq!(pesquisar(&con, "loja").unwrap(), vec![contem, a, b]);
    }

    #[test]
    fn situacao_da_nota_e_pendencias_do_inicio() {
        let con = db::banco_de_teste();
        let notas = pasta_com("pend-notas", &["DANFE Cliente-5551 (21-07-2026).pdf", "DANFE Cliente-555 (20-07-2026).pdf", "DANFE Cliente-900 (19-07-2026).pdf"]);
        let boletos = pasta_com("pend-boletos", &["BOLETO Cliente-5551 (21-07-2026).pdf", "BOLETO Cliente-901 (19-07-2026).pdf"]);
        salvar_pasta(&con, "notas", notas.to_str().unwrap()).unwrap();
        salvar_pasta(&con, "boletos", boletos.to_str().unwrap()).unwrap();
        config::definir(&con, REGISTRO_DESDE, "2026-07-01").unwrap();
        let acme = contato(&con, "5551", "ACME", &["a@acme.com.br"]);
        let ze = contato(&con, "555", "ZÉ", &["z@x.com.br"]);
        contato(&con, "555", "ZÉ FILIAL", &["f@x.com.br"]);
        // Nota de ACME enviada; a de ZÉ não.
        let caminho = notas.join("DANFE Cliente-5551 (21-07-2026).pdf").display().to_string();
        let para = ["a@acme.com.br".to_string()];
        envio::registrar_envio(&con, &envio::Registro { contato_id: acme, contato: "ACME", para: &para, assunto: "x", corpo: "", arquivos: &[caminho], origem: "notas" }).unwrap();
        let l = listar(&con).unwrap();
        let linha = |id| l.contatos.iter().find(|c| c.id == id).unwrap();
        assert_eq!(linha(acme).nota.as_ref().unwrap().nome, "DANFE Cliente-5551 (21-07-2026).pdf");
        assert!(linha(acme).enviada_em.is_some() && !linha(acme).nao_enviada);
        assert_eq!(linha(ze).nota.as_ref().unwrap().nome, "DANFE Cliente-555 (20-07-2026).pdf");
        assert!(linha(ze).nao_enviada && linha(ze).repetido);

        let sem = codigos_sem_contato(&con).unwrap();
        assert_eq!(sem, vec![SemContato { codigo: "900".into(), notas: 1, boletos: 0 }, SemContato { codigo: "901".into(), notas: 0, boletos: 1 }]);
        let p: Vec<(String, Option<String>)> = pendencias(&con, datas::hoje()).unwrap().into_iter().map(|p| (p.frase, p.filtro)).collect();
        assert_eq!(p, vec![
            ("2 notas novas ainda não enviadas".to_string(), Some("nao-enviadas".to_string())),
            ("2 códigos com PDF e sem contato cadastrado".to_string(), Some("sem-contato".to_string())),
            ("2 contatos com o código 555".to_string(), Some("repetidos".to_string())),
        ]);
        // Notas de antes do início do registro não são dadas como não enviadas.
        config::definir(&con, REGISTRO_DESDE, "2026-08-01").unwrap();
        assert!(listar(&con).unwrap().contatos.iter().all(|c| !c.nao_enviada));
        std::fs::remove_dir_all(&notas).unwrap();
        std::fs::remove_dir_all(&boletos).unwrap();
    }

    #[test]
    fn falha_sem_reenvio_vira_pendencia() {
        let con = db::banco_de_teste();
        let para = ["a@x.com.br".to_string()];
        let r = envio::Registro { contato_id: 0, contato: "", para: &para, assunto: "x", corpo: "", arquivos: &[], origem: "notas" };
        envio::registrar_falha(&con, &r, "Sem conexão").unwrap();
        let p = pendencias(&con, datas::hoje()).unwrap();
        assert_eq!((p[0].frase.as_str(), p[0].tom, p[0].filtro.as_deref()), ("1 envio falhou", "perigo", Some("falhas")));
        envio::registrar_envio(&con, &r).unwrap();
        assert!(pendencias(&con, datas::hoje()).unwrap().is_empty());
    }

    #[test]
    fn regras_14_e_16_pastas() {
        let con = db::banco_de_teste();
        let p = pasta_com("pastas", &["DANFE Cliente-1 (01-07-2026).pdf", "DANFE Cliente-1 (02-07-2026).pdf", "DANFE Cliente-2.pdf", "solto.pdf"]);
        // Pasta preenchida precisa existir; vazia é aceita.
        assert!(salvar_pasta(&con, "notas", "Z:\\nao\\existe").unwrap_err().starts_with("Não encontramos a pasta"));
        let c = salvar_pasta(&con, "notas", p.to_str().unwrap()).unwrap();
        assert_eq!((c.pdfs, c.codigos), (3, 2));
        salvar_pasta(&con, "notas", "").unwrap();
        assert_eq!(pasta_notas(&con), "");
        // Uma pasta dos boletos: só uma chave preenchida vale; diferentes perguntam (nunca escolhe sozinha).
        config::definir(&con, "boletos_pasta_pdfs", "C:\\importar").unwrap();
        assert_eq!(pasta_boletos(&con), "C:\\importar");
        assert!(pastas(&con).conflito.is_none());
        config::definir(&con, "autoemail_pasta_boletos", "c:\\IMPORTAR\\").unwrap();
        assert!(pastas(&con).conflito.is_none(), "a mesma pasta com outra caixa e barra no fim não é conflito");
        assert_eq!(pasta_boletos(&con), "c:\\IMPORTAR\\");
        config::definir(&con, "autoemail_pasta_boletos", "C:\\enviar").unwrap();
        assert_eq!(pastas(&con).conflito, Some(("C:\\enviar".to_string(), "C:\\importar".to_string())));
        // Sem escolha, nenhuma das duas é usada: a busca do boleto no envio fica bloqueada.
        assert_eq!(pasta_boletos(&con), "");
        con.execute("INSERT INTO cadastros_email (codigo, nome) VALUES ('1', 'Teste')", []).unwrap();
        let id = con.last_insert_rowid();
        assert_eq!(detalhe(&con, id).unwrap().boletos.situacao, Situacao::Conflito);
        salvar_pasta(&con, "boletos", p.to_str().unwrap()).unwrap();
        assert!(pastas(&con).conflito.is_none());
        assert_eq!(pasta_boletos(&con), p.to_str().unwrap(), "depois da escolha usa a escolhida");
        assert_eq!(detalhe(&con, id).unwrap().boletos.situacao, Situacao::Ok);
        assert_eq!(config::obter(&con, "boletos_pasta_pdfs"), config::obter(&con, "autoemail_pasta_boletos"));
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn protecao_do_codigo_em_arquivo_escolhido_a_mao() {
        let p = pasta_com("protecao", &["DANFE Cliente-5551 (21-07-2026).pdf", "DANFE Cliente-555 (21-07-2026).pdf", "contrato.pdf"]);
        let c = |n: &str| p.join(n).display().to_string();
        let i = info_arquivos(&[c("DANFE Cliente-5551 (21-07-2026).pdf"), c("DANFE Cliente-555 (21-07-2026).pdf"), c("contrato.pdf"), c("sumiu.pdf")], "555");
        let r: Vec<(&str, Option<&str>)> = i.iter().map(|a| (a.nome.as_str(), a.outro_codigo.as_deref())).collect();
        assert_eq!(r, vec![("DANFE Cliente-5551 (21-07-2026).pdf", Some("5551")), ("DANFE Cliente-555 (21-07-2026).pdf", None), ("contrato.pdf", None)]);
        assert_eq!(i[0].data, "2026-07-21");
        std::fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn codigo_repetido_so_avisa_e_conta_pdfs() {
        let con = db::banco_de_teste();
        let p = pasta_com("codigo", &["DANFE Cliente-42 (01-07-2026).pdf", "DANFE Cliente-421.pdf"]);
        salvar_pasta(&con, "notas", p.to_str().unwrap()).unwrap();
        let id = contato(&con, "42", "LOJA", &["l@x.com.br"]);
        let v = verificar_codigo(&con, " 42 ", None).unwrap();
        assert_eq!((v.outro.map(|o| o.id), v.notas, v.boletos), (Some(id), Some(1), None));
        assert!(verificar_codigo(&con, "42", Some(id)).unwrap().outro.is_none());
        // Só avisa: salvar com o mesmo código continua possível (Q-AE6).
        assert!(salvar_contato(&con, &digitado(None, "42", "OUTRA", &["o@x.com.br"], "")).unwrap().id.is_some());
        // Código de contato na Lixeira: avisa para restaurar em vez de cadastrar de novo (5.18).
        let velho = contato(&con, "77", "VELHA", &["v@x.com.br"]);
        lixeira::excluir(&con, "cadastros_email", &[velho]).unwrap();
        let v = verificar_codigo(&con, "77", None).unwrap();
        assert_eq!((v.outro.is_none(), v.na_lixeira.map(|o| o.id)), (true, Some(velho)));
        assert!(verificar_codigo(&con, "42", None).unwrap().na_lixeira.is_none());
        let lidos = ler_emails("a@x.com.br, joao@gmail");
        assert_eq!((lidos.validos, lidos.invalidos), (vec!["a@x.com.br".to_string()], vec!["joao@gmail".to_string()]));
        std::fs::remove_dir_all(&p).unwrap();
    }
}
