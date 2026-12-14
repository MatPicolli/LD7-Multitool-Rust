//! Pares chave/valor da tabela `configuracoes` (ConfiguracaoRepository.cs). As chaves do
//! programa antigo continuam as mesmas: ver a lista em app/PADROES.md.

use rusqlite::{Connection, OptionalExtension};

/// Valor guardado, ou "" se a chave não existir.
pub fn obter(con: &Connection, chave: &str) -> String {
    con.query_row("SELECT valor FROM configuracoes WHERE chave = ?1", [chave], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn definir(con: &Connection, chave: &str, valor: &str) -> Result<(), String> {
    con.execute(
        "INSERT INTO configuracoes (chave, valor) VALUES (?1, ?2) ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
        [chave, valor],
    )
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod testes {
    #[test]
    fn obter_e_definir() {
        let con = crate::db::banco_de_teste();
        assert_eq!(super::obter(&con, "x"), "");
        super::definir(&con, "x", "1").unwrap();
        super::definir(&con, "x", "2").unwrap();
        assert_eq!(super::obter(&con, "x"), "2");
    }
}
