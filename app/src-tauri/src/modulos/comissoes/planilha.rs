//! Importar planilha (spec 6.4, regras 19 a 22; PlanilhaComissoes.cs e ImportarComissoesForm.cs).
//! As colunas são achadas pelo texto do cabeçalho; várias abas de uma vez com um único conjunto
//! de chaves (banco + abas já lidas), e a gravação é numa transação.

use std::collections::HashMap;

use calamine::{Data, Reader, Xlsx, open_workbook};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::Connection;
use rust_decimal::{Decimal, RoundingStrategy, prelude::FromPrimitive};
use serde::Serialize;

use super::{Dados, inserir, regras};
use crate::comum::{datas, dinheiro, erro, texto::plural};

/// Valor de uma célula: o texto como gravado e, se for número (datas também), o número.
#[derive(Clone, Debug)]
pub struct Celula {
    pub texto: String,
    pub numero: Option<f64>,
}

impl Celula {
    /// Número serial do Excel (o normal para datas) ou texto 'dd/mm/aaaa'.
    fn como_data(&self) -> Option<NaiveDate> {
        match self.numero {
            Some(n) if (1.0..2_958_466.0).contains(&n) => NaiveDate::from_ymd_opt(1899, 12, 30).map(|b| b + Duration::days(n.floor() as i64)),
            Some(_) => None,
            None => datas::ler_br(&self.texto),
        }
    }

    /// Número arredondado a 2 casas (como Math.Round do .NET, meio para o par), ou texto 'R$ 1.234,56'.
    fn como_decimal(&self) -> Option<Decimal> {
        match self.numero {
            Some(n) => Decimal::from_f64(n).map(|d| d.round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven)),
            None => dinheiro::ler_digitado(&self.texto),
        }
    }

    /// '10195140' e não '10195140.0' para inteiros.
    fn como_texto(&self) -> String {
        match self.numero {
            Some(n) if n.abs() < 1e15 && n == n.floor() => format!("{}", n as i64),
            _ => self.texto.trim().to_string(),
        }
    }
}

/// As células preenchidas de uma aba, por (linha, coluna) a partir de 1, como no Excel.
#[derive(Default)]
pub struct Aba {
    celulas: HashMap<(u32, u32), Celula>,
    ultima_linha: u32,
    ultima_coluna: u32,
}

impl Aba {
    pub fn nova(celulas: HashMap<(u32, u32), Celula>) -> Self {
        let ultima_linha = celulas.keys().map(|k| k.0).max().unwrap_or(0);
        let ultima_coluna = celulas.keys().map(|k| k.1).max().unwrap_or(0);
        Aba { celulas, ultima_linha, ultima_coluna }
    }
    fn celula(&self, linha: u32, coluna: u32) -> Option<&Celula> {
        self.celulas.get(&(linha, coluna))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Campo {
    NotaFiscal,
    Boleto,
    Cliente,
    Pedido,
    ValorNf,
    Vencimento,
    Parcela,
    ValorParcela,
    Comissao,
    Status,
    DataPagamento,
}

/// Regra 19: a ordem importa — cada coluna fica com o PRIMEIRO campo (ainda livre) cuja regra casar.
type Regra = (Campo, fn(&str) -> bool);
const REGRAS: [Regra; 11] = [
    (Campo::NotaFiscal, |h| h.starts_with("nota fiscal") || h == "nf"),
    (Campo::Boleto, |h| matches!(h, "no b" | "n b" | "boleto") || h.starts_with("no boleto") || h.starts_with("no do boleto")),
    (Campo::Cliente, |h| h.starts_with("cliente")),
    (Campo::ValorParcela, |h| h.starts_with("valor da parcela") || h.starts_with("valor parcela")),
    (Campo::Parcela, |h| h.contains("parcelas") || h == "parcela"),
    (Campo::ValorNf, |h| h.starts_with("valor nf") || h.starts_with("valor da nf") || h.starts_with("valor da nota")),
    (Campo::Vencimento, |h| h.starts_with("vencimento")),
    (Campo::Status, |h| h.starts_with("status")),
    (Campo::DataPagamento, |h| h.starts_with("pag") || h.starts_with("data pag")),
    (Campo::Comissao, |h| h.starts_with("comissao")),
    (Campo::Pedido, |h| h.starts_with("ref") || h.contains("pedido")),
];

const OBRIGATORIOS: [Campo; 3] = [Campo::Cliente, Campo::Vencimento, Campo::ValorParcela];

static ANO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\b(19|20)\d{2}\b").unwrap());

pub const SEM_TABELA: &str = "Esta aba não tem a tabela de comissões (colunas Cliente, Vencimento e Valor da parcela). Escolha outra aba.";

/// 'Nº de parcelas' → 'no de parcelas' (º/° → o, sem acento, minúsculas, espaços únicos).
fn normalizar_titulo(t: &str) -> String {
    regras::normalizar(&t.replace(['º', '°'], "o")).split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Nas 15 primeiras linhas, a com mais títulos reconhecidos que tenha os três obrigatórios.
fn localizar_cabecalho(aba: &Aba) -> Option<(u32, HashMap<Campo, u32>)> {
    let mut melhor: Option<(u32, HashMap<Campo, u32>)> = None;
    for linha in 1..=aba.ultima_linha.min(15) {
        let mut colunas = HashMap::new();
        for coluna in 1..=aba.ultima_coluna {
            let Some(c) = aba.celula(linha, coluna).filter(|c| c.numero.is_none()) else { continue };
            let titulo = normalizar_titulo(&c.texto);
            if let Some((campo, _)) = REGRAS.iter().find(|(campo, casa)| !colunas.contains_key(campo) && casa(&titulo)) {
                colunas.insert(*campo, coluna);
            }
        }
        if OBRIGATORIOS.iter().all(|c| colunas.contains_key(c)) && colunas.len() > melhor.as_ref().map_or(0, |m| m.1.len()) {
            melhor = Some((linha, colunas));
        }
    }
    melhor
}

/// Uma linha da aba: a parcela montada, ou nada quando falta o vencimento.
pub struct Lida {
    pub linha: u32,
    pub dados: Option<Dados>,
}

/// Regra 20. `Err` quando a aba não tem o cabeçalho.
pub fn ler(aba: &Aba, percentual_padrao: Decimal) -> Result<Vec<Lida>, String> {
    let (cabecalho, colunas) = localizar_cabecalho(aba).ok_or(SEM_TABELA)?;
    let mut lidas = Vec::new();
    for linha in cabecalho + 1..=aba.ultima_linha {
        let celula = |c: Campo| colunas.get(&c).and_then(|col| aba.celula(linha, *col));
        let texto = |c: Campo| celula(c).map(Celula::como_texto).unwrap_or_default();
        let cliente = texto(Campo::Cliente);
        let nota_fiscal = texto(Campo::NotaFiscal);
        let valor_parcela = celula(Campo::ValorParcela).and_then(Celula::como_decimal).unwrap_or_default();
        // Linhas-modelo da planilha (só o Nº, a fórmula e 'Não Pago') não são vendas: ficam de fora sem aviso.
        if cliente.is_empty() && nota_fiscal.is_empty() && valor_parcela.is_zero() {
            continue;
        }
        let Some(vencimento) = celula(Campo::Vencimento).and_then(Celula::como_data) else {
            lidas.push(Lida { linha, dados: None });
            continue;
        };
        let paga = matches!(regras::normalizar(&texto(Campo::Status)).as_str(), "pago" | "paga");
        lidas.push(Lida {
            linha,
            dados: Some(Dados {
                nota_fiscal,
                numero_boleto: texto(Campo::Boleto),
                cliente,
                ref_pedido: texto(Campo::Pedido),
                valor_nf: celula(Campo::ValorNf).and_then(Celula::como_decimal).unwrap_or_default(),
                vencimento,
                parcela: ler_parcela(celula(Campo::Parcela)),
                valor_parcela,
                percentual: deduzir_percentual(celula(Campo::Comissao), valor_parcela, percentual_padrao),
                paga,
                data_pagamento: if paga { celula(Campo::DataPagamento).and_then(Celula::como_data) } else { None },
            }),
        });
    }
    Ok(lidas)
}

/// O Excel transformou parcelas como '1/5' em data (exibida '01/05'): dia/mês = parcela/total.
fn ler_parcela(c: Option<&Celula>) -> String {
    let Some(c) = c else { return String::new() };
    match (c.numero, c.como_data()) {
        (Some(n), Some(d)) if n >= 367.0 => format!("{:02}/{:02}", d.day(), d.month()),
        _ => c.como_texto(),
    }
}

/// round(comissão / parcela × 100, 2) se ficar em (0, 100]; senão, o padrão.
fn deduzir_percentual(c: Option<&Celula>, valor_parcela: Decimal, padrao: Decimal) -> Decimal {
    let Some(comissao) = c.and_then(|c| c.numero).filter(|n| *n > 0.0).and_then(Decimal::from_f64) else { return padrao };
    if valor_parcela <= Decimal::ZERO {
        return padrao;
    }
    let p = (comissao / valor_parcela * Decimal::ONE_HUNDRED).round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven);
    if p > Decimal::ZERO && p <= Decimal::ONE_HUNDRED { p } else { padrao }
}

// ——— Arquivo ———

fn celula_de(d: &Data) -> Option<Celula> {
    let (texto, numero) = match d {
        Data::Empty => return None,
        Data::Int(i) => (i.to_string(), Some(*i as f64)),
        Data::Float(f) => (f.to_string(), Some(*f)),
        Data::DateTime(dt) => (dt.as_f64().to_string(), Some(dt.as_f64())),
        Data::String(s) | Data::DateTimeIso(s) | Data::DurationIso(s) => (s.clone(), None),
        Data::Bool(b) => ((if *b { "VERDADEIRO" } else { "FALSO" }).into(), None),
        Data::Error(e) => (e.to_string(), None),
    };
    Some(Celula { texto, numero })
}

pub struct Planilha {
    /// Nome da aba e o conteúdo, ou a frase do que deu errado ao ler.
    pub abas: Vec<(String, Result<Aba, String>)>,
}

pub fn abrir(caminho: &str) -> Result<Planilha, String> {
    let mut wb: Xlsx<std::io::BufReader<std::fs::File>> = open_workbook(caminho).map_err(|e: calamine::XlsxError| {
        erro::com_detalhes(
            "Este arquivo não abriu como planilha do Excel. Se for antigo (.xls), abra no Excel, use Salvar como e escolha \"Pasta de Trabalho do Excel\".",
            &e.to_string(),
        )
    })?;
    let nomes = wb.sheet_names();
    if nomes.is_empty() {
        return Err("Esta planilha está vazia. Confira se escolheu o arquivo certo.".into());
    }
    let abas = nomes
        .into_iter()
        .map(|nome| {
            let aba = wb
                .worksheet_range(&nome)
                .map(|r| {
                    let (l0, c0) = r.start().unwrap_or((0, 0));
                    Aba::nova(r.used_cells().filter_map(|(l, c, d)| celula_de(d).map(|x| ((l0 + l as u32 + 1, c0 + c as u32 + 1), x))).collect())
                })
                .map_err(|e| erro::com_detalhes("Não deu para ler esta aba. Feche a planilha no Excel e tente de novo, ou escolha outra aba.", &e.to_string()));
            (nome, aba)
        })
        .collect();
    Ok(Planilha { abas })
}

// ——— Prévia e gravação ———

#[derive(Serialize, Debug)]
pub struct InfoAba {
    pub nome: String,
    /// Por que a aba não serve ('sem tabela de comissões'); None se tem a tabela.
    pub problema: Option<String>,
    /// Linhas de venda reconhecidas (inclui as que não serão importadas).
    pub linhas: usize,
    /// Quantas entrariam se esta aba fosse importada sozinha.
    pub novas: usize,
    pub ano: Option<i32>,
}

#[derive(Serialize, Debug)]
pub struct LinhaPrevia {
    pub aba: String,
    pub linha: u32,
    pub importar: bool,
    /// Por que não será importada.
    pub motivo: String,
    pub cliente: String,
    pub nota_fiscal: String,
    pub numero_boleto: String,
    pub parcela: String,
    pub vencimento: String,
    pub valor_parcela: String,
    pub comissao: String,
    pub paga: bool,
    pub data_pagamento: String,
}

#[derive(Serialize, Debug)]
pub struct Previa {
    pub abas: Vec<InfoAba>,
    pub selecionadas: Vec<String>,
    pub linhas: Vec<LinhaPrevia>,
    pub novas: usize,
    /// Frase do que não será importado ('10 já existiam, 2 sem data de vencimento').
    pub resumo_nao: String,
}

enum Motivo {
    Nova,
    Existe,
    NaLixeira,
    RepetidaNaAba,
    RepetidaEmOutra(String),
    SemVencimento,
}

/// Chaves já no banco, inclusive as da Lixeira (a chave continua ocupada, spec 5.18).
fn chaves_do_banco(con: &Connection) -> Result<HashMap<String, bool>, String> {
    let mut st = con
        .prepare("SELECT nota_fiscal, numero_boleto, parcela, vencimento, valor_parcela, excluido_em <> '' FROM comissoes")
        .map_err(|e| e.to_string())?;
    let linhas = st
        .query_map([], |r| {
            let chave = regras::chave_importacao(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?, dinheiro::ler_banco(&r.get::<_, String>(4)?));
            Ok((chave, r.get::<_, bool>(5)?))
        })
        .and_then(|l| l.collect::<Result<Vec<_>, _>>())
        .map_err(|e| e.to_string())?;
    let mut mapa = HashMap::new();
    for (chave, lixeira) in linhas {
        // Se a mesma chave existe ativa e na Lixeira, vale 'já existe'.
        let e = mapa.entry(chave).or_insert(lixeira);
        *e = *e && lixeira;
    }
    Ok(mapa)
}

/// Decide a situação de cada linha na ordem da planilha, aba por aba, com um só conjunto de chaves.
fn classificar<'a>(abas: &[(&'a str, &'a [Lida])], banco: &HashMap<String, bool>) -> Vec<(&'a str, &'a Lida, Motivo)> {
    let mut vistas: HashMap<String, &str> = HashMap::new();
    let mut r = Vec::new();
    for &(nome, lidas) in abas {
        for l in lidas {
            let motivo = match &l.dados {
                None => Motivo::SemVencimento,
                Some(d) => {
                    let chave = d.chave();
                    match (banco.get(&chave), vistas.get(&chave)) {
                        (Some(false), _) => Motivo::Existe,
                        (Some(true), _) => Motivo::NaLixeira,
                        (None, Some(outra)) if *outra == nome => Motivo::RepetidaNaAba,
                        (None, Some(outra)) => Motivo::RepetidaEmOutra(outra.to_string()),
                        (None, None) => {
                            vistas.insert(chave, nome);
                            Motivo::Nova
                        }
                    }
                }
            };
            r.push((nome, l, motivo));
        }
    }
    r
}

/// '10 já existiam, 3 repetidas, 2 sem data de vencimento'.
fn resumo_nao(motivos: &[&Motivo]) -> String {
    let existe = motivos.iter().filter(|m| matches!(m, Motivo::Existe | Motivo::NaLixeira)).count() as i64;
    let repetida = motivos.iter().filter(|m| matches!(m, Motivo::RepetidaNaAba | Motivo::RepetidaEmOutra(_))).count() as i64;
    let sem = motivos.iter().filter(|m| matches!(m, Motivo::SemVencimento)).count() as i64;
    [
        (existe > 0).then(|| plural(existe, "já existia", "já existiam")),
        (repetida > 0).then(|| plural(repetida, "repetida", "repetidas")),
        (sem > 0).then(|| format!("{sem} sem data de vencimento")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

struct Lidas {
    abas: Vec<InfoAba>,
    conteudo: Vec<(String, Vec<Lida>)>,
}

fn ler_todas(planilha: &Planilha, padrao: Decimal, banco: &HashMap<String, bool>) -> Lidas {
    let mut abas = Vec::new();
    let mut conteudo = Vec::new();
    for (nome, aba) in &planilha.abas {
        let lidas = aba.as_ref().map_err(|e| e.split(erro::SEPARADOR).next().unwrap_or_default().to_string()).and_then(|a| ler(a, padrao));
        let (problema, lidas) = match lidas {
            Ok(l) if l.is_empty() => (Some("Esta aba não tem linhas de comissão.".to_string()), l),
            Ok(l) => (None, l),
            Err(e) => (Some(e), Vec::new()),
        };
        let novas = classificar(&[(nome.as_str(), lidas.as_slice())], banco).iter().filter(|x| matches!(x.2, Motivo::Nova)).count();
        // O ano do nome da aba ('2026 (NOVA MILITAR)'); sem ano no nome, o maior vencimento.
        let ano = ANO.find(nome).and_then(|m| m.as_str().parse().ok()).or_else(|| lidas.iter().filter_map(|l| l.dados.as_ref().map(|d| d.vencimento.year())).max());
        abas.push(InfoAba { nome: nome.clone(), problema, linhas: lidas.len(), novas, ano });
        conteudo.push((nome.clone(), lidas));
    }
    Lidas { abas, conteudo }
}

/// Prévia. Sem `abas`, pré-seleciona a aba com tabela e o ano mais recente.
pub fn previa(con: &Connection, caminho: &str, abas: Option<Vec<String>>) -> Result<Previa, String> {
    let planilha = abrir(caminho)?;
    let banco = chaves_do_banco(con)?;
    let lidas = ler_todas(&planilha, super::percentual_padrao(con), &banco);
    let selecionadas = abas.unwrap_or_else(|| {
        let com_tabela = lidas.abas.iter().filter(|a| a.problema.is_none());
        let maior = com_tabela.clone().filter_map(|a| a.ano).max();
        com_tabela.filter(|a| a.ano == maior).map(|a| a.nome.clone()).take(1).collect()
    });
    let escolhidas: Vec<(&str, &[Lida])> =
        lidas.conteudo.iter().filter(|(n, _)| selecionadas.contains(n)).map(|(n, l)| (n.as_str(), l.as_slice())).collect();
    let classificadas = classificar(&escolhidas, &banco);
    let novas = classificadas.iter().filter(|x| matches!(x.2, Motivo::Nova)).count();
    let resumo = resumo_nao(&classificadas.iter().map(|x| &x.2).filter(|m| !matches!(m, Motivo::Nova)).collect::<Vec<_>>());
    let ordem_aba = |n: &str| escolhidas.iter().position(|(a, _)| *a == n);
    let mut linhas: Vec<LinhaPrevia> = classificadas
        .into_iter()
        .map(|(aba, l, m)| {
            let d = l.dados.as_ref();
            let motivo = match m {
                Motivo::Nova => String::new(),
                Motivo::Existe => "Já existe no programa".into(),
                Motivo::NaLixeira => "Já existe no programa (está na Lixeira)".into(),
                Motivo::RepetidaNaAba => "Repetida nesta aba".into(),
                Motivo::RepetidaEmOutra(o) => format!("Repetida em outra aba ({o})"),
                Motivo::SemVencimento => format!("Sem data de vencimento (linha {} do Excel)", l.linha),
            };
            LinhaPrevia {
                aba: aba.to_string(),
                linha: l.linha,
                importar: motivo.is_empty(),
                motivo,
                cliente: d.map(|d| d.cliente.clone()).unwrap_or_default(),
                nota_fiscal: d.map(|d| d.nota_fiscal.clone()).unwrap_or_default(),
                numero_boleto: d.map(|d| d.numero_boleto.clone()).unwrap_or_default(),
                parcela: d.map(|d| d.parcela.clone()).unwrap_or_default(),
                vencimento: d.map(|d| datas::iso(d.vencimento)).unwrap_or_default(),
                valor_parcela: d.map(|d| d.valor_parcela.to_string()).unwrap_or_default(),
                comissao: d.map(|d| regras::comissao(d.valor_parcela, d.percentual).to_string()).unwrap_or_default(),
                paga: d.is_some_and(|d| d.paga),
                data_pagamento: d.and_then(|d| d.data_pagamento).map(datas::iso).unwrap_or_default(),
            }
        })
        .collect();
    // Regra 1: na prévia também por vencimento; linhas sem vencimento vão para o fim.
    linhas.sort_by(|a, b| {
        (a.vencimento.is_empty(), &a.vencimento, ordem_aba(&a.aba), a.linha).cmp(&(b.vencimento.is_empty(), &b.vencimento, ordem_aba(&b.aba), b.linha))
    });
    Ok(Previa { abas: lidas.abas, selecionadas, linhas, novas, resumo_nao: resumo })
}

#[derive(Serialize, Debug)]
pub struct Importacao {
    pub ids: Vec<i64>,
    pub mensagem: String,
}

/// Lê o arquivo de novo (a tela não manda dados) e grava as novas numa transação.
pub fn importar(con: &Connection, caminho: &str, abas: &[String]) -> Result<Importacao, String> {
    let planilha = abrir(caminho)?;
    let banco = chaves_do_banco(con)?;
    let lidas = ler_todas(&planilha, super::percentual_padrao(con), &banco);
    let escolhidas: Vec<(&str, &[Lida])> =
        lidas.conteudo.iter().filter(|(n, _)| abas.contains(n)).map(|(n, l)| (n.as_str(), l.as_slice())).collect();
    let classificadas = classificar(&escolhidas, &banco);
    let novas: Vec<&Dados> = classificadas.iter().filter(|x| matches!(x.2, Motivo::Nova)).filter_map(|x| x.1.dados.as_ref()).collect();
    let ids = inserir(con, &novas, false)?;
    let nao: Vec<&Motivo> = classificadas.iter().map(|x| &x.2).filter(|m| !matches!(m, Motivo::Nova)).collect();
    Ok(Importacao { mensagem: mensagem(ids.len(), &escolhidas.iter().map(|x| x.0).collect::<Vec<_>>(), &nao), ids })
}

/// '143 parcelas importadas da aba 2026. 12 não importadas: 10 já existiam, 2 sem data de vencimento.'
fn mensagem(n: usize, abas: &[&str], nao: &[&Motivo]) -> String {
    let onde = match abas {
        [uma] => format!("da aba {uma}"),
        [antes @ .., ultima] => format!("das abas {} e {ultima}", antes.join(", ")),
        [] => String::new(),
    };
    let mut m = if n == 0 { format!("Nenhuma parcela importada {onde}.") } else { format!("{} {onde}.", plural(n as i64, "parcela importada", "parcelas importadas")) };
    if !nao.is_empty() {
        m += &format!(" {}: {}.", plural(nao.len() as i64, "não importada", "não importadas"), resumo_nao(nao));
    }
    m
}

#[cfg(test)]
mod testes {
    use std::str::FromStr;

    use super::*;

    fn t(s: &str) -> Celula {
        Celula { texto: s.into(), numero: None }
    }
    fn n(v: f64) -> Celula {
        Celula { texto: v.to_string(), numero: Some(v) }
    }
    fn d(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }
    fn aba(linhas: &[(u32, Vec<Celula>)]) -> Aba {
        let mut m = HashMap::new();
        for (l, cs) in linhas {
            for (i, c) in cs.iter().enumerate() {
                if !c.texto.is_empty() {
                    m.insert((*l, i as u32 + 1), c.clone());
                }
            }
        }
        Aba::nova(m)
    }
    /// Serial do Excel de uma data.
    fn serial(a: i32, m: u32, dia: u32) -> f64 {
        (NaiveDate::from_ymd_opt(a, m, dia).unwrap() - NaiveDate::from_ymd_opt(1899, 12, 30).unwrap()).num_days() as f64
    }

    /// Como a aba 2026: um cabeçalho parcial da tabela auxiliar uma linha acima do cabeçalho de verdade.
    fn aba_2026() -> Aba {
        let cab = ["Nº", "Nota fiscal", "Nº b", "Cliente", "REF. Pedido", "Valor NF", "Vencimento", "Nº de parcelas", "Valor da parcela", "Comissão 10%", "Status da comissão", "pag. comissão"];
        aba(&[
            (1, vec![t(""), t(""), t(""), t("Cliente"), t(""), t(""), t("Vencimento"), t(""), t("Valor da parcela")]),
            (2, cab.iter().map(|c| t(c)).collect()),
            // Venda em 2 parcelas, a 1ª paga e acertada; a parcela '1/2' virou data (1º de fevereiro).
            (3, vec![n(1.0), n(23.0), t("364-6"), t("ARMEIRO"), n(10195140.0), n(500.0), n(serial(2026, 8, 10)), n(serial(2026, 2, 1)), n(250.0), n(25.0), t("Pago"), n(serial(2026, 9, 7))]),
            (4, vec![n(2.0), n(23.0), t("364-7"), t("ARMEIRO"), n(10195140.0), n(500.0), t("10/09/2026"), t("02/02"), n(250.0), n(25.0), t("Não pago"), n(serial(2026, 9, 7))]),
            // Linha-modelo: ignorada sem aviso.
            (5, vec![n(3.0), t(""), t(""), t(""), t(""), t(""), t(""), t(""), n(0.0), n(0.0), t("Não Pago")]),
            // Sem vencimento: não importada com motivo.
            (6, vec![n(4.0), n(24.0), t("PIX"), t("JOÃO"), t(""), n(80.0), t(""), t("UNICA"), n(80.0), n(12.0), t("Não pago")]),
            // Comissão de 15% deduzida; percentual absurdo cai no padrão.
            (7, vec![n(5.0), n(25.0), t("PIX"), t("MARIA"), t("SEM PEDIDO"), n(100.0), n(serial(2026, 10, 1)), t("UNICA"), n(100.0), n(15.0), t("paga")]),
            (8, vec![n(6.0), n(26.0), t("PIX"), t("MARIA"), t(""), n(100.0), n(serial(2026, 10, 2)), t("UNICA"), n(100.0), n(500.0), t("")]),
        ])
    }

    #[test]
    fn regra_19_cabecalho_pelo_texto_na_linha_com_mais_titulos() {
        let (linha, colunas) = localizar_cabecalho(&aba_2026()).unwrap();
        assert_eq!(linha, 2);
        assert_eq!(colunas.len(), 11);
        assert_eq!(colunas[&Campo::Boleto], 3);
        // 'Valor da parcela' antes de 'Parcela'; 'Comissão' antes de 'Pedido'.
        assert_eq!(colunas[&Campo::Parcela], 8);
        assert_eq!(colunas[&Campo::ValorParcela], 9);
        assert_eq!(colunas[&Campo::Comissao], 10);
        assert_eq!(colunas[&Campo::Pedido], 5);
        assert_eq!(normalizar_titulo("  Nº   de  Parcelas "), "no de parcelas");
        assert_eq!(normalizar_titulo("N° b"), "no b");
        // Sem os três obrigatórios não há tabela.
        let resumo = aba(&[(1, vec![t("Cliente"), t("Total")]), (2, vec![t("ACME"), n(10.0)])]);
        assert_eq!(ler(&resumo, d("10")).err().as_deref(), Some(SEM_TABELA));
        // Só células de texto contam como título.
        assert!(localizar_cabecalho(&aba(&[(1, vec![t("Cliente"), t("Vencimento"), n(3.0)])])).is_none());
    }

    #[test]
    fn regra_20_linhas_da_planilha() {
        let lidas = ler(&aba_2026(), d("10")).unwrap();
        assert_eq!(lidas.iter().map(|l| l.linha).collect::<Vec<_>>(), [3, 4, 6, 7, 8]);
        let a = lidas[0].dados.as_ref().unwrap();
        assert_eq!((a.nota_fiscal.as_str(), a.ref_pedido.as_str(), a.parcela.as_str()), ("23", "10195140", "01/02"));
        assert_eq!(a.vencimento, NaiveDate::from_ymd_opt(2026, 8, 10).unwrap());
        assert!(a.paga);
        assert_eq!(a.data_pagamento, NaiveDate::from_ymd_opt(2026, 9, 7));
        assert_eq!(a.percentual, d("10"));
        // Data de pagamento só é lida quando a parcela está paga.
        let b = lidas[1].dados.as_ref().unwrap();
        assert!(!b.paga && b.data_pagamento.is_none());
        assert_eq!(b.parcela, "02/02");
        assert_eq!(b.vencimento, NaiveDate::from_ymd_opt(2026, 9, 10).unwrap());
        assert!(lidas[2].dados.is_none());
        assert_eq!(lidas[3].dados.as_ref().unwrap().percentual, d("15"));
        assert!(lidas[3].dados.as_ref().unwrap().paga);
        assert_eq!(lidas[4].dados.as_ref().unwrap().percentual, d("10"));
    }

    #[test]
    fn regra_21_duplicidade_no_banco_na_aba_e_em_outra_aba() {
        let con = crate::db::banco_de_teste();
        let a2026 = ler(&aba_2026(), d("10")).unwrap();
        // Já no banco: a primeira linha.
        inserir(&con, &[a2026[0].dados.as_ref().unwrap()], false).unwrap();
        // E outra, na Lixeira: a chave continua ocupada.
        let ids = inserir(&con, &[a2026[3].dados.as_ref().unwrap()], false).unwrap();
        crate::lixeira::excluir(&con, "comissoes", &ids).unwrap();
        let banco = chaves_do_banco(&con).unwrap();
        // A 'outra' aba repete a linha 4 duas vezes.
        let outra = vec![Lida { linha: 9, dados: a2026[1].dados.clone() }, Lida { linha: 10, dados: a2026[1].dados.clone() }];
        let c = classificar(&[("2026", a2026.as_slice()), ("2025", outra.as_slice())], &banco);
        let m: Vec<String> = c
            .iter()
            .map(|x| match &x.2 {
                Motivo::Nova => "nova".into(),
                Motivo::Existe => "existe".into(),
                Motivo::NaLixeira => "lixeira".into(),
                Motivo::RepetidaNaAba => "aba".into(),
                Motivo::RepetidaEmOutra(o) => format!("outra {o}"),
                Motivo::SemVencimento => "sem".into(),
            })
            .collect();
        assert_eq!(m, ["existe", "nova", "sem", "lixeira", "nova", "outra 2026", "outra 2026"]);
        let nao: Vec<&Motivo> = c.iter().map(|x| &x.2).filter(|m| !matches!(m, Motivo::Nova)).collect();
        assert_eq!(mensagem(2, &["2026", "2025"], &nao), "2 parcelas importadas das abas 2026 e 2025. 5 não importadas: 2 já existiam, 2 repetidas, 1 sem data de vencimento.");
        assert_eq!(mensagem(0, &["2026"], &[]), "Nenhuma parcela importada da aba 2026.");
    }

    #[test]
    fn regra_21_arquivo_que_nao_e_planilha() {
        let caminho = std::env::temp_dir().join(format!("ld7-comissoes-{}.xlsx", std::process::id()));
        std::fs::write(&caminho, b"isto nao e um xlsx").unwrap();
        let e = abrir(caminho.to_str().unwrap()).err().unwrap();
        assert!(e.starts_with("Este arquivo não abriu como planilha do Excel."), "{e}");
        std::fs::remove_file(&caminho).unwrap();
    }

    #[test]
    fn celulas_como_data_valor_e_texto() {
        assert_eq!(n(serial(2026, 12, 9)).como_data(), NaiveDate::from_ymd_opt(2026, 12, 9));
        assert_eq!(n(serial(2026, 12, 9) + 0.75).como_data(), NaiveDate::from_ymd_opt(2026, 12, 9));
        assert_eq!(t("9/12/26").como_data(), NaiveDate::from_ymd_opt(2026, 12, 9));
        assert_eq!(t("SEM DATA").como_data(), None);
        assert_eq!(n(1325.4153846).como_decimal(), Some(d("1325.42")));
        assert_eq!(n(0.125).como_decimal(), Some(d("0.12")));
        assert_eq!(t("R$ 1.234,56").como_decimal(), Some(d("1234.56")));
        assert_eq!(n(10195140.0).como_texto(), "10195140");
        assert_eq!(n(12.5).como_texto(), "12.5");
        assert_eq!(t("  PIX ").como_texto(), "PIX");
    }
}
