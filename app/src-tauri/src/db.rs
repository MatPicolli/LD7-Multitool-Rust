//! O `dados.db`: onde fica, como abrir e a preparação feita a cada abertura do programa.
//! O programa antigo (C#) continua usando o mesmo arquivo durante a transição: toda mudança
//! de esquema aqui é ADITIVA e idempotente (nada de DROP, RENAME ou mudar formato de coluna).

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use rusqlite::Connection;
use serde::Serialize;

use crate::{comum::config, lixeira, modulos};

/// Onde fica o `dados.db`.
/// - `LD7_DADOS` (variável de ambiente) vence tudo;
/// - em desenvolvimento, `app/dev-data/dados.db` (uma CÓPIA, nunca o banco em uso);
/// - no programa instalado, ao lado do executável — o programa continua portátil.
pub fn caminho_banco() -> PathBuf {
    if let Ok(p) = std::env::var("LD7_DADOS") {
        return PathBuf::from(p);
    }
    if cfg!(debug_assertions) {
        return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dev-data/dados.db");
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("dados.db")))
        .unwrap_or_else(|| PathBuf::from("dados.db"))
}

/// Pasta onde fica o `dados.db` (e o registro de erros, e os PDFs gerados).
pub fn pasta_dados() -> PathBuf {
    caminho_banco().parent().map(PathBuf::from).unwrap_or_default()
}

#[tauri::command]
pub fn caminho_dados() -> String {
    caminho_banco().display().to_string()
}

/// Abre para leitura e escrita, com chaves estrangeiras ligadas (as cascatas da Lixeira e do
/// programa antigo dependem disso) e espera de até 5 s se o programa antigo estiver gravando.
pub fn abrir() -> Result<Connection, String> {
    abrir_arquivo(&caminho_banco())
}

fn abrir_arquivo(caminho: &Path) -> Result<Connection, String> {
    let con = Connection::open(caminho).map_err(|e| falha_abrir(caminho, &e.to_string()))?;
    ligar(&con).map_err(|e| falha_abrir(caminho, &e))?;
    Ok(con)
}

/// Só depois de `abrir_programa` terminar: antes disso, abrir o banco criaria um `dados.db`
/// vazio e a pergunta sobre os dados anteriores (spec 3.3) não apareceria mais.
static ABERTO: AtomicBool = AtomicBool::new(false);

/// Roda `f` fora da thread da tela, com o banco aberto. Use em todo comando que lê ou grava.
pub async fn no_banco<T: Send + 'static>(f: impl FnOnce(&Connection) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    if !ABERTO.load(Ordering::Relaxed) {
        return Err("O programa ainda não terminou de abrir. Tente de novo em instantes.".into());
    }
    tauri::async_runtime::spawn_blocking(move || f(&abrir()?))
        .await
        .map_err(|e| format!("A operação parou no meio: {e}"))?
}

fn ligar(con: &Connection) -> Result<(), String> {
    con.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
    con.pragma_update(None, "foreign_keys", "ON").map_err(|e| e.to_string())
}

fn falha_abrir(caminho: &std::path::Path, detalhe: &str) -> String {
    let pasta = caminho.parent().map(|p| p.display().to_string()).unwrap_or_default();
    crate::comum::erro::com_detalhes(
        &format!("Não foi possível abrir os dados do programa. A pasta \"{pasta}\" pode estar protegida contra gravação ou o arquivo pode estar aberto em outro computador."),
        detalhe,
    )
}

/// Local usado pelas versões anteriores do programa antigo (Database.cs).
fn caminho_antigo() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("LD7Multitool").join("dados.db"))
}

#[derive(Serialize, Debug)]
pub struct DadosAnteriores {
    /// Pasta onde o programa procura o `dados.db` (para a pessoa ver se pôs o programa no lugar certo).
    pub pasta: String,
    pub arquivo: String,
    /// "02/03/2026"
    pub alterado_em: String,
}

#[derive(Serialize, Debug)]
pub struct Abertura {
    pub caminho: String,
    /// Sem `dados.db` e com o de %AppData%: nada foi criado nem copiado; a tela pergunta (spec 3.3, passo 1).
    pub perguntar: Option<DadosAnteriores>,
}

/// Chamado pela tela uma vez ao abrir (e em 'Tentar de novo'), sem `trazer`; depois da pergunta,
/// com `trazer` = 'Usar dados anteriores' (true) ou 'Começar do zero' (false). Idempotente.
#[tauri::command]
pub async fn abrir_programa(trazer: Option<bool>) -> Result<Abertura, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = abrir_em(&caminho_banco(), caminho_antigo(), trazer, chrono::Local::now().naive_local())?;
        ABERTO.store(r.perguntar.is_none(), Ordering::Relaxed);
        Ok(r)
    })
    .await
    .map_err(|e| format!("A abertura parou no meio: {e}"))?
}

fn abrir_em(caminho: &Path, antigo: Option<PathBuf>, trazer: Option<bool>, agora: chrono::NaiveDateTime) -> Result<Abertura, String> {
    let antigo = antigo.filter(|a| !caminho.exists() && a.exists());
    let resposta = |perguntar| Ok(Abertura { caminho: caminho.display().to_string(), perguntar });
    let trazido = match (&antigo, trazer) {
        (Some(a), None) => {
            let alterado = std::fs::metadata(a).and_then(|m| m.modified()).map(chrono::DateTime::<chrono::Local>::from);
            return resposta(Some(DadosAnteriores {
                pasta: caminho.parent().map(|p| p.display().to_string()).unwrap_or_default(),
                arquivo: a.display().to_string(),
                alterado_em: alterado.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_default(),
            }));
        }
        // Como o antigo: copia e o original fica lá. Grava com outro nome e renomeia, para uma
        // cópia pela metade nunca virar o banco.
        (Some(a), Some(true)) => {
            let parcial = caminho.with_extension("parcial");
            std::fs::copy(a, &parcial)
                .and_then(|_| std::fs::rename(&parcial, caminho))
                .map_err(|e| falha_abrir(caminho, &e.to_string()))?;
            true
        }
        // O arquivo antigo sumiu depois da pergunta: não troca 'Usar dados anteriores' por um banco vazio.
        (None, Some(true)) if !caminho.exists() => {
            return Err("Os dados da versão anterior não estão mais onde estavam. Nada foi criado. Confira se o arquivo foi movido e abra o programa de novo.".into())
        }
        _ => false,
    };
    let mut con = abrir_arquivo(caminho)?;
    preparar(&mut con).map_err(|e| falha_abrir(caminho, &e))?;
    if trazido {
        config::definir(&con, "ld7_dados_trazidos_em", &crate::comum::datas::iso(agora.date()))?;
    }
    if let Err(e) = lixeira::expurgar_com_copia(&mut con, agora, &caminho.with_file_name("copias")) {
        crate::comum::erro::registrar(&format!("A Lixeira não foi limpa nesta abertura; nada foi apagado.\n{e}"));
    }
    resposta(None)
}

/// Esquema, colunas novas e migrações dos módulos — tudo em transação. A limpeza da Lixeira
/// vem depois, em `abrir_em`, porque precisa da cópia do banco (VACUUM não roda em transação).
pub fn preparar(con: &mut Connection) -> Result<(), String> {
    let tx = con.transaction().map_err(|e| e.to_string())?;
    tx.execute_batch(ESQUEMA).map_err(|e| e.to_string())?;
    for (tabela, coluna, tipo) in COLUNAS {
        adicionar_coluna(&tx, tabela, coluna, tipo)?;
    }
    if coluna_existe(&tx, "clientes", "cpf_cnpj")? {
        migrar_cpf_cnpj(&tx)?;
    }
    for tabela in lixeira::TABELAS.iter().map(|t| t.nome) {
        adicionar_coluna(&tx, tabela, "excluido_em", "TEXT NOT NULL DEFAULT ''")?;
    }
    modulos::enviar_notas::migrar(&tx)?;
    modulos::boletos::migrar(&tx)?;
    modulos::clientes::migrar(&tx)?;
    modulos::despesas::migrar(&tx)?;
    modulos::notas_compra::migrar(&tx)?;
    modulos::comissoes::migrar(&tx)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn coluna_existe(con: &Connection, tabela: &str, coluna: &str) -> Result<bool, String> {
    con.query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2", [tabela, coluna], |r| r.get::<_, i64>(0))
        .map(|n| n > 0)
        .map_err(|e| e.to_string())
}

/// `ALTER TABLE ... ADD COLUMN` só se a coluna faltar. Use nas migrações dos módulos.
pub fn adicionar_coluna(con: &Connection, tabela: &str, coluna: &str, tipo: &str) -> Result<(), String> {
    if coluna_existe(con, tabela, coluna)? {
        return Ok(());
    }
    con.execute_batch(&format!("ALTER TABLE {tabela} ADD COLUMN {coluna} {tipo}")).map_err(|e| e.to_string())
}

/// Cópia de Database.MigrarCpfCnpj: 11 dígitos = CPF / Física (0); senão CNPJ / Jurídica (1).
fn migrar_cpf_cnpj(con: &Connection) -> Result<(), String> {
    let mut st = con
        .prepare("SELECT id, cpf_cnpj FROM clientes WHERE cpf = '' AND cnpj = '' AND cpf_cnpj <> ''")
        .map_err(|e| e.to_string())?;
    let linhas: Vec<(i64, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .and_then(|l| l.collect())
        .map_err(|e| e.to_string())?;
    for (id, valor) in linhas {
        let fisica = valor.chars().filter(char::is_ascii_digit).count() == 11;
        let (cpf, cnpj, tipo) = if fisica { (valor.as_str(), "", 0) } else { ("", valor.as_str(), 1) };
        con.execute("UPDATE clientes SET cpf = ?1, cnpj = ?2, tipo_cliente = ?3 WHERE id = ?4", rusqlite::params![cpf, cnpj, tipo, id])
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Colunas que o programa antigo acrescentou depois do lançamento (Database.cs).
const COLUNAS: &[(&str, &str, &str)] = &[
    ("boletos", "caminho_arquivo", "TEXT NOT NULL DEFAULT ''"),
    ("boletos", "caminho_nfe", "TEXT NOT NULL DEFAULT ''"),
    ("cadastros_email", "codigo", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "tipo_cliente", "INTEGER NOT NULL DEFAULT 1"),
    ("clientes", "ativo", "INTEGER NOT NULL DEFAULT 1"),
    ("clientes", "cpf", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "cnpj", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "inscricao_municipal", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "rg", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "estado_civil", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "sexo", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "data_nascimento", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "nacionalidade", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "naturalidade", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "numero", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "complemento", "TEXT NOT NULL DEFAULT ''"),
    ("clientes", "site", "TEXT NOT NULL DEFAULT ''"),
];

/// O esquema completo de Core/Database.cs, para que um banco novo funcione.
/// (`DROP TABLE cadastro_email_arquivos` do antigo não é repetido: aqui nada é apagado.)
const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS configuracoes (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cadastros_email (
    id     INTEGER PRIMARY KEY AUTOINCREMENT,
    codigo TEXT NOT NULL DEFAULT '',
    nome   TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cadastro_email_destinatarios (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    cadastro_id INTEGER NOT NULL REFERENCES cadastros_email(id) ON DELETE CASCADE,
    email       TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS historico_email (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    enviado_em TEXT NOT NULL,
    para       TEXT NOT NULL,
    assunto    TEXT NOT NULL DEFAULT '',
    anexos     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS preferencia_cadastro_boleto (
    nome        TEXT PRIMARY KEY COLLATE NOCASE,
    cadastro_id INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS boletos (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    nome            TEXT NOT NULL,
    valor           TEXT NOT NULL,
    validade        TEXT NOT NULL,
    nosso_numero    TEXT NOT NULL DEFAULT '',
    nfe_referente   TEXT NOT NULL DEFAULT '',
    estado          INTEGER NOT NULL DEFAULT 0,
    caminho_arquivo TEXT NOT NULL DEFAULT '',
    caminho_nfe     TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS representantes (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    nome      TEXT NOT NULL,
    email     TEXT NOT NULL DEFAULT '',
    telefone1 TEXT NOT NULL DEFAULT '',
    telefone2 TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS clientes (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    codigo              TEXT NOT NULL UNIQUE,
    tipo_cliente        INTEGER NOT NULL DEFAULT 1,
    ativo               INTEGER NOT NULL DEFAULT 1,
    razao_social        TEXT NOT NULL,
    nome_fantasia       TEXT NOT NULL DEFAULT '',
    cpf                 TEXT NOT NULL DEFAULT '',
    cnpj                TEXT NOT NULL DEFAULT '',
    ie                  TEXT NOT NULL DEFAULT '',
    inscricao_municipal TEXT NOT NULL DEFAULT '',
    rg                  TEXT NOT NULL DEFAULT '',
    estado_civil        TEXT NOT NULL DEFAULT '',
    sexo                TEXT NOT NULL DEFAULT '',
    data_nascimento     TEXT NOT NULL DEFAULT '',
    nacionalidade       TEXT NOT NULL DEFAULT '',
    naturalidade        TEXT NOT NULL DEFAULT '',
    endereco            TEXT NOT NULL DEFAULT '',
    numero              TEXT NOT NULL DEFAULT '',
    complemento         TEXT NOT NULL DEFAULT '',
    cep                 TEXT NOT NULL DEFAULT '',
    uf                  TEXT NOT NULL DEFAULT '',
    cidade              TEXT NOT NULL DEFAULT '',
    bairro              TEXT NOT NULL DEFAULT '',
    email1              TEXT NOT NULL DEFAULT '',
    email2              TEXT NOT NULL DEFAULT '',
    telefone1           TEXT NOT NULL DEFAULT '',
    telefone2           TEXT NOT NULL DEFAULT '',
    site                TEXT NOT NULL DEFAULT '',
    contato             TEXT NOT NULL DEFAULT '',
    contato_email       TEXT NOT NULL DEFAULT '',
    contato_telefone    TEXT NOT NULL DEFAULT '',
    representante_id    INTEGER REFERENCES representantes(id) ON DELETE SET NULL
);
CREATE TABLE IF NOT EXISTS despesas (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    nome            TEXT NOT NULL,
    fornecedor      TEXT NOT NULL DEFAULT '',
    forma           INTEGER NOT NULL DEFAULT 0,
    metodo_coleta   INTEGER NOT NULL DEFAULT 0,
    url_portal      TEXT NOT NULL DEFAULT '',
    identificador   TEXT NOT NULL DEFAULT '',
    documento       TEXT NOT NULL DEFAULT '',
    login           TEXT NOT NULL DEFAULT '',
    senha           TEXT NOT NULL DEFAULT '',
    dia_vencimento  INTEGER NOT NULL DEFAULT 0,
    padrao_arquivo  TEXT NOT NULL DEFAULT '',
    email_remetente TEXT NOT NULL DEFAULT '',
    email_assunto   TEXT NOT NULL DEFAULT '',
    config_http     TEXT NOT NULL DEFAULT '',
    observacoes     TEXT NOT NULL DEFAULT '',
    ativo           INTEGER NOT NULL DEFAULT 1,
    ordem           INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS despesas_lancamentos (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    despesa_id      INTEGER NOT NULL REFERENCES despesas(id) ON DELETE CASCADE,
    competencia     TEXT NOT NULL DEFAULT '',
    vencimento      TEXT NOT NULL,
    valor           TEXT NOT NULL DEFAULT '0',
    linha_digitavel TEXT NOT NULL DEFAULT '',
    situacao        INTEGER NOT NULL DEFAULT 0,
    caminho_arquivo TEXT NOT NULL DEFAULT '',
    origem          INTEGER NOT NULL DEFAULT 0,
    coletado_em     TEXT NOT NULL DEFAULT '',
    chave_origem    TEXT NOT NULL DEFAULT ''
);
CREATE UNIQUE INDEX IF NOT EXISTS ix_despesas_lancamentos_chave
    ON despesas_lancamentos(despesa_id, chave_origem);
CREATE TABLE IF NOT EXISTS comissoes (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    nota_fiscal    TEXT NOT NULL DEFAULT '',
    numero_boleto  TEXT NOT NULL DEFAULT '',
    cliente        TEXT NOT NULL DEFAULT '',
    ref_pedido     TEXT NOT NULL DEFAULT '',
    valor_nf       TEXT NOT NULL DEFAULT '0',
    vencimento     TEXT NOT NULL,
    parcela        TEXT NOT NULL DEFAULT '',
    valor_parcela  TEXT NOT NULL DEFAULT '0',
    percentual     TEXT NOT NULL DEFAULT '10',
    paga           INTEGER NOT NULL DEFAULT 0,
    data_pagamento TEXT NOT NULL DEFAULT ''
);
";

/// Banco em memória já preparado, para os testes de todos os módulos.
#[cfg(test)]
pub fn banco_de_teste() -> Connection {
    let mut con = Connection::open_in_memory().unwrap();
    ligar(&con).unwrap();
    preparar(&mut con).unwrap();
    con
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn preparar_e_idempotente_e_aditivo() {
        let mut con = banco_de_teste();
        con.execute("INSERT INTO boletos (nome, valor, validade) VALUES ('A', '1.00', '2026-01-01')", []).unwrap();
        preparar(&mut con).unwrap();
        let (n, excluido): (i64, String) =
            con.query_row("SELECT COUNT(*), MAX(excluido_em) FROM boletos", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((n, excluido.as_str()), (1, ""));
        for t in lixeira::TABELAS {
            assert!(coluna_existe(&con, t.nome, "excluido_em").unwrap(), "{}", t.nome);
        }
    }

    #[test]
    fn banco_antigo_ganha_colunas_e_migra_cpf_cnpj() {
        let mut con = Connection::open_in_memory().unwrap();
        con.execute_batch(
            "CREATE TABLE clientes (id INTEGER PRIMARY KEY AUTOINCREMENT, codigo TEXT NOT NULL UNIQUE,
                 razao_social TEXT NOT NULL, cpf_cnpj TEXT NOT NULL DEFAULT '');
             INSERT INTO clientes (codigo, razao_social, cpf_cnpj) VALUES ('1', 'A', '123.456.789-09'), ('2', 'B', '12345678000190');",
        )
        .unwrap();
        preparar(&mut con).unwrap();
        let tipos: Vec<(String, String, i64)> = con
            .prepare("SELECT cpf, cnpj, tipo_cliente FROM clientes ORDER BY id").unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
            .collect::<Result<_, _>>().unwrap();
        assert_eq!(tipos, vec![("123.456.789-09".into(), "".into(), 0), ("".into(), "12345678000190".into(), 1)]);
    }

    #[test]
    fn dados_anteriores_so_com_a_escolha_da_pessoa() {
        let pasta = std::env::temp_dir().join(format!("ld7-abertura-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(pasta.join("appdata")).unwrap();
        let banco = pasta.join("programa").join("dados.db");
        std::fs::create_dir_all(banco.parent().unwrap()).unwrap();
        let antigo = pasta.join("appdata").join("dados.db");
        let agora = chrono::Local::now().naive_local();
        let trazidos = |c: &Connection| config::obter(c, "ld7_dados_trazidos_em");

        // Sem nenhum dos dois: cria o banco vazio sem perguntar.
        let r = abrir_em(&banco, Some(antigo.clone()), None, agora).unwrap();
        assert!(r.perguntar.is_none() && banco.exists());
        std::fs::remove_file(&banco).unwrap();

        {
            let mut con = Connection::open(&antigo).unwrap();
            preparar(&mut con).unwrap();
            con.execute("INSERT INTO despesas (nome) VALUES ('Luz')", []).unwrap();
        }
        // Só o antigo: pergunta e não cria nada.
        let r = abrir_em(&banco, Some(antigo.clone()), None, agora).unwrap();
        let p = r.perguntar.expect("deveria perguntar");
        assert_eq!((p.pasta, p.alterado_em.len()), (banco.parent().unwrap().display().to_string(), 10));
        assert!(!banco.exists());

        // 'Começar do zero': banco vazio, o antigo fica como está.
        abrir_em(&banco, Some(antigo.clone()), Some(false), agora).unwrap();
        let con = Connection::open(&banco).unwrap();
        assert_eq!(con.query_row("SELECT COUNT(*) FROM despesas", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(trazidos(&con), "");
        drop(con);

        // Com os dois: usa o banco da pasta, sem perguntar e sem copiar.
        let r = abrir_em(&banco, Some(antigo.clone()), None, agora).unwrap();
        assert!(r.perguntar.is_none());
        std::fs::remove_file(&banco).unwrap();

        // 'Usar dados anteriores': copia, marca o aviso 'Dados trazidos' e o original continua lá.
        abrir_em(&banco, Some(antigo.clone()), Some(true), agora).unwrap();
        let con = Connection::open(&banco).unwrap();
        assert_eq!(con.query_row("SELECT COUNT(*) FROM despesas", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(trazidos(&con), crate::comum::datas::iso(agora.date()));
        drop(con);
        assert!(antigo.exists());

        // O antigo sumiu depois da pergunta: 'Usar dados anteriores' não vira banco vazio.
        std::fs::remove_file(&banco).unwrap();
        assert!(abrir_em(&banco, Some(pasta.join("sumiu.db")), Some(true), agora).is_err());
        assert!(!banco.exists());

        // Sem %AppData% (variável ausente): abre direto.
        assert!(abrir_em(&banco, None, None, agora).unwrap().perguntar.is_none());
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Roda a preparação numa CÓPIA de um banco real e roda de novo (idempotência):
    /// `LD7_TESTE_BANCO=C:/temp/copia.db cargo test -- --ignored preparar_copia`.
    /// Nunca aponte para o banco em uso.
    #[test]
    #[ignore]
    fn preparar_copia_de_banco_real() {
        let caminho = std::env::var("LD7_TESTE_BANCO").expect("defina LD7_TESTE_BANCO com o caminho de uma cópia");
        for _ in 0..2 {
            let mut con = Connection::open(&caminho).unwrap();
            preparar(&mut con).unwrap();
        }
        let con = Connection::open(&caminho).unwrap();
        for t in lixeira::TABELAS {
            assert!(coluna_existe(&con, t.nome, "excluido_em").unwrap(), "{} sem excluido_em", t.nome);
        }
        let inicio = crate::inicio::calcular(&con, crate::comum::datas::hoje());
        assert!(inicio.falhas.is_empty(), "{:?}", inicio.falhas);
    }
}
