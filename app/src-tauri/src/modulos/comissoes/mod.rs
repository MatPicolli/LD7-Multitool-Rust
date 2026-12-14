//! Comissões. Regras: docs/ESPECIFICACAO-UX.md, 6.4 e capítulo 8. Guia: app/PADROES.md.

use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use rust_decimal::Decimal;
use serde_json::Value;

use super::{Pendencia, desconhecida};
use crate::comum::{datas, dinheiro, texto::plural};

pub const VERIFICA: bool = true;

pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let h = datas::iso(hoje);
    let mut p = Vec::new();
    let (n, total) = comissao(con, "paga = 1 AND data_pagamento = ''", &[])?;
    if n > 0 {
        p.push(Pendencia {
            modulo: "comissoes", frase: format!("A pagar ao vendedor · {}", plural(n, "parcela", "parcelas")),
            valor: Some(dinheiro::formatar(total)), tom: "aviso", acao: "Fechar mês", filtro: Some("a-pagar-vendedor".into()),
        });
    }
    let (n, total) = comissao(con, "paga = 0 AND vencimento < ?1", &[&h])?;
    if n > 0 {
        p.push(Pendencia {
            modulo: "comissoes", frase: format!("{} vencida{} sem receber", plural(n, "parcela", "parcelas"), if n == 1 { "" } else { "s" }),
            valor: Some(format!("comissão {}", dinheiro::formatar(total))), tom: "perigo", acao: "Ver parcelas", filtro: Some("vencidas".into()),
        });
    }
    let (n, total) = comissao(con, "paga = 0 AND vencimento BETWEEN ?1 AND ?2", &[&h, &datas::iso(hoje + Duration::days(7))])?;
    if n > 0 {
        p.push(Pendencia {
            modulo: "comissoes", frase: format!("{} em 7 dias", plural(n, "parcela vence", "parcelas vencem")),
            valor: Some(format!("comissão {}", dinheiro::formatar(total))), tom: "aviso", acao: "Ver parcelas", filtro: Some("vencendo".into()),
        });
    }
    Ok(p)
}

/// Comissão = valor_parcela × percentual / 100, sem arredondar por linha (CLAUDE.md).
fn comissao(con: &Connection, filtro: &str, params: &[&str]) -> Result<(i64, Decimal), String> {
    let sql = format!("SELECT valor_parcela, percentual FROM comissoes WHERE excluido_em = '' AND {filtro}");
    let mut st = con.prepare(&sql).map_err(|e| e.to_string())?;
    let linhas = st
        .query_map(rusqlite::params_from_iter(params), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let (mut n, mut total) = (0, Decimal::ZERO);
    for l in linhas {
        let (valor, pct) = l.map_err(|e| e.to_string())?;
        total += dinheiro::ler_banco(&valor) * dinheiro::ler_banco(&pct) / Decimal::ONE_HUNDRED;
        n += 1;
    }
    Ok((n, total))
}

#[tauri::command]
pub async fn comissoes(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let _ = (app, args);
    Err(desconhecida("Comissões", &acao))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn inserir(con: &Connection, valor: &str, paga: i64, data_pagamento: &str, vencimento: &str) {
        con.execute(
            "INSERT INTO comissoes (valor_parcela, percentual, paga, data_pagamento, vencimento) VALUES (?1, '10', ?2, ?3, ?4)",
            rusqlite::params![valor, paga, data_pagamento, vencimento],
        )
        .unwrap();
    }

    #[test]
    fn comissao_soma_sem_arredondar_por_linha() {
        let con = crate::db::banco_de_teste();
        // 17.230,40 em 13 parcelas: 12 × 1.325,41 + 1.325,48 (GeradorParcelas). Comissão 10% = 1.723,04.
        for i in 0..13 {
            inserir(&con, if i == 12 { "1325.48" } else { "1325.41" }, 1, "", "2026-12-20");
        }
        // Linha já paga ao vendedor não entra; linha na Lixeira também não.
        inserir(&con, "999", 1, "2026-11-01", "2026-10-01");
        inserir(&con, "500", 1, "", "2026-10-01");
        con.execute("UPDATE comissoes SET excluido_em = '2026-12-01 10:00:00.000' WHERE valor_parcela = '500'", []).unwrap();
        let (n, total) = comissao(&con, "paga = 1 AND data_pagamento = ''", &[]).unwrap();
        assert_eq!(n, 13);
        assert_eq!(dinheiro::formatar(total), "R$ 1.723,04");
        // 3 × 0,05 a 10% = 0,015 → arredondar por linha daria 0,03; somando antes dá 0,02.
        for _ in 0..3 {
            inserir(&con, "0.05", 0, "", "2026-12-01");
        }
        let (_, t) = comissao(&con, "paga = 0", &[]).unwrap();
        assert_eq!(dinheiro::formatar(t), "R$ 0,02");

        let p = pendencias(&con, NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()).unwrap();
        let f: Vec<(&str, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.filtro.as_deref())).collect();
        assert_eq!(f, vec![("A pagar ao vendedor · 13 parcelas", Some("a-pagar-vendedor")), ("3 parcelas vencidas sem receber", Some("vencidas"))]);
    }
}
