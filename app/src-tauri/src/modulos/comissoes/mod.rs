//! Comissões (MILITARI). Regras: docs/ESPECIFICACAO-UX.md, 6.4 e capítulo 8. Guia: app/PADROES.md.
//!
//! Uma linha por parcela de venda, como a planilha "Comissão". Dois estados gravados (regra 10):
//! `paga` (o cliente pagou a parcela) e `data_pagamento` (dia em que o vendedor recebeu).
//!
//! Filtros de abertura que a tela entende: `a-pagar-vendedor` (filtra e abre 'Fechar mês'),
//! `fechar-mes` (só abre 'Fechar mês'), `vencidas`, `vencendo` e `importar` (Para começar).
//!
//! Acréscimos ao esquema (regra 27, nada existente muda): `comissoes.venda_id` (parcelas de uma
//! venda lançada aqui; antigas e importadas ficam sem) e a tabela `comissoes_fechamentos`.

mod pdfs;
mod planilha;
mod regras;

use std::{collections::HashSet, path::Path, str::FromStr};

use chrono::{Duration, NaiveDate};
use rusqlite::{Connection, OptionalExtension};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Pendencia, arg, desconhecida, json};
use crate::{
    comum::{config, datas, dinheiro, texto::plural},
    db,
};

pub const VERIFICA: bool = true;

const CHAVE_PERCENTUAL: &str = "comissoes_percentual_padrao";
const CHAVE_LINHAS: &str = "comissoes_linhas_em_branco";

pub fn migrar(con: &Connection) -> Result<(), String> {
    db::adicionar_coluna(con, "comissoes", "venda_id", "INTEGER")?;
    con.execute_batch(
        "CREATE TABLE IF NOT EXISTS comissoes_fechamentos (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            data_pagamento TEXT NOT NULL,
            de             TEXT NOT NULL,
            ate            TEXT NOT NULL,
            parcelas       TEXT NOT NULL,
            total          TEXT NOT NULL,
            registrado_em  TEXT NOT NULL,
            caminho_pdf    TEXT NOT NULL DEFAULT '',
            desfeito_em    TEXT NOT NULL DEFAULT ''
        );
        CREATE INDEX IF NOT EXISTS ix_comissoes_venda ON comissoes(venda_id);",
    )
    .map_err(|e| e.to_string())
}

/// Percentual de uma venda nova (10% se nunca foi ajustado). Mudar não altera o histórico (regra 4).
pub fn percentual_padrao(con: &Connection) -> Decimal {
    Decimal::from_str(config::obter(con, CHAVE_PERCENTUAL).trim())
        .ok()
        .filter(|p| *p > Decimal::ZERO && *p <= Decimal::ONE_HUNDRED)
        .unwrap_or(Decimal::TEN)
}

/// SAVEPOINT: funciona sozinho ou dentro de outro bloco (registrar fechamento usa pagar_vendedor).
fn em_bloco<T>(con: &Connection, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    con.execute_batch("SAVEPOINT comissoes").map_err(|e| e.to_string())?;
    match f() {
        Ok(v) => con.execute_batch("RELEASE comissoes").map(|_| v).map_err(|e| erro_gravar(&e.to_string())),
        Err(e) => {
            let _ = con.execute_batch("ROLLBACK TO comissoes; RELEASE comissoes");
            Err(e)
        }
    }
}

fn erro_gravar(detalhe: &str) -> String {
    crate::comum::erro::com_detalhes("Não consegui gravar as comissões. Nada foi alterado.", detalhe)
}

// ——— Parcelas ———

#[derive(Serialize, Clone, Debug)]
pub struct Parcela {
    pub id: i64,
    /// Nº: posição na ordem de vencimento de todas as parcelas (regra 2).
    pub numero: usize,
    pub nota_fiscal: String,
    pub numero_boleto: String,
    pub cliente: String,
    pub ref_pedido: String,
    pub valor_nf: String,
    pub vencimento: String,
    pub parcela: String,
    pub valor_parcela: String,
    pub percentual: String,
    pub paga: bool,
    /// '' quando o vendedor ainda não recebeu.
    pub data_pagamento: String,
    pub venda_id: Option<i64>,
    /// valor_parcela × percentual / 100 cheio, sem arredondar (regra 3).
    pub comissao: String,
}

impl Parcela {
    fn venc(&self) -> Option<NaiveDate> {
        datas::ler_iso(&self.vencimento)
    }
    fn com(&self) -> Decimal {
        dinheiro::ler_banco(&self.comissao)
    }
}

const COLUNAS: &str = "id, nota_fiscal, numero_boleto, cliente, ref_pedido, valor_nf, vencimento, parcela, valor_parcela, percentual, paga, data_pagamento, venda_id";

fn ler_parcela(r: &rusqlite::Row) -> rusqlite::Result<Parcela> {
    let valor_parcela: String = r.get(8)?;
    let percentual: String = r.get(9)?;
    let data: String = r.get(11)?;
    Ok(Parcela {
        id: r.get(0)?,
        numero: 0,
        nota_fiscal: r.get(1)?,
        numero_boleto: r.get(2)?,
        cliente: r.get(3)?,
        ref_pedido: r.get(4)?,
        valor_nf: r.get(5)?,
        vencimento: r.get(6)?,
        parcela: r.get(7)?,
        comissao: regras::comissao(dinheiro::ler_banco(&valor_parcela), dinheiro::ler_banco(&percentual)).to_string(),
        valor_parcela,
        percentual,
        paga: r.get::<_, i64>(10)? != 0,
        // Como o programa antigo: data que não se lê é data nula.
        data_pagamento: if datas::ler_iso(&data).is_some() { data } else { String::new() },
        venda_id: r.get(12)?,
    })
}

/// Regras 1 e 2: todas as parcelas fora da Lixeira, por vencimento (a data, não o texto) e, no
/// mesmo dia, por Id; o Nº é a posição nessa ordem.
pub fn listar(con: &Connection) -> Result<Vec<Parcela>, String> {
    let mut st = con.prepare(&format!("SELECT {COLUNAS} FROM comissoes WHERE excluido_em = ''")).map_err(|e| e.to_string())?;
    let mut l = st.query_map([], ler_parcela).and_then(|l| l.collect::<Result<Vec<_>, _>>()).map_err(|e| e.to_string())?;
    l.sort_by_key(|p| (p.venc(), p.id));
    for (i, p) in l.iter_mut().enumerate() {
        p.numero = i + 1;
    }
    Ok(l)
}

/// As parcelas pedidas, na ordem da lista e com o Nº dela.
fn por_ids(con: &Connection, ids: &[i64]) -> Result<Vec<Parcela>, String> {
    let ids: HashSet<i64> = ids.iter().copied().collect();
    Ok(listar(con)?.into_iter().filter(|p| ids.contains(&p.id)).collect())
}

/// O que se grava de uma parcela nova (venda lançada ou linha da planilha).
#[derive(Clone, Debug)]
pub struct Dados {
    pub nota_fiscal: String,
    pub numero_boleto: String,
    pub cliente: String,
    pub ref_pedido: String,
    pub valor_nf: Decimal,
    pub vencimento: NaiveDate,
    pub parcela: String,
    pub valor_parcela: Decimal,
    pub percentual: Decimal,
    pub paga: bool,
    pub data_pagamento: Option<NaiveDate>,
}

impl Dados {
    fn chave(&self) -> String {
        regras::chave_importacao(&self.nota_fiscal, &self.numero_boleto, &self.parcela, &datas::iso(self.vencimento), self.valor_parcela)
    }
}

/// Regra 22: texto invariante, datas ISO, tudo numa transação. Com `venda`, todas ganham o
/// `venda_id` (o id da primeira).
fn inserir(con: &Connection, linhas: &[&Dados], venda: bool) -> Result<Vec<i64>, String> {
    em_bloco(con, || {
        let mut ids: Vec<i64> = Vec::with_capacity(linhas.len());
        for d in linhas {
            con.execute(
                "INSERT INTO comissoes (nota_fiscal, numero_boleto, cliente, ref_pedido, valor_nf, vencimento, parcela, valor_parcela, percentual, paga, data_pagamento, venda_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                rusqlite::params![
                    d.nota_fiscal,
                    d.numero_boleto,
                    d.cliente,
                    d.ref_pedido,
                    dinheiro::para_banco(d.valor_nf),
                    datas::iso(d.vencimento),
                    d.parcela,
                    dinheiro::para_banco(d.valor_parcela),
                    dinheiro::para_banco(d.percentual.normalize()),
                    d.paga as i64,
                    if d.paga { d.data_pagamento.map(datas::iso).unwrap_or_default() } else { String::new() },
                    if venda { ids.first().copied() } else { None },
                ],
            )
            .map_err(|e| e.to_string())?;
            ids.push(con.last_insert_rowid());
        }
        if venda && let Some(primeira) = ids.first() {
            con.execute("UPDATE comissoes SET venda_id = ?1 WHERE id = ?1", [primeira]).map_err(|e| e.to_string())?;
        }
        Ok(ids)
    })
}

/// Executa `sql` (?1 = id, ?2 = `extra`) para cada id, num bloco só; devolve os ids que mudaram.
fn em_lote(con: &Connection, ids: &[i64], sql: &str, extra: Option<&str>) -> Result<Vec<i64>, String> {
    em_bloco(con, || {
        let mut alteradas = Vec::new();
        for id in ids {
            let n = match extra {
                Some(x) => con.execute(sql, rusqlite::params![id, x]),
                None => con.execute(sql, [id]),
            }
            .map_err(|e| e.to_string())?;
            if n > 0 {
                alteradas.push(*id);
            }
        }
        Ok(alteradas)
    })
}

/// 'Marcar recebida' (regra 11): sem data, a parcela espera o próximo fechamento. Parcelas que
/// já foram pagas ao vendedor ficam intocadas (Q-C3).
fn marcar_recebida(con: &Connection, ids: &[i64]) -> Result<Vec<i64>, String> {
    em_lote(con, ids, "UPDATE comissoes SET paga = 1 WHERE id = ?1 AND paga = 0 AND data_pagamento = '' AND excluido_em = ''", None)
}

/// 'Já paguei o vendedor', 'Marcar antigas como já pagas' e o registro do fechamento: recebida +
/// data (obrigatória), sem tocar quem já tem data (Q-C3).
fn pagar_vendedor(con: &Connection, ids: &[i64], data: &str) -> Result<Vec<i64>, String> {
    let data = data_obrigatoria(data)?;
    em_lote(con, ids, "UPDATE comissoes SET paga = 1, data_pagamento = ?2 WHERE id = ?1 AND data_pagamento = '' AND excluido_em = ''", Some(&data))
}

fn data_obrigatoria(data: &str) -> Result<String, String> {
    datas::ler_iso(data).map(datas::iso).ok_or_else(|| "Digite a data do pagamento ao vendedor.".to_string())
}

/// 'Desfazer pagamento': 'O cliente ainda não pagou' volta para A receber e apaga a data (regra 10);
/// 'O vendedor ainda não recebeu' só apaga a data.
fn desfazer_pagamento(con: &Connection, ids: &[i64], cliente: bool) -> Result<Vec<i64>, String> {
    let sql = if cliente {
        "UPDATE comissoes SET paga = 0, data_pagamento = '' WHERE id = ?1 AND (paga = 1 OR data_pagamento <> '')"
    } else {
        "UPDATE comissoes SET data_pagamento = '' WHERE id = ?1 AND data_pagamento <> ''"
    };
    em_lote(con, ids, sql, None)
}

#[derive(Deserialize)]
struct Estado {
    id: i64,
    paga: bool,
    data_pagamento: String,
}

/// 'Desfazer' dos avisos: devolve paga e data como estavam (data só com paga, regra 10).
fn restaurar_estado(con: &Connection, estados: &[Estado]) -> Result<(), String> {
    em_bloco(con, || {
        for e in estados {
            let data = if e.paga { e.data_pagamento.as_str() } else { "" };
            con.execute("UPDATE comissoes SET paga = ?1, data_pagamento = ?2 WHERE id = ?3", rusqlite::params![e.paga as i64, data, e.id])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

// ——— Lançar venda e corrigir parcela ———

#[derive(Deserialize)]
struct Venda {
    cliente: String,
    nota_fiscal: String,
    ref_pedido: String,
    /// Texto invariante ('17230.40').
    valor_nf: String,
    quantidade: u32,
    primeiro_vencimento: String,
    intervalo: u32,
    primeiro_boleto: String,
    percentual: String,
}

fn ler_percentual(texto: &str) -> Result<Decimal, String> {
    dinheiro::ler_digitado(texto)
        .filter(|p| *p >= Decimal::ZERO && *p <= Decimal::ONE_HUNDRED)
        .map(|p| p.round_dp(2))
        .ok_or_else(|| "Digite a comissão em %, de 0 a 100.".to_string())
}

/// Regras 5 a 8: as parcelas que a venda cria (a prévia e o que se grava são o mesmo cálculo).
fn parcelas_da_venda(v: &Venda) -> Result<(Decimal, Decimal, Vec<regras::Gerada>), String> {
    let valor = dinheiro::ler_banco(&v.valor_nf);
    if valor <= Decimal::ZERO {
        return Err("Digite o valor total da nota (maior que zero).".into());
    }
    if !(1..=120).contains(&v.quantidade) {
        return Err("O número de parcelas vai de 1 a 120.".into());
    }
    if !regras::INTERVALOS.contains(&v.intervalo) {
        return Err("Escolha de quanto em quanto tempo as parcelas vencem.".into());
    }
    let primeiro = datas::ler_iso(&v.primeiro_vencimento).ok_or("Digite o primeiro vencimento (dd/mm/aaaa).")?;
    let percentual = ler_percentual(&v.percentual)?;
    Ok((valor, percentual, regras::gerar(valor, v.quantidade, primeiro, v.intervalo, &v.primeiro_boleto, percentual)))
}

/// Regra 9: obrigatórios só o cliente e o valor > 0; as parcelas nascem a receber, sem data.
fn lancar_venda(con: &Connection, v: &Venda) -> Result<Vec<i64>, String> {
    if v.cliente.trim().is_empty() {
        return Err("Digite o nome do cliente para salvar a venda.".into());
    }
    let (valor, percentual, geradas) = parcelas_da_venda(v)?;
    let linhas: Vec<Dados> = geradas
        .into_iter()
        .map(|g| Dados {
            nota_fiscal: v.nota_fiscal.trim().into(),
            numero_boleto: g.numero_boleto,
            cliente: v.cliente.trim().into(),
            ref_pedido: v.ref_pedido.trim().into(),
            valor_nf: valor,
            vencimento: datas::ler_iso(&g.vencimento).unwrap_or_default(),
            parcela: g.parcela,
            valor_parcela: dinheiro::ler_banco(&g.valor_parcela),
            percentual,
            paga: false,
            data_pagamento: None,
        })
        .collect();
    inserir(con, &linhas.iter().collect::<Vec<_>>(), true)
}

#[derive(Serialize)]
struct NfLancada {
    parcelas: Vec<Parcela>,
    clientes: Vec<String>,
}

/// Q-C5: a NF já tem parcelas? Só para avisar, não bloqueia.
fn nf_lancada(con: &Connection, nf: &str) -> Result<NfLancada, String> {
    let alvo = regras::normalizar(nf);
    let parcelas: Vec<Parcela> =
        if alvo.is_empty() { Vec::new() } else { listar(con)?.into_iter().filter(|p| regras::normalizar(&p.nota_fiscal) == alvo).collect() };
    let mut clientes: Vec<String> = Vec::new();
    for p in &parcelas {
        if !clientes.iter().any(|c| c.to_lowercase() == p.cliente.to_lowercase()) {
            clientes.push(p.cliente.clone());
        }
    }
    Ok(NfLancada { parcelas, clientes })
}

#[derive(Serialize)]
struct Sugestao {
    nome: String,
    /// "comissoes" (já usado numa venda) ou "clientes" (cadastro de Clientes).
    origem: &'static str,
}

/// Regra 18: nomes já usados + razão social e nome fantasia de Clientes, sem repetir (sem maiúsculas).
fn sugestoes(con: &Connection) -> Result<Vec<Sugestao>, String> {
    let mut vistos = HashSet::new();
    let mut r = Vec::new();
    for (sql, origem) in [
        ("SELECT DISTINCT trim(cliente) FROM comissoes WHERE excluido_em = '' ORDER BY 1", "comissoes"),
        ("SELECT trim(razao_social) FROM clientes WHERE excluido_em = '' UNION SELECT trim(nome_fantasia) FROM clientes WHERE excluido_em = '' ORDER BY 1", "clientes"),
    ] {
        let nomes: Vec<String> = con.prepare(sql).and_then(|mut st| st.query_map([], |r| r.get(0))?.collect()).map_err(|e| e.to_string())?;
        for nome in nomes {
            if !nome.is_empty() && vistos.insert(nome.to_lowercase()) {
                r.push(Sugestao { nome, origem });
            }
        }
    }
    Ok(r)
}

#[derive(Deserialize)]
struct Correcao {
    id: i64,
    cliente: String,
    nota_fiscal: String,
    numero_boleto: String,
    ref_pedido: String,
    valor_nf: String,
    vencimento: String,
    parcela: String,
    valor_parcela: String,
    percentual: String,
    /// "a-receber", "recebida" ou "paga" (paga ao vendedor, com data).
    situacao: String,
    data_pagamento: String,
    /// Outras parcelas da mesma venda que recebem cliente, NF, pedido e valor da NF.
    aplicar: Vec<i64>,
}

/// 'Corrigir parcela'. A data de pagamento é digitada, nunca preenchida sozinha (Q-C2).
fn salvar_parcela(con: &Connection, c: &Correcao) -> Result<(), String> {
    if c.cliente.trim().is_empty() {
        return Err("Digite o nome do cliente para salvar.".into());
    }
    let valor = dinheiro::ler_banco(&c.valor_parcela);
    if valor <= Decimal::ZERO {
        return Err("O valor da parcela precisa ser maior que zero.".into());
    }
    let venc = datas::ler_iso(&c.vencimento).ok_or("Digite o vencimento (dd/mm/aaaa).")?;
    let percentual = ler_percentual(&c.percentual)?;
    let (paga, data) = match c.situacao.as_str() {
        "a-receber" => (false, String::new()),
        "recebida" => (true, String::new()),
        "paga" => (true, data_obrigatoria(&c.data_pagamento)?),
        _ => return Err("Escolha a situação da parcela.".into()),
    };
    let valor_nf = dinheiro::para_banco(dinheiro::ler_banco(&c.valor_nf));
    em_bloco(con, || {
        con.execute(
            "UPDATE comissoes SET nota_fiscal = ?1, numero_boleto = ?2, cliente = ?3, ref_pedido = ?4, valor_nf = ?5, vencimento = ?6,
             parcela = ?7, valor_parcela = ?8, percentual = ?9, paga = ?10, data_pagamento = ?11 WHERE id = ?12",
            rusqlite::params![
                c.nota_fiscal.trim(),
                c.numero_boleto.trim(),
                c.cliente.trim(),
                c.ref_pedido.trim(),
                valor_nf,
                datas::iso(venc),
                c.parcela.trim(),
                dinheiro::para_banco(valor),
                dinheiro::para_banco(percentual.normalize()),
                paga as i64,
                data,
                c.id
            ],
        )
        .map_err(|e| e.to_string())?;
        for id in c.aplicar.iter().filter(|i| **i != c.id) {
            con.execute(
                "UPDATE comissoes SET cliente = ?1, nota_fiscal = ?2, ref_pedido = ?3, valor_nf = ?4 WHERE id = ?5 AND excluido_em = ''",
                rusqlite::params![c.cliente.trim(), c.nota_fiscal.trim(), c.ref_pedido.trim(), valor_nf, id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

#[derive(Serialize)]
struct MesmaVenda {
    /// true: agrupadas pelo `venda_id`; false: sugestão por mesma NF + cliente (pede confirmação).
    por_venda: bool,
    parcelas: Vec<Parcela>,
}

/// Parcelas da mesma venda: pelo `venda_id` quando há; senão, mesma NF e mesmo cliente.
fn mesma_venda(con: &Connection, id: i64) -> Result<MesmaVenda, String> {
    let todas = listar(con)?;
    let p = todas.iter().find(|p| p.id == id).ok_or("Esta parcela não existe mais (pode ter ido para a Lixeira).")?.clone();
    if let Some(v) = p.venda_id {
        return Ok(MesmaVenda { por_venda: true, parcelas: todas.into_iter().filter(|x| x.venda_id == Some(v)).collect() });
    }
    let (nf, cliente) = (regras::normalizar(&p.nota_fiscal), regras::normalizar(&p.cliente));
    let parcelas = if nf.is_empty() {
        vec![p]
    } else {
        todas.into_iter().filter(|x| regras::normalizar(&x.nota_fiscal) == nf && regras::normalizar(&x.cliente) == cliente).collect()
    };
    Ok(MesmaVenda { por_venda: false, parcelas })
}

// ——— Fechar mês ———

/// Maior vencimento entre as parcelas já acertadas com o vendedor.
fn ultimo_acertado(todas: &[Parcela]) -> Option<NaiveDate> {
    todas.iter().filter(|p| !p.data_pagamento.is_empty()).filter_map(Parcela::venc).max()
}

#[derive(Serialize)]
struct Candidata {
    #[serde(flatten)]
    parcela: Parcela,
    /// Vencimento antes do 'de' do período.
    anterior: bool,
}

#[derive(Serialize)]
struct Previa {
    de: String,
    ate: String,
    /// Maior vencimento já acertado ('o último fechamento cobriu até').
    ultimo_ate: Option<String>,
    /// Data do pagamento mais recente ao vendedor.
    ultimo_pagamento: Option<String>,
    /// Nenhuma parcela tem data de pagamento ainda (primeiro fechamento no programa).
    primeiro: bool,
    /// Regra 13, já com as A receber de antes do período (a tela as mostra recolhidas e desmarcadas).
    parcelas: Vec<Candidata>,
}

/// Regras 12 e 13: data nula e vencimento ≤ 'até', na ordem da lista.
fn previa_fechamento(con: &Connection, de: Option<&str>, ate: Option<&str>, hoje: NaiveDate) -> Result<Previa, String> {
    let todas = listar(con)?;
    let ultimo = ultimo_acertado(&todas);
    let (de_s, ate_s) = regras::periodo_sugerido(ultimo, hoje);
    let de = de.and_then(datas::ler_iso).unwrap_or(de_s);
    let ate = ate.and_then(datas::ler_iso).unwrap_or(ate_s);
    let ultimo_pagamento = todas.iter().filter_map(|p| datas::ler_iso(&p.data_pagamento)).max();
    let parcelas = todas
        .into_iter()
        .filter_map(|p| {
            let v = p.venc()?;
            (p.data_pagamento.is_empty() && v <= ate).then_some(Candidata { anterior: v < de, parcela: p })
        })
        .collect();
    Ok(Previa {
        de: datas::iso(de),
        ate: datas::iso(ate),
        ultimo_ate: ultimo.map(datas::iso),
        primeiro: ultimo_pagamento.is_none(),
        ultimo_pagamento: ultimo_pagamento.map(datas::iso),
        parcelas,
    })
}

/// Regra 14: grava recebida + data em todas as marcadas (inclusive as A receber marcadas à mão)
/// e guarda o fechamento para 'Reabrir PDF' e 'Desfazer fechamento'.
fn registrar_fechamento(con: &Connection, ids: &[i64], data: &str, de: &str, ate: &str) -> Result<i64, String> {
    let data = data_obrigatoria(data)?;
    if datas::ler_iso(de).is_none() || datas::ler_iso(ate).is_none() {
        return Err("O período do fechamento veio errado. Confira as datas de e até.".into());
    }
    if ids.is_empty() {
        return Err("Marque ao menos uma parcela para pagar.".into());
    }
    em_bloco(con, || {
        let acertadas = pagar_vendedor(con, ids, &data)?;
        if acertadas.is_empty() {
            return Err("Estas parcelas já foram pagas ao vendedor. Nada foi alterado.".into());
        }
        let total = pdfs::total(&por_ids(con, &acertadas)?);
        let lista = acertadas.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        con.execute(
            "INSERT INTO comissoes_fechamentos (data_pagamento, de, ate, parcelas, total, registrado_em) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![data, de, ate, lista, dinheiro::para_banco(total), agora()],
        )
        .map_err(|e| e.to_string())?;
        Ok(con.last_insert_rowid())
    })
}

fn agora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[derive(Serialize)]
struct Fechamento {
    id: i64,
    data_pagamento: String,
    de: String,
    ate: String,
    ids: Vec<i64>,
    total: String,
    caminho_pdf: String,
}

fn ler_fechamento(r: &rusqlite::Row) -> rusqlite::Result<Fechamento> {
    let ids: String = r.get(4)?;
    Ok(Fechamento {
        id: r.get(0)?,
        data_pagamento: r.get(1)?,
        de: r.get(2)?,
        ate: r.get(3)?,
        ids: ids.split(',').filter_map(|i| i.parse().ok()).collect(),
        total: r.get(5)?,
        caminho_pdf: r.get(6)?,
    })
}

const SQL_FECHAMENTO: &str = "SELECT id, data_pagamento, de, ate, parcelas, total, caminho_pdf FROM comissoes_fechamentos";

fn fechamento(con: &Connection, id: i64) -> Result<Fechamento, String> {
    con.query_row(&format!("{SQL_FECHAMENTO} WHERE id = ?1 AND desfeito_em = ''"), [id], ler_fechamento)
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Este fechamento já foi desfeito.".into())
}

#[derive(Serialize)]
struct PorData {
    data: String,
    quantidade: usize,
    total: String,
}

#[derive(Serialize)]
struct Fechamentos {
    registrados: Vec<Fechamento>,
    /// Pagamentos sem registro (feitos no programa antigo ou à mão), só para consulta.
    por_data: Vec<PorData>,
}

fn fechamentos(con: &Connection) -> Result<Fechamentos, String> {
    let registrados: Vec<Fechamento> = con
        .prepare(&format!("{SQL_FECHAMENTO} WHERE desfeito_em = '' ORDER BY data_pagamento DESC, id DESC"))
        .and_then(|mut st| st.query_map([], ler_fechamento)?.collect())
        .map_err(|e| e.to_string())?;
    let registradas: HashSet<(i64, &str)> = registrados.iter().flat_map(|f| f.ids.iter().map(|i| (*i, f.data_pagamento.as_str()))).collect();
    let mut pagas: Vec<Parcela> = listar(con)?
        .into_iter()
        .filter(|p| !p.data_pagamento.is_empty() && !registradas.contains(&(p.id, p.data_pagamento.as_str())))
        .collect();
    pagas.sort_by(|a, b| b.data_pagamento.cmp(&a.data_pagamento));
    let por_data = pagas
        .chunk_by(|a, b| a.data_pagamento == b.data_pagamento)
        .map(|g| PorData { data: g[0].data_pagamento.clone(), quantidade: g.len(), total: pdfs::total(g).to_string() })
        .collect();
    Ok(Fechamentos { registrados, por_data })
}

/// Apaga a data das parcelas desse fechamento que ainda estão com ela; continuam Recebidas.
fn desfazer_fechamento(con: &Connection, id: i64) -> Result<usize, String> {
    let f = fechamento(con, id)?;
    em_bloco(con, || {
        let mut n = 0;
        for p in &f.ids {
            n += con
                .execute("UPDATE comissoes SET data_pagamento = '' WHERE id = ?1 AND data_pagamento = ?2", rusqlite::params![p, f.data_pagamento])
                .map_err(|e| e.to_string())?;
        }
        con.execute("UPDATE comissoes_fechamentos SET desfeito_em = ?1 WHERE id = ?2", rusqlite::params![agora(), id]).map_err(|e| e.to_string())?;
        Ok(n)
    })
}

/// PDF do fechamento registrado: reabre o que já existe ou gera de novo.
fn pdf_registrado(con: &Connection, id: i64, pasta: &Path) -> Result<String, String> {
    let f = fechamento(con, id)?;
    if !f.caminho_pdf.is_empty() && Path::new(&f.caminho_pdf).is_file() {
        return Ok(f.caminho_pdf);
    }
    let (de, ate) = (datas::ler_iso(&f.de).unwrap_or_default(), datas::ler_iso(&f.ate).unwrap_or_default());
    let caminho = pdfs::fechamento(&por_ids(con, &f.ids)?, de, ate, pasta)?.display().to_string();
    con.execute("UPDATE comissoes_fechamentos SET caminho_pdf = ?1 WHERE id = ?2", rusqlite::params![caminho, id]).map_err(|e| e.to_string())?;
    Ok(caminho)
}

// ——— Início ———

/// Pendências do cartão (spec 3.2), sobre TODAS as parcelas fora da Lixeira.
pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let todas = listar(con)?;
    let soma = |l: &[&Parcela]| dinheiro::formatar(l.iter().map(|p| p.com()).sum());
    let filtro = |f: fn(&Parcela, NaiveDate) -> bool| todas.iter().filter(|p| f(p, hoje)).collect::<Vec<_>>();
    let mut r = Vec::new();
    let mut p = |frase: String, valor: Option<String>, tom, acao, filtro: &str| {
        r.push(Pendencia { modulo: "comissoes", frase, valor, tom, acao, filtro: Some(filtro.into()) });
    };

    let a_pagar = filtro(|p, _| p.paga && p.data_pagamento.is_empty());
    if !a_pagar.is_empty() {
        p(format!("A pagar ao vendedor · {}", plural(a_pagar.len() as i64, "parcela", "parcelas")), Some(soma(&a_pagar)), "aviso", "Fechar mês", "a-pagar-vendedor");
    }
    // Q-C7 (spec 3.2): o maior vencimento já acertado ficou há mais de 35 dias e há recebidas esperando.
    if let Some(ate) = ultimo_acertado(&todas)
        && ate < hoje - Duration::days(35)
        && !a_pagar.is_empty()
    {
        p(format!("Último fechamento cobriu até {}", datas::br(ate)), None, "aviso", "Fechar mês", "fechar-mes");
    }
    let (de, _) = regras::periodo_sugerido(ultimo_acertado(&todas), hoje);
    let esquecidas = a_pagar.iter().filter(|p| p.venc().is_some_and(|v| v < de)).count() as i64;
    if esquecidas > 0 {
        let frase = format!("{} de meses anteriores sem pagar o vendedor", plural(esquecidas, "parcela recebida", "parcelas recebidas"));
        p(frase, None, "aviso", "Fechar mês", "fechar-mes");
    }
    let vencidas = filtro(|p, h| !p.paga && p.venc().is_some_and(|v| v < h));
    if !vencidas.is_empty() {
        p(format!("Parcelas vencidas: {}", vencidas.len()), Some(format!("comissão {}", soma(&vencidas))), "perigo", "Ver", "vencidas");
    }
    let vencendo = filtro(|p, h| !p.paga && p.venc().is_some_and(|v| v >= h && v <= h + Duration::days(7)));
    if !vencendo.is_empty() {
        p(format!("Vencem em 7 dias: {}", vencendo.len()), Some(format!("comissão {}", soma(&vencendo))), "aviso", "Ver", "vencendo");
    }
    Ok(r)
}

// ——— Despachante ———

const SQL_DESFAZER_IMPORTACAO: &str = "DELETE FROM comissoes WHERE id = ?1 AND venda_id IS NULL AND excluido_em = ''";

#[derive(Serialize)]
struct Lista {
    parcelas: Vec<Parcela>,
    percentual_padrao: String,
}

#[tauri::command]
pub async fn comissoes(_app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let ids = || arg::<Vec<i64>>(&args, "ids");
    let texto = |nome: &str| arg::<String>(&args, nome);
    match acao.as_str() {
        "listar" => json(db::no_banco(|con| Ok(Lista { parcelas: listar(con)?, percentual_padrao: percentual_padrao(con).to_string() })).await?),
        "sugestoes" => json(db::no_banco(sugestoes).await?),
        "gerar" => json(parcelas_da_venda(&arg(&args, "venda")?)?.2),
        "nf_lancada" => {
            let nf = texto("nf")?;
            json(db::no_banco(move |con| nf_lancada(con, &nf)).await?)
        }
        "lancar_venda" => {
            let v: Venda = arg(&args, "venda")?;
            let usar_nas_proximas: bool = arg(&args, "usar_nas_proximas").unwrap_or(false);
            json(
                db::no_banco(move |con| {
                    let ids = lancar_venda(con, &v)?;
                    if usar_nas_proximas {
                        config::definir(con, CHAVE_PERCENTUAL, &dinheiro::para_banco(ler_percentual(&v.percentual)?.normalize()))?;
                    }
                    Ok(ids)
                })
                .await?,
            )
        }
        "salvar_parcela" => {
            let c: Correcao = arg(&args, "parcela")?;
            json(db::no_banco(move |con| salvar_parcela(con, &c)).await?)
        }
        "mesma_venda" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| mesma_venda(con, id)).await?)
        }
        "marcar_recebida" => {
            let ids = ids()?;
            json(db::no_banco(move |con| marcar_recebida(con, &ids)).await?)
        }
        "pagar_vendedor" => {
            let (ids, data) = (ids()?, texto("data")?);
            json(db::no_banco(move |con| pagar_vendedor(con, &ids, &data)).await?)
        }
        "desfazer_pagamento" => {
            let (ids, cliente) = (ids()?, arg::<bool>(&args, "cliente")?);
            json(db::no_banco(move |con| desfazer_pagamento(con, &ids, cliente)).await?)
        }
        "restaurar_estado" => {
            let estados: Vec<Estado> = arg(&args, "estados")?;
            json(db::no_banco(move |con| restaurar_estado(con, &estados)).await?)
        }
        "fechamento" => {
            let (de, ate) = (texto("de").ok(), texto("ate").ok());
            json(db::no_banco(move |con| previa_fechamento(con, de.as_deref(), ate.as_deref(), datas::hoje())).await?)
        }
        "registrar_fechamento" => {
            let (ids, data, de, ate) = (ids()?, texto("data")?, texto("de")?, texto("ate")?);
            json(db::no_banco(move |con| registrar_fechamento(con, &ids, &data, &de, &ate)).await?)
        }
        "fechamentos" => json(db::no_banco(fechamentos).await?),
        "desfazer_fechamento" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| desfazer_fechamento(con, id)).await?)
        }
        "pdf_fechamento" => {
            // Com `id`: o fechamento registrado. Sem: as marcadas no passo 'Conferir', antes de pagar.
            if let Ok(id) = arg::<i64>(&args, "id") {
                return json(db::no_banco(move |con| pdf_registrado(con, id, &db::pasta_dados())).await?);
            }
            let (ids, de, ate) = (ids()?, texto("de")?, texto("ate")?);
            json(
                db::no_banco(move |con| {
                    let (de, ate) = (datas::ler_iso(&de).unwrap_or_default(), datas::ler_iso(&ate).unwrap_or_default());
                    Ok(pdfs::fechamento(&por_ids(con, &ids)?, de, ate, &db::pasta_dados())?.display().to_string())
                })
                .await?,
            )
        }
        "copiar_fechamento" => {
            let ids = ids()?;
            json(db::no_banco(move |con| Ok(pdfs::texto_fechamento(&por_ids(con, &ids)?))).await?)
        }
        "imprimir" => {
            let (ids, titulo) = (ids()?, texto("titulo")?);
            let (linhas, mandar): (usize, bool) = (arg(&args, "linhas")?, arg(&args, "mandar")?);
            json(
                db::no_banco(move |con| {
                    let linhas = linhas.min(1000);
                    config::definir(con, CHAVE_LINHAS, &linhas.to_string())?;
                    let titulo = if titulo.trim().is_empty() { "NOVA MILITARI" } else { titulo.trim() };
                    let caminho = pdfs::tabela(&por_ids(con, &ids)?, linhas, titulo, &db::pasta_dados())?;
                    if mandar {
                        pdfs::mandar_imprimir(&caminho)?;
                    }
                    Ok(caminho.display().to_string())
                })
                .await?,
            )
        }
        "pastas" => json([pdfs::PASTA_IMPRESSAO, pdfs::PASTA_FECHAMENTOS].map(|p| db::pasta_dados().join(p).display().to_string())),
        "planilha" => {
            let caminho = texto("caminho")?;
            let abas: Option<Vec<String>> = arg(&args, "abas").ok();
            json(db::no_banco(move |con| planilha::previa(con, &caminho, abas)).await?)
        }
        "importar" => {
            let (caminho, abas) = (texto("caminho")?, arg::<Vec<String>>(&args, "abas")?);
            json(db::no_banco(move |con| planilha::importar(con, &caminho, &abas)).await?)
        }
        "desfazer_importacao" => {
            let ids = ids()?;
            // Desfaz a criação: as linhas acabaram de entrar, e a chave precisa ficar livre para importar de novo.
            // Só linhas importadas (sem venda_id) e fora da Lixeira: nunca apaga de vez uma venda lançada.
            json(db::no_banco(move |con| em_lote(con, &ids, SQL_DESFAZER_IMPORTACAO, None)).await?)
        }
        _ => Err(desconhecida("Comissões", &acao)),
    }
}

#[cfg(test)]
mod testes;
