//! Lixeira (ESPECIFICACAO-UX.md, 5.18): Excluir grava a data em `excluido_em` em vez de apagar.
//! O item some de tudo (toda consulta de módulo filtra `excluido_em = ''`) e volta com Restaurar.
//! Filhos seguem o pai com o MESMO carimbo; restaurar traz só os filhos com esse carimbo
//! (o que já estava na Lixeira antes continua lá). Depois de 30 dias, a abertura apaga de vez,
//! e aí valem as cascatas do esquema (e-mails do contato, contas do item, representante → NULL).

use chrono::{Duration, Local, NaiveDateTime};
use rusqlite::Connection;
use serde::Serialize;

use crate::{
    comum::{dinheiro, texto::plural},
    db,
};

pub const DIAS: i64 = 30;
const FORMATO: &str = "%Y-%m-%d %H:%M:%S%.3f";

pub struct Tabela {
    pub nome: &'static str,
    /// Módulo que mostra o item (id do menu).
    pub modulo: &'static str,
    pub origem: &'static str,
    /// Expressão SQL sobre o alias `t` com o que o item é.
    descricao: &'static str,
    /// Expressão SQL com o valor em texto invariante, ou "''".
    valor: &'static str,
    /// (tabela pai, coluna que aponta para ela): o item vai junto quando o pai é excluído.
    pai: Option<(&'static str, &'static str)>,
    /// Como o item se chama quando vai junto com o pai ("3 e-mails").
    singular: &'static str,
    plural: &'static str,
}

macro_rules! dmy {
    ($c:literal) => {
        concat!("substr(", $c, ",9,2)||'/'||substr(", $c, ",6,2)||'/'||substr(", $c, ",1,4)")
    };
}

pub const TABELAS: &[Tabela] = &[
    Tabela {
        nome: "cadastros_email", modulo: "enviar-notas", origem: "Enviar notas",
        descricao: "'Contato ' || CASE WHEN trim(t.codigo) <> '' THEN trim(t.codigo) || ' · ' ELSE '' END || t.nome",
        valor: "''", pai: None, singular: "contato", plural: "contatos",
    },
    Tabela {
        nome: "cadastro_email_destinatarios", modulo: "enviar-notas", origem: "Enviar notas",
        descricao: "'E-mail ' || t.email || ' do contato ' || coalesce((SELECT p.nome FROM cadastros_email p WHERE p.id = t.cadastro_id), '')",
        valor: "''", pai: Some(("cadastros_email", "cadastro_id")), singular: "e-mail", plural: "e-mails",
    },
    Tabela {
        nome: "boletos", modulo: "boletos", origem: "Boletos",
        descricao: concat!("'Boleto de ' || t.nome || ' · vence ' || ", dmy!("t.validade")),
        valor: "t.valor", pai: None, singular: "boleto", plural: "boletos",
    },
    Tabela {
        nome: "clientes", modulo: "clientes", origem: "Clientes",
        descricao: "'Cliente ' || t.codigo || ' · ' || t.razao_social",
        valor: "''", pai: None, singular: "cliente", plural: "clientes",
    },
    Tabela {
        nome: "representantes", modulo: "clientes", origem: "Clientes",
        descricao: "'Representante ' || t.nome",
        valor: "''", pai: None, singular: "representante", plural: "representantes",
    },
    Tabela {
        nome: "comissoes", modulo: "comissoes", origem: "Comissões",
        descricao: concat!("'Parcela ' || t.parcela || ' de ' || t.cliente || ' · NF ' || t.nota_fiscal || ' · vence ' || ", dmy!("t.vencimento")),
        valor: "t.valor_parcela", pai: None, singular: "parcela", plural: "parcelas",
    },
    Tabela {
        nome: "despesas", modulo: "despesas", origem: "Despesas",
        descricao: "'Item de despesa ' || t.nome",
        valor: "''", pai: None, singular: "item", plural: "itens",
    },
    Tabela {
        nome: "despesas_lancamentos", modulo: "despesas", origem: "Despesas",
        descricao: concat!("'Conta de ' || coalesce((SELECT d.nome FROM despesas d WHERE d.id = t.despesa_id), '') || ' · vence ' || ", dmy!("t.vencimento")),
        valor: "t.valor", pai: Some(("despesas", "despesa_id")), singular: "conta", plural: "contas",
    },
];

fn tabela(nome: &str) -> Result<&'static Tabela, String> {
    TABELAS.iter().find(|t| t.nome == nome).ok_or_else(|| format!("A Lixeira não conhece a tabela \"{nome}\"."))
}

fn filhos(pai: &str) -> impl Iterator<Item = (&'static Tabela, &'static str)> + '_ {
    TABELAS.iter().filter_map(move |t| t.pai.filter(|(p, _)| *p == pai).map(|(_, fk)| (t, fk)))
}

/// SAVEPOINT funciona dentro ou fora de uma transação do chamador.
fn em_bloco<T>(con: &Connection, f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    con.execute_batch("SAVEPOINT lixeira").map_err(|e| e.to_string())?;
    match f() {
        Ok(v) => con.execute_batch("RELEASE lixeira").map(|_| v).map_err(|e| e.to_string()),
        Err(e) => {
            let _ = con.execute_batch("ROLLBACK TO lixeira; RELEASE lixeira");
            Err(e)
        }
    }
}

/// Manda para a Lixeira (com os filhos que ainda não estavam lá). Devolve o carimbo usado.
pub fn excluir(con: &Connection, nome: &str, ids: &[i64]) -> Result<String, String> {
    let t = tabela(nome)?;
    let carimbo = Local::now().naive_local().format(FORMATO).to_string();
    em_bloco(con, || {
        for id in ids {
            con.execute(&format!("UPDATE {} SET excluido_em = ?1 WHERE id = ?2 AND excluido_em = ''", t.nome), rusqlite::params![carimbo, id])
                .map_err(|e| e.to_string())?;
            for (f, fk) in filhos(t.nome) {
                con.execute(&format!("UPDATE {} SET excluido_em = ?1 WHERE {fk} = ?2 AND excluido_em = ''", f.nome), rusqlite::params![carimbo, id])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })?;
    Ok(carimbo)
}

/// Traz de volta o item e só os filhos que foram junto (mesmo carimbo).
pub fn restaurar(con: &Connection, nome: &str, ids: &[i64]) -> Result<(), String> {
    let t = tabela(nome)?;
    em_bloco(con, || {
        for id in ids {
            let carimbo: String = con
                .query_row(&format!("SELECT excluido_em FROM {} WHERE id = ?1", t.nome), [id], |r| r.get(0))
                .map_err(|e| e.to_string())?;
            if carimbo.is_empty() {
                continue;
            }
            con.execute(&format!("UPDATE {} SET excluido_em = '' WHERE id = ?1", t.nome), [id]).map_err(|e| e.to_string())?;
            for (f, fk) in filhos(t.nome) {
                con.execute(&format!("UPDATE {} SET excluido_em = '' WHERE {fk} = ?1 AND excluido_em = ?2", f.nome), rusqlite::params![id, carimbo])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
}

/// Apaga de vez um item que está na Lixeira (as cascatas do esquema levam os filhos).
pub fn excluir_agora(con: &Connection, nome: &str, id: i64) -> Result<(), String> {
    let t = tabela(nome)?;
    con.execute(&format!("DELETE FROM {} WHERE id = ?1 AND excluido_em <> ''", t.nome), [id]).map(|_| ()).map_err(|e| e.to_string())
}

pub fn esvaziar(con: &Connection) -> Result<(), String> {
    em_bloco(con, || {
        for t in TABELAS {
            con.execute(&format!("DELETE FROM {} WHERE excluido_em <> ''", t.nome), []).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

/// O que está há mais de 30 dias na Lixeira é apagado de vez (chamado na abertura, em transação).
pub fn expurgar(con: &Connection, agora: NaiveDateTime) -> Result<(), String> {
    let limite = (agora - Duration::days(DIAS)).format(FORMATO).to_string();
    for t in TABELAS {
        con.execute(&format!("DELETE FROM {} WHERE excluido_em <> '' AND excluido_em < ?1", t.nome), [&limite])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Serialize, Debug)]
pub struct ItemLixeira {
    pub tabela: &'static str,
    pub id: i64,
    pub o_que: String,
    pub de_onde: &'static str,
    pub modulo: &'static str,
    /// "12/12/2026 às 14:05"
    pub quando: String,
    pub dias_restantes: i64,
    pub valor: Option<String>,
    /// O que foi junto e volta junto: "3 e-mails".
    pub junto: Option<String>,
    #[serde(skip)]
    carimbo: String,
}

/// Itens na Lixeira, mais recentes primeiro. Filhos que foram junto com o pai não aparecem sozinhos.
pub fn listar(con: &Connection, agora: NaiveDateTime) -> Result<Vec<ItemLixeira>, String> {
    let mut itens = Vec::new();
    for t in TABELAS {
        let fora_do_pai = t.pai.map_or(String::new(), |(p, fk)| {
            format!(" AND NOT EXISTS (SELECT 1 FROM {p} p WHERE p.id = t.{fk} AND p.excluido_em = t.excluido_em)")
        });
        let junto = filhos(t.nome)
            .map(|(f, fk)| format!("(SELECT COUNT(*) FROM {} f WHERE f.{fk} = t.id AND f.excluido_em = t.excluido_em)", f.nome))
            .next()
            .unwrap_or_else(|| "0".into());
        let sql = format!(
            "SELECT t.id, {}, {}, t.excluido_em, {junto} FROM {} t WHERE t.excluido_em <> ''{fora_do_pai}",
            t.descricao, t.valor, t.nome
        );
        let mut st = con.prepare(&sql).map_err(|e| e.to_string())?;
        let linhas = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, i64>(4)?)))
            .map_err(|e| e.to_string())?;
        let filho = filhos(t.nome).next().map(|(f, _)| f);
        for l in linhas {
            let (id, o_que, valor, carimbo, n) = l.map_err(|e| e.to_string())?;
            let excluido = NaiveDateTime::parse_from_str(&carimbo, FORMATO).unwrap_or(agora);
            itens.push(ItemLixeira {
                tabela: t.nome,
                id,
                o_que,
                de_onde: t.origem,
                modulo: t.modulo,
                quando: excluido.format("%d/%m/%Y às %H:%M").to_string(),
                dias_restantes: (DIAS - (agora.date() - excluido.date()).num_days()).max(0),
                valor: (!valor.trim().is_empty()).then(|| dinheiro::formatar(dinheiro::ler_banco(&valor))),
                junto: filho.filter(|_| n > 0).map(|f| plural(n, f.singular, f.plural)),
                carimbo,
            });
        }
    }
    itens.sort_by(|a, b| b.carimbo.cmp(&a.carimbo));
    Ok(itens)
}

#[tauri::command]
pub async fn lixeira_listar() -> Result<Vec<ItemLixeira>, String> {
    db::no_banco(|con| listar(con, Local::now().naive_local())).await
}

#[tauri::command]
pub async fn lixeira_excluir(tabela: String, ids: Vec<i64>) -> Result<String, String> {
    db::no_banco(move |con| excluir(con, &tabela, &ids)).await
}

#[tauri::command]
pub async fn lixeira_restaurar(tabela: String, ids: Vec<i64>) -> Result<(), String> {
    db::no_banco(move |con| restaurar(con, &tabela, &ids)).await
}

#[tauri::command]
pub async fn lixeira_excluir_agora(tabela: String, id: i64) -> Result<(), String> {
    db::no_banco(move |con| excluir_agora(con, &tabela, id)).await
}

#[tauri::command]
pub async fn lixeira_esvaziar() -> Result<(), String> {
    db::no_banco(esvaziar).await
}

#[cfg(test)]
mod testes {
    use super::*;

    fn contar(con: &Connection, sql: &str) -> i64 {
        con.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn banco() -> Connection {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO despesas (id, nome) VALUES (1, 'Luz'), (2, 'Água');
             INSERT INTO despesas_lancamentos (id, despesa_id, vencimento, valor, chave_origem) VALUES
                (10, 1, '2026-12-10', '100.5', 'a'), (11, 1, '2026-11-10', '90', 'b'), (12, 2, '2026-12-05', '40', 'c');
             INSERT INTO representantes (id, nome) VALUES (1, 'Rep');
             INSERT INTO clientes (id, codigo, razao_social, representante_id) VALUES (1, '0492', 'ACME', 1);",
        )
        .unwrap();
        con
    }

    #[test]
    fn filhos_seguem_o_pai_e_so_voltam_os_que_foram_junto() {
        let con = banco();
        // A conta 11 já estava na Lixeira antes do item.
        excluir(&con, "despesas_lancamentos", &[11]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        excluir(&con, "despesas", &[1]).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas_lancamentos WHERE excluido_em = ''"), 1);

        let itens = listar(&con, Local::now().naive_local()).unwrap();
        let resumo: Vec<(&str, Option<&str>)> = itens.iter().map(|i| (i.tabela, i.junto.as_deref())).collect();
        assert_eq!(resumo, vec![("despesas", Some("1 conta")), ("despesas_lancamentos", None)]);
        assert_eq!(itens[1].valor.as_deref(), Some("R$ 90,00"));
        assert_eq!(itens[0].dias_restantes, 30);

        restaurar(&con, "despesas", &[1]).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas_lancamentos WHERE excluido_em = ''"), 2);
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas_lancamentos WHERE id = 11 AND excluido_em <> ''"), 1);
    }

    #[test]
    fn expurgo_de_30_dias_respeita_cascatas() {
        let con = banco();
        excluir(&con, "despesas", &[1]).unwrap();
        excluir(&con, "representantes", &[1]).unwrap();
        let agora = Local::now().naive_local();
        expurgar(&con, agora + Duration::days(29)).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas"), 2);
        expurgar(&con, agora + Duration::days(31)).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas"), 1);
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas_lancamentos"), 1);
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM clientes WHERE representante_id IS NULL"), 1);
    }

    #[test]
    fn excluir_agora_so_apaga_o_que_esta_na_lixeira() {
        let con = banco();
        excluir_agora(&con, "despesas", 2).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas"), 2);
        excluir(&con, "despesas", &[2]).unwrap();
        excluir_agora(&con, "despesas", 2).unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM despesas_lancamentos WHERE despesa_id = 2"), 0);
        assert!(excluir(&con, "configuracoes; DROP TABLE x", &[1]).is_err());
    }
}
