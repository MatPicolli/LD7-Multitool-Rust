//! Busca de endereço pelo CEP (ViaCEP) e de empresa pelo CNPJ em 4 serviços ao mesmo tempo,
//! com o resultado mais comum campo a campo (ServicoCep.cs, ServicoCnpj.cs; spec 6.3 regras 9–12).

use std::time::Instant;

use serde::Serialize;
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::comum::{dinheiro, erro, http, texto::digitos};

// ——— CEP ———

#[derive(Serialize, Debug, PartialEq)]
pub struct Endereco {
    pub endereco: String,
    pub bairro: String,
    pub cidade: String,
    pub uf: String,
    /// 00000-000
    pub cep: String,
}

pub async fn cep(texto: &str) -> Result<Endereco, String> {
    cep_em("https://viacep.com.br/ws", texto).await
}

const CEP_NAO_ACHADO: &str = "Não achamos esse CEP. Confira os números ou preencha o endereço à mão.";

async fn cep_em(base: &str, texto: &str) -> Result<Endereco, String> {
    let d = digitos(texto);
    if d.len() != 8 {
        return Err("CEP incompleto: digite os 8 números.".into());
    }
    let cliente = http::cliente(10)?;
    let r = cliente.get(format!("{base}/{d}/json/")).send().await.map_err(|e| {
        let frase = if e.is_timeout() {
            "A busca do CEP demorou demais. Preencha o endereço à mão ou tente de novo."
        } else {
            "Sem conexão com a internet. Preencha o endereço à mão ou tente de novo."
        };
        erro::com_detalhes(frase, &e.to_string())
    })?;
    let status = r.status();
    if status.as_u16() == 400 || status.as_u16() == 404 {
        return Err(CEP_NAO_ACHADO.into());
    }
    if !status.is_success() {
        return Err(erro::com_detalhes("O serviço de CEP não respondeu direito. Preencha o endereço à mão ou tente de novo.", &status.to_string()));
    }
    let v: Value = r.json().await.map_err(|e| erro::com_detalhes(CEP_NAO_ACHADO, &e.to_string()))?;
    ler_viacep(&v).ok_or_else(|| CEP_NAO_ACHADO.into())
}

/// Regra 12: endereço, bairro, cidade e estado em MAIÚSCULAS; CEP 00000-000; número e complemento não mudam.
fn ler_viacep(v: &Value) -> Option<Endereco> {
    if v.get("erro").is_some() {
        return None;
    }
    let cep = digitos(&texto(v, "cep"));
    Some(Endereco {
        endereco: texto(v, "logradouro").to_uppercase(),
        bairro: texto(v, "bairro").to_uppercase(),
        cidade: texto(v, "localidade").to_uppercase(),
        uf: texto(v, "uf").to_uppercase(),
        cep: if cep.len() == 8 { format!("{}-{}", &cep[..5], &cep[5..]) } else { texto(v, "cep") },
    })
}

// ——— CNPJ ———

/// Os campos de uma empresa, na ordem do comparativo.
pub const ROTULOS: [&str; 17] = [
    "Razão social", "Nome fantasia", "Situação na Receita", "Abertura", "Natureza jurídica", "CNAE principal", "Porte",
    "Capital social", "Endereço", "Número", "Complemento", "Bairro", "CEP", "Cidade", "Estado", "Telefone", "E-mail",
];
const SITUACAO: usize = 2;

/// Campo do comparativo → coluna do cliente, com a transformação da regra 11 ao aplicar.
/// `so_se_vier`: CEP, telefone e e-mail não apagam o que já existe.
const APLICAR: [(usize, &str, bool, bool); 11] = [
    // (índice, coluna, maiúsculas, só se vier preenchido)
    (0, "razao_social", false, false),
    (1, "nome_fantasia", false, false),
    (8, "endereco", true, false),
    (9, "numero", false, false),
    (10, "complemento", true, false),
    (11, "bairro", true, false),
    (12, "cep", false, true),
    (13, "cidade", true, false),
    (14, "uf", true, false),
    (15, "telefone1", false, true),
    (16, "email1", false, true),
];

type Dados = [String; 17];

#[derive(Clone, Copy)]
enum Formato {
    /// BrasilAPI e Minha Receita (o dump da Receita Federal).
    Receita,
    ReceitaWs,
    CnpjWs,
}

const FONTES: [(&str, &str, Formato); 4] = [
    ("BrasilAPI", "https://brasilapi.com.br/api/cnpj/v1/", Formato::Receita),
    ("ReceitaWS", "https://receitaws.com.br/v1/cnpj/", Formato::ReceitaWs),
    ("CNPJ.ws", "https://publica.cnpj.ws/cnpj/", Formato::CnpjWs),
    ("Minha Receita", "https://minhareceita.org/", Formato::Receita),
];

#[derive(Serialize, Debug)]
pub struct Fonte {
    pub nome: String,
    /// Valores na ordem de ROTULOS; None se não respondeu ou não achou.
    pub valores: Option<Vec<String>>,
    /// Por que não veio ('não achou este CNPJ', 'não respondeu a tempo').
    pub erro: Option<String>,
    pub tempo_ms: u64,
    /// O que este serviço mudaria no cadastro ('Usar só esta fonte').
    pub propostas: Vec<Proposta>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Consolidado {
    pub valor: String,
    pub concordam: usize,
    pub total: usize,
}

#[derive(Serialize, Debug, PartialEq, Clone)]
pub struct Proposta {
    pub campo: &'static str,
    pub rotulo: &'static str,
    pub valor: String,
}

#[derive(Serialize, Debug)]
pub struct Consulta {
    pub rotulos: [&'static str; 17],
    pub fontes: Vec<Fonte>,
    pub consolidado: Vec<Consolidado>,
    /// O resultado mais comum, já com as transformações da regra 11.
    pub propostas: Vec<Proposta>,
    /// 'Os dados batem em 3 dos 4 serviços consultados.'
    pub resumo: String,
    /// 'Atenção: empresa com situação BAIXADA na Receita'
    pub alerta: Option<String>,
}

pub async fn cnpj(texto: &str) -> Result<Consulta, String> {
    let fontes: Vec<(String, String, Formato)> = FONTES.iter().map(|(n, u, f)| (n.to_string(), u.to_string(), *f)).collect();
    cnpj_em(fontes, texto).await
}

async fn cnpj_em(fontes: Vec<(String, String, Formato)>, texto: &str) -> Result<Consulta, String> {
    let d = digitos(texto);
    if d.len() != 14 {
        return Err("Faltam números no CNPJ: são 14.".into());
    }
    // Regra 9: 25 s, User-Agent (o cliente comum manda), as 4 em paralelo e o tempo de cada uma.
    let cliente = http::cliente(25)?;
    let tarefas: Vec<_> = fontes
        .into_iter()
        .map(|(nome, url, formato)| {
            let (c, d) = (cliente.clone(), d.clone());
            tauri::async_runtime::spawn(async move {
                let inicio = Instant::now();
                let r = buscar(&c, &format!("{url}{d}"), formato).await;
                (nome, r, inicio.elapsed().as_millis() as u64)
            })
        })
        .collect();
    let mut respostas = Vec::new();
    for t in tarefas {
        respostas.push(t.await.map_err(|e| e.to_string())?);
    }
    montar(respostas)
}

/// Ok(None) = o serviço respondeu que o CNPJ não existe (HTTP 404, ou ERROR da ReceitaWS), não é falha.
async fn buscar(c: &reqwest::Client, url: &str, formato: Formato) -> Result<Option<Dados>, String> {
    let r = c.get(url).header("Accept", "application/json").send().await.map_err(|e| motivo(&e))?;
    if r.status().as_u16() == 404 {
        return Ok(None);
    }
    let r = r.error_for_status().map_err(|e| motivo(&e))?;
    let v: Value = r.json().await.map_err(|e| format!("resposta ilegível ({e})"))?;
    match formato {
        Formato::Receita => Ok(Some(ler_receita(&v))),
        Formato::CnpjWs => Ok(Some(ler_cnpjws(&v))),
        Formato::ReceitaWs => ler_receitaws(&v),
    }
}

fn motivo(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "não respondeu a tempo".into()
    } else if let Some(s) = e.status() {
        if s.as_u16() == 429 { "estava ocupado (muitas consultas)".into() } else { format!("respondeu com o erro {}", s.as_u16()) }
    } else {
        "não respondeu (sem conexão?)".into()
    }
}

fn montar(respostas: Vec<(String, Result<Option<Dados>, String>, u64)>) -> Result<Consulta, String> {
    let fontes: Vec<Fonte> = respostas
        .into_iter()
        .map(|(nome, r, tempo_ms)| {
            let (valores, erro) = match r {
                Ok(Some(v)) => (Some(v.to_vec()), None),
                Ok(None) => (None, Some("não achou este CNPJ".to_string())),
                Err(e) => (None, Some(e)),
            };
            let propostas = valores.as_deref().map(propor).unwrap_or_default();
            Fonte { nome, valores, erro, tempo_ms, propostas }
        })
        .collect();
    let com_dados: Vec<&Vec<String>> = fontes.iter().filter_map(|f| f.valores.as_ref()).collect();
    if com_dados.is_empty() {
        let detalhe = fontes.iter().map(|f| format!("{}: {} ({} ms)", f.nome, f.erro.as_deref().unwrap_or(""), f.tempo_ms)).collect::<Vec<_>>().join("\n");
        let algum_nao_achou = fontes.iter().any(|f| f.erro.as_deref() == Some("não achou este CNPJ"));
        let frase = if algum_nao_achou {
            "Não achamos esse CNPJ na Receita. Confira os números ou preencha à mão."
        } else {
            "Sem conexão com a internet, ou os serviços da Receita estão fora do ar. Preencha à mão ou tente de novo daqui a pouco."
        };
        return Err(erro::com_detalhes(frase, &detalhe));
    }
    let consolidado: Vec<Consolidado> = (0..ROTULOS.len())
        .map(|i| {
            let (valor, concordam, total) = maioria(&com_dados.iter().map(|d| d[i].as_str()).collect::<Vec<_>>());
            Consolidado { valor, concordam, total }
        })
        .collect();
    let valores: Vec<String> = consolidado.iter().map(|c| c.valor.clone()).collect();
    let resumo = resumo(&fontes, &valores);
    let situacao = normalizar(&valores[SITUACAO]);
    let alerta = (!situacao.is_empty() && situacao != "ATIVA").then(|| format!("Atenção: empresa com situação {situacao} na Receita"));
    Ok(Consulta { rotulos: ROTULOS, propostas: propor(&valores), fontes, consolidado, resumo, alerta })
}

/// Quantos serviços batem com o resultado mais comum em todos os campos que vão para o cadastro.
fn resumo(fontes: &[Fonte], consolidado: &[String]) -> String {
    let total = fontes.len();
    let responderam = fontes.iter().filter(|f| f.valores.is_some()).count();
    if responderam < total {
        let nao_acharam = fontes.iter().filter(|f| f.erro.as_deref() == Some("não achou este CNPJ")).count();
        let mut t = format!("Dados de {responderam} dos {total} serviços");
        t += &match (nao_acharam, total - responderam - nao_acharam) {
            (0, _) => " (os outros não responderam).".to_string(),
            (_, 0) => " (os outros não acharam este CNPJ).".to_string(),
            (a, b) => format!(" ({a} não achou este CNPJ e {b} não respondeu)."),
        };
        return t;
    }
    let batem = fontes
        .iter()
        .filter_map(|f| f.valores.as_ref())
        .filter(|v| APLICAR.iter().all(|(i, ..)| v[*i].trim().is_empty() || normalizar(&v[*i]) == normalizar(&consolidado[*i])))
        .count();
    if batem == total {
        format!("Os dados batem nos {total} serviços consultados.")
    } else {
        format!("Os dados batem em {batem} dos {total} serviços consultados. Confira os campos marcados como diferente.")
    }
}

/// Regra 11: razão social e fantasia como vieram; endereço, complemento, bairro, cidade e estado em
/// MAIÚSCULAS; número como veio; CEP, telefone e e-mail só se não vierem vazios.
fn propor(v: &[String]) -> Vec<Proposta> {
    APLICAR
        .iter()
        .filter(|(i, _, _, so_se_vier)| !(*so_se_vier && v[*i].trim().is_empty()))
        .map(|(i, campo, maiusculas, _)| Proposta {
            campo,
            rotulo: ROTULOS[*i],
            valor: if *maiusculas { v[*i].to_uppercase() } else { v[*i].clone() },
        })
        .collect()
}

/// Regra 10: ignora vazios; agrupa pelo valor normalizado; vence o maior grupo; empate pela ordem
/// alfabética da chave; mostra a primeira grafia do grupo vencedor.
fn maioria(valores: &[&str]) -> (String, usize, usize) {
    let lista: Vec<&str> = valores.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).collect();
    let mut grupos: Vec<(String, &str, usize)> = Vec::new();
    for v in &lista {
        let k = normalizar(v);
        match grupos.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.2 += 1,
            None => grupos.push((k, v, 1)),
        }
    }
    match grupos.iter().max_by(|a, b| a.2.cmp(&b.2).then(b.0.cmp(&a.0))) {
        Some(g) => (g.1.to_string(), g.2, lista.len()),
        None => (String::new(), 0, 0),
    }
}

/// Maiúsculas, sem acento, espaços colapsados (ServicoCnpj.Normalizar).
pub fn normalizar(t: &str) -> String {
    t.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn texto(v: &Value, campo: &str) -> String {
    match v.get(campo) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(outro) => outro.to_string(),
    }
}

fn cnae(codigo: &str, descricao: &str) -> String {
    match (codigo.trim(), descricao.trim()) {
        ("", d) => d.to_string(),
        (c, "") => c.to_string(),
        (c, d) => format!("{c} - {d}"),
    }
}

fn data(valor: &str) -> String {
    valor.get(..10).and_then(crate::comum::datas::ler_iso).map(crate::comum::datas::br).unwrap_or_else(|| valor.to_string())
}

fn moeda(valor: &str) -> String {
    match valor.trim() {
        "" => String::new(),
        t => t.parse::<rust_decimal::Decimal>().map(dinheiro::formatar).unwrap_or_else(|_| t.to_string()),
    }
}

/// O primeiro telefone antes de '/', como '(00) 0000-0000' ou '(00) 00000-0000'.
fn telefone(t: &str) -> String {
    let primeiro = t.split('/').next().unwrap_or("");
    let d = digitos(primeiro);
    match d.len() {
        10 => format!("({}) {}-{}", &d[..2], &d[2..6], &d[6..]),
        11 => format!("({}) {}-{}", &d[..2], &d[2..7], &d[7..]),
        _ => primeiro.trim().to_string(),
    }
}

fn ler_receita(r: &Value) -> Dados {
    let porte = texto(r, "porte");
    [
        texto(r, "razao_social"),
        texto(r, "nome_fantasia"),
        texto(r, "descricao_situacao_cadastral"),
        data(&texto(r, "data_inicio_atividade")),
        texto(r, "natureza_juridica"),
        cnae(&texto(r, "cnae_fiscal"), &texto(r, "cnae_fiscal_descricao")),
        if porte.is_empty() { texto(r, "descricao_porte") } else { porte },
        moeda(&texto(r, "capital_social")),
        texto(r, "logradouro"),
        texto(r, "numero"),
        texto(r, "complemento"),
        texto(r, "bairro"),
        digitos(&texto(r, "cep")),
        texto(r, "municipio"),
        texto(r, "uf"),
        telefone(&texto(r, "ddd_telefone_1")),
        texto(r, "email"),
    ]
}

fn ler_receitaws(r: &Value) -> Result<Option<Dados>, String> {
    if texto(r, "status").eq_ignore_ascii_case("ERROR") {
        let msg = texto(r, "message");
        let m = msg.to_lowercase();
        if m.contains("não encontrado") || m.contains("rejeitado") {
            return Ok(None);
        }
        return Err(if msg.is_empty() { "respondeu com erro".into() } else { msg });
    }
    let atividade = r.get("atividade_principal").and_then(|a| a.get(0)).cloned().unwrap_or(Value::Null);
    Ok(Some([
        texto(r, "nome"),
        texto(r, "fantasia"),
        texto(r, "situacao"),
        texto(r, "abertura"),
        texto(r, "natureza_juridica"),
        cnae(&texto(&atividade, "code"), &texto(&atividade, "text")),
        texto(r, "porte"),
        moeda(&texto(r, "capital_social")),
        texto(r, "logradouro"),
        texto(r, "numero"),
        texto(r, "complemento"),
        texto(r, "bairro"),
        digitos(&texto(r, "cep")),
        texto(r, "municipio"),
        texto(r, "uf"),
        telefone(&texto(r, "telefone")),
        texto(r, "email"),
    ]))
}

fn ler_cnpjws(r: &Value) -> Dados {
    let objeto = |v: &Value, campo: &str| -> Value { v.get(campo).filter(|o| o.is_object()).cloned().unwrap_or(Value::Null) };
    let e = &objeto(r, "estabelecimento");
    let atividade = objeto(e, "atividade_principal");
    [
        texto(r, "razao_social"),
        texto(e, "nome_fantasia"),
        texto(e, "situacao_cadastral"),
        data(&texto(e, "data_inicio_atividade")),
        texto(&objeto(r, "natureza_juridica"), "descricao"),
        cnae(&texto(&atividade, "id"), &texto(&atividade, "descricao")),
        texto(&objeto(r, "porte"), "descricao"),
        moeda(&texto(r, "capital_social")),
        texto(e, "logradouro"),
        texto(e, "numero"),
        texto(e, "complemento"),
        texto(e, "bairro"),
        digitos(&texto(e, "cep")),
        texto(&objeto(e, "cidade"), "nome"),
        texto(&objeto(e, "estado"), "sigla"),
        telefone(&(texto(e, "ddd1") + &texto(e, "telefone1"))),
        texto(e, "email"),
    ]
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    // Empresa fictícia: nenhum dado real (regra 19).
    fn brasilapi() -> Value {
        json!({"razao_social": "EMPRESA EXEMPLO LTDA", "nome_fantasia": "EXEMPLO", "descricao_situacao_cadastral": "ATIVA",
            "data_inicio_atividade": "2010-03-15", "natureza_juridica": "Sociedade Empresária Limitada", "cnae_fiscal": 4781400,
            "cnae_fiscal_descricao": "Comércio varejista de artigos do vestuário", "porte": "", "descricao_porte": "DEMAIS",
            "capital_social": 15000.5, "logradouro": "Rua das Flores", "numero": "100", "complemento": "sala 2", "bairro": "Centro",
            "cep": "01001-000", "municipio": "São Paulo", "uf": "SP", "ddd_telefone_1": "1133334444", "email": null})
    }

    #[test]
    fn formatos_das_quatro_fontes() {
        let b = ler_receita(&brasilapi());
        assert_eq!(b[3], "15/03/2010");
        assert_eq!(b[5], "4781400 - Comércio varejista de artigos do vestuário");
        assert_eq!(b[6], "DEMAIS");
        assert_eq!(b[7], "R$ 15.000,50");
        assert_eq!(b[12], "01001000");
        assert_eq!(b[15], "(11) 3333-4444");
        assert_eq!(b[16], "");

        let ws = ler_receitaws(&json!({"status": "OK", "nome": "EMPRESA EXEMPLO LTDA", "atividade_principal": [{"code": "47.81-4-00", "text": "Vestuário"}],
            "telefone": "(11) 98888-7777 / (11) 3333-4444", "cep": "01.001-000", "abertura": "15/03/2010"})).unwrap().unwrap();
        assert_eq!(ws[5], "47.81-4-00 - Vestuário");
        assert_eq!(ws[15], "(11) 98888-7777");
        assert_eq!(ws[12], "01001000");
        // ReceitaWS: ERROR com 'não encontrado' ou 'rejeitado' = não achou; outro ERROR = falha.
        assert_eq!(ler_receitaws(&json!({"status": "ERROR", "message": "CNPJ rejeitado pela Receita Federal"})).unwrap(), None);
        assert_eq!(ler_receitaws(&json!({"status": "ERROR", "message": "CNPJ não encontrado"})).unwrap(), None);
        assert!(ler_receitaws(&json!({"status": "ERROR", "message": "Too many requests"})).is_err());

        let cw = ler_cnpjws(&json!({"razao_social": "EMPRESA EXEMPLO LTDA", "capital_social": "1000.00", "porte": {"descricao": "Demais"},
            "natureza_juridica": {"descricao": "Ltda"}, "estabelecimento": {"nome_fantasia": "EXEMPLO", "cep": "01001000",
            "cidade": {"nome": "São Paulo"}, "estado": {"sigla": "SP"}, "ddd1": "11", "telefone1": "33334444",
            "atividade_principal": {"id": "4781400", "descricao": "Vestuário"}, "data_inicio_atividade": "2010-03-15"}}));
        assert_eq!(cw[13], "São Paulo");
        assert_eq!(cw[14], "SP");
        assert_eq!(cw[15], "(11) 3333-4444");
        assert_eq!(cw[7], "R$ 1.000,00");
        assert_eq!(cw[3], "15/03/2010");
        // Sem estabelecimento: só a razão social.
        assert_eq!(ler_cnpjws(&json!({"razao_social": "X"}))[13], "");
    }

    #[test]
    fn regra_10_maioria_campo_a_campo() {
        // Vence o maior grupo, ignorando acento, maiúsculas e espaços; mostra a primeira grafia do grupo.
        assert_eq!(maioria(&["São Paulo", "SAO  PAULO", "Santos", ""]), ("São Paulo".into(), 2, 3));
        // Empate: ordem alfabética da chave normalizada.
        assert_eq!(maioria(&["beta", "Alfa"]), ("Alfa".into(), 1, 2));
        assert_eq!(maioria(&["", "  "]), (String::new(), 0, 0));
        assert_eq!(normalizar("  Ação   Já "), "ACAO JA");
    }

    #[test]
    fn regra_11_aplicar_cnpj() {
        let mut v: Vec<String> = ler_receita(&brasilapi()).to_vec();
        let p = propor(&v);
        let achar = |p: &[Proposta], c: &str| p.iter().find(|x| x.campo == c).map(|x| x.valor.clone());
        assert_eq!(achar(&p, "razao_social").as_deref(), Some("EMPRESA EXEMPLO LTDA"));
        assert_eq!(achar(&p, "nome_fantasia").as_deref(), Some("EXEMPLO"));
        assert_eq!(achar(&p, "endereco").as_deref(), Some("RUA DAS FLORES"));
        assert_eq!(achar(&p, "complemento").as_deref(), Some("SALA 2"));
        assert_eq!(achar(&p, "cidade").as_deref(), Some("SÃO PAULO"));
        assert_eq!(achar(&p, "numero").as_deref(), Some("100"));
        assert_eq!(achar(&p, "cep").as_deref(), Some("01001000"));
        // E-mail vazio não apaga o do cadastro.
        assert_eq!(achar(&p, "email1"), None);
        v[15].clear();
        v[12].clear();
        let p = propor(&v);
        assert_eq!((achar(&p, "telefone1"), achar(&p, "cep")), (None, None));
    }

    #[test]
    fn regra_12_cep() {
        let e = ler_viacep(&json!({"cep": "01001-000", "logradouro": "Praça da Sé", "bairro": "Sé", "localidade": "São Paulo", "uf": "sp"})).unwrap();
        assert_eq!(e, Endereco { endereco: "PRAÇA DA SÉ".into(), bairro: "SÉ".into(), cidade: "SÃO PAULO".into(), uf: "SP".into(), cep: "01001-000".into() });
        assert!(ler_viacep(&json!({"erro": true})).is_none());
        let r = tauri::async_runtime::block_on(cep_em("http://127.0.0.1:9", "0100-100"));
        assert_eq!(r.unwrap_err(), "CEP incompleto: digite os 8 números.");
    }

    /// Servidor local que responde a uma requisição com `resposta`.
    fn local(resposta: String) -> String {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", ouvinte.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = ouvinte.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).contains("LD7Multitool/1.0"), "sem User-Agent");
            s.write_all(resposta.as_bytes()).unwrap();
        });
        url
    }

    fn ok(corpo: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}", corpo.len())
    }

    const NAO_ACHOU: &str = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

    #[test]
    fn regra_9_quatro_fontes_404_e_nao_achou() {
        let corpo = brasilapi().to_string();
        let mut outra = brasilapi();
        outra["municipio"] = json!("Santos");
        let fontes = vec![
            ("A".into(), local(ok(&corpo)), Formato::Receita),
            ("B".into(), local(NAO_ACHOU.into()), Formato::Receita),
            ("C".into(), local(ok(&outra.to_string())), Formato::Receita),
            ("D".into(), local(ok(&corpo)), Formato::Receita),
        ];
        let c = tauri::async_runtime::block_on(cnpj_em(fontes, "11.222.333/0001-81")).unwrap();
        assert_eq!(c.fontes[1].erro.as_deref(), Some("não achou este CNPJ"));
        assert_eq!(c.consolidado[13], Consolidado { valor: "São Paulo".into(), concordam: 2, total: 3 });
        assert_eq!(c.resumo, "Dados de 3 dos 4 serviços (os outros não acharam este CNPJ).");
        assert_eq!(c.alerta, None);

        // Ninguém achou: frase própria, sem comparativo.
        let fontes = vec![("A".into(), local(NAO_ACHOU.into()), Formato::Receita)];
        let e = tauri::async_runtime::block_on(cnpj_em(fontes, "11222333000181")).unwrap_err();
        assert!(e.starts_with("Não achamos esse CNPJ na Receita."), "{e}");
        // Só com 14 dígitos, sem ir à internet.
        let e = tauri::async_runtime::block_on(cnpj_em(Vec::new(), "1122233300018")).unwrap_err();
        assert_eq!(e, "Faltam números no CNPJ: são 14.");
    }

    #[test]
    fn situacao_diferente_de_ativa_vira_alerta_e_resumo_conta_quem_bate() {
        let mut a = ler_receita(&brasilapi());
        a[SITUACAO] = "BAIXADA".into();
        let mut b = a.clone();
        b[8] = "Rua Outra".into();
        let c = montar(vec![("A".into(), Ok(Some(a.clone())), 1), ("B".into(), Ok(Some(a)), 1), ("C".into(), Ok(Some(b)), 1)]).unwrap();
        assert_eq!(c.alerta.as_deref(), Some("Atenção: empresa com situação BAIXADA na Receita"));
        assert_eq!(c.resumo, "Os dados batem em 2 dos 3 serviços consultados. Confira os campos marcados como diferente.");
        assert_eq!(c.fontes[2].propostas.iter().find(|p| p.campo == "endereco").unwrap().valor, "RUA OUTRA");
    }
}
