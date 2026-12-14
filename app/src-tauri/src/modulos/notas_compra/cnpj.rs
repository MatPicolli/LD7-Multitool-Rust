//! Fornecedor pelo CNPJ: ao guardar uma nota, o programa aprende a pasta do CNPJ do emitente; quando o
//! mesmo CNPJ aparece de novo, sugere a pasta. Só sugere: nada é guardado sem 'Guardar nota'.
//!
//! O CNPJ vem da chave de acesso (44 dígitos, com dígito verificador). Sem chave legível, vale um CNPJ
//! válido da página que já foi aprendido e não é da loja (visto como "não emitente" em 2 ou mais notas).

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{Connection, params};
use serde::Serialize;

use super::ocr::{Palavra, numeros};

#[derive(Clone, Debug, PartialEq)]
pub struct Chave {
    pub chave: String,
    /// CNPJ do emitente (posições 7 a 20), só dígitos.
    pub emitente: String,
    pub aamm: String,
    pub modelo: String,
    pub serie: u32,
    pub numero: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotaLida {
    pub chave: Option<Chave>,
    /// CNPJs válidos da página, de cima para baixo, sem repetir e sem o emitente da chave.
    pub cnpjs: Vec<String>,
}

/// Módulo 11 com pesos 2 a 9 da direita para a esquerda: o mesmo da chave da NF-e e do CNPJ.
fn dv11(digitos: &str) -> u8 {
    let soma: u32 = digitos.bytes().rev().zip((2..=9).cycle()).map(|(c, p)| u32::from(c - b'0') * p).sum();
    match soma % 11 {
        0 | 1 => b'0',
        r => b'0' + (11 - r) as u8,
    }
}

pub fn cnpj_valido(d: &str) -> bool {
    let b = d.as_bytes();
    b.len() == 14 && b.iter().all(u8::is_ascii_digit) && b.iter().any(|&c| c != b[0]) && dv11(&d[..12]) == b[12] && dv11(&d[..13]) == b[13]
}

const UFS: [&str; 27] = ["11", "12", "13", "14", "15", "16", "17", "21", "22", "23", "24", "25", "26", "27", "28", "29", "31", "32", "33", "35", "41", "42", "43", "50", "51", "52", "53"];

/// Chave de 44 dígitos com DV certo, UF e mês possíveis, modelo 55/65 e CNPJ válido (CPF fica de fora).
pub fn ler_chave(k: &str) -> Option<Chave> {
    let mes: u32 = k.get(4..6)?.parse().ok()?;
    let ok = k.len() == 44
        && dv11(&k[..43]) == k.as_bytes()[43]
        && UFS.contains(&&k[..2])
        && (1..=12).contains(&mes)
        && matches!(&k[20..22], "55" | "65")
        && cnpj_valido(&k[6..20]);
    ok.then(|| Chave {
        chave: k.into(),
        emitente: k[6..20].into(),
        aamm: k[2..6].into(),
        modelo: k[20..22].into(),
        serie: k[22..25].parse().unwrap_or(0),
        numero: k[25..34].parse().unwrap_or(0),
    })
}

/// 00.000.000/0000-00 ou 14 dígitos seguidos; o OCR às vezes troca o separador por espaço, vírgula, ' ou _.
static CNPJ: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{2}[.,'_ ]?\d{3}[.,'_ ]?\d{3}[/'_ ]?\d{4}[-_ ]?\d{2}").unwrap());
/// Separadores que o OCR põe no meio dos números.
const SEPARADORES: &str = ".-/,'_";

/// Chave de acesso e CNPJs nas linhas do OCR.
pub fn ler(linhas: &[Vec<Palavra>]) -> NotaLida {
    let mut achados: Vec<(f32, String)> = Vec::new();
    for linha in linhas {
        let frase = numeros(&linha.iter().map(|p| p.texto.as_str()).collect::<Vec<_>>().join(" "));
        let y = linha.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        for m in CNPJ.find_iter(&frase) {
            let digito = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            if digito(frase[..m.start()].chars().next_back()) || digito(frase[m.end()..].chars().next()) {
                continue;
            }
            let d: String = m.as_str().chars().filter(char::is_ascii_digit).collect();
            if cnpj_valido(&d) {
                achados.push((y, d));
            }
        }
    }
    achados.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut todos: Vec<String> = Vec::new();
    for (_, d) in achados {
        if !todos.contains(&d) {
            todos.push(d);
        }
    }
    // Dígitos seguidos de cada linha: palavras só de números e separadores emendam (chave partida em grupos).
    let corridas: Vec<Vec<String>> = linhas
        .iter()
        .map(|linha| {
            let mut v = vec![String::new()];
            for p in linha {
                // Nas digitalizações o OCR troca 5 por S e 8 por B dentro dos grupos da chave; só em palavras
                // que já são quase só números (o DV e o CNPJ na página conferem o resultado).
                let t = numeros(&p.texto);
                let t = if t.chars().filter(char::is_ascii_digit).count() >= 2 {
                    t.chars().map(|c| match c { 'S' | 's' => '5', 'B' => '8', 'Z' => '2', c => c }).collect()
                } else {
                    t
                };
                if t.chars().any(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || SEPARADORES.contains(c)) {
                    v.last_mut().unwrap().extend(t.chars().filter(char::is_ascii_digit));
                } else if !v.last().unwrap().is_empty() {
                    v.push(String::new());
                }
            }
            v.retain(|s| !s.is_empty());
            v
        })
        .collect();
    // A chave também pode quebrar de uma linha para a seguinte.
    let emendas = corridas.windows(2).filter_map(|w| Some(format!("{}{}", w[0].last()?, w[1].first()?)));
    let trechos: Vec<String> = corridas.iter().flatten().cloned().chain(emendas).collect();
    let janelas = || trechos.iter().flat_map(|s| (0..=s.len().saturating_sub(44)).filter_map(move |i| s.get(i..i + 44)));
    let chave = janelas().find_map(ler_chave).or_else(|| {
        // Um dígito lido errado: só vale a correção única cujo CNPJ também está escrito na página (sem
        // isso, num quadro de produtos cheio de números, uma "chave" corrigida pode sair do nada). Erro no
        // número ou no código fica ambíguo e cai fora (não inventa chave).
        let mut corrigidas: Vec<Chave> = Vec::new();
        // Um dígito que o OCR engoliu: 43 dígitos e o que falta em cada posição, com a mesma conferência.
        let curtas = trechos.iter().flat_map(|s| (0..=s.len().saturating_sub(43)).filter_map(move |i| s.get(i..i + 43)));
        for j in curtas.filter(|j| j.len() == 43) {
            for i in 0..=43 {
                for d in '0'..='9' {
                    let k = format!("{}{d}{}", &j[..i], &j[i..]);
                    if let Some(c) = ler_chave(&k).filter(|c| !corrigidas.contains(c)) {
                        corrigidas.push(c);
                    }
                }
            }
        }
        for j in janelas() {
            for i in 0..44 {
                for d in (b'0'..=b'9').filter(|&d| d != j.as_bytes()[i]) {
                    let mut k = j.as_bytes().to_vec();
                    k[i] = d;
                    if let Some(c) = String::from_utf8(k).ok().as_deref().and_then(ler_chave).filter(|c| !corrigidas.contains(c)) {
                        corrigidas.push(c);
                    }
                }
            }
        }
        corrigidas.retain(|c| todos.contains(&c.emitente));
        (corrigidas.len() == 1).then(|| corrigidas.remove(0))
    });

    let cnpjs = todos.into_iter().filter(|d| chave.as_ref().is_none_or(|c| &c.emitente != d)).collect();
    NotaLida { chave, cnpjs }
}

/// Uma linha por nota guardada: o emitente com a pasta e, quando a chave foi lida, os outros CNPJs da
/// página (emitente = 0). `nota` é onde a 1ª página ficou, para o 'Desfazer' tirar o que aprendeu.
pub fn migrar(con: &Connection) -> Result<(), String> {
    con.execute_batch(
        "CREATE TABLE IF NOT EXISTS notas_compra_cnpj (
            id          INTEGER PRIMARY KEY,
            cnpj        TEXT NOT NULL,
            pasta       TEXT NOT NULL DEFAULT '',
            emitente    INTEGER NOT NULL DEFAULT 1,
            nota        TEXT NOT NULL,
            guardado_em TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS ix_notas_compra_cnpj ON notas_compra_cnpj(cnpj);
        CREATE INDEX IF NOT EXISTS ix_notas_compra_cnpj_nota ON notas_compra_cnpj(nota);",
    )
    .map_err(|e| e.to_string())
}

fn contar(con: &Connection, sql: &str, cnpj: &str) -> Result<i64, String> {
    con.query_row(sql, [cnpj], |r| r.get(0)).map_err(|e| e.to_string())
}

/// O emitente: o da chave; sem chave, o primeiro CNPJ (de cima para baixo) já aprendido e que não é da loja.
fn emitente(con: &Connection, nota: &NotaLida) -> Result<Option<String>, String> {
    if let Some(c) = &nota.chave {
        return Ok(Some(c.emitente.clone()));
    }
    for c in &nota.cnpjs {
        let loja = contar(con, "SELECT COUNT(DISTINCT nota) FROM notas_compra_cnpj WHERE cnpj = ?1 AND emitente = 0", c)? >= 2;
        if !loja && contar(con, "SELECT COUNT(*) FROM notas_compra_cnpj WHERE cnpj = ?1 AND emitente = 1", c)? > 0 {
            return Ok(Some(c.clone()));
        }
    }
    Ok(None)
}

/// Depois de 'Guardar nota'. Pasta diferente da de antes vira a mais recente (correção).
pub fn aprender(con: &Connection, nota: &NotaLida, pasta: &str, guardada: &str) -> Result<(), String> {
    let Some(cnpj) = emitente(con, nota)? else { return Ok(()) };
    let agora = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let sql = "INSERT INTO notas_compra_cnpj (cnpj, pasta, emitente, nota, guardado_em) VALUES (?1, ?2, ?3, ?4, ?5)";
    tx.execute(sql, params![cnpj, pasta, 1, guardada, agora]).map_err(|e| e.to_string())?;
    if nota.chave.is_some() {
        for outro in &nota.cnpjs {
            tx.execute(sql, params![outro, "", 0, guardada, agora]).map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

/// 'Desfazer' do guardar: tira o que foi aprendido com estas notas.
pub fn esquecer(con: &Connection, guardadas: &[String]) -> Result<(), String> {
    for g in guardadas {
        con.execute("DELETE FROM notas_compra_cnpj WHERE nota = ?1", [g]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Sugestao {
    pub cnpj: String,
    /// A pasta mais recente deste CNPJ (grafia de hoje no disco).
    pub pasta: String,
    /// Notas já guardadas nela com este CNPJ.
    pub notas: i64,
    /// Outras pastas em que este CNPJ já foi guardado, da mais recente para a mais antiga.
    pub outras: Vec<String>,
}

/// Pastas aprendidas para o emitente que ainda existem (`existentes`).
pub fn sugerir(con: &Connection, nota: &NotaLida, existentes: &[String]) -> Result<Option<Sugestao>, String> {
    let Some(cnpj) = emitente(con, nota)? else { return Ok(None) };
    let mut st = con
        .prepare("SELECT pasta, COUNT(*) FROM notas_compra_cnpj WHERE cnpj = ?1 AND emitente = 1 GROUP BY pasta ORDER BY MAX(id) DESC")
        .map_err(|e| e.to_string())?;
    let pastas: Vec<(String, i64)> = st
        .query_map([&cnpj], |r| Ok((r.get(0)?, r.get(1)?)))
        .and_then(|linhas| linhas.collect())
        .map_err(|e| e.to_string())?;
    let mut vivas = pastas.into_iter().filter_map(|(p, n)| existentes.iter().find(|e| e.to_lowercase() == p.to_lowercase()).map(|e| (e.clone(), n)));
    let Some((pasta, notas)) = vivas.next() else { return Ok(None) };
    let mut outras: Vec<String> = Vec::new();
    for (p, _) in vivas {
        if p != pasta && !outras.contains(&p) {
            outras.push(p);
        }
    }
    Ok(Some(Sugestao { cnpj, pasta, notas, outras }))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::db;

    // CNPJs e chave inventados (dígitos verificadores certos), nunca de empresas de verdade.
    const CHAVE: &str = "35251111222333000181550010000043211876543213";
    const EMITENTE: &str = "11222333000181";
    const LOJA: &str = "99888777000100";
    const OUTRO: &str = "44555666000181";

    fn linha(y: f32, palavras: &[&str]) -> Vec<Palavra> {
        palavras.iter().enumerate().map(|(i, t)| Palavra { texto: (*t).into(), x: i as f32 * 50.0, y, w: 40.0, h: 10.0 }).collect()
    }

    #[test]
    fn digito_da_chave_e_do_cnpj() {
        let c = ler_chave(CHAVE).unwrap();
        assert_eq!((c.emitente.as_str(), c.aamm.as_str(), c.modelo.as_str(), c.serie, c.numero), (EMITENTE, "2511", "55", 1, 4321));
        // Um dígito trocado: a chave não vale.
        let mut errada = CHAVE.to_string();
        errada.replace_range(30..31, "9");
        assert!(ler_chave(&errada).is_none());
        assert!(ler_chave(&CHAVE[..43]).is_none());
        assert!(cnpj_valido(EMITENTE) && cnpj_valido(LOJA));
        assert!(!cnpj_valido("11222333000182"));
        assert!(!cnpj_valido("00000000000000"));
    }

    #[test]
    fn chave_partida_com_confusoes_do_ocr() {
        // Em grupos de 4, com O no lugar de 0 e l no lugar de 1, quebrada em duas linhas.
        let l = vec![
            linha(10.0, &["CHAVE", "DE", "ACESSO"]),
            linha(20.0, &["3525", "1l11", "2223", "33OO", "0181", "5500"]),
            linha(30.0, &["1000.0043-2118/7654", "3213"]),
            linha(40.0, &["CNPJ:", "11.222.333/0001-81", "DESTINATÁRIO", "99.888.777/0001-00"]),
        ];
        let n = ler(&l);
        assert_eq!(n.chave.unwrap().numero, 4321);
        assert_eq!(n.cnpjs, [LOJA], "o emitente sai da lista de outros CNPJs");

        // Um dígito errado no CNPJ da chave (3 lido como 6), com vírgula e ' no meio: corrige se o CNPJ
        // está escrito na página; sem ele, não arrisca.
        let errada_cnpj = || linha(9.0, &["35", "2511", "11222,'363", "000181-55-001", "000004321", "1876", "54321-3"]);
        assert_eq!(ler(&[errada_cnpj()]).chave, None);
        let n = ler(&[linha(0.0, &["CNPJ", "11.222.333/0001-81"]), errada_cnpj()]);
        assert_eq!(n.chave.map(|c| c.emitente), Some(EMITENTE.into()));
        // Um dígito errado no número da nota: várias correções possíveis, não inventa.
        let mut errada = CHAVE.to_string();
        errada.replace_range(30..31, "9");
        assert_eq!(ler(&[linha(0.0, &[&errada])]).chave, None);
        // Erro no CNPJ com mais de uma correção possível: desempata o CNPJ escrito na página.
        let ambigua = "35251101222333000181550010000043211876543213";
        assert_eq!(ler(&[linha(0.0, &[ambigua])]).chave, None);
        let n = ler(&[linha(0.0, &["CNPJ", "11.222.333/0001-81"]), linha(9.0, &[ambigua])]);
        assert_eq!((n.chave.map(|c| c.emitente), n.cnpjs.len()), (Some(EMITENTE.into()), 0));
    }

    #[test]
    fn digitalizacao_com_letra_e_digito_perdido() {
        // Como nas fotos reais: 5 lido como S dentro de um grupo da chave.
        let n = ler(&[linha(0.0, &["3525", "1111", "2223", "33OO", "0181", "SS00", "1000", "0043", "2118", "7654", "3213"])]);
        assert_eq!(n.chave.map(|c| c.numero), Some(4321));
        // Um dígito engolido (43 dígitos): recupera só com o CNPJ escrito na página.
        let curta = format!("{}{}", &CHAVE[..20], &CHAVE[21..]);
        assert_eq!(ler(&[linha(0.0, &[&curta])]).chave, None);
        let n = ler(&[linha(0.0, &["CNPJ", "11.222.333/0001-81"]), linha(9.0, &[&curta])]);
        assert_eq!(n.chave.map(|c| c.chave), Some(CHAVE.into()));
        // S solto numa palavra que não é número continua letra.
        assert_eq!(ler(&[linha(0.0, &["DAS", "S"])]), NotaLida::default());
    }

    #[test]
    fn cnpjs_sem_chave_de_cima_para_baixo() {
        // Também com o separador lido como espaço ou _.
        let l = vec![linha(90.0, &["CNPJ", "99888777000100"]), linha(5.0, &["11.222", "333/0001-81", "e", "11222333000182"]), linha(50.0, &["11_222333/0001-81"])];
        assert_eq!(ler(&l), NotaLida { chave: None, cnpjs: vec![EMITENTE.into(), LOJA.into()] });
    }

    fn pastas(con: &Connection, nota: &NotaLida, existentes: &[&str]) -> Option<(String, i64, Vec<String>)> {
        let e: Vec<String> = existentes.iter().map(|s| s.to_string()).collect();
        sugerir(con, nota, &e).unwrap().map(|s| (s.pasta, s.notas, s.outras))
    }

    #[test]
    fn aprende_sugere_corrige_e_desfaz() {
        let con = db::banco_de_teste();
        migrar(&con).unwrap();
        let com_chave = NotaLida { chave: ler_chave(CHAVE), cnpjs: vec![LOJA.into()] };
        let todas = ["IMPRIMAX", "IMPRIMAX FILIAL"];
        assert_eq!(pastas(&con, &com_chave, &todas), None, "nada aprendido ainda");

        aprender(&con, &com_chave, "IMPRIMAX", "n1").unwrap();
        aprender(&con, &com_chave, "IMPRIMAX", "n2").unwrap();
        assert_eq!(pastas(&con, &com_chave, &todas), Some(("IMPRIMAX".into(), 2, vec![])));
        // Grafia de hoje no disco.
        assert_eq!(pastas(&con, &com_chave, &["imprimax"]).unwrap().0, "imprimax");

        // Guardou em outra pasta: correção, a mais recente vence e a antiga vira 'Usar ...'.
        aprender(&con, &com_chave, "IMPRIMAX FILIAL", "n3").unwrap();
        assert_eq!(pastas(&con, &com_chave, &todas), Some(("IMPRIMAX FILIAL".into(), 1, vec!["IMPRIMAX".into()])));
        // Pasta que não existe mais não é sugerida.
        assert_eq!(pastas(&con, &com_chave, &["IMPRIMAX"]), Some(("IMPRIMAX".into(), 2, vec![])));
        assert_eq!(pastas(&con, &com_chave, &["OUTRA"]), None);

        // Desfazer a última nota tira o que ela ensinou.
        esquecer(&con, &["n3".into()]).unwrap();
        assert_eq!(pastas(&con, &com_chave, &todas), Some(("IMPRIMAX".into(), 2, vec![])));
    }

    #[test]
    fn sem_chave_ignora_o_cnpj_da_loja() {
        let con = db::banco_de_teste();
        migrar(&con).unwrap();
        let chave_outro = |cnpjs: &[&str]| NotaLida { chave: ler_chave(CHAVE), cnpjs: cnpjs.iter().map(|s| s.to_string()).collect() };
        aprender(&con, &chave_outro(&[LOJA]), "IMPRIMAX", "n1").unwrap();
        // A loja também já foi "emitente" por engano numa pasta: com 2 notas como não emitente, deixa de valer.
        let so_loja = NotaLida { chave: None, cnpjs: vec![LOJA.into()] };
        let e = ["IMPRIMAX", "LOJA"].map(String::from);
        con.execute("INSERT INTO notas_compra_cnpj (cnpj, pasta, emitente, nota, guardado_em) VALUES (?1, 'LOJA', 1, 'x', '')", [LOJA]).unwrap();
        assert_eq!(sugerir(&con, &so_loja, &e).unwrap().unwrap().pasta, "LOJA", "vista como não emitente em 1 nota só");
        aprender(&con, &chave_outro(&[LOJA]), "IMPRIMAX", "n2").unwrap();
        assert_eq!(sugerir(&con, &so_loja, &e).unwrap(), None);

        // A loja no topo, o fornecedor embaixo: sugere o fornecedor.
        let sem_chave = NotaLida { chave: None, cnpjs: vec![LOJA.into(), EMITENTE.into(), OUTRO.into()] };
        assert_eq!(sugerir(&con, &sem_chave, &e).unwrap().unwrap().cnpj, EMITENTE);
        // Dois aprendidos em pastas diferentes: vale o de cima.
        aprender(&con, &NotaLida { chave: None, cnpjs: vec![OUTRO.into()] }, "OUTRO", "n3").unwrap();
        assert_eq!(contar(&con, "SELECT COUNT(*) FROM notas_compra_cnpj WHERE cnpj = ?1", OUTRO).unwrap(), 0, "sem chave e sem aprendizado, não aprende");
        con.execute("INSERT INTO notas_compra_cnpj (cnpj, pasta, emitente, nota, guardado_em) VALUES (?1, 'OUTRO', 1, 'y', '')", [OUTRO]).unwrap();
        let e = ["IMPRIMAX", "OUTRO"].map(String::from);
        let r = sugerir(&con, &NotaLida { chave: None, cnpjs: vec![OUTRO.into(), EMITENTE.into()] }, &e).unwrap().unwrap();
        assert_eq!((r.cnpj.as_str(), r.pasta.as_str()), (OUTRO, "OUTRO"));
    }
}
