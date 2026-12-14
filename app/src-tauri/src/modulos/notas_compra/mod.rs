//! Notas de compra. Regras: docs/ESPECIFICACAO-UX.md, 6.6 e capítulo 8. Guia: app/PADROES.md.

use std::path::Path;

use chrono::{Local, NaiveDate};
use rusqlite::Connection;
use serde_json::Value;

use super::{Pendencia, desconhecida};
use crate::comum::{config, texto::plural};

pub const VERIFICA: bool = true;

/// Nome real da pasta de fotos novas no disco (não muda; na tela ela se chama 'Fotos novas').
pub const PASTA_FOTOS_NOVAS: &str = "---------- PARA SEPARAR";

pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

/// Fotos (*.jpg/*.jpeg, sem maiúsculas) no primeiro nível de "<pasta das notas>\---------- PARA SEPARAR".
pub fn pendencias(con: &Connection, _hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let raiz = config::obter(con, "notasentrada_pasta_raiz");
    if raiz.trim().is_empty() {
        return Ok(Vec::new());
    }
    let Some((n, antiga)) = fotos_para_separar(&Path::new(&raiz).join(PASTA_FOTOS_NOVAS)) else { return Ok(Vec::new()) };
    Ok((n > 0)
        .then(|| Pendencia {
            modulo: "notas-compra",
            frase: format!("{} para separar", plural(n, "foto", "fotos")),
            valor: antiga.map(|a| format!("a mais antiga é de {}", a.format("%d/%m"))),
            tom: "aviso",
            acao: "Separar fotos",
            filtro: None,
        })
        .into_iter()
        .collect())
}

fn fotos_para_separar(pasta: &Path) -> Option<(i64, Option<NaiveDate>)> {
    let mut n = 0;
    let mut antiga: Option<std::time::SystemTime> = None;
    for e in std::fs::read_dir(pasta).ok()?.flatten() {
        let caminho = e.path();
        let ext = caminho.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if caminho.is_file() && (ext == "jpg" || ext == "jpeg") {
            n += 1;
            if let Ok(m) = e.metadata().and_then(|m| m.modified()) {
                antiga = Some(antiga.map_or(m, |a| a.min(m)));
            }
        }
    }
    Some((n, antiga.map(|t| chrono::DateTime::<Local>::from(t).date_naive())))
}

#[tauri::command]
pub async fn notas_compra(app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    let _ = (app, args);
    Err(desconhecida("Notas de compra", &acao))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn conta_so_fotos_do_primeiro_nivel() {
        let raiz = std::env::temp_dir().join(format!("ld7-teste-notas-{}", std::process::id()));
        let fotos = raiz.join(PASTA_FOTOS_NOVAS);
        std::fs::create_dir_all(fotos.join("sub")).unwrap();
        for nome in ["a.jpg", "b.JPEG", "c.png", "sub/d.jpg"] {
            std::fs::write(fotos.join(nome), b"x").unwrap();
        }
        let con = crate::db::banco_de_teste();
        config::definir(&con, "notasentrada_pasta_raiz", &raiz.display().to_string()).unwrap();
        let p = pendencias(&con, crate::comum::datas::hoje()).unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].frase, "2 fotos para separar");
        std::fs::remove_dir_all(&raiz).unwrap();
    }
}
