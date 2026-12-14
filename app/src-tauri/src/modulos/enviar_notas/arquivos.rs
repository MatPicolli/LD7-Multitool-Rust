//! PDFs dos contatos nas pastas de notas e de boletos (6.1, regras 2 e 3). Só a pasta principal,
//! só .pdf, nome com 'Cliente-{código}' seguido de algo que não é dígito (decidido, Q-AE1).

use std::{collections::BTreeMap, fs, path::Path, sync::LazyLock, time::SystemTime};

use chrono::{DateTime, Local, NaiveDate};
use regex::Regex;
use serde::Serialize;

use crate::comum::datas;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Arquivo {
    pub caminho: String,
    pub nome: String,
    /// Data da nota (ISO): a escrita no nome '(dd-mm-aaaa)' ou, sem ela, a de criação do arquivo.
    pub data: String,
    #[serde(skip)]
    criado: SystemTime,
}

/// Como está a pasta configurada (spec 6.1, estados vazios: não escolhida ≠ fora do ar ≠ sem arquivo).
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Situacao {
    NaoEscolhida,
    ForaDoAr,
    /// Pasta dos boletos com as duas chaves antigas diferentes e sem escolha (regra 14).
    Conflito,
    Ok,
}

static DATA_NO_NOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((\d{2})-(\d{2})-(\d{4})\)").unwrap());
static CODIGO_NO_NOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)cliente-(\d+)").unwrap());

fn data_no_nome(nome: &str) -> Option<NaiveDate> {
    DATA_NO_NOME.captures_iter(nome).find_map(|c| NaiveDate::from_ymd_opt(c[3].parse().ok()?, c[2].parse().ok()?, c[1].parse().ok()?))
}

/// O código escrito no nome ('DANFE Cliente-5551 (…).pdf' → "5551"), para a proteção do código.
pub fn codigo_no_nome(nome: &str) -> Option<String> {
    CODIGO_NO_NOME.captures(nome).map(|c| c[1].to_string())
}

/// Regra 2: 'Cliente-{código}' seguido de algo que não é dígito, sem diferenciar maiúsculas.
/// O contato 555 acha 'Cliente-555 (…)' e não acha 'Cliente-5551'.
pub fn e_do_codigo(nome: &str, codigo: &str) -> bool {
    let codigo = codigo.trim();
    if codigo.is_empty() {
        return false;
    }
    let nome = nome.to_lowercase();
    let alvo = format!("cliente-{}", codigo.to_lowercase());
    nome.match_indices(&alvo).any(|(i, _)| !nome[i + alvo.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

pub fn arquivo(caminho: &Path) -> Option<Arquivo> {
    let meta = fs::metadata(caminho).ok()?;
    let nome = caminho.file_name()?.to_string_lossy().into_owned();
    let criado = meta.created().or_else(|_| meta.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    let data = data_no_nome(&nome).unwrap_or_else(|| DateTime::<Local>::from(criado).date_naive());
    Some(Arquivo { caminho: caminho.display().to_string(), nome, data: datas::iso(data), criado })
}

/// Todos os .pdf da pasta principal (sem subpastas), ou a situação da pasta.
pub fn pdfs(pasta: &str) -> Result<Vec<Arquivo>, Situacao> {
    if pasta.trim().is_empty() {
        return Err(Situacao::NaoEscolhida);
    }
    let lidos = fs::read_dir(pasta.trim()).map_err(|_| Situacao::ForaDoAr)?;
    Ok(lidos
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
        .filter_map(|p| arquivo(&p))
        .collect())
}

/// Regra 3: do mais recente ao mais antigo pela data do nome (sem ela, a de criação);
/// na mesma data, o criado por último primeiro.
pub fn ordenar(arquivos: &mut [Arquivo]) {
    arquivos.sort_by(|a, b| b.data.cmp(&a.data).then(b.criado.cmp(&a.criado)));
}

/// Os PDFs do código, já na ordem da regra 3 (o primeiro é o sugerido).
pub fn do_codigo(todos: &[Arquivo], codigo: &str) -> Vec<Arquivo> {
    let mut l: Vec<Arquivo> = todos.iter().filter(|a| e_do_codigo(&a.nome, codigo)).cloned().collect();
    ordenar(&mut l);
    l
}

/// Códigos com PDF na pasta e quantos PDFs cada um tem.
pub fn por_codigo(todos: &[Arquivo]) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for a in todos {
        if let Some(c) = codigo_no_nome(&a.nome) {
            *m.entry(c).or_insert(0) += 1;
        }
    }
    m
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Contagem {
    pub situacao: Situacao,
    /// PDFs com 'Cliente-' no nome.
    pub pdfs: usize,
    pub codigos: usize,
    /// Há PDFs numa subpasta (eles não são lidos).
    pub em_subpastas: bool,
}

/// 'Encontramos 128 notas de 47 clientes nesta pasta' (Ajustes › Pastas).
pub fn contar(pasta: &str) -> Contagem {
    match pdfs(pasta) {
        Err(situacao) => Contagem { situacao, pdfs: 0, codigos: 0, em_subpastas: false },
        Ok(todos) => {
            let codigos = por_codigo(&todos);
            // Só um nível abaixo: varrer a árvore inteira de uma pasta de rede travaria a tela.
            let em_subpastas = fs::read_dir(pasta.trim()).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).any(|d| {
                fs::read_dir(d.path()).into_iter().flatten().flatten().any(|f| f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
            });
            Contagem { situacao: Situacao::Ok, pdfs: codigos.values().sum(), codigos: codigos.len(), em_subpastas }
        }
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;
    use std::path::PathBuf;

    /// Pasta temporária com os arquivos pedidos (criados nessa ordem, com uma pausa para a data de criação diferir).
    pub fn pasta_com(nome: &str, arquivos: &[&str]) -> PathBuf {
        let p = std::env::temp_dir().join(format!("ld7-enviar-notas-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        for a in arquivos {
            fs::write(p.join(a), b"%PDF-1.4").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        p
    }

    #[test]
    fn regra_2_codigo_exato_seguido_de_nao_digito() {
        assert!(e_do_codigo("DANFE Cliente-555 (21-07-2026).pdf", "555"));
        assert!(e_do_codigo("danfe cliente-555.pdf", " 555 "));
        assert!(e_do_codigo("BOLETO CLIENTE-555", "555"));
        assert!(!e_do_codigo("DANFE Cliente-5551 (21-07-2026).pdf", "555"));
        assert!(e_do_codigo("Cliente-5551 e Cliente-555 juntos.pdf", "555"));
        assert!(!e_do_codigo("DANFE Cliente-555.pdf", ""));
        assert_eq!(codigo_no_nome("DANFE Cliente-5551 (21-07-2026).pdf").as_deref(), Some("5551"));
        assert_eq!(codigo_no_nome("outro.pdf"), None);
    }

    #[test]
    fn regra_2_so_pdf_e_so_a_pasta_principal() {
        let p = pasta_com("regra2", &["DANFE Cliente-555 (01-07-2026).pdf", "DANFE Cliente-555 (02-07-2026).PDF", "Cliente-555.xml", "DANFE Cliente-5551 (03-07-2026).pdf"]);
        fs::create_dir_all(p.join("antigas")).unwrap();
        fs::write(p.join("antigas").join("DANFE Cliente-555 (09-07-2026).pdf"), b"x").unwrap();
        let todos = pdfs(p.to_str().unwrap()).unwrap();
        let nomes: Vec<String> = do_codigo(&todos, "555").into_iter().map(|a| a.nome).collect();
        assert_eq!(nomes, vec!["DANFE Cliente-555 (02-07-2026).PDF", "DANFE Cliente-555 (01-07-2026).pdf"]);
        let c = contar(p.to_str().unwrap());
        assert_eq!((c.pdfs, c.codigos, c.em_subpastas), (3, 2, true));
        assert_eq!(pdfs(""), Err(Situacao::NaoEscolhida));
        assert_eq!(pdfs(p.join("nao-existe").to_str().unwrap()), Err(Situacao::ForaDoAr));
        fs::remove_dir_all(&p).unwrap();
    }

    #[test]
    fn regra_3_ordem_pela_data_do_nome_e_empate_pelo_criado_por_ultimo() {
        // Criados nesta ordem: a data do nome vence a de criação; na mesma data, o criado por último vem primeiro.
        let p = pasta_com("regra3", &[
            "DANFE Cliente-7 (21-07-2026).pdf",
            "DANFE Cliente-7 (15-07-2026).pdf",
            "DANFE Cliente-7 (21-07-2026) segunda via.pdf",
            "DANFE Cliente-7 (31-02-2026).pdf",
        ]);
        let todos = pdfs(p.to_str().unwrap()).unwrap();
        let l = do_codigo(&todos, "7");
        let nomes: Vec<&str> = l.iter().map(|a| a.nome.as_str()).collect();
        // A data inválida (31/02) usa a de criação, que é hoje: fica à frente das datas de julho de 2026 só se hoje for depois.
        let hoje = datas::iso(datas::hoje());
        let sem_data = l.iter().find(|a| a.nome.contains("31-02")).unwrap();
        assert_eq!(sem_data.data, hoje);
        let com_data: Vec<&str> = nomes.iter().copied().filter(|n| !n.contains("31-02")).collect();
        assert_eq!(com_data, vec!["DANFE Cliente-7 (21-07-2026) segunda via.pdf", "DANFE Cliente-7 (21-07-2026).pdf", "DANFE Cliente-7 (15-07-2026).pdf"]);
        assert_eq!(l.iter().find(|a| a.nome.contains("15-07")).unwrap().data, "2026-07-15");
        fs::remove_dir_all(&p).unwrap();
    }
}
