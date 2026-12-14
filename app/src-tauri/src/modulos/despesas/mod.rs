//! Despesas. Regras: docs/ESPECIFICACAO-UX.md, 6.5 e capítulo 8. Guia: app/PADROES.md.

use chrono::{Duration, NaiveDate};
use rusqlite::Connection;
use serde_json::Value;

use super::{Pendencia, contar_e_somar, desconhecida};
use crate::comum::{datas, dinheiro, texto::plural};

pub const VERIFICA: bool = true;

pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

/// Situação: 0 Aberto, 1 Pago, 2 Cancelado (Despesa.cs). Qualquer conta, não só a última do item.
pub fn pendencias(con: &Connection, hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let h = datas::iso(hoje);
    let base = "SELECT valor FROM despesas_lancamentos WHERE excluido_em = '' AND situacao = 0
                AND despesa_id IN (SELECT id FROM despesas WHERE excluido_em = '')";
    let mut p = Vec::new();
    let (n, total) = contar_e_somar(con, &format!("{base} AND vencimento < ?1"), &[&h])?;
    if n > 0 {
        p.push(Pendencia {
            modulo: "despesas", frase: format!("{} vencida{}", plural(n, "conta", "contas"), if n == 1 { "" } else { "s" }),
            valor: Some(dinheiro::formatar(total)), tom: "perigo", acao: "Ver contas", filtro: Some("vencidas".into()),
        });
    }
    let (n, total) = contar_e_somar(con, &format!("{base} AND vencimento BETWEEN ?1 AND ?2"), &[&h, &datas::iso(hoje + Duration::days(3))])?;
    if n > 0 {
        p.push(Pendencia {
            modulo: "despesas", frase: format!("{} em até 3 dias", plural(n, "conta vence", "contas vencem")),
            valor: Some(dinheiro::formatar(total)), tom: "aviso", acao: "Ver contas", filtro: Some("vencendo".into()),
        });
    }
    Ok(p)
}

#[tauri::command]
pub async fn despesas(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let _ = (app, args);
    Err(desconhecida("Despesas", &acao))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contas_vencidas_e_vencendo_fora_da_lixeira() {
        let con = crate::db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO despesas (id, nome) VALUES (1, 'Luz'), (2, 'Água');
             INSERT INTO despesas_lancamentos (despesa_id, vencimento, valor, situacao, chave_origem) VALUES
                (1, '2026-12-01', '80', 0, 'a'), (1, '2026-12-12', '20', 0, 'b'), (1, '2026-12-01', '5', 1, 'c'),
                (2, '2026-12-01', '33', 0, 'd');
             UPDATE despesas SET excluido_em = '2026-12-09 10:00:00.000' WHERE id = 2;",
        )
        .unwrap();
        let p = pendencias(&con, NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()).unwrap();
        let f: Vec<(&str, Option<&str>)> = p.iter().map(|p| (p.frase.as_str(), p.valor.as_deref())).collect();
        assert_eq!(f, vec![("1 conta vencida", Some("R$ 80,00")), ("1 conta vence em até 3 dias", Some("R$ 20,00"))]);
    }
}
