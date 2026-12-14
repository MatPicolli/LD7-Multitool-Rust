//! Nota fiscal (DANFE) do boleto: número lido do PDF e ligação pelo número (LeitorNfePdf.cs e
//! VinculadorNfe.cs). Regras 16 a 19 de 6.2.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::SystemTime,
};

use regex::Regex;
use rusqlite::Connection;
use serde::Serialize;

use crate::comum::pdf_texto;

/// "Nº", "N°", "N.º", "No" e o número, com pontos de milhar ou de 3 a 12 dígitos (regra 16).
static NUMERO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)N[º°o.\s]{1,3}\s*(\d{1,3}(?:\.\d{3})+|\d{3,12})").unwrap());

/// Número normalizado no texto da primeira página do DANFE.
pub fn numero_no_texto(texto: &str) -> Option<String> {
    NUMERO.captures(texto).map(|c| normalizar(&c[1])).filter(|n| !n.is_empty())
}

/// Regra 17: tira os pontos, pega o PRIMEIRO grupo de dígitos ('9028/001' → '9028') e tira os zeros
/// à esquerda. '000.009.028', '9028' e '9.028' dão '9028'.
pub fn normalizar(numero: &str) -> String {
    let sem_pontos = numero.replace('.', "");
    let grupo: String = sem_pontos.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    grupo.trim_start_matches('0').to_string()
}

/// Ler PDF é lento e a pasta das notas é relida a cada abertura do módulo: guarda o número de cada
/// arquivo enquanto a data de modificação não muda.
type Lidos = HashMap<PathBuf, (SystemTime, Option<String>)>;
static LIDOS: LazyLock<Mutex<Lidos>> = LazyLock::new(Default::default);

fn numero_do_arquivo(caminho: &Path, modificado: SystemTime) -> Option<String> {
    if let Some((_, n)) = LIDOS.lock().unwrap().get(caminho).filter(|(m, _)| *m == modificado) {
        return n.clone();
    }
    // Erro de leitura = PDF sem número (como o catch do C#).
    let n = pdf_texto::paginas(caminho).ok().and_then(|p| p.first().and_then(|t| numero_no_texto(t)));
    LIDOS.lock().unwrap().insert(caminho.to_path_buf(), (modificado, n.clone()));
    n
}

/// PDFs do nível principal de uma pasta (sem maiúsculas na extensão, como o *.pdf do Windows).
pub fn pdfs_da_pasta(pasta: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(pasta)
        .map(|l| {
            l.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
                .collect()
        })
        .unwrap_or_default()
}

/// Número → caminho. Regra 18: com números repetidos vale o PDF criado por último; só a pasta principal.
pub fn indexar(pasta: &str) -> HashMap<String, String> {
    let mut indice = HashMap::new();
    if pasta.trim().is_empty() {
        return indice;
    }
    let mut arquivos: Vec<(SystemTime, SystemTime, PathBuf)> = pdfs_da_pasta(Path::new(pasta))
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            Some((m.created().unwrap_or(SystemTime::UNIX_EPOCH), m.modified().unwrap_or(SystemTime::UNIX_EPOCH), p))
        })
        .collect();
    arquivos.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, modificado, p) in arquivos {
        if let Some(n) = numero_do_arquivo(&p, modificado) {
            indice.entry(n).or_insert_with(|| p.display().to_string());
        }
    }
    indice
}

/// Caminho da nota com este número, se houver (o mesmo índice da regra 18).
pub fn achar(indice: &HashMap<String, String>, numero: &str) -> Option<String> {
    let n = normalizar(numero);
    if n.is_empty() { None } else { indice.get(&n).cloned() }
}

#[derive(Serialize, Debug, PartialEq, Default)]
pub struct Procura {
    pub ligados: i64,
    pub sem_numero: i64,
    pub sem_nota_na_pasta: i64,
    /// Os que continuam sem nota (para 'Ver quais').
    pub ids_sem_nota: Vec<i64>,
    pub pasta_configurada: bool,
}

/// 'Procurar notas' e a ligação automática (regra 19): só boletos SEM nota e COM número; nunca
/// troca uma ligação existente nem a escolha manual ('Tirar' também é escolha: `nfe_manual`).
pub fn procurar(con: &Connection, pasta: &str) -> Result<Procura, String> {
    let mut r = Procura { pasta_configurada: !pasta.trim().is_empty(), ..Default::default() };
    let mut st = con
        .prepare("SELECT id, nfe_referente FROM boletos WHERE excluido_em = '' AND caminho_nfe = '' AND nfe_manual = 0 ORDER BY validade, nome")
        .map_err(|e| e.to_string())?;
    let sem: Vec<(i64, String)> = st.query_map([], |l| Ok((l.get(0)?, l.get(1)?))).and_then(Iterator::collect).map_err(|e| e.to_string())?;
    let com_numero = sem.iter().any(|(_, n)| !normalizar(n).is_empty());
    // Sem candidato não vale ler a pasta inteira.
    let indice = if com_numero { indexar(pasta) } else { HashMap::new() };
    for (id, numero) in sem {
        if normalizar(&numero).is_empty() {
            r.sem_numero += 1;
            r.ids_sem_nota.push(id);
        } else if let Some(c) = achar(&indice, &numero) {
            con.execute("UPDATE boletos SET caminho_nfe = ?1 WHERE id = ?2", rusqlite::params![c, id]).map_err(|e| e.to_string())?;
            r.ligados += 1;
        } else {
            r.sem_nota_na_pasta += 1;
            r.ids_sem_nota.push(id);
        }
    }
    Ok(r)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::comum::pdf::{Estilo, Orientacao, Pdf};

    fn danfe(caminho: &Path, texto: &str) {
        let pdf = Pdf::novo("DANFE", Orientacao::Retrato).unwrap();
        pdf.texto(texto, 40.0, 40.0, 12.0, Estilo::Normal);
        pdf.salvar(caminho).unwrap();
    }

    #[test]
    fn regra_16_numero_no_topo_do_danfe() {
        assert_eq!(numero_no_texto("DANFE Nº 000.009.028 SÉRIE 1").as_deref(), Some("9028"));
        assert_eq!(numero_no_texto("N° 9028").as_deref(), Some("9028"));
        assert_eq!(numero_no_texto("N.º 12.345").as_deref(), Some("12345"));
        assert_eq!(numero_no_texto("no 004512 folha 1").as_deref(), Some("4512"));
        assert_eq!(numero_no_texto("Nº 12 só dois dígitos"), None);
        assert_eq!(numero_no_texto("sem número"), None);
    }

    #[test]
    fn regra_17_comparacao_do_numero() {
        for n in ["000.009.028", "9028", "9.028", "9028/001", "NF 9028-1"] {
            assert_eq!(normalizar(n), "9028", "{n}");
        }
        assert_eq!(normalizar("000"), "");
        assert_eq!(normalizar("abc"), "");
    }

    #[test]
    fn regras_18_e_19_ligacao_pela_pasta() {
        let pasta = std::env::temp_dir().join(format!("ld7-boletos-nfe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(pasta.join("sub")).unwrap();
        danfe(&pasta.join("antiga 9028.pdf"), "DANFE Nº 000.009.028");
        std::thread::sleep(std::time::Duration::from_millis(30));
        danfe(&pasta.join("nova 9028.PDF"), "DANFE Nº 9.028");
        danfe(&pasta.join("outra.pdf"), "DANFE Nº 777");
        danfe(&pasta.join("sub").join("dentro.pdf"), "DANFE Nº 555");
        std::fs::write(pasta.join("estragado.pdf"), b"nao e pdf").unwrap();

        let indice = indexar(&pasta.display().to_string());
        // Regra 18: vale a criada por último; subpasta não entra.
        assert_eq!(achar(&indice, "9028/001").unwrap(), pasta.join("nova 9028.PDF").display().to_string());
        assert!(achar(&indice, "555").is_none());

        let con = crate::db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, nfe_referente, caminho_nfe) VALUES
                ('ja ligado', '1', '2026-01-01', '777', 'C:\\outra nota.pdf'),
                ('sem nota', '1', '2026-01-02', '777', ''),
                ('sem numero', '1', '2026-01-03', '', ''),
                ('nao achada', '1', '2026-01-04', '123', '');
             INSERT INTO boletos (nome, valor, validade, nfe_referente, nfe_manual) VALUES ('tirada a mao', '1', '2026-01-05', '777', 1);
             INSERT INTO boletos (nome, valor, validade, nfe_referente, excluido_em) VALUES ('lixeira', '1', '2026-01-06', '777', 'x');",
        )
        .unwrap();
        let r = procurar(&con, &pasta.display().to_string()).unwrap();
        assert_eq!((r.ligados, r.sem_numero, r.sem_nota_na_pasta, r.ids_sem_nota.len()), (1, 1, 1, 2));
        let caminho = |nome: &str| con.query_row("SELECT caminho_nfe FROM boletos WHERE nome = ?1", [nome], |l| l.get::<_, String>(0)).unwrap();
        assert_eq!(caminho("ja ligado"), "C:\\outra nota.pdf"); // nunca sobrescreve
        assert_eq!(caminho("sem nota"), pasta.join("outra.pdf").display().to_string());
        assert_eq!(caminho("tirada a mao"), "");
        assert_eq!(caminho("lixeira"), "");
        // Pasta não configurada: nada ligado, sem erro.
        assert_eq!(procurar(&con, "").unwrap().ligados, 0);
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
