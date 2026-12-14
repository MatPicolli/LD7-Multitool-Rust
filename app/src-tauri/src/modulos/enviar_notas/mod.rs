//! Enviar notas. Regras: docs/ESPECIFICACAO-UX.md, capítulo 6 e capítulo 8. Guia: app/PADROES.md.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::Value;

use super::{Pendencia, desconhecida};

/// Ainda não há verificações para o Início (o cartão não diz "Em dia" sem ter olhado).
pub const VERIFICA: bool = false;

pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

pub fn pendencias(_con: &Connection, _hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub async fn enviar_notas(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let _ = (app, args);
    Err(desconhecida("Enviar notas", &acao))
}
