//! Mensagens de erro no modelo da especificação (5.1) e o registro de erros em arquivo (6.7).
//!
//! Convenção dos comandos: `Err(String)` traz a frase para o usuário; se houver texto técnico,
//! ele vem depois de uma linha "---" e a tela mostra em 'Ver detalhes' (ver `erroDe` em comum/api.ts).

use std::io::Write;

pub const SEPARADOR: &str = "\n---\n";

/// Frase para o usuário + texto técnico. O técnico também vai para o registro de erros.
pub fn com_detalhes(frase: &str, detalhe: &str) -> String {
    registrar(&format!("{frase}\n{detalhe}"));
    format!("{frase}{SEPARADOR}{detalhe}")
}

/// Acrescenta ao `registro-erros.txt`, ao lado do `dados.db`. Falhar aqui não pode derrubar nada.
pub fn registrar(texto: &str) {
    // Testes provocam erros de propósito: não sujam o registro da pasta de dados.
    if cfg!(test) {
        return;
    }
    let caminho = crate::db::pasta_dados().join("registro-erros.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(caminho) {
        // Uma escrita só, para erros simultâneos não se misturarem no arquivo.
        let linha = format!("[{}] {texto}\n\n", chrono::Local::now().format("%d/%m/%Y %H:%M:%S"));
        let _ = f.write_all(linha.as_bytes());
    }
}
