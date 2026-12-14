//! Os seis módulos. Cada um vive na própria pasta (`modulos/<m>/`) e só mexe nela; este arquivo,
//! `lib.rs`, `db.rs`, `inicio.rs` e `comum/` são compartilhados (ver app/PADROES.md).
//!
//! Contrato de cada módulo:
//! - `pub fn migrar(con) -> Result<(), String>`: mudanças ADITIVAS e idempotentes no esquema,
//!   chamadas em transação a cada abertura (`db::preparar`);
//! - `pub fn pendencias(con, hoje) -> Result<Vec<Pendencia>, String>`: os avisos do cartão no Início;
//! - `pub const VERIFICA: bool`: se o cartão do Início pode dizer "Em dia" (há verificações);
//! - o comando despachante `#[tauri::command] <modulo>(app, acao, args)`, chamado pela tela com
//!   `chamar("<modulo>", "<acao>", args)` (app/src/comum/api.ts).

pub mod boletos;
pub mod clientes;
pub mod comissoes;
pub mod despesas;
pub mod enviar_notas;
pub mod notas_compra;

use rusqlite::Connection;
use rust_decimal::Decimal;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::comum::dinheiro;

#[derive(Serialize, Debug, PartialEq)]
pub struct Pendencia {
    /// Módulo que o botão abre (id do menu): "boletos", "despesas", "comissoes", "notas-compra",
    /// "enviar-notas", "clientes" ou "ajustes".
    pub modulo: &'static str,
    pub frase: String,
    pub valor: Option<String>,
    /// "perigo" (já passou do prazo) ou "aviso" (precisa de atenção logo).
    pub tom: &'static str,
    /// Rótulo do botão: verbo primeiro, 1–2 palavras.
    pub acao: &'static str,
    /// Filtro com que o módulo abre (a tela recebe em `filtro`). Ex.: "vencidos".
    pub filtro: Option<String>,
}

/// Lê um argumento obrigatório de `args`.
#[allow(dead_code)] // para os despachantes dos módulos
pub fn arg<T: DeserializeOwned>(args: &Value, nome: &str) -> Result<T, String> {
    serde_json::from_value(args.get(nome).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("O argumento \"{nome}\" veio errado: {e}"))
}

/// Resposta do despachante.
#[allow(dead_code)] // para os despachantes dos módulos
pub fn json<T: Serialize>(valor: T) -> Result<Value, String> {
    serde_json::to_value(valor).map_err(|e| e.to_string())
}

pub fn desconhecida(modulo: &str, acao: &str) -> String {
    format!("Ação desconhecida em {modulo}: \"{acao}\".")
}

/// Quantidade e soma dos valores (1ª coluna, texto invariante) de uma consulta.
pub fn contar_e_somar(con: &Connection, sql: &str, params: &[&str]) -> Result<(i64, Decimal), String> {
    let mut st = con.prepare(sql).map_err(|e| e.to_string())?;
    let linhas = st.query_map(rusqlite::params_from_iter(params), |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    let (mut n, mut total) = (0, Decimal::ZERO);
    for v in linhas {
        total += dinheiro::ler_banco(&v.map_err(|e| e.to_string())?);
        n += 1;
    }
    Ok((n, total))
}
