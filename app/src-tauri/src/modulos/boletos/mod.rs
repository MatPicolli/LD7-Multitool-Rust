//! Boletos. Regras: docs/ESPECIFICACAO-UX.md, 6.2 e capítulo 8. Guia: app/PADROES.md.
//!
//! Estado gravado como inteiro (regra 1): 0 Aberto ('A receber'), 1 Pago ('Recebido'),
//! 2 Cancelado, 3 Protestado. Aviso de vencimento com 2 dias (Q-B7).
//!
//! Colunas novas (aditivas, o programa antigo ignora): `pagina` (página do PDF, nula nos antigos),
//! `recebido_em` (Q-B4, opcional), `enviado_em` (último envio por e-mail), `nao_lidos` (campos que a
//! leitura do PDF não achou: "nome,valor,vencimento") e `nfe_manual` (nota escolhida ou tirada à mão:
//! a busca automática não mexe).
//!
//! Filtros com que a tela abre: `vencidos`, `vencendo`, `protestados`, `importar` (abre a importação),
//! `conferir`, `sem-pdf`, `sem-nota`, `nao-enviados` e `escolher-pasta` (vai direto a Ajustes › Boletos,
//! onde as duas pastas antigas aparecem para a escolha, regra 14).

mod envio;
mod importar;
mod nfe;

use std::{collections::HashMap, path::Path};

use chrono::{Duration, NaiveDate};
use rusqlite::{Connection, Row};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Pendencia, arg, contar_e_somar, desconhecida, json};
use crate::{
    comum::{config, datas, dinheiro, email::ContaEnvio, texto::plural},
    db,
};

pub const VERIFICA: bool = true;
const AVISO_DIAS: i64 = 2;

pub fn migrar(con: &Connection) -> Result<(), String> {
    db::adicionar_coluna(con, "boletos", "pagina", "INTEGER")?;
    db::adicionar_coluna(con, "boletos", "recebido_em", "TEXT NOT NULL DEFAULT ''")?;
    db::adicionar_coluna(con, "boletos", "enviado_em", "TEXT NOT NULL DEFAULT ''")?;
    db::adicionar_coluna(con, "boletos", "nao_lidos", "TEXT NOT NULL DEFAULT ''")?;
    db::adicionar_coluna(con, "boletos", "nfe_manual", "INTEGER NOT NULL DEFAULT 0")
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Boleto {
    pub id: i64,
    pub nome: String,
    /// Texto invariante ("1325.41").
    pub valor: String,
    /// 'yyyy-MM-dd'.
    pub validade: String,
    pub nosso_numero: String,
    pub nfe_referente: String,
    pub estado: i64,
    pub caminho_arquivo: String,
    pub caminho_nfe: String,
    pub pagina: Option<i64>,
    pub recebido_em: String,
    pub enviado_em: String,
    pub nao_lidos: String,
    pub nfe_manual: bool,
}

const COLUNAS: &str =
    "id, nome, valor, validade, nosso_numero, nfe_referente, estado, caminho_arquivo, caminho_nfe, pagina, recebido_em, enviado_em, nao_lidos, nfe_manual";

fn ler(l: &Row) -> rusqlite::Result<Boleto> {
    Ok(Boleto {
        id: l.get(0)?,
        nome: l.get(1)?,
        valor: l.get(2)?,
        validade: l.get(3)?,
        nosso_numero: l.get(4)?,
        nfe_referente: l.get(5)?,
        estado: l.get(6)?,
        caminho_arquivo: l.get(7)?,
        caminho_nfe: l.get(8)?,
        pagina: l.get(9)?,
        recebido_em: l.get(10)?,
        enviado_em: l.get(11)?,
        nao_lidos: l.get(12)?,
        nfe_manual: l.get(13)?,
    })
}

fn consultar(con: &Connection, filtro: &str, params: impl rusqlite::Params) -> Result<Vec<Boleto>, String> {
    let mut st = con.prepare(&format!("SELECT {COLUNAS} FROM boletos WHERE {filtro}")).map_err(|e| e.to_string())?;
    st.query_map(params, ler).and_then(Iterator::collect).map_err(|e| e.to_string())
}

pub fn buscar(con: &Connection, id: i64) -> Result<Boleto, String> {
    consultar(con, "id = ?1 AND excluido_em = ''", [id])?
        .pop()
        .ok_or_else(|| "Este boleto não existe mais. Talvez tenha sido excluído.".to_string())
}

// ——— Situação (regras 4 e 5) ———

/// Vencimento de verdade. O que a leitura do PDF não achou foi gravado como o dia da importação
/// (regra 11) e não é prazo: não conta como vencido nem vencendo (B-5), só como 'Precisa conferir'.
fn prazo(b: &Boleto) -> Option<NaiveDate> {
    if b.nao_lidos.contains("vencimento") { None } else { datas::ler_iso(&b.validade) }
}

/// Mesma regra de `prazo` para as consultas do Início.
const COM_PRAZO: &str = "instr(nao_lidos, 'vencimento') = 0";

/// Regra 4: só Aberto vence; protestado vencido continua 'Protestado' (Q-B2).
pub fn vencido(b: &Boleto, hoje: NaiveDate) -> bool {
    b.estado == 0 && prazo(b).is_some_and(|v| v < hoje)
}

/// Regra 5: Aberto e vencimento até hoje + 2 dias, vencidos incluídos.
pub fn alerta(b: &Boleto, hoje: NaiveDate) -> bool {
    b.estado == 0 && prazo(b).is_some_and(|v| v <= hoje + Duration::days(AVISO_DIAS))
}

/// Palavra da coluna Situação (spec 5.8) e o tom do ícone.
pub fn situacao(b: &Boleto, hoje: NaiveDate) -> (String, &'static str) {
    match b.estado {
        1 => match datas::ler_iso(&b.recebido_em) {
            Some(d) => (format!("Recebido em {}", datas::br(d)), "sucesso"),
            None => ("Recebido".into(), "sucesso"),
        },
        2 => ("Cancelado".into(), "neutro"),
        3 => ("Protestado".into(), "aviso"),
        // O vencimento que a leitura não achou é "hoje" só para preencher (regra 11): não é prazo de verdade.
        _ if b.nao_lidos.contains("vencimento") => ("Precisa conferir".into(), "aviso"),
        _ => match datas::ler_iso(&b.validade).map(|v| (v - hoje).num_days()) {
            Some(d) if d < 0 => (format!("Vencido há {}", plural(-d, "dia", "dias")), "perigo"),
            Some(0) => ("Vence hoje".into(), "aviso"),
            Some(d) => (format!("Vence em {}", plural(d, "dia", "dias")), if d <= AVISO_DIAS { "aviso" } else { "neutro" }),
            None => ("A receber".into(), "neutro"),
        },
    }
}

/// Campos da pesquisa (regra 8). A tela compara com `casa`, que ignora acento, maiúsculas e
/// pontuação: "1.234,50", "1234,50" e "1234.50" casam com o mesmo valor.
fn busca(b: &Boleto, situacao: &str) -> Vec<String> {
    let nome_estado = match b.estado {
        0 => "A receber Aberto",
        1 => "Recebido Pago",
        2 => "Cancelado",
        _ => "Protestado A receber",
    };
    vec![
        b.nome.clone(),
        dinheiro::numero(dinheiro::ler_banco(&b.valor)),
        datas::iso_para_br(&b.validade),
        b.nosso_numero.clone(),
        b.nfe_referente.clone(),
        situacao.to_string(),
        nome_estado.to_string(),
    ]
}

// ——— Lista ———

#[derive(Serialize)]
struct Linha {
    #[serde(flatten)]
    b: Boleto,
    situacao: String,
    tom: &'static str,
    alerta: bool,
    vencido: bool,
    existe_pdf: bool,
    existe_nfe: bool,
    /// Sem PDF ou PDF apagado; com a pasta fora do ar não dá para saber, então não conta.
    sem_pdf: bool,
    /// '1 de 3' quando o mesmo PDF tem vários boletos.
    parcela: String,
    conferir: bool,
    busca: Vec<String>,
}

#[derive(Serialize)]
struct Lista {
    boletos: Vec<Linha>,
    hoje: String,
    conta_configurada: bool,
    pastas: Pastas,
}

/// Arquivo existe? None quando a pasta dele não responde (disco de rede desconectado).
/// Pasta fora do ar demora a responder: pergunta cada pasta uma vez só.
fn existe(caminho: &str, pastas: &mut HashMap<String, bool>) -> Option<bool> {
    if caminho.is_empty() {
        return Some(false);
    }
    let p = Path::new(caminho);
    let pai = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
    pastas.entry(pai.clone()).or_insert_with(|| Path::new(&pai).is_dir()).then(|| p.is_file())
}

/// Regra 6: vencimento crescente, empate por nome.
fn listar(con: &Connection, hoje: NaiveDate) -> Result<Lista, String> {
    let boletos = consultar(con, "excluido_em = '' ORDER BY validade, nome", [])?;
    let mut por_arquivo: HashMap<String, Vec<(Option<i64>, String, i64)>> = HashMap::new();
    for b in boletos.iter().filter(|b| !b.caminho_arquivo.is_empty()) {
        por_arquivo.entry(b.caminho_arquivo.to_lowercase()).or_default().push((b.pagina, b.validade.clone(), b.id));
    }
    por_arquivo.values_mut().for_each(|v| v.sort());
    let mut pastas_vistas = HashMap::new();
    let linhas = boletos
        .into_iter()
        .map(|b| {
            let (situacao, tom) = situacao(&b, hoje);
            let pdf = existe(&b.caminho_arquivo, &mut pastas_vistas);
            let parcela = por_arquivo
                .get(&b.caminho_arquivo.to_lowercase())
                .filter(|v| v.len() > 1)
                .and_then(|v| v.iter().position(|x| x.2 == b.id).map(|i| format!("{} de {}", i + 1, v.len())))
                .unwrap_or_default();
            Linha {
                alerta: alerta(&b, hoje),
                vencido: vencido(&b, hoje),
                existe_pdf: pdf == Some(true),
                sem_pdf: pdf == Some(false),
                existe_nfe: existe(&b.caminho_nfe, &mut pastas_vistas) == Some(true),
                conferir: b.estado != 2 && precisa_conferir(&b),
                busca: busca(&b, &situacao),
                parcela,
                situacao,
                tom,
                b,
            }
        })
        .collect();
    Ok(Lista { boletos: linhas, hoje: datas::iso(hoje), conta_configurada: ContaEnvio::carregar(con).configurada(), pastas: pastas(con) })
}

// ——— Lançar e corrigir ———

/// Regra 10: nome obrigatório; valor de 0 a 1.000.000.000 com 2 casas; textos com Trim.
/// Regra 7: valor em texto invariante e vencimento 'yyyy-MM-dd'.
pub fn validar(b: &mut Boleto) -> Result<(), String> {
    b.nome = b.nome.trim().to_string();
    b.nosso_numero = b.nosso_numero.trim().to_string();
    b.nfe_referente = b.nfe_referente.trim().to_string();
    if b.nome.is_empty() {
        return Err("Informe o nome do cliente.".into());
    }
    let valor = b.valor.trim().parse::<Decimal>().map_err(|_| "Informe o valor do boleto, por exemplo 1.325,41.".to_string())?;
    if valor < Decimal::ZERO || valor > Decimal::from(1_000_000_000) {
        return Err("O valor precisa ficar entre R$ 0,00 e R$ 1.000.000.000,00.".into());
    }
    b.valor = dinheiro::para_banco(valor.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero));
    b.validade = datas::ler_iso(&b.validade).map(datas::iso).ok_or("Informe o vencimento (dd/mm/aaaa).")?;
    if !(0..=3).contains(&b.estado) {
        return Err("Escolha a situação do boleto.".into());
    }
    b.recebido_em = if b.estado == 1 { datas::ler_iso(&b.recebido_em).map(datas::iso).unwrap_or_default() } else { String::new() };
    Ok(())
}

/// Possível duplicata (aviso, nunca chave): mesmo nosso número, ou mesmo cliente + valor + vencimento.
pub fn duplicata(con: &Connection, b: &Boleto) -> Result<Option<Boleto>, String> {
    let valor = dinheiro::ler_banco(&b.valor);
    let nome = b.nome.to_lowercase();
    Ok(consultar(
        con,
        "excluido_em = '' AND id <> ?1 AND ((?2 <> '' AND nosso_numero = ?2) OR validade = ?3) ORDER BY validade, nome",
        rusqlite::params![b.id, b.nosso_numero, b.validade],
    )?
    .into_iter()
    .find(|o| {
        (!b.nosso_numero.is_empty() && o.nosso_numero == b.nosso_numero)
            || (o.validade == b.validade && o.nome.to_lowercase() == nome && dinheiro::ler_banco(&o.valor) == valor)
    }))
}

#[derive(Serialize, Debug)]
struct Salvo {
    id: i64,
    /// Possível duplicata: nada foi gravado; a tela pergunta 'Salvar mesmo assim'.
    duplicata: Option<Boleto>,
}

fn salvar(con: &Connection, mut b: Boleto, forcar: bool) -> Result<Salvo, String> {
    validar(&mut b)?;
    let erro = |e: rusqlite::Error| crate::comum::erro::com_detalhes("Não consegui gravar o boleto. Nada foi alterado.", &e.to_string());
    if b.id == 0 {
        let d = if forcar { None } else { duplicata(con, &b)? };
        if d.is_some() {
            return Ok(Salvo { id: 0, duplicata: d });
        }
        con.execute(
            "INSERT INTO boletos (nome, valor, validade, nosso_numero, nfe_referente, estado, caminho_arquivo, caminho_nfe, pagina, recebido_em, nao_lidos, nfe_manual)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            rusqlite::params![b.nome, b.valor, b.validade, b.nosso_numero, b.nfe_referente, b.estado, b.caminho_arquivo, b.caminho_nfe, b.pagina, b.recebido_em, b.nao_lidos, b.nfe_manual],
        )
        .map_err(erro)?;
        return Ok(Salvo { id: con.last_insert_rowid(), duplicata: None });
    }
    // `pagina` e `enviado_em` não são do formulário: ficam como estão.
    let n = con
        .execute(
            "UPDATE boletos SET nome = ?1, valor = ?2, validade = ?3, nosso_numero = ?4, nfe_referente = ?5, estado = ?6,
                 caminho_arquivo = ?7, caminho_nfe = ?8, recebido_em = ?9, nao_lidos = ?10, nfe_manual = ?11
             WHERE id = ?12 AND excluido_em = ''",
            rusqlite::params![b.nome, b.valor, b.validade, b.nosso_numero, b.nfe_referente, b.estado, b.caminho_arquivo, b.caminho_nfe, b.recebido_em, b.nao_lidos, b.nfe_manual, b.id],
        )
        .map_err(erro)?;
    if n == 0 {
        return Err("Este boleto não existe mais. Talvez tenha sido excluído. Nada foi alterado.".into());
    }
    Ok(Salvo { id: b.id, duplicata: None })
}

// ——— Mudar a situação ———

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Antes {
    id: i64,
    estado: i64,
    recebido_em: String,
}

/// Grava na hora e devolve como estava, para 'Desfazer'. Só mexe nos que mudam de fato.
fn marcar(con: &Connection, ids: &[i64], estado: i64) -> Result<Vec<Antes>, String> {
    if !(0..=3).contains(&estado) {
        return Err("Situação desconhecida.".into());
    }
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut antes = Vec::new();
    for id in ids {
        let atual = tx.query_row(
            "SELECT estado, recebido_em FROM boletos WHERE id = ?1 AND excluido_em = '' AND estado <> ?2",
            rusqlite::params![id, estado],
            |l| Ok(Antes { id: *id, estado: l.get(0)?, recebido_em: l.get(1)? }),
        );
        let Ok(a) = atual else { continue };
        tx.execute("UPDATE boletos SET estado = ?1, recebido_em = '' WHERE id = ?2", rusqlite::params![estado, id]).map_err(|e| e.to_string())?;
        antes.push(a);
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(antes)
}

fn restaurar_estados(con: &Connection, antes: &[Antes]) -> Result<(), String> {
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    for a in antes {
        tx.execute("UPDATE boletos SET estado = ?1, recebido_em = ?2 WHERE id = ?3", rusqlite::params![a.estado, a.recebido_em, a.id])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

// ——— Pastas (Q-G1: uma 'Pasta dos boletos' só) ———

const CONFLITO: &str = "Há duas pastas de boletos da versão anterior. Escolha qual usar";

#[derive(Serialize, Debug, PartialEq)]
pub struct Pastas {
    pub boletos: String,
    pub notas: String,
    /// As duas chaves antigas preenchidas com pastas diferentes: (importação, Enviar notas).
    /// A tela pergunta qual usar (6.1 regra 14); até lá `boletos` vem vazia e importar fica bloqueado.
    pub conflito: Option<(String, String)>,
}

pub fn pastas(con: &Connection) -> Pastas {
    // Uma regra só com o Enviar notas (Q-G1): mesma pasta e mesma checagem de conflito.
    use crate::modulos::enviar_notas;
    Pastas {
        boletos: enviar_notas::pasta_boletos(con).trim().to_string(),
        notas: config::obter(con, "autoemail_pasta_nfe").trim().to_string(),
        conflito: enviar_notas::conflito(con).map(|(envio, importacao)| (importacao, envio)),
    }
}

/// Regra 26: vazia é aceita; preenchida precisa existir. A pasta dos boletos vai para as duas
/// chaves antigas (a do Enviar notas e a da importação), que passam a ser um ajuste só.
fn salvar_pastas(con: &Connection, boletos: Option<&str>, notas: Option<&str>) -> Result<(), String> {
    let boletos = boletos.map(str::trim);
    let notas = notas.map(str::trim);
    if let Some(p) = boletos.filter(|p| !p.is_empty() && !Path::new(p).is_dir()) {
        return Err(format!("Não encontramos a pasta {p}. Pode ter sido renomeada ou estar num disco desconectado. Nada foi salvo."));
    }
    if let Some(p) = notas.filter(|p| !p.is_empty() && !Path::new(p).is_dir()) {
        return Err(format!("Não encontramos a pasta de notas {p}. Nada foi salvo."));
    }
    if let Some(p) = boletos {
        config::definir(con, "boletos_pasta_pdfs", p)?;
        config::definir(con, "autoemail_pasta_boletos", p)?;
    }
    if let Some(p) = notas {
        config::definir(con, "autoemail_pasta_nfe", p)?;
    }
    Ok(())
}

// ——— Início (spec 3.2) ———

/// Valor zero, nome igual ao do arquivo (a leitura não achou o pagador) ou campo marcado como não lido.
pub fn precisa_conferir(b: &Boleto) -> bool {
    let arquivo = Path::new(&b.caminho_arquivo).file_stem().map(|s| s.to_string_lossy().to_lowercase());
    dinheiro::ler_banco(&b.valor).is_zero() || !b.nao_lidos.is_empty() || arquivo.is_some_and(|a| a == b.nome.to_lowercase())
}

pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let h = datas::iso(hoje);
    let ate = datas::iso(hoje + Duration::days(AVISO_DIAS));
    let mut p = Vec::new();
    let mut checar = |sql: &str, params: &[&str], acao, filtro: &str, frase: &dyn Fn(i64) -> String, com_valor: bool| -> Result<(), String> {
        let (n, total) = contar_e_somar(con, sql, params)?;
        if n > 0 {
            let tom = if filtro == "vencidos" { "perigo" } else { "aviso" };
            p.push(Pendencia { modulo: "boletos", frase: frase(n), valor: com_valor.then(|| dinheiro::formatar(total)), tom, acao, filtro: Some(filtro.into()) });
        }
        Ok(())
    };
    checar(&format!("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 0 AND {COM_PRAZO} AND validade < ?1"), &[&h], "Ver boletos", "vencidos",
        &|n| format!("{} vencido{}", plural(n, "boleto", "boletos"), if n == 1 { "" } else { "s" }), true)?;
    let dia = (hoje + Duration::days(AVISO_DIAS)).format("%d/%m").to_string();
    checar(&format!("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 0 AND {COM_PRAZO} AND validade BETWEEN ?1 AND ?2"), &[&h, &ate], "Ver boletos", "vencendo",
        &|n| format!("{} até {dia}", plural(n, "vence", "vencem")), true)?;
    checar("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 3", &[], "Ver boletos", "protestados",
        &|n| plural(n, "boleto protestado", "boletos protestados"), true)?;
    checar(&format!("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 0 AND {COM_PRAZO} AND validade BETWEEN ?1 AND ?2 AND enviado_em = ''"), &[&h, &ate],
        "Ver boletos", "nao-enviados", &|n| format!("{} ainda não {}", plural(n, "boleto vencendo", "boletos vencendo"), if n == 1 { "enviado" } else { "enviados" }), false)?;
    // Cancelados ficam de fora: não serão cobrados.
    let conferir = consultar(con, "excluido_em = '' AND estado <> 2", [])?.iter().filter(|b| precisa_conferir(b)).count() as i64;
    let mut pastas_vistas = HashMap::new();
    let sem_pdf = consultar(con, "excluido_em = '' AND estado IN (0, 3)", [])?.iter().filter(|b| existe(&b.caminho_arquivo, &mut pastas_vistas) == Some(false)).count() as i64;
    // Só os a receber: é para mandar ao cliente que a nota importa.
    let (sem_nota, _) = contar_e_somar(con, "SELECT valor FROM boletos WHERE excluido_em = '' AND estado IN (0, 3) AND nfe_referente <> '' AND caminho_nfe = ''", &[])?;
    let pastas = pastas(con);
    // Regra 14: com as duas pastas antigas diferentes, 'PDFs novos' não conta de nenhuma; pede a escolha.
    if pastas.conflito.is_some() {
        p.push(Pendencia { modulo: "boletos", frase: CONFLITO.into(), valor: None, tom: "aviso", acao: "Escolher pasta", filtro: Some("escolher-pasta".into()) });
    }
    let pasta = pastas.boletos;
    let novos = if !pasta.is_empty() && Path::new(&pasta).is_dir() { importar::arquivos(con, &pasta, false)?.arquivos.len() as i64 } else { 0 };
    for (n, acao, filtro, frase) in [
        (conferir, "Conferir", "conferir", format!("{} de conferência", plural(conferir, "boleto precisa", "boletos precisam"))),
        (sem_pdf, "Ver boletos", "sem-pdf", format!("{} sem PDF", plural(sem_pdf, "boleto a receber", "boletos a receber"))),
        (sem_nota, "Procurar notas", "sem-nota", format!("{} sem nota fiscal ligada", plural(sem_nota, "boleto", "boletos"))),
        (novos, "Importar PDFs", "importar", format!("Há {} para importar", plural(novos, "PDF de boleto", "PDFs de boleto"))),
    ] {
        if n > 0 {
            p.push(Pendencia { modulo: "boletos", frase, valor: None, tom: "aviso", acao, filtro: Some(filtro.into()) });
        }
    }
    Ok(p)
}

// ——— Despachante ———

#[derive(Serialize)]
struct NotaAchada {
    caminho: Option<String>,
    pasta_configurada: bool,
    pasta_existe: bool,
}

fn atualizar(con: &Connection, sql: &str, caminho: &str, id: i64) -> Result<(), String> {
    con.execute(sql, rusqlite::params![caminho, id]).map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn boletos(_app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        "listar" => json(db::no_banco(|con| listar(con, datas::hoje())).await?),
        "salvar" => {
            let b: Boleto = arg(&args, "boleto")?;
            let forcar = arg::<Option<bool>>(&args, "forcar")?.unwrap_or(false);
            json(db::no_banco(move |con| salvar(con, b, forcar)).await?)
        }
        "marcar" => {
            let (ids, estado): (Vec<i64>, i64) = (arg(&args, "ids")?, arg(&args, "estado")?);
            json(db::no_banco(move |con| marcar(con, &ids, estado)).await?)
        }
        "restaurar_estados" => {
            let antes: Vec<Antes> = arg(&args, "antes")?;
            json(db::no_banco(move |con| restaurar_estados(con, &antes)).await?)
        }
        "trocar_pdf" => {
            let (id, caminho): (i64, String) = (arg(&args, "id")?, arg(&args, "caminho")?);
            json(db::no_banco(move |con| atualizar(con, "UPDATE boletos SET caminho_arquivo = ?1 WHERE id = ?2 AND excluido_em = ''", &caminho, id)).await?)
        }
        // Nota escolhida ou tirada à mão: a busca automática não mexe mais.
        "trocar_nota" => {
            let (id, caminho): (i64, String) = (arg(&args, "id")?, arg(&args, "caminho")?);
            json(db::no_banco(move |con| atualizar(con, "UPDATE boletos SET caminho_nfe = ?1, nfe_manual = 1 WHERE id = ?2 AND excluido_em = ''", &caminho, id)).await?)
        }
        "procurar_nota" => {
            let numero: String = arg(&args, "numero")?;
            json(db::no_banco(move |con| {
                let pasta = pastas(con).notas;
                let pasta_existe = !pasta.is_empty() && Path::new(&pasta).is_dir();
                let caminho = if pasta_existe { nfe::achar(&nfe::indexar(&pasta), &numero) } else { None };
                Ok(NotaAchada { caminho, pasta_configurada: !pasta.is_empty(), pasta_existe })
            })
            .await?)
        }
        "procurar_notas" => json(db::no_banco(|con| nfe::procurar(con, &pastas(con).notas)).await?),
        "pastas" => json(db::no_banco(|con| Ok(pastas(con))).await?),
        "salvar_pastas" => {
            let (b, n): (Option<String>, Option<String>) = (arg(&args, "boletos")?, arg(&args, "notas")?);
            json(db::no_banco(move |con| salvar_pastas(con, b.as_deref(), n.as_deref())).await?)
        }
        "arquivos" => {
            let reimportar = arg::<Option<bool>>(&args, "reimportar")?.unwrap_or(false);
            json(db::no_banco(move |con| {
                let p = pastas(con);
                if p.conflito.is_some() {
                    return Err(format!("{CONFLITO} em Ajustes › Boletos. Nada foi importado."));
                }
                importar::arquivos(con, &p.boletos, reimportar)
            })
            .await?)
        }
        "ler_pdf" => {
            let caminho: String = arg(&args, "caminho")?;
            let faltando = arg::<Option<bool>>(&args, "faltando")?.unwrap_or(false);
            json(db::no_banco(move |con| importar::ler_pdf(con, &caminho, faltando)).await?)
        }
        "importar" => {
            let candidatos: Vec<importar::Candidato> = arg(&args, "candidatos")?;
            json(db::no_banco(move |con| importar::importar(con, candidatos, &pastas(con).notas, datas::hoje())).await?)
        }
        "desfazer_importacao" => {
            let ids: Vec<i64> = arg(&args, "ids")?;
            json(db::no_banco(move |con| importar::desfazer(con, &ids)).await?)
        }
        "modelo" => json(db::no_banco(|con| Ok(envio::modelo(con))).await?),
        "preparar_envio" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| envio::preparar(con, id)).await?)
        }
        "enviar" => {
            let pedido: envio::Pedido = arg(&args, "pedido")?;
            json(db::no_banco(move |con| envio::enviar(con, pedido)).await?)
        }
        _ => Err(desconhecida("Boletos", &acao)),
    }
}

#[cfg(test)]
pub(crate) mod testes {
    use super::*;

    pub fn dia(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    pub fn boleto(nome: &str, valor: &str, validade: &str, estado: i64) -> Boleto {
        Boleto { nome: nome.into(), valor: valor.into(), validade: validade.into(), estado, ..Default::default() }
    }

    #[test]
    fn migracao_aditiva_e_idempotente() {
        let con = db::banco_de_teste();
        migrar(&con).unwrap();
        for c in ["pagina", "recebido_em", "enviado_em", "nao_lidos", "nfe_manual"] {
            assert!(db::coluna_existe(&con, "boletos", c).unwrap(), "{c}");
        }
        // INSERT do programa antigo (sem as colunas novas) continua funcionando.
        con.execute(
            "INSERT INTO boletos (nome, valor, validade, nosso_numero, nfe_referente, estado, caminho_arquivo, caminho_nfe) VALUES ('A', '1.5', '2026-01-01', '', '', 0, '', '')",
            [],
        )
        .unwrap();
        let b = buscar(&con, 1).unwrap();
        assert_eq!((b.pagina, b.nfe_manual, b.nao_lidos.as_str()), (None, false, ""));
    }

    #[test]
    fn pendencias_por_data_e_fora_da_lixeira() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, estado, caminho_arquivo) VALUES
                ('A', '100.00', '2026-12-08', 0, 'C:\\x.pdf'), ('B', '50.50', '2026-12-08', 0, 'C:\\x.pdf'),
                ('C', '10', '2026-12-11', 0, 'C:\\x.pdf'), ('D', '10', '2026-12-12', 0, 'C:\\x.pdf'),
                ('E', '300', '2026-01-01', 3, 'C:\\x.pdf'), ('F', '999', '2026-01-01', 1, ''),
                ('H', '1', '2027-06-01', 0, 'C:\\pasta-que-nao-existe-ld7\\boleto-h.pdf');
             UPDATE boletos SET enviado_em = '2026-12-09 10:00' WHERE nome = 'C';
             INSERT INTO boletos (nome, valor, validade, estado, excluido_em) VALUES ('G', '7', '2026-12-01', 0, '2026-12-09 10:00:00.000');
             INSERT INTO boletos (nome, valor, validade, estado, caminho_arquivo, nao_lidos) VALUES ('I', '0', '2026-12-08', 0, 'C:\\x.pdf', 'valor,vencimento');",
        )
        .unwrap();
        let p = pendencias(&con, dia(2026, 12, 9)).unwrap();
        let f: Vec<(&str, Option<&str>, &str, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.valor.as_deref(), p.tom, p.filtro.as_deref())).collect();
        assert_eq!(f, vec![
            ("2 boletos vencidos", Some("R$ 150,50"), "perigo", Some("vencidos")),
            ("1 vence até 11/12", Some("R$ 10,00"), "aviso", Some("vencendo")),
            ("1 boleto protestado", Some("R$ 300,00"), "aviso", Some("protestados")),
            // O 'C' já foi enviado; nenhum dos PDFs existe. O 'H' está numa pasta fora do ar: não dá para saber, não conta.
            // O 'I' não tem vencimento lido: não é vencido, só precisa de conferência.
            ("1 boleto precisa de conferência", None, "aviso", Some("conferir")),
            ("6 boletos a receber sem PDF", None, "aviso", Some("sem-pdf")),
        ]);
    }

    #[test]
    fn pendencias_novas_conferir_sem_nota_nao_enviados_e_pdfs_novos() {
        let pasta = std::env::temp_dir().join(format!("ld7-boletos-pend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let pdf = pasta.join("BOLETO Cliente-1.pdf");
        std::fs::write(&pdf, b"x").unwrap();
        std::fs::write(pasta.join("novo.PDF"), b"x").unwrap();
        std::fs::write(pasta.join("nota.txt"), b"x").unwrap();
        let con = db::banco_de_teste();
        config::definir(&con, "boletos_pasta_pdfs", &pasta.display().to_string()).unwrap();
        // Nome igual ao do arquivo = a leitura não achou o pagador.
        con.execute(
            "INSERT INTO boletos (nome, valor, validade, estado, caminho_arquivo, nfe_referente) VALUES ('BOLETO Cliente-1', '10', '2026-12-10', 0, ?1, '9028')",
            [pdf.display().to_string()],
        )
        .unwrap();
        con.execute_batch("INSERT INTO boletos (nome, valor, validade, estado, nao_lidos) VALUES ('X', '0', '2026-12-20', 2, 'valor');").unwrap();
        let p = pendencias(&con, dia(2026, 12, 9)).unwrap();
        let f: Vec<(&str, &str, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.acao, p.filtro.as_deref())).collect();
        assert_eq!(f, vec![
            ("1 vence até 11/12", "Ver boletos", Some("vencendo")),
            ("1 boleto vencendo ainda não enviado", "Ver boletos", Some("nao-enviados")),
            ("1 boleto precisa de conferência", "Conferir", Some("conferir")),
            ("1 boleto sem nota fiscal ligada", "Procurar notas", Some("sem-nota")),
            ("Há 1 PDF de boleto para importar", "Importar PDFs", Some("importar")),
        ]);
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn regras_1_4_e_5_situacao_vencido_e_alerta() {
        let hoje = dia(2026, 12, 9);
        let s = |b: &Boleto| situacao(b, hoje).0;
        assert_eq!(s(&boleto("A", "1", "2026-12-04", 0)), "Vencido há 5 dias");
        assert_eq!(s(&boleto("A", "1", "2026-12-08", 0)), "Vencido há 1 dia");
        assert_eq!(s(&boleto("A", "1", "2026-12-09", 0)), "Vence hoje");
        assert_eq!(s(&boleto("A", "1", "2026-12-11", 0)), "Vence em 2 dias");
        assert_eq!(s(&boleto("A", "1", "2026-12-04", 1)), "Recebido");
        assert_eq!(s(&Boleto { recebido_em: "2026-12-05".into(), ..boleto("A", "1", "2026-12-04", 1) }), "Recebido em 05/12/2026");
        assert_eq!(s(&boleto("A", "1", "2026-12-04", 2)), "Cancelado");
        // Q-B2: protestado vencido aparece como 'Protestado'.
        assert_eq!(s(&boleto("A", "1", "2026-12-04", 3)), "Protestado");
        assert_eq!(s(&Boleto { nao_lidos: "valor,vencimento".into(), ..boleto("A", "0", "2026-12-09", 0) }), "Precisa conferir");

        for estado in [1, 2, 3] {
            assert!(!vencido(&boleto("A", "1", "2026-01-01", estado), hoje));
            assert!(!alerta(&boleto("A", "1", "2026-01-01", estado), hoje));
        }
        assert!(vencido(&boleto("A", "1", "2026-12-08", 0), hoje));
        assert!(!vencido(&boleto("A", "1", "2026-12-09", 0), hoje));
        // Regra 5: até hoje + 2, vencidos incluídos.
        assert!(alerta(&boleto("A", "1", "2026-12-01", 0), hoje));
        assert!(alerta(&boleto("A", "1", "2026-12-11", 0), hoje));
        assert!(!alerta(&boleto("A", "1", "2026-12-12", 0), hoje));
        // B-5: vencimento que a leitura não achou (gravado como o dia da importação) não é prazo.
        let nao_lido = Boleto { nao_lidos: "vencimento".into(), ..boleto("A", "0", "2026-12-01", 0) };
        assert!(!vencido(&nao_lido, hoje) && !alerta(&nao_lido, hoje));
    }

    #[test]
    fn regra_6_ordem_e_parcela_na_lista_sem_a_lixeira() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, caminho_arquivo, pagina) VALUES
                ('Zeca', '1', '2026-01-02', 'C:\\b.pdf', 2), ('Ana', '1', '2026-01-02', 'c:\\B.PDF', 1),
                ('Bia', '1', '2026-01-01', '', NULL);
             INSERT INTO boletos (nome, valor, validade, excluido_em) VALUES ('Lixo', '1', '2025-01-01', 'x');",
        )
        .unwrap();
        let l = listar(&con, dia(2026, 12, 9)).unwrap();
        let nomes: Vec<(&str, &str)> = l.boletos.iter().map(|x| (x.b.nome.as_str(), x.parcela.as_str())).collect();
        assert_eq!(nomes, vec![("Bia", ""), ("Ana", "1 de 2"), ("Zeca", "2 de 2")]);
    }

    #[test]
    fn regra_8_pesquisa_por_valor_data_e_situacao() {
        use crate::comum::texto::casa;
        let b = Boleto { nosso_numero: "1334-0".into(), nfe_referente: "9028".into(), ..boleto("José da Silva", "1234.5", "2026-12-10", 3) };
        let campos = busca(&b, &situacao(&b, dia(2026, 12, 9)).0);
        let campos: Vec<&str> = campos.iter().map(String::as_str).collect();
        for consulta in ["jose", "1234,50", "1234.50", "1.234,50", "10/12/2026", "1334-0", "9028", "protestado", "a receber"] {
            assert!(casa(&campos, consulta), "{consulta}");
        }
        assert!(!casa(&campos, "recebido"));
    }

    #[test]
    fn regras_7_e_10_validacao_e_gravacao() {
        let con = db::banco_de_teste();
        let mut b = Boleto { nosso_numero: " 1334-0 ".into(), nfe_referente: " 9028 ".into(), ..boleto("  ACME  ", "1325.405", "2026-12-10", 0) };
        validar(&mut b).unwrap();
        assert_eq!((b.nome.as_str(), b.valor.as_str(), b.nosso_numero.as_str(), b.nfe_referente.as_str()), ("ACME", "1325.41", "1334-0", "9028"));
        let id = salvar(&con, b, false).unwrap().id;
        let (valor, validade): (String, String) =
            con.query_row("SELECT valor, validade FROM boletos WHERE id = ?1", [id], |l| Ok((l.get(0)?, l.get(1)?))).unwrap();
        assert_eq!((valor.as_str(), validade.as_str()), ("1325.41", "2026-12-10"));

        let erro = |b: Boleto| salvar(&con, b, true).unwrap_err();
        assert_eq!(erro(boleto("  ", "1", "2026-12-10", 0)), "Informe o nome do cliente.");
        assert!(erro(boleto("A", "-1", "2026-12-10", 0)).starts_with("O valor precisa"));
        assert!(erro(boleto("A", "1000000000.01", "2026-12-10", 0)).starts_with("O valor precisa"));
        assert!(erro(boleto("A", "", "2026-12-10", 0)).starts_with("Informe o valor"));
        assert!(erro(boleto("A", "1", "10/12/2026", 0)).starts_with("Informe o vencimento"));
        assert!(salvar(&con, boleto("A", "1000000000", "2026-12-10", 0), true).is_ok());
        assert!(salvar(&con, boleto("A", "0", "2026-12-10", 0), true).is_ok());
        // Recebido em só vale para recebido.
        let mut b = Boleto { recebido_em: "2026-12-11".into(), ..boleto("A", "1", "2026-12-10", 0) };
        validar(&mut b).unwrap();
        assert_eq!(b.recebido_em, "");
    }

    #[test]
    fn duplicata_por_nosso_numero_ou_cliente_valor_e_vencimento() {
        let con = db::banco_de_teste();
        let id = salvar(&con, Boleto { nosso_numero: "1334-0".into(), ..boleto("ACME", "10.5", "2026-12-10", 0) }, false).unwrap().id;
        let d = salvar(&con, boleto("acme", "10.50", "2026-12-10", 0), false).unwrap();
        assert_eq!((d.id, d.duplicata.map(|b| b.id)), (0, Some(id)));
        let d = salvar(&con, Boleto { nosso_numero: "1334-0".into(), ..boleto("Outro", "1", "2027-01-01", 0) }, false).unwrap();
        assert!(d.duplicata.is_some());
        assert!(salvar(&con, boleto("ACME", "11", "2026-12-10", 0), false).unwrap().duplicata.is_none());
        // 'Salvar mesmo assim'.
        assert!(salvar(&con, boleto("acme", "10.50", "2026-12-10", 0), true).unwrap().id > 0);
        // Editar o próprio boleto não acusa ele mesmo.
        let mut b = buscar(&con, id).unwrap();
        b.nome = "ACME LTDA".into();
        assert_eq!(salvar(&con, b, false).unwrap().id, id);
    }

    #[test]
    fn marcar_recebido_e_desfazer() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, estado) VALUES ('A', '1', '2026-01-01', 0), ('B', '1', '2026-01-01', 1), ('C', '1', '2026-01-01', 3);
             UPDATE boletos SET recebido_em = '2026-01-02' WHERE nome = 'B';",
        )
        .unwrap();
        let antes = marcar(&con, &[1, 2, 3], 1).unwrap();
        assert_eq!(antes.iter().map(|a| a.id).collect::<Vec<_>>(), vec![1, 3]); // o B já estava recebido
        let estados = || {
            con.prepare("SELECT estado FROM boletos ORDER BY id").unwrap().query_map([], |l| l.get::<_, i64>(0)).unwrap().map(Result::unwrap).collect::<Vec<_>>()
        };
        assert_eq!(estados(), vec![1, 1, 1]);
        restaurar_estados(&con, &antes).unwrap();
        assert_eq!(estados(), vec![0, 1, 3]);
        // Desfazer recebimento limpa a data; desfazer isso devolve a data.
        let antes = marcar(&con, &[2], 0).unwrap();
        assert_eq!(buscar(&con, 2).unwrap().recebido_em, "");
        restaurar_estados(&con, &antes).unwrap();
        assert_eq!(buscar(&con, 2).unwrap().recebido_em, "2026-01-02");
    }

    #[test]
    fn regra_9_excluir_vai_para_a_lixeira_e_nao_apaga_o_pdf() {
        let pdf = std::env::temp_dir().join(format!("ld7-boletos-excluir-{}.pdf", std::process::id()));
        std::fs::write(&pdf, b"x").unwrap();
        let con = db::banco_de_teste();
        let id = salvar(&con, Boleto { caminho_arquivo: pdf.display().to_string(), ..boleto("A", "1", "2026-01-01", 0) }, false).unwrap().id;
        crate::lixeira::excluir(&con, "boletos", &[id]).unwrap();
        assert!(pdf.exists());
        assert!(listar(&con, dia(2026, 12, 9)).unwrap().boletos.is_empty());
        std::fs::remove_file(&pdf).unwrap();
    }

    #[test]
    fn regras_20_e_26_pastas_unificadas() {
        let con = db::banco_de_teste();
        assert_eq!(pastas(&con), Pastas { boletos: "".into(), notas: "".into(), conflito: None });
        config::definir(&con, "autoemail_pasta_boletos", "C:\\Boletos").unwrap();
        assert_eq!(pastas(&con).boletos, "C:\\Boletos");
        config::definir(&con, "boletos_pasta_pdfs", "c:\\boletos\\").unwrap();
        assert_eq!(pastas(&con).conflito, None); // a mesma pasta escrita diferente
        config::definir(&con, "boletos_pasta_pdfs", "D:\\Importar").unwrap();
        let p = pastas(&con);
        // Regra 14: sem escolha, nenhuma das duas vale; 'PDFs novos' vira o pedido de escolha.
        assert_eq!((p.boletos.as_str(), p.conflito), ("", Some(("D:\\Importar".into(), "C:\\Boletos".into()))));
        let escolher = |con: &Connection| pendencias(con, dia(2026, 12, 9)).unwrap().into_iter().filter(|x| x.filtro.as_deref() == Some("escolher-pasta")).count();
        assert_eq!(escolher(&con), 1);
        salvar_pastas(&con, None, Some("")).unwrap(); // salvar só a pasta das notas não escolhe nada
        assert!(pastas(&con).conflito.is_some());

        // Regra 26: preenchida e inexistente é recusada; vazia é aceita.
        assert!(salvar_pastas(&con, Some("Z:\\nao\\existe"), None).unwrap_err().starts_with("Não encontramos a pasta Z:"));
        assert!(salvar_pastas(&con, None, Some("Z:\\nao\\existe")).unwrap_err().starts_with("Não encontramos a pasta de notas"));
        let tmp = std::env::temp_dir().display().to_string();
        salvar_pastas(&con, Some(&tmp), Some("")).unwrap();
        assert_eq!(pastas(&con), Pastas { boletos: tmp.clone(), notas: "".into(), conflito: None });
        assert_eq!(config::obter(&con, "autoemail_pasta_boletos"), tmp);
        assert_eq!(config::obter(&con, "boletos_pasta_pdfs"), tmp, "o programa antigo segue a mesma pasta");
        assert_eq!(escolher(&con), 0);
        salvar_pastas(&con, Some(""), None).unwrap();
        assert_eq!(pastas(&con).boletos, "");
    }
}
