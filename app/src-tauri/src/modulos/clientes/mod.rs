//! Clientes (MILITARI). Regras: docs/ESPECIFICACAO-UX.md, 6.3 e capítulo 8. Guia: app/PADROES.md.
//!
//! Filtros com que a tela abre (PropsTela.filtro):
//! - `importar`: 'Para começar' › Importar clientes (abre a importação);
//! - `representantes-incompletos`: aba Representantes só com os sem e-mail nem telefone;
//! - `documento-em-dobro`: clientes que dividem CPF/CNPJ com outro.

mod consulta;
mod ficha;
mod importar;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Pendencia, arg, desconhecida, json};
use crate::{
    comum::{
        datas,
        texto::{digitos, plural},
    },
    db,
};

/// As pendências olham representantes incompletos e CPF/CNPJ em dobro.
pub const VERIFICA: bool = true;

/// Nada a acrescentar ao esquema: a situação na Receita só é mostrada, não guardada (Q-CL6).
pub fn migrar(_con: &Connection) -> Result<(), String> {
    Ok(())
}

/// Tipo de cliente no banco (regra 5).
const FISICA: i64 = 0;
const JURIDICA: i64 = 1;

/// Um cliente, com os nomes das colunas do banco.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Cliente {
    pub id: i64,
    pub codigo: String,
    pub tipo_cliente: i64,
    pub ativo: bool,
    pub razao_social: String,
    pub nome_fantasia: String,
    pub cpf: String,
    pub cnpj: String,
    pub ie: String,
    pub inscricao_municipal: String,
    pub rg: String,
    pub estado_civil: String,
    pub sexo: String,
    pub data_nascimento: String,
    pub nacionalidade: String,
    pub naturalidade: String,
    pub endereco: String,
    pub numero: String,
    pub complemento: String,
    pub cep: String,
    pub uf: String,
    pub cidade: String,
    pub bairro: String,
    pub email1: String,
    pub email2: String,
    pub telefone1: String,
    pub telefone2: String,
    pub site: String,
    pub contato: String,
    pub contato_email: String,
    pub contato_telefone: String,
    pub representante_id: Option<i64>,
    // Só leitura (montados na lista).
    pub representante_nome: String,
    pub representante_na_lixeira: bool,
    pub documento_em_dobro: bool,
}

/// Colunas de texto, na ordem de `Cliente::textos` (o código é a última: não muda ao editar).
const TEXTOS: [&str; 28] = [
    "razao_social", "nome_fantasia", "cpf", "cnpj", "ie", "inscricao_municipal", "rg", "estado_civil", "sexo", "data_nascimento",
    "nacionalidade", "naturalidade", "endereco", "numero", "complemento", "cep", "uf", "cidade", "bairro", "email1", "email2",
    "telefone1", "telefone2", "site", "contato", "contato_email", "contato_telefone", "codigo",
];

impl Cliente {
    fn textos(&self) -> [&String; 28] {
        [
            &self.razao_social, &self.nome_fantasia, &self.cpf, &self.cnpj, &self.ie, &self.inscricao_municipal, &self.rg,
            &self.estado_civil, &self.sexo, &self.data_nascimento, &self.nacionalidade, &self.naturalidade, &self.endereco,
            &self.numero, &self.complemento, &self.cep, &self.uf, &self.cidade, &self.bairro, &self.email1, &self.email2,
            &self.telefone1, &self.telefone2, &self.site, &self.contato, &self.contato_email, &self.contato_telefone, &self.codigo,
        ]
    }

    fn textos_mut(&mut self) -> [&mut String; 28] {
        [
            &mut self.razao_social, &mut self.nome_fantasia, &mut self.cpf, &mut self.cnpj, &mut self.ie, &mut self.inscricao_municipal,
            &mut self.rg, &mut self.estado_civil, &mut self.sexo, &mut self.data_nascimento, &mut self.nacionalidade,
            &mut self.naturalidade, &mut self.endereco, &mut self.numero, &mut self.complemento, &mut self.cep, &mut self.uf,
            &mut self.cidade, &mut self.bairro, &mut self.email1, &mut self.email2, &mut self.telefone1, &mut self.telefone2,
            &mut self.site, &mut self.contato, &mut self.contato_email, &mut self.contato_telefone, &mut self.codigo,
        ]
    }

    fn ler(l: &Row) -> rusqlite::Result<Cliente> {
        let mut c = Cliente {
            id: l.get(0)?,
            tipo_cliente: l.get(1)?,
            ativo: l.get::<_, i64>(2)? != 0,
            representante_id: l.get(3)?,
            representante_nome: l.get(4)?,
            representante_na_lixeira: l.get(5)?,
            ..Default::default()
        };
        for (i, campo) in c.textos_mut().into_iter().enumerate() {
            *campo = l.get(6 + i)?;
        }
        Ok(c)
    }
}

fn select() -> String {
    format!(
        "SELECT c.id, c.tipo_cliente, c.ativo, c.representante_id, coalesce(r.nome, ''), coalesce(r.excluido_em, '') <> '', {}
         FROM clientes c LEFT JOIN representantes r ON r.id = c.representante_id",
        TEXTOS.map(|t| format!("c.{t}")).join(", ")
    )
}

/// Regra 7: por razão social, ativos e inativos; quem está na Lixeira some.
fn listar(con: &Connection) -> Result<Vec<Cliente>, String> {
    let em_dobro: HashSet<i64> = documentos_em_dobro(con)?.into_values().flatten().collect();
    let mut st = con.prepare(&format!("{} WHERE c.excluido_em = '' ORDER BY c.razao_social", select())).map_err(|e| e.to_string())?;
    let l = st
        .query_map([], |l| {
            let mut c = Cliente::ler(l)?;
            c.documento_em_dobro = em_dobro.contains(&c.id);
            Ok(c)
        })
        .map_err(|e| e.to_string())?;
    l.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

pub(crate) fn buscar(con: &Connection, id: i64) -> Result<Cliente, String> {
    con.query_row(&format!("{} WHERE c.id = ?1 AND c.excluido_em = ''", select()), [id], Cliente::ler)
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Este cliente não está mais na lista: ele pode ter ido para a Lixeira.".to_string())
}

/// CPF/CNPJ (só dígitos) → clientes fora da Lixeira que o usam, quando são dois ou mais.
fn documentos_em_dobro(con: &Connection) -> Result<HashMap<String, Vec<i64>>, String> {
    let mut st = con.prepare("SELECT id, cpf, cnpj FROM clientes WHERE excluido_em = ''").map_err(|e| e.to_string())?;
    let mut por_doc: HashMap<String, Vec<i64>> = HashMap::new();
    for l in st.query_map([], |l| Ok((l.get::<_, i64>(0)?, l.get::<_, String>(1)?, l.get::<_, String>(2)?))).map_err(|e| e.to_string())? {
        let (id, cpf, cnpj) = l.map_err(|e| e.to_string())?;
        for d in [digitos(&cpf), digitos(&cnpj)] {
            let ids = por_doc.entry(d).or_default();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    por_doc.retain(|d, ids| !d.is_empty() && ids.len() > 1);
    Ok(por_doc)
}

// ——— Código (regra 1) ———

/// '492' e '0492' valem 492; código com letra não ocupa número.
pub(crate) fn valor_numerico(codigo: &str) -> Option<u32> {
    let t = codigo.trim();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit())).then(|| t.parse().ok()).flatten()
}

/// Números ocupados por qualquer cliente, inclusive na Lixeira (a chave continua ocupada, 5.18).
pub(crate) fn codigos_ocupados(con: &Connection) -> Result<HashSet<u32>, String> {
    let mut st = con.prepare("SELECT codigo FROM clientes").map_err(|e| e.to_string())?;
    let l = st.query_map([], |l| l.get::<_, String>(0)).map_err(|e| e.to_string())?;
    let mut ocupados = HashSet::new();
    for c in l {
        ocupados.extend(valor_numerico(&c.map_err(|e| e.to_string())?));
    }
    Ok(ocupados)
}

/// O menor número livre de 0000 a 9999, com 4 dígitos (Q-CL4).
pub(crate) fn menor_livre(ocupados: &HashSet<u32>) -> Result<String, String> {
    (0..=9999u32)
        .find(|n| !ocupados.contains(n))
        .map(|n| format!("{n:04}"))
        .ok_or_else(|| "Todos os códigos de 0000 a 9999 já estão em uso. Exclua de vez da Lixeira os clientes que não servem mais.".into())
}

/// Ficha nova: Jurídica, Ativo, Nacionalidade 'BRASILEIRA' e o menor código livre (regras 1 e 5).
fn novo(con: &Connection) -> Result<Cliente, String> {
    Ok(Cliente {
        codigo: menor_livre(&codigos_ocupados(con)?)?,
        tipo_cliente: JURIDICA,
        ativo: true,
        nacionalidade: "BRASILEIRA".into(),
        ..Default::default()
    })
}

// ——— CPF/CNPJ (regras 2 e 3) ———

/// Só os dígitos, cortando o excesso (CPF 11, CNPJ 14).
fn documento_do_tipo(tipo: i64, texto: &str) -> String {
    digitos(texto).chars().take(if tipo == FISICA { 11 } else { 14 }).collect()
}

/// Máscara de exibição: CPF '000.000.000-00', CNPJ '00.000.000/0000-00'; outro tamanho fica como está.
pub(crate) fn documento_formatado(texto: &str) -> String {
    let d = digitos(texto);
    match d.len() {
        11 => format!("{}.{}.{}-{}", &d[..3], &d[3..6], &d[6..9], &d[9..]),
        14 => format!("{}.{}.{}/{}-{}", &d[..2], &d[2..5], &d[5..8], &d[8..12], &d[12..]),
        _ => texto.to_string(),
    }
}

fn digito_verificador(d: &[u32], pesos: impl Iterator<Item = u32>) -> u32 {
    let resto = d.iter().zip(pesos).map(|(a, p)| a * p).sum::<u32>() % 11;
    if resto < 2 { 0 } else { 11 - resto }
}

/// Dígitos verificadores de CPF (11) ou CNPJ (14). Sequências repetidas ('000...') não valem.
fn documento_valido(d: &str) -> bool {
    let n: Vec<u32> = d.chars().filter_map(|c| c.to_digit(10)).collect();
    if n.len() != d.len() || n.windows(2).all(|w| w[0] == w[1]) {
        return false;
    }
    match n.len() {
        11 => digito_verificador(&n[..9], (2..=10).rev()) == n[9] && digito_verificador(&n[..10], (2..=11).rev()) == n[10],
        14 => {
            let pesos = |k: usize| [6u32, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2].into_iter().skip(13 - k);
            digito_verificador(&n[..12], pesos(12)) == n[12] && digito_verificador(&n[..13], pesos(13)) == n[13]
        }
        _ => false,
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Dono {
    pub id: i64,
    pub codigo: String,
    pub razao_social: String,
    pub na_lixeira: bool,
}

/// Outro cliente com os mesmos dígitos em cpf OU cnpj (inclusive gravados com pontuação ou na Lixeira).
pub(crate) fn dono_do_documento(con: &Connection, doc: &str, ignorar: i64) -> Result<Option<Dono>, String> {
    if doc.is_empty() {
        return Ok(None);
    }
    let mut st = con
        .prepare("SELECT id, codigo, razao_social, excluido_em <> '', cpf, cnpj FROM clientes WHERE id <> ?1 ORDER BY excluido_em <> '', id")
        .map_err(|e| e.to_string())?;
    let l = st
        .query_map([ignorar], |l| {
            Ok((Dono { id: l.get(0)?, codigo: l.get(1)?, razao_social: l.get(2)?, na_lixeira: l.get(3)? }, l.get::<_, String>(4)?, l.get::<_, String>(5)?))
        })
        .map_err(|e| e.to_string())?;
    for r in l {
        let (dono, cpf, cnpj) = r.map_err(|e| e.to_string())?;
        if digitos(&cpf) == doc || digitos(&cnpj) == doc {
            return Ok(Some(dono));
        }
    }
    Ok(None)
}

#[derive(Serialize, Debug)]
pub struct Conferencia {
    pub digitos: String,
    pub completo: bool,
    /// Dígitos verificadores certos (Q-CL3: errado só avisa).
    pub valido: bool,
    pub dono: Option<Dono>,
}

fn conferir_documento(con: &Connection, tipo: i64, texto: &str, ignorar: i64) -> Result<Conferencia, String> {
    let d = documento_do_tipo(tipo, texto);
    let completo = d.len() == if tipo == FISICA { 11 } else { 14 };
    Ok(Conferencia { valido: completo && documento_valido(&d), completo, dono: dono_do_documento(con, &d, ignorar)?, digitos: d })
}

fn frase_dono(tipo: i64, d: &Dono) -> String {
    let rotulo = if tipo == FISICA { "CPF" } else { "CNPJ" };
    if d.na_lixeira {
        format!("Este {rotulo} é do cliente {}, que está na Lixeira.", d.codigo)
    } else {
        format!("Este {rotulo} já é do cliente {} · {}. Não dá para cadastrar o mesmo {rotulo} duas vezes.", d.codigo, d.razao_social)
    }
}

// ——— Salvar ———

#[derive(Serialize, Debug, PartialEq)]
pub struct Salvo {
    pub id: i64,
    pub codigo: String,
    /// Q-CL8: comissões com a razão social antiga (elas não mudam sozinhas).
    pub comissoes_nome_antigo: i64,
}

/// Valida tudo antes de gravar qualquer coisa (regras 2–6); só razão social é obrigatória.
fn salvar(con: &Connection, mut c: Cliente) -> Result<Salvo, String> {
    for t in c.textos_mut() {
        *t = t.trim().to_string();
    }
    if c.tipo_cliente != FISICA {
        c.tipo_cliente = JURIDICA;
    }
    // Grava só o documento do tipo escolhido, em dígitos.
    let (cpf, cnpj) = (documento_do_tipo(FISICA, &c.cpf), documento_do_tipo(JURIDICA, &c.cnpj));
    (c.cpf, c.cnpj) = if c.tipo_cliente == FISICA { (cpf, String::new()) } else { (String::new(), cnpj) };
    if c.razao_social.is_empty() {
        return Err(if c.tipo_cliente == FISICA { "Preencha o nome completo para salvar." } else { "Preencha a razão social para salvar." }.into());
    }
    if !c.data_nascimento.is_empty() && datas::ler_iso(&c.data_nascimento).is_none() {
        return Err("A data de nascimento não é uma data. Digite no formato dd/mm/aaaa ou deixe em branco.".into());
    }
    if !["", "Masculino", "Feminino"].contains(&c.sexo.as_str()) {
        return Err("Sexo: escolha Masculino, Feminino ou deixe em branco.".into());
    }
    let doc = if c.tipo_cliente == FISICA { &c.cpf } else { &c.cnpj };
    if let Some(d) = dono_do_documento(con, doc, c.id)? {
        return Err(frase_dono(c.tipo_cliente, &d));
    }
    let falhou = |e: rusqlite::Error| crate::comum::erro::com_detalhes("Não consegui salvar o cliente. Nada foi alterado.", &e.to_string());
    if c.id == 0 {
        // O código foi gerado ao abrir o formulário; se alguém ocupou o número nesse meio-tempo, fica o próximo livre.
        let ocupados = codigos_ocupados(con)?;
        if valor_numerico(&c.codigo).is_none_or(|n| n > 9999 || ocupados.contains(&n)) {
            c.codigo = menor_livre(&ocupados)?;
        }
        let mut valores: Vec<&dyn rusqlite::ToSql> = vec![&c.tipo_cliente, &c.representante_id];
        valores.extend(c.textos().map(|t| t as &dyn rusqlite::ToSql));
        let sql = format!(
            "INSERT INTO clientes (ativo, tipo_cliente, representante_id, {}) VALUES (1, ?1, ?2, {}) RETURNING id",
            TEXTOS.join(", "),
            (3..3 + TEXTOS.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ")
        );
        let id = con.query_row(&sql, valores.as_slice(), |l| l.get(0)).map_err(falhou)?;
        return Ok(Salvo { id, codigo: c.codigo, comissoes_nome_antigo: 0 });
    }
    let atual = buscar(con, c.id)?;
    // Código nunca muda depois de criado; ativo muda só por Desativar/Reativar.
    let mut valores: Vec<&dyn rusqlite::ToSql> = vec![&c.tipo_cliente, &c.representante_id];
    valores.extend(c.textos()[..TEXTOS.len() - 1].iter().map(|t| *t as &dyn rusqlite::ToSql));
    valores.push(&c.id);
    let sql = format!(
        "UPDATE clientes SET tipo_cliente = ?1, representante_id = ?2, {} WHERE id = ?{} AND excluido_em = ''",
        TEXTOS[..TEXTOS.len() - 1].iter().enumerate().map(|(i, t)| format!("{t} = ?{}", i + 3)).collect::<Vec<_>>().join(", "),
        TEXTOS.len() + 2
    );
    con.execute(&sql, valores.as_slice()).map_err(falhou)?;
    let comissoes_nome_antigo = if atual.razao_social.trim() == c.razao_social {
        0
    } else {
        con.query_row(
            "SELECT COUNT(*) FROM comissoes WHERE excluido_em = '' AND lower(trim(cliente)) = lower(?1)",
            [atual.razao_social.trim()],
            |l| l.get(0),
        )
        .map_err(|e| e.to_string())?
    };
    Ok(Salvo { id: c.id, codigo: atual.codigo, comissoes_nome_antigo })
}

/// Desativar / Reativar (reversível, com Desfazer na tela).
fn ativar(con: &Connection, ids: &[i64], ativo: bool) -> Result<(), String> {
    for id in ids {
        con.execute("UPDATE clientes SET ativo = ?1 WHERE id = ?2 AND excluido_em = ''", params![ativo as i64, id]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ——— Representantes ———

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Representante {
    pub id: i64,
    pub nome: String,
    pub email: String,
    pub telefone1: String,
    pub telefone2: String,
    /// Clientes fora da Lixeira com este representante.
    pub clientes: i64,
    /// Sem e-mail e sem telefones.
    pub incompleto: bool,
}

fn representantes(con: &Connection) -> Result<Vec<Representante>, String> {
    let mut st = con
        .prepare(
            "SELECT r.id, r.nome, r.email, r.telefone1, r.telefone2,
                (SELECT COUNT(*) FROM clientes c WHERE c.representante_id = r.id AND c.excluido_em = '')
             FROM representantes r WHERE r.excluido_em = '' ORDER BY r.nome",
        )
        .map_err(|e| e.to_string())?;
    let l = st
        .query_map([], |l| {
            let r = Representante { id: l.get(0)?, nome: l.get(1)?, email: l.get(2)?, telefone1: l.get(3)?, telefone2: l.get(4)?, clientes: l.get(5)?, incompleto: false };
            Ok(Representante { incompleto: [&r.email, &r.telefone1, &r.telefone2].iter().all(|t| t.trim().is_empty()), ..r })
        })
        .map_err(|e| e.to_string())?;
    l.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// Regra 4: só o nome é obrigatório; tudo com Trim.
fn salvar_representante(con: &Connection, r: Representante) -> Result<i64, String> {
    let [nome, email, t1, t2] = [&r.nome, &r.email, &r.telefone1, &r.telefone2].map(|t| t.trim());
    if nome.is_empty() {
        return Err("Preencha o nome para salvar.".into());
    }
    let falhou = |e: rusqlite::Error| crate::comum::erro::com_detalhes("Não consegui salvar o representante. Nada foi alterado.", &e.to_string());
    if r.id == 0 {
        con.query_row("INSERT INTO representantes (nome, email, telefone1, telefone2) VALUES (?1, ?2, ?3, ?4) RETURNING id", [nome, email, t1, t2], |l| l.get(0))
            .map_err(falhou)
    } else {
        con.execute(
            "UPDATE representantes SET nome = ?1, email = ?2, telefone1 = ?3, telefone2 = ?4 WHERE id = ?5 AND excluido_em = ''",
            params![nome, email, t1, t2, r.id],
        )
        .map_err(falhou)?;
        Ok(r.id)
    }
}

// ——— Início ———

pub fn pendencias(con: &Connection, _hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let mut p = Vec::new();
    let incompletos = representantes(con)?.iter().filter(|r| r.incompleto).count() as i64;
    if incompletos > 0 {
        p.push(Pendencia {
            modulo: "clientes",
            frase: format!("{} sem e-mail nem telefone", plural(incompletos, "representante", "representantes")),
            valor: None,
            tom: "aviso",
            acao: "Ver",
            filtro: Some("representantes-incompletos".into()),
        });
    }
    let em_dobro = documentos_em_dobro(con)?.len() as i64;
    if em_dobro > 0 {
        p.push(Pendencia {
            modulo: "clientes",
            frase: format!("{} em dobro", plural(em_dobro, "CPF/CNPJ cadastrado", "CPFs/CNPJs cadastrados")),
            valor: None,
            tom: "aviso",
            acao: "Ver",
            filtro: Some("documento-em-dobro".into()),
        });
    }
    Ok(p)
}

// ——— Despachante ———

#[derive(Serialize)]
struct Lista {
    clientes: Vec<Cliente>,
    representantes: Vec<Representante>,
}

#[tauri::command]
pub async fn clientes(_app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        "listar" => json(db::no_banco(|con| Ok(Lista { clientes: listar(con)?, representantes: representantes(con)? })).await?),
        "novo" => json(db::no_banco(novo).await?),
        "conferir_documento" => {
            let (tipo, documento, ignorar): (i64, String, i64) = (arg(&args, "tipo")?, arg(&args, "documento")?, arg(&args, "ignorar")?);
            json(db::no_banco(move |con| conferir_documento(con, tipo, &documento, ignorar)).await?)
        }
        "salvar" => {
            let c: Cliente = arg(&args, "cliente")?;
            json(db::no_banco(move |con| salvar(con, c)).await?)
        }
        "ativar" => {
            let (ids, ativo): (Vec<i64>, bool) = (arg(&args, "ids")?, arg(&args, "ativo")?);
            json(db::no_banco(move |con| ativar(con, &ids, ativo)).await?)
        }
        "salvar_representante" => {
            let r: Representante = arg(&args, "representante")?;
            json(db::no_banco(move |con| salvar_representante(con, r)).await?)
        }
        "consultar_cep" => json(consulta::cep(&arg::<String>(&args, "cep")?).await?),
        "consultar_cnpj" => json(consulta::cnpj(&arg::<String>(&args, "cnpj")?).await?),
        "gerar_ficha" => {
            let id: i64 = arg(&args, "id")?;
            json(db::no_banco(move |con| ficha::gerar(con, id)).await?)
        }
        "imprimir" => {
            let caminho: String = arg(&args, "caminho")?;
            json(tauri::async_runtime::spawn_blocking(move || ficha::imprimir(&caminho)).await.map_err(|e| e.to_string())??)
        }
        "pasta_fichas" => {
            let pasta = ficha::pasta();
            std::fs::create_dir_all(&pasta).map_err(|e| crate::comum::erro::com_detalhes("A pasta das fichas não pôde ser criada.", &e.to_string()))?;
            json(pasta.display().to_string())
        }
        "ler_importacao" => {
            let caminho: PathBuf = arg(&args, "caminho")?;
            json(db::no_banco(move |con| importar::previa(con, &caminho)).await?)
        }
        "importar" => {
            let caminho: PathBuf = arg(&args, "caminho")?;
            json(db::no_banco(move |con| importar::importar(con, &caminho)).await?)
        }
        "desfazer_importacao" => {
            let imp: importar::Resultado = arg(&args, "importacao")?;
            json(db::no_banco(move |con| importar::desfazer(con, &imp)).await?)
        }
        _ => Err(desconhecida("Clientes", &acao)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::lixeira;

    // Dados fictícios (regra 19). CPF/CNPJ de exemplo com dígitos verificadores corretos.
    const CPF: &str = "11144477735";
    const CNPJ: &str = "11222333000181";

    fn cliente(razao: &str) -> Cliente {
        Cliente { razao_social: razao.into(), tipo_cliente: JURIDICA, ..Default::default() }
    }

    #[test]
    fn regra_1_codigo_menor_livre() {
        let con = db::banco_de_teste();
        assert_eq!(novo(&con).unwrap().codigo, "0000");
        // '1' ocupa 0001, '00003' ocupa 0003; código com letra não ocupa número; quem está na Lixeira continua ocupando.
        con.execute_batch("INSERT INTO clientes (id, codigo, razao_social) VALUES (1, '0000', 'A'), (2, '1', 'B'), (3, '0002X', 'C'), (4, '00003', 'D');")
            .unwrap();
        assert_eq!(novo(&con).unwrap().codigo, "0002");
        lixeira::excluir(&con, "clientes", &[2]).unwrap();
        assert_eq!(novo(&con).unwrap().codigo, "0002");
        let tudo: HashSet<u32> = (0..=9999).collect();
        assert!(menor_livre(&tudo).unwrap_err().starts_with("Todos os códigos"));
        assert_eq!(valor_numerico(" 492 "), Some(492));
        assert_eq!(valor_numerico("49a"), None);

        // Ao salvar: o código gerado é o gravado; se foi ocupado no meio-tempo, vem o próximo livre.
        let mut c = cliente("Novo");
        c.codigo = "0002".into();
        assert_eq!(salvar(&con, c.clone()).unwrap().codigo, "0002");
        assert_eq!(salvar(&con, c).unwrap().codigo, "0004");
    }

    #[test]
    fn regra_1_codigo_nao_muda_ao_editar() {
        let con = db::banco_de_teste();
        let s = salvar(&con, Cliente { codigo: "0000".into(), ..cliente("A") }).unwrap();
        let mut c = buscar(&con, s.id).unwrap();
        c.codigo = "9999".into();
        assert_eq!(salvar(&con, c).unwrap().codigo, "0000");
        assert_eq!(buscar(&con, s.id).unwrap().codigo, "0000");
    }

    #[test]
    fn regras_2_e_3_documento_so_digitos_e_duplicidade_bloqueia() {
        let con = db::banco_de_teste();
        // Documento antigo gravado com pontuação (migração cpf_cnpj) também conta.
        con.execute_batch("INSERT INTO clientes (id, codigo, razao_social, cnpj) VALUES (1, '0001', 'Antigo', '11.222.333/0001-81');").unwrap();
        let c = Cliente { codigo: "0002".into(), cnpj: "11.222.333/0001-81".into(), ..cliente("Novo") };
        assert_eq!(salvar(&con, c.clone()).unwrap_err(), "Este CNPJ já é do cliente 0001 · Antigo. Não dá para cadastrar o mesmo CNPJ duas vezes.");
        // O próprio cliente não conta; o excesso é cortado.
        let mut proprio = buscar(&con, 1).unwrap();
        proprio.cnpj = "11222333000181999".into();
        salvar(&con, proprio).unwrap();
        assert_eq!(buscar(&con, 1).unwrap().cnpj, CNPJ);
        // Na Lixeira continua ocupado.
        lixeira::excluir(&con, "clientes", &[1]).unwrap();
        assert_eq!(salvar(&con, c).unwrap_err(), "Este CNPJ é do cliente 0001, que está na Lixeira.");
        // Compara com cpf OU cnpj do outro cliente.
        con.execute_batch(&format!("INSERT INTO clientes (codigo, razao_social, cnpj) VALUES ('0009', 'Legado', '{CPF}')")).unwrap();
        let pf = Cliente { tipo_cliente: FISICA, cpf: "111.444.777-35".into(), cnpj: CNPJ.into(), ..cliente("Pessoa") };
        assert!(salvar(&con, pf).unwrap_err().starts_with("Este CPF já é do cliente 0009"));
        // Documento vazio é permitido, quantas vezes for.
        salvar(&con, cliente("Sem doc 1")).unwrap();
        salvar(&con, cliente("Sem doc 2")).unwrap();
    }

    #[test]
    fn regras_4_5_e_6_validacao_tipo_e_campos() {
        let con = db::banco_de_teste();
        assert_eq!(salvar(&con, cliente("   ")).unwrap_err(), "Preencha a razão social para salvar.");
        assert_eq!(salvar(&con, Cliente { tipo_cliente: FISICA, ..cliente("") }).unwrap_err(), "Preencha o nome completo para salvar.");
        let n = novo(&con).unwrap();
        assert_eq!((n.tipo_cliente, n.ativo, n.nacionalidade.as_str()), (JURIDICA, true, "BRASILEIRA"));
        // Grava só o documento do tipo escolhido; campos com Trim.
        let s = salvar(&con, Cliente { tipo_cliente: FISICA, cpf: CPF.into(), cnpj: CNPJ.into(), estado_civil: " Casado(a) ".into(), ..cliente(" Ana ") }).unwrap();
        let c = buscar(&con, s.id).unwrap();
        assert_eq!((c.cpf.as_str(), c.cnpj.as_str(), c.razao_social.as_str(), c.estado_civil.as_str(), c.ativo), (CPF, "", "Ana", "Casado(a)", true));
        // Estado civil aceita texto livre; sexo só '', Masculino ou Feminino; nascimento ISO ou vazio.
        salvar(&con, Cliente { id: s.id, tipo_cliente: FISICA, estado_civil: "Separado".into(), data_nascimento: "1990-02-28".into(), ..cliente("Ana") }).unwrap();
        assert!(salvar(&con, Cliente { id: s.id, sexo: "X".into(), ..cliente("Ana") }).is_err());
        assert!(salvar(&con, Cliente { id: s.id, data_nascimento: "28/02/1990".into(), ..cliente("Ana") }).unwrap_err().starts_with("A data de nascimento"));
        // Representante só com nome; Trim.
        assert_eq!(salvar_representante(&con, Representante { nome: "  ".into(), ..Default::default() }).unwrap_err(), "Preencha o nome para salvar.");
        let r = salvar_representante(&con, Representante { nome: " João ".into(), ..Default::default() }).unwrap();
        assert_eq!(representantes(&con).unwrap()[0].nome, "João");
        assert!(representantes(&con).unwrap()[0].incompleto);
        salvar_representante(&con, Representante { id: r, nome: "João".into(), telefone2: "1".into(), ..Default::default() }).unwrap();
        assert!(!representantes(&con).unwrap()[0].incompleto);
    }

    #[test]
    fn digitos_verificadores_so_avisam() {
        assert!(documento_valido(CPF));
        assert!(documento_valido(CNPJ));
        assert!(!documento_valido("11144477736"));
        assert!(!documento_valido("11222333000182"));
        assert!(!documento_valido("00000000000"));
        let con = db::banco_de_teste();
        let c = conferir_documento(&con, JURIDICA, "11.222.333/0001-82", 0).unwrap();
        assert_eq!((c.completo, c.valido, c.digitos.as_str()), (true, false, "11222333000182"));
        // Inválido não impede salvar (Q-CL3).
        salvar(&con, Cliente { cnpj: "11222333000182".into(), ..cliente("X") }).unwrap();
        assert!(!conferir_documento(&con, FISICA, "111.444", 0).unwrap().completo);
        assert_eq!(documento_formatado(CNPJ), "11.222.333/0001-81");
        assert_eq!(documento_formatado("111.444.777-35"), "111.444.777-35");
        assert_eq!(documento_formatado("123"), "123");
    }

    #[test]
    fn regras_7_e_8_lista_por_razao_social_com_inativos_e_sem_lixeira() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO representantes (id, nome) VALUES (1, 'Rep');
             INSERT INTO clientes (id, codigo, razao_social, ativo, representante_id) VALUES
                (1, '1', 'Beta', 1, 1), (2, '2', 'Alfa', 0, NULL), (3, '3', 'Gama', 1, NULL);",
        )
        .unwrap();
        lixeira::excluir(&con, "clientes", &[3]).unwrap();
        let l = listar(&con).unwrap();
        assert_eq!(l.iter().map(|c| (c.razao_social.as_str(), c.ativo)).collect::<Vec<_>>(), vec![("Alfa", false), ("Beta", true)]);
        // Representante na Lixeira aparece marcado; os clientes continuam com ele até o prazo.
        lixeira::excluir(&con, "representantes", &[1]).unwrap();
        let beta = listar(&con).unwrap().into_iter().find(|c| c.id == 1).unwrap();
        assert_eq!((beta.representante_nome.as_str(), beta.representante_na_lixeira), ("Rep", true));
        assert!(representantes(&con).unwrap().is_empty());
        // Desativar e reativar.
        ativar(&con, &[1], false).unwrap();
        assert!(!buscar(&con, 1).unwrap().ativo);
        ativar(&con, &[1], true).unwrap();
        assert!(buscar(&con, 1).unwrap().ativo);
    }

    #[test]
    fn regra_18_renomear_avisa_mas_nao_muda_comissoes() {
        let con = db::banco_de_teste();
        let s = salvar(&con, Cliente { codigo: "0000".into(), ..cliente("Loja Velha") }).unwrap();
        con.execute_batch("INSERT INTO comissoes (cliente, vencimento) VALUES ('Loja Velha', '2026-01-01'), (' loja velha ', '2026-02-01'), ('Outra', '2026-01-01');")
            .unwrap();
        let mut c = buscar(&con, s.id).unwrap();
        assert_eq!(salvar(&con, c.clone()).unwrap().comissoes_nome_antigo, 0);
        c.razao_social = "Loja Nova".into();
        assert_eq!(salvar(&con, c).unwrap().comissoes_nome_antigo, 2);
        let n: i64 = con.query_row("SELECT COUNT(*) FROM comissoes WHERE cliente = 'Loja Velha'", [], |l| l.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn pendencias_representantes_incompletos_e_documento_em_dobro() {
        let con = db::banco_de_teste();
        assert!(pendencias(&con, datas::hoje()).unwrap().is_empty());
        con.execute_batch(&format!(
            "INSERT INTO representantes (nome, email) VALUES ('A', ''), ('B', ''), ('C', 'c@x');
             INSERT INTO clientes (id, codigo, razao_social, cnpj, cpf) VALUES
                (1, '1', 'X', '{CNPJ}', ''), (2, '2', 'Y', '11.222.333/0001-81', ''), (3, '3', 'Z', '', '{CPF}'), (4, '4', 'W', '{CPF}', '');"
        ))
        .unwrap();
        let p = pendencias(&con, datas::hoje()).unwrap();
        assert_eq!(
            p.iter().map(|p| (p.frase.as_str(), p.filtro.as_deref())).collect::<Vec<_>>(),
            vec![("2 representantes sem e-mail nem telefone", Some("representantes-incompletos")), ("2 CPFs/CNPJs cadastrados em dobro", Some("documento-em-dobro"))]
        );
        assert!(listar(&con).unwrap().iter().all(|c| c.documento_em_dobro));
        // Quem está na Lixeira não entra na conta.
        lixeira::excluir(&con, "clientes", &[1, 3]).unwrap();
        assert_eq!(pendencias(&con, datas::hoje()).unwrap().len(), 1);
    }
}
