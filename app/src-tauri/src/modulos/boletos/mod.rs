//! Boletos. Regras: docs/ESPECIFICACAO-UX.md, 6.2 e capítulo 8. Guia: app/PADROES.md.

use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::Value;

use super::{Pendencia, contar_e_somar, desconhecida};
use crate::comum::{datas, dinheiro, texto::plural};

pub const VERIFICA: bool = true;

pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

/// Estado: 0 Aberto, 1 Pago, 2 Cancelado, 3 Protestado (Boleto.cs). Aviso com 2 dias (Q-B7).
pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let h = datas::iso(hoje);
    let ate = datas::iso(hoje + Duration::days(2));
    let mut p = Vec::new();
    let mut checar = |sql: &str, params: &[&str], tom, filtro: &str, frase: &dyn Fn(i64) -> String| -> Result<(), String> {
        let (n, total) = contar_e_somar(con, sql, params)?;
        if n > 0 {
            p.push(Pendencia {
                modulo: "boletos", frase: frase(n), valor: Some(dinheiro::formatar(total)), tom, acao: "Ver boletos", filtro: Some(filtro.into()),
            });
        }
        Ok(())
    };
    checar("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 0 AND validade < ?1", &[&h], "perigo", "vencidos",
        &|n| format!("{} vencido{}", plural(n, "boleto", "boletos"), if n == 1 { "" } else { "s" }))?;
    let dia = (hoje + Duration::days(2)).format("%d/%m").to_string();
    checar("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 0 AND validade BETWEEN ?1 AND ?2", &[&h, &ate], "aviso", "vencendo",
        &|n| format!("{} até {dia}", plural(n, "vence", "vencem")))?;
    checar("SELECT valor FROM boletos WHERE excluido_em = '' AND estado = 3", &[], "aviso", "protestados",
        &|n| plural(n, "boleto protestado", "boletos protestados"))?;
    Ok(p)
}

#[tauri::command]
pub async fn boletos(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let _ = (app, args);
    Err(desconhecida("Boletos", &acao))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pendencias_por_data_e_fora_da_lixeira() {
        let con = crate::db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, estado) VALUES
                ('A', '100.00', '2026-12-08', 0), ('B', '50.50', '2026-12-08', 0),
                ('C', '10', '2026-12-11', 0), ('D', '10', '2026-12-12', 0),
                ('E', '300', '2026-01-01', 3), ('F', '999', '2026-01-01', 1);
             INSERT INTO boletos (nome, valor, validade, estado, excluido_em) VALUES ('G', '7', '2026-12-01', 0, '2026-12-09 10:00:00.000');",
        )
        .unwrap();
        let p = pendencias(&con, NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()).unwrap();
        let f: Vec<(&str, Option<&str>, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.valor.as_deref(), p.filtro.as_deref())).collect();
        assert_eq!(f, vec![
            ("2 boletos vencidos", Some("R$ 150,50"), Some("vencidos")),
            ("1 vence até 11/12", Some("R$ 10,00"), Some("vencendo")),
            ("1 boleto protestado", Some("R$ 300,00"), Some("protestados")),
        ]);
    }
}
