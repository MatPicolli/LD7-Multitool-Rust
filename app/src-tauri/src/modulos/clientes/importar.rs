//! Importar clientes de CSV (ImportarClientesForm.cs, LeitorCsv.cs; spec 6.3 regras 13–16).
//! Detecta separador (',' ou ';'), codificação (UTF-8 com/sem BOM ou Windows-1252) e cabeçalho
//! por títulos conhecidos; sem cabeçalho, as 18 colunas na ordem fixa. Nunca sobrescreve.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{codigos_ocupados, dono_do_documento, menor_livre, valor_numerico};
use crate::comum::{
    erro,
    texto::{chave, digitos, plural},
};

/// Regra 13: as 18 colunas do MILITARISYS, nesta ordem. Cada uma com os títulos aceitos no cabeçalho
/// (comparados sem acento, maiúsculas nem pontuação).
const COLUNAS: [&[&str]; 18] = [
    &["codigo", "cod", "codcliente", "codigodocliente"],
    &["razaosocial", "razao", "nome", "nomecompleto", "cliente"],
    &["nomefantasia", "fantasia"],
    &["cpfcnpj", "cnpjcpf", "cpf", "cnpj", "documento"],
    &["ie", "inscricaoestadual", "inscestadual"],
    &["endereco", "logradouro", "rua"],
    &["cep"],
    &["uf", "estado"],
    &["cidade", "municipio"],
    &["bairro"],
    &["email1", "email", "emailprincipal"],
    &["email2"],
    &["telefone1", "telefone", "fone", "fone1"],
    &["telefone2", "celular", "fone2"],
    &["contato", "nomedocontato", "pessoadecontato"],
    &["emaildocontato", "contatoemail", "emailcontato"],
    &["telefonedocontato", "contatotelefone", "telefonecontato"],
    &["representante", "vendedor"],
];
const CODIGO: usize = 0;
const RAZAO: usize = 1;
const FANTASIA: usize = 2;
const DOC: usize = 3;
const IE: usize = 4;
const ENDERECO: usize = 5;
const CEP: usize = 6;
const UF: usize = 7;
const CIDADE: usize = 8;
const BAIRRO: usize = 9;
const EMAIL1: usize = 10;
const EMAIL2: usize = 11;
const TEL1: usize = 12;
const TEL2: usize = 13;
const CONTATO: usize = 14;
const CONTATO_EMAIL: usize = 15;
const CONTATO_TEL: usize = 16;
const REP: usize = 17;

#[derive(Serialize, Debug)]
pub struct LinhaPrevia {
    /// Linha do arquivo (1 = primeira).
    pub linha: usize,
    pub codigo: String,
    pub razao_social: String,
    pub documento: String,
    pub representante: String,
    pub situacao: String,
    /// "sucesso" (vai ser importado), "aviso" (vai, mas confira) ou "neutro" (não vai).
    pub tom: &'static str,
    pub importavel: bool,
}

#[derive(Serialize, Debug)]
pub struct Previa {
    pub linhas: Vec<LinhaPrevia>,
    pub importaveis: usize,
    pub representantes_novos: Vec<String>,
    /// '120 clientes no arquivo: 110 serão importados, 10 já estão cadastrados e ficarão como estão.'
    pub resumo: String,
}

/// A tela devolve este resultado inteiro no 'Desfazer' da importação.
#[derive(Serialize, Deserialize, Debug)]
pub struct Resultado {
    pub clientes: Vec<i64>,
    pub representantes: Vec<i64>,
    pub resumo: String,
    /// Retrato de cada linha logo depois de gravada: os clientes, depois os representantes, na ordem acima.
    pub retratos: Vec<String>,
}

struct Candidato {
    c: Vec<String>,
    importavel: bool,
}

pub fn previa(con: &Connection, caminho: &Path) -> Result<Previa, String> {
    analisar(con, &ler(caminho)?).map(|(_, p)| p)
}

/// Grava numa transação só o que a prévia mostrou como importável (o arquivo é relido e reanalisado).
pub fn importar(con: &Connection, caminho: &Path) -> Result<Resultado, String> {
    let (candidatos, previa) = analisar(con, &ler(caminho)?)?;
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let falhou = |e: rusqlite::Error| erro::com_detalhes("A importação parou no meio. Nenhum cliente foi importado.", &e.to_string());
    // Código em branco ganha o menor número livre, sem pegar um que está no próprio arquivo.
    let mut ocupados = codigos_ocupados(&tx)?;
    ocupados.extend(candidatos.iter().filter_map(|c| valor_numerico(&c.c[CODIGO])));
    let mut reps = representantes_por_nome(&tx)?;
    let mut r = Resultado { clientes: Vec::new(), representantes: Vec::new(), resumo: String::new(), retratos: Vec::new() };
    for cand in candidatos.iter().filter(|c| c.importavel) {
        let c = &cand.c;
        let codigo = match c[CODIGO].as_str() {
            "" => {
                let novo = menor_livre(&ocupados)?;
                ocupados.extend(valor_numerico(&novo));
                novo
            }
            outro => outro.to_string(),
        };
        // Regra 15: 11 dígitos = pessoa física (CPF); o resto, empresa (CNPJ). Grava só os dígitos.
        let doc = digitos(&c[DOC]);
        let fisica = doc.len() == 11;
        // Regra 16: representante pelo nome, sem maiúsculas; inexistente é criado só com o nome e reaproveitado.
        let rep = match c[REP].as_str() {
            "" => None,
            nome => Some(match reps.get(&nome.to_lowercase()) {
                Some(id) => *id,
                None => {
                    let id: i64 = tx.query_row("INSERT INTO representantes (nome) VALUES (?1) RETURNING id", [nome], |l| l.get(0)).map_err(falhou)?;
                    reps.insert(nome.to_lowercase(), id);
                    r.representantes.push(id);
                    id
                }
            }),
        };
        let id: i64 = tx
            .query_row(
                "INSERT INTO clientes (codigo, tipo_cliente, ativo, razao_social, nome_fantasia, cpf, cnpj, ie, endereco, cep, uf, cidade,
                    bairro, email1, email2, telefone1, telefone2, contato, contato_email, contato_telefone, representante_id)
                 VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20) RETURNING id",
                params![
                    codigo, if fisica { 0 } else { 1 }, c[RAZAO], c[FANTASIA], if fisica { doc.as_str() } else { "" },
                    if fisica { "" } else { doc.as_str() }, c[IE], c[ENDERECO], c[CEP], c[UF], c[CIDADE], c[BAIRRO], c[EMAIL1], c[EMAIL2],
                    c[TEL1], c[TEL2], c[CONTATO], c[CONTATO_EMAIL], c[CONTATO_TEL], rep
                ],
                |l| l.get(0),
            )
            .map_err(falhou)?;
        r.clientes.push(id);
    }
    for (tabela, id) in r.clientes.iter().map(|id| ("clientes", id)).chain(r.representantes.iter().map(|id| ("representantes", id))) {
        r.retratos.push(retrato(&tx, tabela, *id)?.unwrap_or_default());
    }
    tx.commit().map_err(falhou)?;
    let nao = candidatos.len() - r.clientes.len();
    let mut t = format!("Importação concluída: {} novos.", plural(r.clientes.len() as i64, "cliente", "clientes"));
    if !r.representantes.is_empty() {
        t += &format!(
            " {} só com o nome: complete os dados {}.",
            plural(r.representantes.len() as i64, "representante foi criado", "representantes foram criados"),
            if r.representantes.len() == 1 { "dele" } else { "deles" }
        );
    }
    if nao > 0 {
        t += &format!(" {} (já cadastradas ou sem nome).", plural(nao as i64, "linha não foi importada", "linhas não foram importadas"));
    }
    r.resumo = t;
    debug_assert_eq!(r.clientes.len(), previa.importaveis);
    Ok(r)
}

/// Resumo de todas as colunas da linha (None se ela não existe mais). Muda se alguém mexer nela,
/// inclusive mandar para a Lixeira.
fn retrato(con: &Connection, tabela: &str, id: i64) -> Result<Option<String>, String> {
    let mut st = con.prepare(&format!("SELECT * FROM {tabela} WHERE id = ?1")).map_err(|e| e.to_string())?;
    let colunas = st.column_count();
    st.query_row([id], |l| {
        let mut h = DefaultHasher::new();
        for i in 0..colunas {
            format!("{:?}", l.get_ref(i)?).hash(&mut h);
        }
        Ok(format!("{:016x}", h.finish()))
    })
    .optional()
    .map_err(|e| e.to_string())
}

/// 'Desfazer' da importação: apaga de vez o que ela criou e ninguém mexeu depois (PADROES.md, exceção ao
/// "nunca DELETE"). Na Lixeira, os códigos ficariam ocupados por 30 dias e o arquivo corrigido não entraria.
/// Nenhuma tabela aponta para clientes (comissões guardam o nome em texto); representante só sai se nenhum
/// cliente que ficou o usa. Devolve "" se apagou tudo, ou a frase dizendo o que ficou e por quê.
pub fn desfazer(con: &Connection, imp: &Resultado) -> Result<String, String> {
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let falhou = |e: rusqlite::Error| erro::com_detalhes("Não consegui desfazer a importação. Nada foi apagado.", &e.to_string());
    let mut retratos = imp.retratos.iter();
    let mut ficaram = 0;
    for id in &imp.clientes {
        let antes = retratos.next();
        match retrato(&tx, "clientes", *id)? {
            Some(agora) if Some(&agora) == antes => {
                tx.execute("DELETE FROM clientes WHERE id = ?1", [id]).map_err(falhou)?;
            }
            Some(_) => ficaram += 1,
            None => {}
        }
    }
    let mut reps_ficaram = 0;
    for id in &imp.representantes {
        let antes = retratos.next();
        let igual = retrato(&tx, "representantes", *id)?.as_ref() == antes;
        let usado: bool = tx.query_row("SELECT EXISTS (SELECT 1 FROM clientes WHERE representante_id = ?1)", [id], |l| l.get(0)).map_err(falhou)?;
        if igual && !usado {
            tx.execute("DELETE FROM representantes WHERE id = ?1", [id]).map_err(falhou)?;
        } else {
            reps_ficaram += 1;
        }
    }
    tx.commit().map_err(falhou)?;
    let mut partes = Vec::new();
    if ficaram > 0 {
        partes.push(format!("{} porque {} depois da importação.", plural(ficaram, "cliente ficou", "clientes ficaram"), if ficaram == 1 { "mudou" } else { "mudaram" }));
    }
    if reps_ficaram > 0 {
        partes.push(format!(
            "{} porque {} em uso ou {}.",
            plural(reps_ficaram, "representante criado nela ficou", "representantes criados nela ficaram"),
            if reps_ficaram == 1 { "está" } else { "estão" },
            if reps_ficaram == 1 { "mudou" } else { "mudaram" }
        ));
    }
    let t = if partes.is_empty() { String::new() } else { format!("Importação desfeita, mas {}", partes.join(" ")) };
    Ok(t)
}

fn representantes_por_nome(con: &Connection) -> Result<HashMap<String, i64>, String> {
    let mut st = con.prepare("SELECT id, nome FROM representantes WHERE excluido_em = '' ORDER BY id").map_err(|e| e.to_string())?;
    let mut m = HashMap::new();
    for l in st.query_map([], |l| Ok((l.get::<_, i64>(0)?, l.get::<_, String>(1)?))).map_err(|e| e.to_string())? {
        let (id, nome) = l.map_err(|e| e.to_string())?;
        m.entry(nome.trim().to_lowercase()).or_insert(id);
    }
    Ok(m)
}

fn ler(caminho: &Path) -> Result<String, String> {
    let ext = caminho.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "xls" || ext == "xlsx" {
        return Err("Esta planilha está no formato do Excel. Abra no Excel, use Salvar como › CSV (separado por vírgulas) e importe de novo.".into());
    }
    std::fs::read(caminho)
        .map(|b| decodificar(&b))
        .map_err(|e| erro::com_detalhes("Não foi possível abrir o arquivo. Se ele estiver aberto no Excel, feche e tente de novo.", &e.to_string()))
}

/// UTF-8 (com ou sem BOM); se não for UTF-8 válido, Windows-1252 (o que o Excel grava em pt-BR).
fn decodificar(bytes: &[u8]) -> String {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&x| cp1252(x)).collect(),
    }
}

fn cp1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–',
        '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&b) { ALTOS[(b - 0x80) as usize] } else { b as char }
}

/// ';' se a primeira linha tiver mais ';' que ',' fora de aspas.
fn separador(texto: &str) -> u8 {
    let (mut aspas, mut virgulas, mut pontos) = (false, 0, 0);
    for ch in texto.chars() {
        match ch {
            '\n' if !aspas => break,
            '"' => aspas = !aspas,
            ',' if !aspas => virgulas += 1,
            ';' if !aspas => pontos += 1,
            _ => {}
        }
    }
    if pontos > virgulas { b';' } else { b',' }
}

/// Linhas com as 18 colunas na ordem da regra 13 (curtas completadas com vazio; vazias descartadas),
/// já sem o cabeçalho, com o número da linha no arquivo.
fn linhas(texto: &str) -> Result<Vec<(usize, Vec<String>)>, String> {
    let mut leitor = csv::ReaderBuilder::new().has_headers(false).flexible(true).delimiter(separador(texto)).from_reader(texto.as_bytes());
    let mut todas = Vec::new();
    for r in leitor.records() {
        let r = r.map_err(|e| erro::com_detalhes("Este arquivo não parece uma lista de clientes.", &e.to_string()))?;
        let linha = r.position().map_or(0, |p| p.line() as usize);
        let campos: Vec<String> = r.iter().map(|c| c.trim().to_string()).collect();
        if campos.iter().any(|c| !c.is_empty()) {
            todas.push((linha, campos));
        }
    }
    // Cabeçalho: a primeira linha com pelo menos dois títulos conhecidos; as colunas seguem os títulos.
    let mapa: Option<Vec<Option<usize>>> = todas.first().and_then(|(_, primeira)| {
        let mut usadas = HashSet::new();
        let m: Vec<Option<usize>> = primeira
            .iter()
            .map(|t| {
                let k = chave(t);
                COLUNAS.iter().position(|titulos| titulos.contains(&k.as_str())).filter(|c| usadas.insert(*c))
            })
            .collect();
        (m.iter().flatten().count() >= 2).then_some(m)
    });
    if mapa.is_some() {
        todas.remove(0);
    }
    Ok(todas
        .into_iter()
        .map(|(n, campos)| {
            let mut c = vec![String::new(); COLUNAS.len()];
            for (i, v) in campos.into_iter().enumerate() {
                let destino = match &mapa {
                    Some(m) => m.get(i).copied().flatten(),
                    None => (i < COLUNAS.len()).then_some(i),
                };
                if let Some(d) = destino {
                    c[d] = v;
                }
            }
            (n, c)
        })
        .collect())
}

fn analisar(con: &Connection, texto: &str) -> Result<(Vec<Candidato>, Previa), String> {
    let todas = linhas(texto)?;
    if todas.is_empty() {
        return Err("O arquivo está vazio: nenhum cliente para importar.".into());
    }
    if todas.iter().all(|(_, c)| c[RAZAO].is_empty()) {
        return Err("Este arquivo não parece uma lista de clientes: esperávamos colunas como código, razão social, CNPJ...".into());
    }
    // Regra 14: código comparado sem maiúsculas com TODOS os cadastrados (inclusive na Lixeira).
    let codigos: HashSet<String> = {
        let mut st = con.prepare("SELECT codigo FROM clientes").map_err(|e| e.to_string())?;
        let l = st.query_map([], |l| l.get::<_, String>(0)).map_err(|e| e.to_string())?;
        l.map(|c| c.map(|c| c.trim().to_lowercase())).collect::<Result<_, _>>().map_err(|e| e.to_string())?
    };
    let reps = representantes_por_nome(con)?;
    let mut no_arquivo: HashMap<String, usize> = HashMap::new();
    let mut docs_no_arquivo: HashMap<String, usize> = HashMap::new();
    let mut novos: Vec<String> = Vec::new();
    let mut candidatos = Vec::new();
    let mut linhas_previa = Vec::new();
    let (mut ja, mut sem_nome) = (0, 0);
    for (n, c) in todas {
        let codigo = c[CODIGO].to_lowercase();
        let doc = digitos(&c[DOC]);
        let (situacao, tom, importavel) = if c[RAZAO].is_empty() {
            sem_nome += 1;
            ("Sem nome: não será importado".to_string(), "neutro", false)
        } else if let Some(outra) = (!codigo.is_empty()).then(|| no_arquivo.get(&codigo)).flatten() {
            ja += 1;
            (format!("Código repetido no arquivo (linha {outra}): não será importado"), "neutro", false)
        } else if !codigo.is_empty() && codigos.contains(&codigo) {
            ja += 1;
            ("Já cadastrado (mesmo código): não será importado".to_string(), "neutro", false)
        } else {
            // Q-CL11: documento já cadastrado sob outro código só avisa; a linha é importada.
            let dono = if doc.is_empty() { None } else { dono_do_documento(con, &doc, 0)? };
            let aviso = match (dono, docs_no_arquivo.get(&doc)) {
                (Some(d), _) => Some(format!("Já cadastrado (mesmo CPF/CNPJ do cliente {}): será importado mesmo assim", d.codigo)),
                (None, Some(l)) => Some(format!("Mesmo CPF/CNPJ da linha {l}: será importado mesmo assim")),
                _ => None,
            };
            match aviso {
                Some(a) => (a, "aviso", true),
                None if codigo.is_empty() => ("Novo (código será criado)".to_string(), "sucesso", true),
                None => ("Novo".to_string(), "sucesso", true),
            }
        };
        if importavel {
            if !codigo.is_empty() {
                no_arquivo.insert(codigo, n);
            }
            if !doc.is_empty() {
                docs_no_arquivo.entry(doc.clone()).or_insert(n);
            }
            let rep = &c[REP];
            if !rep.is_empty() && !reps.contains_key(&rep.to_lowercase()) && !novos.iter().any(|x| x.to_lowercase() == rep.to_lowercase()) {
                novos.push(rep.clone());
            }
        }
        linhas_previa.push(LinhaPrevia {
            linha: n,
            codigo: c[CODIGO].clone(),
            razao_social: c[RAZAO].clone(),
            documento: doc,
            representante: c[REP].clone(),
            situacao,
            tom,
            importavel,
        });
        candidatos.push(Candidato { c, importavel });
    }
    let total = linhas_previa.len();
    let importaveis = total - ja - sem_nome;
    // Só diz "já estão cadastrados" quando é verdade para todas as linhas.
    let resumo = if importaveis == 0 && sem_nome == 0 {
        "Todos os clientes deste arquivo já estão cadastrados. Nada a importar.".to_string()
    } else {
        let mut t = format!(
            "{} no arquivo: {}",
            plural(total as i64, "cliente", "clientes"),
            plural(importaveis as i64, "será importado", "serão importados")
        );
        if ja > 0 {
            t += &format!(", {} e {} como {}", plural(ja as i64, "já está cadastrado", "já estão cadastrados"), if ja == 1 { "ficará" } else { "ficarão" }, if ja == 1 { "está" } else { "estão" });
        }
        if sem_nome > 0 {
            t += &format!(", {} sem nome não {}", plural(sem_nome as i64, "linha", "linhas"), if sem_nome == 1 { "será importada" } else { "serão importadas" });
        }
        t + "."
    };
    Ok((candidatos, Previa { linhas: linhas_previa, importaveis, representantes_novos: novos, resumo }))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::db;

    fn csv(con: &Connection, conteudo: &[u8]) -> (Result<Previa, String>, std::path::PathBuf) {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let caminho = std::env::temp_dir().join(format!(
            "ld7-clientes-{}-{:?}-{}.csv",
            std::process::id(),
            std::thread::current().id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::write(&caminho, conteudo).unwrap();
        (previa(con, &caminho), caminho)
    }

    // Dados fictícios (regra 19).
    const SEM_CABECALHO: &str = "0101,Alfa Comercio,Alfa,11.222.333/0001-81,123,Rua A,01001-000,SP,Sao Paulo,Centro,a@x.com,,1133334444,11999998888,Ana,ana@x.com,1122223333,Joao\n\
        \n\
        ,Beta Roupas,,111.444.777-35,,,,,,,,,,,,,,JOAO\n\
        0101,Repetido,,,,,,,,,,,,,,,,\n\
        0202,\"Gama \"\"Ltda\"\", filial\",,,,,,,,,,,,,,,,Maria\n\
        0303\n\
        ,,,,,,,,,,,,,,,,,\n";

    #[test]
    fn regras_13_a_16_importacao() {
        let con = db::banco_de_teste();
        con.execute_batch("INSERT INTO representantes (nome) VALUES ('Maria'); INSERT INTO clientes (codigo, razao_social) VALUES ('0303X', 'Outro');").unwrap();
        let (p, caminho) = csv(&con, SEM_CABECALHO.as_bytes());
        let p = p.unwrap();
        let sit: Vec<(&str, bool)> = p.linhas.iter().map(|l| (l.situacao.as_str(), l.importavel)).collect();
        assert_eq!(
            sit,
            vec![
                ("Novo", true),
                ("Novo (código será criado)", true),
                ("Código repetido no arquivo (linha 1): não será importado", false),
                ("Novo", true),
                ("Sem nome: não será importado", false),
            ]
        );
        // Aspas RFC 4180 ("" = uma aspa) e vírgula dentro das aspas.
        assert_eq!(p.linhas[3].razao_social, "Gama \"Ltda\", filial");
        // Regra 16: 'Joao' e 'JOAO' são o mesmo representante novo; 'Maria' já existe.
        assert_eq!(p.representantes_novos, vec!["Joao"]);
        assert_eq!(p.resumo, "5 clientes no arquivo: 3 serão importados, 1 já está cadastrado e ficará como está, 1 linha sem nome não será importada.");

        let r = importar(&con, &caminho).unwrap();
        assert_eq!(r.clientes.len(), 3);
        assert_eq!(r.representantes.len(), 1);
        assert_eq!(
            r.resumo,
            "Importação concluída: 3 clientes novos. 1 representante foi criado só com o nome: complete os dados dele. 2 linhas não foram importadas (já cadastradas ou sem nome)."
        );
        let linhas: Vec<(String, i64, String, String, String, i64)> = con
            .prepare("SELECT codigo, tipo_cliente, cpf, cnpj, telefone2, coalesce(representante_id, 0) FROM clientes WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY id")
            .unwrap()
            .query_map([serde_json::to_string(&r.clientes).unwrap()], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?, l.get(4)?, l.get(5)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        // Regra 15: 11 dígitos = Física com CPF; senão Jurídica com CNPJ; só dígitos; 'telefone 2' vira Celular.
        assert_eq!(linhas[0], ("0101".into(), 1, "".into(), "11222333000181".into(), "11999998888".into(), r.representantes[0]));
        // Código em branco: menor número livre (0000 está livre).
        assert_eq!((linhas[1].0.as_str(), linhas[1].1, linhas[1].2.as_str()), ("0000", 0, "11144477735"));
        assert_eq!(linhas[1].5, r.representantes[0]);
        assert_eq!(linhas[2].0, "0202");

        // Regra 14: importar de novo não sobrescreve nada (códigos comparados sem maiúsculas).
        let p = previa(&con, &caminho).unwrap();
        assert_eq!(p.importaveis, 1); // só a linha sem código, que sempre ganha código novo
        assert_eq!(p.linhas[1].situacao, "Já cadastrado (mesmo CPF/CNPJ do cliente 0000): será importado mesmo assim");
        let _ = std::fs::remove_file(caminho);
    }

    #[test]
    fn desfazer_apaga_de_vez_e_deixa_importar_de_novo() {
        let con = db::banco_de_teste();
        let (_, caminho) = csv(&con, "0101,Alfa,,,,,,,,,,,,,,,,Joao\n0202,Beta,,,,,,,,,,,,,,,,Joao\n".as_bytes());
        let r = importar(&con, &caminho).unwrap();
        assert_eq!((r.clientes.len(), r.representantes.len(), r.retratos.len()), (2, 1, 3));
        // Ida e volta pela tela (JSON), como o 'Desfazer' faz.
        let r: Resultado = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(desfazer(&con, &r).unwrap(), "");
        let contar = |sql: &str| con.query_row(sql, [], |l| l.get::<_, i64>(0)).unwrap();
        assert_eq!((contar("SELECT COUNT(*) FROM clientes"), contar("SELECT COUNT(*) FROM representantes")), (0, 0));
        // O mesmo arquivo entra de novo: nada ficou ocupando os códigos.
        assert_eq!(previa(&con, &caminho).unwrap().importaveis, 2);
        let r = importar(&con, &caminho).unwrap();

        // Mexido depois da importação fica, e o representante que ele usa também.
        con.execute("UPDATE clientes SET telefone1 = '1133334444' WHERE id = ?1", [r.clientes[0]]).unwrap();
        // Mandado para a Lixeira também conta como mexido: não some de vez.
        crate::lixeira::excluir(&con, "clientes", &[r.clientes[1]]).unwrap();
        assert_eq!(
            desfazer(&con, &r).unwrap(),
            "Importação desfeita, mas 2 clientes ficaram porque mudaram depois da importação. 1 representante criado nela ficou porque está em uso ou mudou."
        );
        assert_eq!((contar("SELECT COUNT(*) FROM clientes"), contar("SELECT COUNT(*) FROM representantes")), (2, 1));
        // Desfazer de novo não apaga o que ficou.
        desfazer(&con, &r).unwrap();
        assert_eq!(contar("SELECT COUNT(*) FROM clientes"), 2);
        let _ = std::fs::remove_file(caminho);
    }

    #[test]
    fn cabecalho_ponto_e_virgula_e_windows_1252() {
        let con = db::banco_de_teste();
        // "Razão Social;CPF/CNPJ;Código" em Windows-1252, colunas fora da ordem fixa.
        let mut bytes = b"Raz\xe3o Social;CPF/CNPJ;C\xf3digo;Cidade\r\n".to_vec();
        bytes.extend_from_slice(b"Jos\xe9 da Silva;111.444.777-35;abc;S\xe3o Paulo\r\n");
        let (p, caminho) = csv(&con, &bytes);
        let p = p.unwrap();
        assert_eq!(p.linhas.len(), 1);
        assert_eq!((p.linhas[0].razao_social.as_str(), p.linhas[0].codigo.as_str(), p.linhas[0].documento.as_str()), ("José da Silva", "abc", "11144477735"));
        importar(&con, &caminho).unwrap();
        let cidade: String = con.query_row("SELECT cidade FROM clientes WHERE codigo = 'abc'", [], |l| l.get(0)).unwrap();
        assert_eq!(cidade, "São Paulo");
        // 'ABC' já existe como 'abc': pulado.
        let (p, c2) = csv(&con, "ABC,Outro nome\n".as_bytes());
        assert!(!p.unwrap().linhas[0].importavel);
        // Nada a importar, mas não é tudo "já cadastrado": o resumo conta cada caso.
        let (p, c3) = csv(&con, "ABC,Outro nome\nXYZ,,Fantasia\n".as_bytes());
        assert_eq!(p.unwrap().resumo, "2 clientes no arquivo: 0 serão importados, 1 já está cadastrado e ficará como está, 1 linha sem nome não será importada.");
        let _ = std::fs::remove_file(c3);
        let _ = std::fs::remove_file(caminho);
        let _ = std::fs::remove_file(c2);
    }

    #[test]
    fn arquivos_que_nao_servem() {
        let con = db::banco_de_teste();
        let (p, c1) = csv(&con, b"\xEF\xBB\xBF\r\n\r\n");
        assert_eq!(p.unwrap_err(), "O arquivo está vazio: nenhum cliente para importar.");
        let (p, c2) = csv(&con, b"so uma coluna\noutra\n");
        assert!(p.unwrap_err().starts_with("Este arquivo não parece uma lista de clientes"));
        assert!(previa(&con, Path::new("x.xlsx")).unwrap_err().contains("formato do Excel"));
        assert!(previa(&con, Path::new("Z:/nao/existe.csv")).unwrap_err().starts_with("Não foi possível abrir o arquivo."));
        let _ = (std::fs::remove_file(c1), std::fs::remove_file(c2));
    }
}
