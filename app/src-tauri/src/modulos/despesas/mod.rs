//! Despesas. Regras: docs/ESPECIFICACAO-UX.md, 6.5 e capítulo 8. Guia: app/PADROES.md.
//!
//! Item recorrente (`despesas`: onde e como tirar a 2ª via) separado da conta do mês
//! (`despesas_lancamentos`). A busca automática fica em `coleta.rs`; o catálogo inicial em `catalogo.rs`.
//!
//! Filtros de abertura (a tela entende todos): `vencidas`, `vencendo`, `senhas` (do Início),
//! `faltam` (falta a conta do mês), `completar` (conta sem valor vinda da busca) e `atencao`
//! (busca parada, que falhou ou conta para completar).
//!
//! Colunas novas (aditivas) em `despesas`: `busca_em`, `busca_resultado`, `busca_erro` — a data e o
//! resultado da última busca de cada item, para o aviso 'Erro na última busca' (spec 3.2).

mod catalogo;
mod coleta;

use std::{path::Path, str::FromStr, time::SystemTime};

use chrono::{Datelike, Duration, Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Pendencia, arg, desconhecida, json};
use crate::{
    comum::{config, datas, dinheiro, erro, febraban, pdf_texto, segredo, texto},
    db, sistema,
};
use coleta::{Ajustes, Encontrada};

pub const VERIFICA: bool = true;
/// Alerta de vencimento das contas (regra 7).
const AVISO_DIAS: i64 = 3;

pub fn migrar(con: &Connection) -> Result<(), String> {
    db::adicionar_coluna(con, "despesas", "busca_em", "TEXT NOT NULL DEFAULT ''")?;
    db::adicionar_coluna(con, "despesas", "busca_resultado", "TEXT NOT NULL DEFAULT ''")?;
    db::adicionar_coluna(con, "despesas", "busca_erro", "INTEGER NOT NULL DEFAULT 0")
}

// ——— Dados ———

/// Item de despesa (Despesa.cs), sem a senha: ela nunca vai para a tela.
/// Forma: 0 Portal, 1 Email, 2 Terceiro, 3 Telefone. Método: 0 Nenhum, 1 Pasta, 2 Email, 3 Http.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Item {
    pub id: i64,
    pub nome: String,
    pub fornecedor: String,
    pub forma: i64,
    pub metodo: i64,
    pub url_portal: String,
    pub identificador: String,
    pub documento: String,
    pub login: String,
    pub dia_vencimento: i64,
    pub padrao_arquivo: String,
    pub email_remetente: String,
    pub email_assunto: String,
    pub config_http: String,
    pub observacoes: String,
    pub ativo: bool,
    pub ordem: i64,
}

const COLUNAS_ITEM: &str = "id, nome, fornecedor, forma, metodo_coleta, url_portal, identificador, documento, login, \
    dia_vencimento, padrao_arquivo, email_remetente, email_assunto, config_http, observacoes, ativo, ordem, senha, \
    busca_em, busca_resultado, busca_erro";

fn ler_item(r: &Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        nome: r.get(1)?,
        fornecedor: r.get(2)?,
        forma: r.get(3)?,
        metodo: r.get(4)?,
        url_portal: r.get(5)?,
        identificador: r.get(6)?,
        documento: r.get(7)?,
        login: r.get(8)?,
        dia_vencimento: r.get(9)?,
        padrao_arquivo: r.get(10)?,
        email_remetente: r.get(11)?,
        email_assunto: r.get(12)?,
        config_http: r.get(13)?,
        observacoes: r.get(14)?,
        ativo: r.get::<_, i64>(15)? != 0,
        ordem: r.get(16)?,
    })
}

/// Conta do mês (LancamentoDespesa). Situação: 0 Aberto (A pagar), 1 Paga, 2 Cancelada.
/// Origem: 0 à mão, 1 pasta, 2 e-mail, 3 site.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Conta {
    pub id: i64,
    pub despesa_id: i64,
    pub competencia: String,
    pub vencimento: String,
    pub valor: String,
    pub linha_digitavel: String,
    pub situacao: i64,
    pub caminho_arquivo: String,
    pub origem: i64,
    pub coletado_em: String,
    /// 'MM/aaaa' (regra 4).
    #[serde(skip_deserializing)]
    pub mes: String,
    /// Veio da busca sem valor nem código de barras: 'Precisa completar'.
    #[serde(skip_deserializing)]
    pub completar: bool,
}

const COLUNAS_CONTA: &str =
    "id, despesa_id, competencia, vencimento, valor, linha_digitavel, situacao, caminho_arquivo, origem, coletado_em, chave_origem";

fn ler_conta(r: &Row) -> rusqlite::Result<Conta> {
    let (competencia, vencimento, valor, linha): (String, String, String, String) = (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?);
    let situacao: i64 = r.get(6)?;
    let chave: String = r.get(10)?;
    Ok(Conta {
        id: r.get(0)?,
        despesa_id: r.get(1)?,
        mes: coleta::competencia_formatada(&competencia, &vencimento),
        completar: situacao == 0
            && dinheiro::ler_banco(&valor).is_zero()
            && linha.is_empty()
            && (chave.starts_with("arquivo:") || chave.starts_with("email:")),
        competencia,
        vencimento,
        valor,
        linha_digitavel: linha,
        situacao,
        caminho_arquivo: r.get(7)?,
        origem: r.get(8)?,
        coletado_em: r.get(9)?,
    })
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Corrigir {
    /// "item" (abre o cadastro do item) ou "ajustes" (abre Ajustes › Despesas).
    pub onde: &'static str,
    pub botao: &'static str,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Situacao {
    pub texto: String,
    /// "perigo", "aviso", "sucesso", "neutro".
    pub tom: &'static str,
}

/// Uma linha da lista: o item, as contas (da mais nova para a mais antiga) e o que se deduz delas.
#[derive(Serialize)]
pub struct Linha {
    #[serde(flatten)]
    pub item: Item,
    /// "sim", "ilegivel" (salva em outro computador) ou "nao".
    pub senha: &'static str,
    pub contas: Vec<Conta>,
    pub a_pagar: i64,
    pub vencidas: i64,
    pub vencendo: i64,
    pub completar: i64,
    pub falta: bool,
    /// Por que a busca automática não roda (só itens ativos que buscam sozinhos).
    pub parada: Option<String>,
    pub corrigir: Option<Corrigir>,
    pub situacao: Situacao,
    pub vencimento_sugerido: String,
    /// Texto onde a pesquisa procura (regra 24).
    pub pesquisa: String,
    pub busca_em: String,
    pub busca_resultado: String,
    pub busca_erro: bool,
    /// Onde os PDFs dos e-mails deste item são guardados (só para quem busca pelo e-mail).
    pub pasta_anexos: Option<String>,
}

// ——— Regras ———

/// Regra 19: dia do item (limitado ao último dia do mês) no mês atual se ainda não passou,
/// senão no seguinte; dia 0 ou fora de 1–31 = hoje.
pub fn vencimento_sugerido(dia: i64, hoje: NaiveDate) -> NaiveDate {
    if !(1..=31).contains(&dia) {
        return hoje;
    }
    let no_mes = |ano: i32, mes: u32| {
        let seguinte = if mes == 12 { NaiveDate::from_ymd_opt(ano + 1, 1, 1) } else { NaiveDate::from_ymd_opt(ano, mes + 1, 1) };
        let ultimo = seguinte.unwrap() - Duration::days(1);
        NaiveDate::from_ymd_opt(ano, mes, (dia as u32).min(ultimo.day())).unwrap()
    };
    let d = no_mes(hoje.year(), hoje.month());
    if d >= hoje {
        d
    } else if hoje.month() == 12 {
        no_mes(hoje.year() + 1, 1)
    } else {
        no_mes(hoje.year(), hoje.month() + 1)
    }
}

/// Regra 6: item ativo sem conta, ou cuja última conta tem competência (ou mês do vencimento,
/// se vazia) anterior ao mês atual, em comparação de texto 'aaaa-MM'. Inativos nunca faltam.
pub fn falta_conta(item: &Item, ultima: Option<&Conta>, hoje: NaiveDate) -> bool {
    if !item.ativo {
        return false;
    }
    let Some(u) = ultima else { return true };
    let competencia: String = if u.competencia.is_empty() { u.vencimento.chars().take(7).collect() } else { u.competencia.clone() };
    competencia < hoje.format("%Y-%m").to_string()
}

fn dias_ate(vencimento: &str, hoje: NaiveDate) -> Option<i64> {
    datas::ler_iso(vencimento).map(|v| (v - hoje).num_days())
}

/// Regra 8 (precedência): inativo > vencida > vence em até 3 dias > falta a conta > situação.
/// Vencidas e a pagar contam todas as contas do item (spec 6.5, Ver passo 3).
pub fn situacao_item(item: &Item, contas: &[Conta], falta: bool, hoje: NaiveDate) -> Situacao {
    let s = |texto: String, tom| Situacao { texto, tom };
    if !item.ativo {
        return s("Inativo".into(), "neutro");
    }
    let prazos: Vec<i64> = contas.iter().filter(|c| c.situacao == 0).filter_map(|c| dias_ate(&c.vencimento, hoje)).collect();
    let vencidas: Vec<i64> = prazos.iter().copied().filter(|d| *d < 0).collect();
    if vencidas.len() == 1 {
        return s(format!("Vencida há {}", texto::plural(-vencidas[0], "dia", "dias")), "perigo");
    }
    if vencidas.len() > 1 {
        return s(format!("{} vencidas", texto::plural(vencidas.len() as i64, "conta", "contas")), "perigo");
    }
    if let Some(d) = prazos.iter().copied().filter(|d| (0..=AVISO_DIAS).contains(d)).min() {
        return s(if d == 0 { "Vence hoje".into() } else { format!("Vence em {}", texto::plural(d, "dia", "dias")) }, "aviso");
    }
    if contas.is_empty() {
        return s("Nenhuma conta ainda".into(), "aviso");
    }
    if falta {
        return s("Falta a conta".into(), "aviso");
    }
    if contas.iter().any(|c| c.completar) {
        return s("Precisa completar".into(), "aviso");
    }
    match prazos.len() {
        0 => {}
        1 => return s("A pagar".into(), "neutro"),
        n => return s(format!("{} a pagar", texto::plural(n as i64, "conta", "contas")), "neutro"),
    }
    match contas[0].situacao {
        1 => s("Paga".into(), "sucesso"),
        2 => s("Cancelada".into(), "neutro"),
        _ => s("A pagar".into(), "neutro"),
    }
}

fn pasta_existe(aj: &Ajustes) -> bool {
    !aj.pasta.is_empty() && Path::new(&aj.pasta).is_dir()
}

const FORMAS: [&str; 4] = ["Pelo site", "Por e-mail", "Alguém traz", "Por telefone"];

/// Por que a busca automática não pode rodar para o item (MotivoIndisponivel de cada coletor).
/// `pasta_ok`: a pasta das 2ª vias existe (conferida uma vez por lista: disco de rede fora do ar demora).
pub fn motivo_indisponivel(item: &Item, aj: &Ajustes, pasta_ok: bool) -> Option<(String, Corrigir)> {
    let c = |onde, botao| Corrigir { onde, botao };
    match item.metodo {
        1 if aj.pasta.is_empty() => Some(("Falta escolher a pasta onde você salva as 2ª vias.".into(), c("ajustes", "Escolher pasta"))),
        1 if !pasta_ok => {
            Some((format!("A pasta {} não existe mais neste computador.", aj.pasta), c("ajustes", "Escolher outra pasta")))
        }
        1 if item.padrao_arquivo.trim().is_empty() => {
            Some(("Falta dizer qual arquivo é deste item.".into(), c("item", "Escolher um PDF de exemplo")))
        }
        1 => None,
        2 if aj.imap.senha_ilegivel => {
            Some(("A senha do e-mail foi salva em outro computador. Digite de novo.".into(), c("ajustes", "Digitar senha")))
        }
        2 if !aj.imap.configurada() => Some(("Falta informar o e-mail onde as contas chegam.".into(), c("ajustes", "Configurar e-mail"))),
        2 if item.email_remetente.trim().is_empty() && item.email_assunto.trim().is_empty() => {
            Some(("Falta dizer qual e-mail traz esta conta.".into(), c("item", "Escolher um e-mail de exemplo")))
        }
        2 if aj.pasta.is_empty() => {
            Some(("Falta escolher a pasta onde os PDFs dos e-mails serão guardados.".into(), c("ajustes", "Escolher pasta")))
        }
        2 => None,
        3 if item.config_http.trim().is_empty() => Some((
            "Este item consulta o site, mas o roteiro está vazio. Prefira \"pela pasta\".".into(),
            c("item", "Trocar forma"),
        )),
        3 => None,
        _ => Some(("Este item não chega sozinho.".into(), c("item", "Configurar"))),
    }
}

/// Itens, contas e o que se deduz delas. Tudo fora da Lixeira; lista na ordem do relatório e
/// depois o nome (regra 23); contas da mais nova para a mais antiga (regra 5).
pub fn carregar(con: &Connection, hoje: NaiveDate, aj: &Ajustes) -> Result<Vec<Linha>, String> {
    let mut contas: Vec<Conta> = {
        let mut st = con
            .prepare(&format!(
                "SELECT {COLUNAS_CONTA} FROM despesas_lancamentos WHERE excluido_em = '' ORDER BY despesa_id, vencimento DESC, id DESC"
            ))
            .map_err(|e| e.to_string())?;
        st.query_map([], ler_conta).and_then(|l| l.collect::<Result<_, _>>()).map_err(|e| e.to_string())?
    };
    let mut st = con
        .prepare(&format!("SELECT {COLUNAS_ITEM} FROM despesas WHERE excluido_em = '' ORDER BY ordem, nome"))
        .map_err(|e| e.to_string())?;
    let itens = st
        .query_map([], |r| Ok((ler_item(r)?, r.get::<_, String>(17)?, r.get::<_, String>(18)?, r.get::<_, String>(19)?, r.get::<_, i64>(20)?)))
        .and_then(|l| l.collect::<Result<Vec<_>, _>>())
        .map_err(|e| e.to_string())?;
    let pasta_ok = pasta_existe(aj);
    let mut linhas = Vec::new();
    for (item, senha, busca_em, busca_resultado, busca_erro) in itens {
        let (do_item, resto): (Vec<Conta>, Vec<Conta>) = contas.into_iter().partition(|c| c.despesa_id == item.id);
        contas = resto;
        let falta = falta_conta(&item, do_item.first(), hoje);
        let abertas: Vec<i64> = do_item.iter().filter(|c| c.situacao == 0).filter_map(|c| dias_ate(&c.vencimento, hoje)).collect();
        let (parada, corrigir) = if item.ativo && item.metodo != 0 { motivo_indisponivel(&item, aj, pasta_ok).unzip() } else { (None, None) };
        let senha = segredo::revelar(&senha);
        let ultima = do_item.first();
        let pesquisa = [
            item.nome.as_str(),
            &item.fornecedor,
            FORMAS.get(item.forma as usize).copied().unwrap_or_default(),
            &item.identificador,
            &item.observacoes,
            &ultima.map(|u| dinheiro::numero(dinheiro::ler_banco(&u.valor))).unwrap_or_default(),
            &ultima.map(|u| datas::iso_para_br(&u.vencimento)).unwrap_or_default(),
        ]
        .join(" ");
        linhas.push(Linha {
            senha: if senha.ilegivel { "ilegivel" } else if senha.texto.is_empty() { "nao" } else { "sim" },
            a_pagar: abertas.len() as i64,
            vencidas: abertas.iter().filter(|d| **d < 0).count() as i64,
            vencendo: abertas.iter().filter(|d| (0..=AVISO_DIAS).contains(*d)).count() as i64,
            completar: do_item.iter().filter(|c| c.completar).count() as i64,
            situacao: situacao_item(&item, &do_item, falta, hoje),
            vencimento_sugerido: datas::iso(vencimento_sugerido(item.dia_vencimento, hoje)),
            pasta_anexos: (item.metodo == 2 && !aj.pasta.is_empty()).then(|| coleta::pasta_anexos(&aj.pasta, &item.nome).display().to_string()),
            falta,
            parada,
            corrigir,
            pesquisa,
            busca_em,
            busca_resultado,
            busca_erro: busca_erro != 0,
            contas: do_item,
            item,
        });
    }
    Ok(linhas)
}

/// Pendências do cartão no Início. Itens inativos não contam (glossário: 'inativo sai das pendências').
pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let linhas = carregar(con, hoje, &Ajustes::carregar(con))?;
    let ativas: Vec<&Linha> = linhas.iter().filter(|l| l.item.ativo).collect();
    let abertas = || ativas.iter().flat_map(|l| l.contas.iter()).filter(|c| c.situacao == 0);
    let soma = |f: &dyn Fn(i64) -> bool| {
        abertas()
            .filter(|c| dias_ate(&c.vencimento, hoje).is_some_and(f))
            .fold((0i64, Decimal::ZERO), |(n, t), c| (n + 1, t + dinheiro::ler_banco(&c.valor)))
    };
    let p = |frase: String, valor: Option<String>, tom, acao, filtro: &str| Pendencia {
        modulo: "despesas",
        frase,
        valor,
        tom,
        acao,
        filtro: Some(filtro.into()),
    };
    let mut lista = Vec::new();
    let (n, total) = soma(&|d| d < 0);
    if n > 0 {
        let frase = format!("{} vencida{}", texto::plural(n, "conta", "contas"), if n == 1 { "" } else { "s" });
        lista.push(p(frase, Some(dinheiro::formatar(total)), "perigo", "Ver contas", "vencidas"));
    }
    let (n, total) = soma(&|d| (0..=AVISO_DIAS).contains(&d));
    if n > 0 {
        let frase = format!("{} em até 3 dias", texto::plural(n, "conta vence", "contas vencem"));
        lista.push(p(frase, Some(dinheiro::formatar(total)), "aviso", "Ver contas", "vencendo"));
    }
    let n = ativas.iter().filter(|l| l.falta).count() as i64;
    if n > 0 {
        let frase = if n == 1 { "Falta 1 conta deste mês".to_string() } else { format!("Faltam {n} contas deste mês") };
        lista.push(p(frase, None, "aviso", "Ver contas", "faltam"));
    }
    let n = abertas().filter(|c| c.completar).count() as i64;
    if n > 0 {
        lista.push(p(format!("{} sem valor para completar", texto::plural(n, "conta", "contas")), None, "aviso", "Completar", "completar"));
    }
    let n = ativas.iter().filter(|l| l.parada.is_some()).count() as i64;
    if n > 0 {
        lista.push(p(texto::plural(n, "item não está sendo buscado", "itens não estão sendo buscados"), None, "aviso", "Corrigir", "atencao"));
    }
    let n = ativas.iter().filter(|l| l.item.metodo != 0 && l.parada.is_none() && l.busca_erro).count() as i64;
    if n > 0 {
        lista.push(p(texto::plural(n, "item falhou na última busca", "itens falharam na última busca"), None, "aviso", "Ver", "atencao"));
    }
    Ok(lista)
}

/// Regra 15: só itens ativos com método ≠ Nenhum entram em 'Buscar contas'.
pub fn automatizaveis(linhas: &[Linha]) -> Vec<i64> {
    linhas.iter().filter(|l| l.item.ativo && l.item.metodo != 0).map(|l| l.item.id).collect()
}

// ——— Gravação ———

fn agora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 32 dígitos hexadecimais (o GUID sem hífens do antigo), para 'manual:<GUID>'.
fn guid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let parte = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default());
        h.finish()
    };
    format!("{:016x}{:016x}", parte(), parte())
}

fn sql(e: rusqlite::Error) -> String {
    erro::com_detalhes("Não foi possível gravar nos dados do programa. Nada foi alterado.", &e.to_string())
}

/// Cadastra (id 0) ou atualiza o item. A senha só muda quando vem uma nova (spec 5.17, P13).
pub fn salvar_item(con: &Connection, mut i: Item, nova_senha: Option<String>) -> Result<i64, String> {
    i.nome = i.nome.trim().to_string();
    if i.nome.is_empty() {
        return Err("Dê um nome ao item, por exemplo: Luz — Loja.".into());
    }
    if !(0..=31).contains(&i.dia_vencimento) {
        return Err("O dia do vencimento vai de 1 a 31 (ou 'Varia').".into());
    }
    if !(0..=3).contains(&i.forma) || !(0..=3).contains(&i.metodo) {
        return Err("Escolha como a conta chega.".into());
    }
    for campo in [
        &mut i.fornecedor, &mut i.url_portal, &mut i.identificador, &mut i.login, &mut i.observacoes,
        &mut i.padrao_arquivo, &mut i.email_remetente, &mut i.email_assunto, &mut i.config_http,
    ] {
        *campo = campo.trim().to_string();
    }
    // Regra 17: CPF/CNPJ só com dígitos.
    i.documento = texto::digitos(&i.documento);
    if i.metodo == 3 && !i.config_http.is_empty() {
        coleta::validar_roteiro(&i.config_http)?;
    }
    // Regra 16: cifra que falha não grava (nunca texto puro).
    let senha = match nova_senha.filter(|s| !s.is_empty()) {
        Some(s) => Some(segredo::proteger(&s)?),
        None => None,
    };
    let campos = params![
        i.nome, i.fornecedor, i.forma, i.metodo, i.url_portal, i.identificador, i.documento, i.login, i.dia_vencimento,
        i.padrao_arquivo, i.email_remetente, i.email_assunto, i.config_http, i.observacoes, i.ativo as i64
    ];
    if i.id == 0 {
        // Regra 23: item novo = maior ordem + 1.
        con.execute(
            "INSERT INTO despesas (nome, fornecedor, forma, metodo_coleta, url_portal, identificador, documento, login, dia_vencimento,
                padrao_arquivo, email_remetente, email_assunto, config_http, observacoes, ativo, ordem, senha)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                (SELECT COALESCE(MAX(ordem), 0) + 1 FROM despesas), ?16)",
            [campos, params![senha.unwrap_or_default()]].concat().as_slice(),
        )
        .map_err(sql)?;
        return Ok(con.last_insert_rowid());
    }
    con.execute(
        "UPDATE despesas SET nome = ?1, fornecedor = ?2, forma = ?3, metodo_coleta = ?4, url_portal = ?5, identificador = ?6,
            documento = ?7, login = ?8, dia_vencimento = ?9, padrao_arquivo = ?10, email_remetente = ?11, email_assunto = ?12,
            config_http = ?13, observacoes = ?14, ativo = ?15 WHERE id = ?16",
        [campos, params![i.id]].concat().as_slice(),
    )
    .map_err(sql)?;
    if let Some(s) = senha {
        con.execute("UPDATE despesas SET senha = ?1 WHERE id = ?2", params![s, i.id]).map_err(sql)?;
    }
    Ok(i.id)
}

/// Lança (id 0) ou atualiza uma conta à mão. Regra 2: com código de barras a chave é 'linha:'
/// (se ainda livre no item), senão 'manual:<GUID>'; editar o código troca a chave se ela estiver livre.
/// Chave vinda da busca ('arquivo:', 'email:', 'portal:') não muda: é ela que impede a próxima
/// busca de recriar a mesma conta a partir do mesmo arquivo.
pub fn salvar_conta(con: &Connection, c: Conta) -> Result<i64, String> {
    let vencimento = datas::ler_iso(&c.vencimento).ok_or("Digite o vencimento como dd/mm/aaaa.")?;
    // Regra 18: valor ≥ 0 (zero permitido).
    let valor = Decimal::from_str(c.valor.trim())
        .ok()
        .filter(|v| !v.is_sign_negative() || v.is_zero())
        .ok_or("Digite o valor em reais, por exemplo 189,90.")?;
    if !(0..=2).contains(&c.situacao) {
        return Err("Escolha a situação da conta.".into());
    }
    let linha = texto::digitos(&c.linha_digitavel);
    let competencia = coleta::ler_competencia(&c.competencia).unwrap_or_else(|| coleta::competencia_de(vencimento));
    let ocupadas = coleta::chaves_de(con, c.despesa_id)?;
    let por_linha = format!("linha:{linha}");
    let linha_livre = !linha.is_empty() && !ocupadas.contains(&por_linha);
    let base = params![competencia, datas::iso(vencimento), dinheiro::para_banco(valor), linha, c.situacao, c.caminho_arquivo.trim()];
    if c.id == 0 {
        let chave = if linha_livre { por_linha } else { format!("manual:{}", guid()) };
        con.execute(
            "INSERT INTO despesas_lancamentos (competencia, vencimento, valor, linha_digitavel, situacao, caminho_arquivo, despesa_id, origem, coletado_em, chave_origem)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)",
            [base, params![c.despesa_id, agora(), chave]].concat().as_slice(),
        )
        .map_err(sql)?;
        return Ok(con.last_insert_rowid());
    }
    con.execute(
        "UPDATE despesas_lancamentos SET competencia = ?1, vencimento = ?2, valor = ?3, linha_digitavel = ?4, situacao = ?5, caminho_arquivo = ?6,
            chave_origem = CASE WHEN ?7 = 1 AND (chave_origem LIKE 'manual:%' OR chave_origem LIKE 'linha:%') THEN ?8 ELSE chave_origem END
         WHERE id = ?9",
        [base, params![linha_livre as i64, por_linha, c.id]].concat().as_slice(),
    )
    .map_err(sql)?;
    Ok(c.id)
}

/// 'Esta conta já foi lançada em dd/mm/aaaa': outra conta do item com o mesmo código de barras.
pub fn conta_repetida(con: &Connection, despesa_id: i64, linha: &str, id: i64) -> Result<Option<String>, String> {
    let linha = texto::digitos(linha);
    if linha.is_empty() {
        return Ok(None);
    }
    con.query_row(
        "SELECT coletado_em, vencimento FROM despesas_lancamentos
         WHERE despesa_id = ?1 AND id <> ?2 AND excluido_em = '' AND (linha_digitavel = ?3 OR lower(chave_origem) = 'linha:' || ?3)
         ORDER BY id LIMIT 1",
        params![despesa_id, id, linha],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .optional()
    .map(|o| o.map(|(quando, venc)| datas::ler_iso(quando.get(..10).unwrap_or_default()).map(datas::br).unwrap_or_else(|| datas::iso_para_br(&venc))))
    .map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
pub struct Lido {
    pub valor: Option<String>,
    pub vencimento: Option<String>,
    pub linha: String,
    pub competencia: Option<String>,
}

fn lido(valor: Option<Decimal>, vencimento: Option<NaiveDate>, linha: String) -> Lido {
    Lido {
        valor: valor.map(dinheiro::para_banco),
        vencimento: vencimento.map(datas::iso),
        competencia: vencimento.map(coleta::competencia_de),
        linha,
    }
}

/// Regra 20: o leitor de Boletos; um boleto por página com linha. PDF ilegível = lista vazia
/// (o arquivo continua vinculado na tela).
pub fn ler_pdf(caminho: &Path) -> Vec<Lido> {
    let nome = caminho.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(paginas) = pdf_texto::paginas(caminho) else { return Vec::new() };
    febraban::ler_boleto(&paginas, &nome).into_iter().filter(|b| !b.linha.is_empty()).map(|b| lido(b.valor, b.vencimento, b.linha)).collect()
}

/// Várias contas do mesmo PDF ('Lançar os 3'): como a busca, sem repetir o que já existe.
/// Boleto sem vencimento na linha fica com a data do arquivo, como na busca pela pasta.
pub fn lancar_varias(con: &Connection, despesa_id: i64, lidas: &[Lido], caminho: &str) -> Result<(i64, i64), String> {
    let data_arquivo = std::fs::metadata(caminho).and_then(|m| m.modified()).map(coleta::data_local).unwrap_or_else(|_| datas::hoje());
    let encontradas: Vec<Encontrada> = lidas
        .iter()
        .map(|l| {
            Encontrada {
                vencimento: l.vencimento.as_deref().and_then(datas::ler_iso).unwrap_or(data_arquivo),
                valor: l.valor.as_deref().map(dinheiro::ler_banco).unwrap_or_default(),
                linha: texto::digitos(&l.linha),
                caminho: caminho.to_string(),
                origem: 0,
                chave: format!("linha:{}", texto::digitos(&l.linha)),
            }
        })
        .collect();
    let (novas, repetidas, _) = coleta::gravar(con, despesa_id, &encontradas, &agora())?;
    Ok((novas, repetidas))
}

// ——— Busca ———

#[derive(Serialize, Debug)]
pub struct Resultado {
    /// "novas", "nada", "configurar" ou "erro".
    pub tipo: &'static str,
    /// Frase para a pessoa (com detalhe técnico depois de "\n---\n" quando houver).
    pub frase: String,
    pub novas: i64,
    pub repetidas: i64,
    /// Contas novas sem valor ('Conta sem valor — completar').
    pub completar: Vec<i64>,
    pub corrigir: Option<Corrigir>,
}

fn sem_nada(item: &Item, aj: &Ajustes) -> String {
    let pasta = Path::new(&aj.pasta).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(aj.pasta.clone());
    match item.metodo {
        1 => {
            let palavras: Vec<&str> = item.padrao_arquivo.trim_end_matches(".pdf").split('*').filter(|p| !p.is_empty()).collect();
            format!("Nenhuma conta nova. Nenhum arquivo novo com \"{}\" no nome na pasta {pasta}.", palavras.join(", "))
        }
        2 if !item.email_remetente.trim().is_empty() => {
            format!("Nenhuma conta nova. Nenhum e-mail novo de \"{}\" nos últimos {} dias.", item.email_remetente.trim(), aj.dias)
        }
        2 => format!("Nenhuma conta nova. Nenhum e-mail novo com \"{}\" no assunto nos últimos {} dias.", item.email_assunto.trim(), aj.dias),
        _ => "Nenhuma conta nova. O site não mostrou nenhuma conta.".into(),
    }
}

fn corrigir_erro(frase: &str) -> Option<Corrigir> {
    if frase.starts_with("O provedor recusou") {
        Some(Corrigir { onde: "ajustes", botao: "Corrigir senha" })
    } else if frase.starts_with("O roteiro") {
        Some(Corrigir { onde: "item", botao: "Abrir item" })
    } else if frase.starts_with("A pasta") || frase.starts_with("Sem permissão") {
        Some(Corrigir { onde: "ajustes", botao: "Escolher pasta" })
    } else {
        None
    }
}

type Coletor = Box<dyn FnOnce() -> Result<Vec<Encontrada>, String> + Send>;

/// Roda o coletor do método do item. Pasta e e-mail bloqueiam: vão para outra thread.
async fn coletar(item: Item, senha: String, aj: Ajustes, hoje: NaiveDate) -> Result<Vec<Encontrada>, String> {
    let bloqueante = |f: Coletor| async move { tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("A busca parou no meio: {e}"))? };
    match item.metodo {
        1 => bloqueante(Box::new(move || coleta::coletar_pasta(&item, Path::new(&aj.pasta), aj.dias, SystemTime::now()))).await,
        2 => bloqueante(Box::new(move || coleta::coletar_email(&item, &aj, hoje))).await,
        _ => coleta::coletar_http(&item, &senha, hoje).await,
    }
}

/// Regra 15: resultado por item (novas / já cadastradas / erro), gravando o que é novo, e o
/// registro em `busca_*` (para o aviso de erro no Início). Erro nunca derruba nada.
pub fn registrar_busca(con: &Connection, item: &Item, aj: &Ajustes, achadas: Result<Vec<Encontrada>, String>) -> Result<Resultado, String> {
    let vazio = |tipo, frase: String, corrigir| Resultado { tipo, frase, novas: 0, repetidas: 0, completar: Vec::new(), corrigir };
    let r = match achadas {
        Err(frase) => vazio("erro", frase.clone(), corrigir_erro(&frase)),
        Ok(lista) if lista.is_empty() => vazio("nada", sem_nada(item, aj), None),
        Ok(lista) => {
            let (novas, repetidas, completar) = coleta::gravar(con, item.id, &lista, &agora())?;
            let frase = if novas > 0 {
                texto::plural(novas, "conta nova", "contas novas")
            } else {
                "Nada novo: as contas encontradas já estavam registradas.".into()
            };
            Resultado { tipo: if novas > 0 { "novas" } else { "nada" }, frase, novas, repetidas, completar, corrigir: None }
        }
    };
    let curta = r.frase.split(erro::SEPARADOR).next().unwrap_or_default();
    con.execute(
        "UPDATE despesas SET busca_em = ?1, busca_resultado = ?2, busca_erro = ?3 WHERE id = ?4",
        params![agora(), curta, (r.tipo == "erro") as i64, item.id],
    )
    .map_err(|e| e.to_string())?;
    Ok(r)
}

fn item_e_senha(con: &Connection, id: i64) -> Result<(Item, String), String> {
    con.query_row(&format!("SELECT {COLUNAS_ITEM} FROM despesas WHERE id = ?1 AND excluido_em = ''"), [id], |r| {
        Ok((ler_item(r)?, r.get::<_, String>(17)?))
    })
    .optional()
    .map_err(|e| e.to_string())?
    .map(|(i, s)| (i, segredo::revelar(&s).texto))
    .ok_or_else(|| "Este item não existe mais (pode estar na Lixeira).".into())
}

async fn buscar(id: i64) -> Result<Resultado, String> {
    let (item, senha, aj) = db::no_banco(move |con| {
        let (i, s) = item_e_senha(con, id)?;
        Ok((i, s, Ajustes::carregar(con)))
    })
    .await?;
    if let Some((frase, corrigir)) = motivo_indisponivel(&item, &aj, pasta_existe(&aj)) {
        return Ok(Resultado { tipo: "configurar", frase, novas: 0, repetidas: 0, completar: Vec::new(), corrigir: Some(corrigir) });
    }
    let achadas = coletar(item.clone(), senha, aj.clone(), datas::hoje()).await;
    db::no_banco(move |con| registrar_busca(con, &item, &aj, achadas)).await
}

#[derive(Serialize)]
struct Achada {
    valor: String,
    vencimento: String,
    ja_registrada: bool,
}

/// 'Testar busca' no cadastro: roda o coletor com os dados do formulário, sem gravar contas.
async fn testar_busca(item: Item, nova_senha: Option<String>) -> Result<Vec<Achada>, String> {
    let id = item.id;
    let (senha, aj, ja) = db::no_banco(move |con| {
        let senha = if id > 0 { item_e_senha(con, id).map(|(_, s)| s).unwrap_or_default() } else { String::new() };
        Ok((senha, Ajustes::carregar(con), if id > 0 { coleta::chaves_de(con, id)? } else { Default::default() }))
    })
    .await?;
    if item.metodo == 3 {
        coleta::validar_roteiro(&item.config_http)?;
    }
    if let Some((frase, _)) = motivo_indisponivel(&item, &aj, pasta_existe(&aj)) {
        return Err(frase);
    }
    let senha = nova_senha.filter(|s| !s.is_empty()).unwrap_or(senha);
    let achadas = coletar(item, senha, aj, datas::hoje()).await?;
    Ok(achadas
        .into_iter()
        .map(|a| Achada { ja_registrada: ja.contains(&a.chave.to_lowercase()), valor: dinheiro::para_banco(a.valor), vencimento: datas::iso(a.vencimento) })
        .collect())
}

// ——— Ajustes do módulo ———

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AjustesTela {
    pub pasta: String,
    /// Downloads do usuário, para sugerir quando a pasta ainda não foi escolhida.
    #[serde(skip_deserializing)]
    pub sugerida: String,
    pub dias: i64,
    pub servidor: String,
    pub porta: i64,
    pub ssl: bool,
    pub usuario: String,
    #[serde(skip_deserializing)]
    pub senha: &'static str,
}

fn ler_ajustes(con: &Connection) -> AjustesTela {
    let aj = Ajustes::carregar(con);
    let sugerida = std::env::var("USERPROFILE").map(|u| Path::new(&u).join("Downloads")).ok().filter(|p| p.is_dir());
    AjustesTela {
        pasta: aj.pasta,
        sugerida: sugerida.map(|p| p.display().to_string()).unwrap_or_default(),
        dias: aj.dias,
        servidor: aj.imap.servidor,
        porta: aj.imap.porta.into(),
        ssl: aj.imap.ssl,
        usuario: aj.imap.usuario,
        senha: if aj.imap.senha_ilegivel { "ilegivel" } else if aj.imap.senha.is_empty() { "nao" } else { "sim" },
    }
}

/// Salva a pasta, os dias e o e-mail das contas; com `testar`, entra no e-mail antes (só leitura).
fn salvar_ajustes(con: &Connection, a: AjustesTela, nova_senha: Option<String>, testar: bool) -> Result<(), String> {
    let pasta = a.pasta.trim();
    if !pasta.is_empty() && !Path::new(pasta).is_dir() {
        return Err("Essa pasta não foi encontrada neste computador.".into());
    }
    if !(7..=730).contains(&a.dias) {
        return Err("Escolha de 7 a 730 dias.".into());
    }
    let porta = u16::try_from(a.porta).ok().filter(|p| *p > 0).ok_or("A porta vai de 1 a 65535.")?;
    let nova_senha = nova_senha.filter(|s| !s.is_empty());
    if testar {
        let senha = nova_senha.clone().unwrap_or_else(|| Ajustes::carregar(con).imap.senha);
        let mut s = crate::comum::email::abrir_imap(&a.servidor, porta, a.ssl, &a.usuario, &senha)?;
        s.examine("INBOX").map_err(|e| erro::com_detalhes("O servidor de e-mail respondeu de um jeito inesperado.", &e.to_string()))?;
        let _ = s.logout();
    }
    config::definir(con, "despesas_pasta_downloads", pasta)?;
    config::definir(con, "despesas_dias_busca", &a.dias.to_string())?;
    config::definir(con, "despesas_imap_servidor", a.servidor.trim())?;
    config::definir(con, "despesas_imap_porta", &porta.to_string())?;
    config::definir(con, "despesas_imap_ssl", if a.ssl { "1" } else { "0" })?;
    config::definir(con, "despesas_imap_usuario", a.usuario.trim())?;
    if let Some(s) = nova_senha {
        config::definir(con, "despesas_imap_senha", &segredo::proteger(&s)?)?;
    }
    Ok(())
}

// ——— Despachante ———

#[tauri::command]
pub async fn despesas(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        "listar" => json(
            db::no_banco(|con| {
                catalogo::semear_se_necessario(con)?;
                carregar(con, datas::hoje(), &Ajustes::carregar(con))
            })
            .await?,
        ),
        "automatizaveis" => json(db::no_banco(|con| Ok(automatizaveis(&carregar(con, datas::hoje(), &Ajustes::carregar(con))?))).await?),
        "salvar_item" => {
            let (item, senha): (Item, Option<String>) = (arg(&args, "item")?, arg(&args, "nova_senha")?);
            json(db::no_banco(move |con| salvar_item(con, item, senha)).await?)
        }
        "ativar" => {
            let (id, ativo): (i64, bool) = (arg(&args, "id")?, arg(&args, "ativo")?);
            json(db::no_banco(move |con| con.execute("UPDATE despesas SET ativo = ?1 WHERE id = ?2", params![ativo as i64, id]).map_err(sql)).await?)
        }
        "salvar_conta" => {
            let conta: Conta = arg(&args, "conta")?;
            json(db::no_banco(move |con| salvar_conta(con, conta)).await?)
        }
        "conta_repetida" => {
            let (despesa_id, linha, id): (i64, String, i64) = (arg(&args, "despesa_id")?, arg(&args, "linha")?, arg(&args, "id")?);
            json(db::no_banco(move |con| conta_repetida(con, despesa_id, &linha, id)).await?)
        }
        "lancar_varias" => {
            let (despesa_id, lidas, caminho): (i64, Vec<Lido>, String) = (arg(&args, "despesa_id")?, arg(&args, "lidas")?, arg(&args, "caminho")?);
            json(db::no_banco(move |con| lancar_varias(con, despesa_id, &lidas, &caminho)).await?)
        }
        "marcar" => {
            let (ids, situacao): (Vec<i64>, i64) = (arg(&args, "ids")?, arg(&args, "situacao")?);
            json(
                db::no_banco(move |con| {
                    for id in &ids {
                        con.execute("UPDATE despesas_lancamentos SET situacao = ?1 WHERE id = ?2 AND excluido_em = ''", params![situacao, id])
                            .map_err(sql)?;
                    }
                    Ok(())
                })
                .await?,
            )
        }
        "anexar_pdf" => {
            let (id, caminho): (i64, String) = (arg(&args, "id")?, arg(&args, "caminho")?);
            json(
                db::no_banco(move |con| con.execute("UPDATE despesas_lancamentos SET caminho_arquivo = ?1 WHERE id = ?2", params![caminho, id]).map_err(sql))
                    .await?,
            )
        }
        "ler_pdf" => {
            let caminho: String = arg(&args, "caminho")?;
            json(tauri::async_runtime::spawn_blocking(move || ler_pdf(Path::new(&caminho))).await.map_err(|e| e.to_string())?)
        }
        "ler_codigo" => {
            let t: String = arg(&args, "texto")?;
            let l = febraban::ler(&t).ok_or("Não reconhecemos este código de barras. Confira os números, ou digite o valor e o vencimento.")?;
            json(lido(l.valor, l.vencimento, l.linha))
        }
        "copiar_senha" => {
            let id: i64 = arg(&args, "id")?;
            let guardada: String =
                db::no_banco(move |con| con.query_row("SELECT senha FROM despesas WHERE id = ?1", [id], |r| r.get(0)).map_err(|e| e.to_string())).await?;
            let senha = segredo::revelar(&guardada);
            if senha.ilegivel {
                return Err("A senha foi salva em outro computador. Digite de novo.".into());
            }
            if senha.texto.is_empty() {
                return Err("Este item ainda não tem senha.".into());
            }
            json(sistema::copiar_por_um_tempo(&app, senha.texto, 30)?)
        }
        "buscar" => json(buscar(arg(&args, "id")?).await?),
        "testar_busca" => json(testar_busca(arg(&args, "item")?, arg(&args, "nova_senha")?).await?),
        "arquivos" => {
            let mascara: String = arg(&args, "mascara")?;
            json(
                db::no_banco(move |con| {
                    let pasta = Ajustes::carregar(con).pasta;
                    if pasta.is_empty() {
                        return Err("Falta escolher a pasta onde você salva as 2ª vias.".into());
                    }
                    let lista = coleta::arquivos_da_pasta(Path::new(&pasta), &coleta::mascara_completa(&mascara))?;
                    Ok(lista.into_iter().filter_map(|(p, _)| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect::<Vec<_>>())
                })
                .await?,
            )
        }
        "emails_exemplo" => json(
            db::no_banco(|con| {
                let aj = Ajustes::carregar(con);
                if !aj.imap.configurada() {
                    return Err("Falta informar o e-mail onde as contas chegam.".into());
                }
                coleta::emails_exemplo(&aj, datas::hoje(), 15)
            })
            .await?,
        ),
        "ler_ajustes" => json(db::no_banco(|con| Ok(ler_ajustes(con))).await?),
        "salvar_ajustes" => {
            let (a, senha, testar): (AjustesTela, Option<String>, bool) = (arg(&args, "ajustes")?, arg(&args, "nova_senha")?, arg(&args, "testar")?);
            json(db::no_banco(move |con| salvar_ajustes(con, a, senha, testar)).await?)
        }
        _ => Err(desconhecida("Despesas", &acao)),
    }
}

#[cfg(test)]
mod testes;
