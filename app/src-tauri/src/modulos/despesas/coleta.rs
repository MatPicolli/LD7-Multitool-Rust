//! Busca automática das contas (porte de ServicoColeta.cs e dos coletores Pasta, E-mail e Portal).
//! Cada coletor só ACHA contas; quem descarta as já cadastradas (pela `chave_origem`) e grava é
//! `gravar`. Para um coletor novo: uma função `coletar_<x>` e um braço em `mod.rs::coletar`.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration as Espera, SystemTime},
};

use chrono::{DateTime, Datelike, Duration, Local, Months, NaiveDate};
use regex::{Regex, RegexBuilder};
use rusqlite::{Connection, params};
use rust_decimal::Decimal;
use serde_json::Value;

use super::Item;
use crate::comum::{config, datas, dinheiro, email, erro, febraban, pdf_texto, segredo, texto};

/// Teto de mensagens lidas por item numa busca (caixa enorme com filtro largo demais).
pub const MAXIMO_MENSAGENS: usize = 30;
/// Tempo máximo de cada resposta do site (ColetorHttp.cs).
pub const ESPERA_SITE: u64 = 45;

// Origem (OrigemLancamento): 0 Manual, 1 Pasta, 2 Email, 3 Portal.
pub const ORIGEM_PASTA: i64 = 1;
pub const ORIGEM_EMAIL: i64 = 2;
pub const ORIGEM_PORTAL: i64 = 3;

/// Uma conta achada por um coletor (ainda não gravada).
#[derive(Debug, Clone, PartialEq)]
pub struct Encontrada {
    pub vencimento: NaiveDate,
    pub valor: Decimal,
    pub linha: String,
    pub caminho: String,
    pub origem: i64,
    pub chave: String,
}

/// Pasta das 2ª vias, janela de busca e o e-mail das contas (DespesasConfigForm.cs).
#[derive(Clone)]
pub struct Ajustes {
    pub pasta: String,
    pub dias: i64,
    pub imap: Imap,
}

#[derive(Clone)]
pub struct Imap {
    pub servidor: String,
    pub porta: u16,
    pub ssl: bool,
    pub usuario: String,
    pub senha: String,
    pub senha_ilegivel: bool,
}

impl Imap {
    pub fn configurada(&self) -> bool {
        !self.servidor.trim().is_empty() && !self.usuario.trim().is_empty() && !self.senha.is_empty()
    }
}

pub const DIAS_PADRAO: i64 = 60;

impl Ajustes {
    pub fn carregar(con: &Connection) -> Self {
        let senha = segredo::revelar(&config::obter(con, "despesas_imap_senha"));
        Ajustes {
            pasta: config::obter(con, "despesas_pasta_downloads").trim().to_string(),
            dias: config::obter(con, "despesas_dias_busca").trim().parse().ok().filter(|d| *d > 0).unwrap_or(DIAS_PADRAO),
            imap: Imap {
                servidor: config::obter(con, "despesas_imap_servidor"),
                porta: config::obter(con, "despesas_imap_porta").trim().parse().unwrap_or(993),
                // Sem a chave, o antigo usa SSL ligado.
                ssl: config::obter(con, "despesas_imap_ssl") != "0",
                usuario: config::obter(con, "despesas_imap_usuario"),
                senha: senha.texto,
                senha_ilegivel: senha.ilegivel,
            },
        }
    }
}

// ——— Mês da conta (competência) ———

/// Regra 3 (Q-D1, todos os itens): vencimento até o dia 10 → mês anterior; senão o próprio mês.
pub fn competencia_de(vencimento: NaiveDate) -> String {
    let d = if vencimento.day() <= 10 { vencimento.checked_sub_months(Months::new(1)).unwrap_or(vencimento) } else { vencimento };
    d.format("%Y-%m").to_string()
}

/// Regra 4: aceita MM/aaaa, M/aaaa e aaaa-MM; devolve 'aaaa-MM' ou None (aí vale `competencia_de`).
pub fn ler_competencia(texto: &str) -> Option<String> {
    static BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,2})/(\d{4})$").unwrap());
    static ISO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{2})$").unwrap());
    let t = texto.trim();
    let (ano, mes): (i32, u32) = if let Some(c) = BR.captures(t) {
        (c[2].parse().ok()?, c[1].parse().ok()?)
    } else {
        let c = ISO.captures(t)?;
        (c[1].parse().ok()?, c[2].parse().ok()?)
    };
    NaiveDate::from_ymd_opt(ano, mes, 1).map(|d| d.format("%Y-%m").to_string())
}

/// 'MM/aaaa' para a tela; competência inválida mostra o mês do vencimento (regra 4).
pub fn competencia_formatada(competencia: &str, vencimento: &str) -> String {
    match NaiveDate::parse_from_str(&format!("{competencia}-01"), "%Y-%m-%d") {
        Ok(d) if competencia.len() == 7 => datas::mes_ano(d),
        _ => datas::ler_iso(vencimento).map(datas::mes_ano).unwrap_or_default(),
    }
}

// ——— Pasta ———

/// Máscara de arquivo como no Windows (`*` e `?`, sem diferenciar maiúsculas).
pub fn casa_mascara(nome: &str, mascara: &str) -> bool {
    let padrao: String = mascara
        .chars()
        .map(|c| match c {
            '*' => ".*".to_string(),
            '?' => ".".to_string(),
            c => regex::escape(&c.to_string()),
        })
        .collect();
    RegexBuilder::new(&format!("^{padrao}$")).case_insensitive(true).build().is_ok_and(|r| r.is_match(nome))
}

/// Regra 10: máscara sem ponto ganha '.pdf'.
pub fn mascara_completa(padrao: &str) -> String {
    let m = padrao.trim().to_string();
    if m.contains('.') { m } else { format!("{m}.pdf") }
}

/// Arquivos do nível principal da pasta que casam com a máscara, com a data de modificação,
/// do mais antigo ao mais novo.
pub fn arquivos_da_pasta(pasta: &Path, mascara: &str) -> Result<Vec<(PathBuf, SystemTime)>, String> {
    let ler = std::fs::read_dir(pasta).map_err(|e| {
        erro::com_detalhes(
            &format!("A pasta \"{}\" não está acessível agora. Confira se o disco ou a rede está conectado.", pasta.display()),
            &e.to_string(),
        )
    })?;
    let mut arquivos: Vec<(PathBuf, SystemTime)> = ler
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| casa_mascara(&e.file_name().to_string_lossy(), mascara))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    arquivos.sort_by_key(|(_, quando)| *quando);
    Ok(arquivos)
}

pub fn data_local(quando: SystemTime) -> NaiveDate {
    DateTime::<Local>::from(quando).date_naive()
}

/// Uma conta por página com linha digitável; nenhuma (PDF escaneado, protegido, ilegível) dá uma
/// conta pendente, zerada, para completar — melhor do que sumir com a conta (ColetorPasta.cs).
fn contas_do_pdf(paginas: &[String], caminho: &Path, origem: i64, data_padrao: NaiveDate, chave_pendente: String) -> Vec<Encontrada> {
    let mut contas: Vec<Encontrada> = paginas
        .iter()
        .filter_map(|p| febraban::ler(p))
        .map(|l| Encontrada {
            vencimento: l.vencimento.unwrap_or(data_padrao),
            valor: l.valor.unwrap_or(Decimal::ZERO),
            chave: format!("linha:{}", l.linha),
            linha: l.linha,
            caminho: caminho.display().to_string(),
            origem,
        })
        .collect();
    if contas.is_empty() {
        contas.push(Encontrada {
            vencimento: data_padrao,
            valor: Decimal::ZERO,
            linha: String::new(),
            caminho: caminho.display().to_string(),
            origem,
            chave: chave_pendente,
        });
    }
    contas
}

/// Regra 10: só a pasta configurada, sem subpastas; só arquivos modificados nos últimos N dias;
/// do mais antigo ao mais novo; vencimento da página ou, sem ele, a data do arquivo.
pub fn coletar_pasta(item: &Item, pasta: &Path, dias: i64, agora: SystemTime) -> Result<Vec<Encontrada>, String> {
    let limite = agora - Espera::from_secs(dias.max(0) as u64 * 86_400);
    let mut contas = Vec::new();
    for (caminho, quando) in arquivos_da_pasta(pasta, &mascara_completa(&item.padrao_arquivo))? {
        if quando < limite {
            continue;
        }
        let nome = caminho.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let paginas = pdf_texto::paginas(&caminho).unwrap_or_default();
        contas.extend(contas_do_pdf(&paginas, &caminho, ORIGEM_PASTA, data_local(quando), format!("arquivo:{nome}")));
    }
    Ok(contas)
}

// ——— E-mail ———

/// Troca os caracteres que o Windows não aceita em nome de arquivo por '_'.
pub fn nome_seguro(nome: &str) -> String {
    nome.chars().map(|c| if c < ' ' || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
}

/// Regra 11: anexos em <pasta das 2ª vias>\Despesas\<nome do item>.
pub fn pasta_anexos(pasta: &str, item: &str) -> PathBuf {
    Path::new(pasta).join("Despesas").join(nome_seguro(item).trim())
}

fn citar(t: &str) -> String {
    format!("\"{}\"", t.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Filtro IMAP: entregues desde `desde` E remetente contém E assunto contém (os preenchidos).
pub fn criterio_imap(item: &Item, desde: NaiveDate) -> String {
    let mut c = format!("SINCE {}", desde.format("%d-%b-%Y"));
    if !item.email_remetente.trim().is_empty() {
        c += &format!(" FROM {}", citar(item.email_remetente.trim()));
    }
    if !item.email_assunto.trim().is_empty() {
        c += &format!(" SUBJECT {}", citar(item.email_assunto.trim()));
    }
    // shortcut: texto com acento vai entre aspas com CHARSET UTF-8 (Gmail e Outlook aceitam);
    // trocar por literal IMAP se algum servidor recusar.
    if c.is_ascii() { c } else { format!("CHARSET UTF-8 {c}") }
}

/// Contas de uma mensagem: cada anexo .pdf é salvo como '<UID>-<anexo>' (sem sobrescrever) e lido;
/// anexo vazio é ignorado; sem linha digitável, conta pendente com a data do e-mail.
pub fn contas_da_mensagem(bruto: &[u8], uid: u32, recebido: NaiveDate, pasta: &Path) -> Result<Vec<Encontrada>, String> {
    let Some(m) = email::ler_mensagem(bruto) else { return Ok(Vec::new()) };
    let recebido = mail_parser::MessageParser::default()
        .parse(bruto)
        .and_then(|m| m.date().map(|d| d.to_timestamp()))
        .and_then(|t| DateTime::from_timestamp(t, 0))
        .map(|d| d.with_timezone(&Local).date_naive())
        .unwrap_or(recebido);
    let mut contas = Vec::new();
    for a in m.anexos.iter().filter(|a| a.nome.to_lowercase().ends_with(".pdf") && !a.dados.is_empty()) {
        std::fs::create_dir_all(pasta)
            .map_err(|e| erro::com_detalhes(&format!("Sem permissão para gravar em \"{}\". Escolha outra pasta.", pasta.display()), &e.to_string()))?;
        let caminho = pasta.join(format!("{uid}-{}", nome_seguro(&a.nome)));
        if !caminho.exists() {
            std::fs::write(&caminho, &a.dados)
                .map_err(|e| erro::com_detalhes(&format!("Não foi possível guardar o anexo em \"{}\".", pasta.display()), &e.to_string()))?;
        }
        let paginas = pdf_texto::paginas(&caminho).unwrap_or_default();
        contas.extend(contas_do_pdf(&paginas, &caminho, ORIGEM_EMAIL, recebido, format!("email:{uid}:{}", a.nome.to_lowercase())));
    }
    Ok(contas)
}

fn erro_imap(e: imap::Error) -> String {
    erro::com_detalhes("O servidor de e-mail respondeu de um jeito inesperado.", &e.to_string())
}

/// Regra 11: só a Caixa de Entrada, SOMENTE LEITURA (EXAMINE e BODY.PEEK); do mais recente para
/// trás, no máximo 30 mensagens; resultado por vencimento.
pub fn coletar_email(item: &Item, aj: &Ajustes, hoje: NaiveDate) -> Result<Vec<Encontrada>, String> {
    let pasta = pasta_anexos(&aj.pasta, &item.nome);
    let mut s = email::abrir_imap(&aj.imap.servidor, aj.imap.porta, aj.imap.ssl, &aj.imap.usuario, &aj.imap.senha)?;
    s.examine("INBOX").map_err(erro_imap)?;
    let mut uids: Vec<u32> = s.uid_search(criterio_imap(item, hoje - Duration::days(aj.dias))).map_err(erro_imap)?.into_iter().collect();
    uids.sort_unstable_by(|a, b| b.cmp(a));
    uids.truncate(MAXIMO_MENSAGENS);
    let mut contas = Vec::new();
    for uid in uids {
        let fetches = s.uid_fetch(uid.to_string(), "(INTERNALDATE BODY.PEEK[])").map_err(erro_imap)?;
        for f in fetches.iter() {
            let recebido = f.internal_date().map(|d| d.with_timezone(&Local).date_naive()).unwrap_or(hoje);
            if let Some(b) = f.body() {
                contas.extend(contas_da_mensagem(b, uid, recebido, &pasta)?);
            }
        }
    }
    let _ = s.logout();
    contas.sort_by_key(|c| c.vencimento);
    Ok(contas)
}

/// Uma mensagem recente com PDF, para 'Escolher um e-mail de exemplo'.
#[derive(serde::Serialize)]
pub struct EmailExemplo {
    pub de: String,
    pub assunto: String,
    pub data: String,
    pub anexos: Vec<String>,
}

/// As mensagens recentes da Caixa de Entrada que trazem PDF (somente leitura).
pub fn emails_exemplo(aj: &Ajustes, hoje: NaiveDate, quantos: usize) -> Result<Vec<EmailExemplo>, String> {
    let mut s = email::abrir_imap(&aj.imap.servidor, aj.imap.porta, aj.imap.ssl, &aj.imap.usuario, &aj.imap.senha)?;
    s.examine("INBOX").map_err(erro_imap)?;
    let desde = (hoje - Duration::days(aj.dias)).format("%d-%b-%Y");
    let mut uids: Vec<u32> = s.uid_search(format!("SINCE {desde}")).map_err(erro_imap)?.into_iter().collect();
    uids.sort_unstable_by(|a, b| b.cmp(a));
    let mut lista = Vec::new();
    for uid in uids.into_iter().take(MAXIMO_MENSAGENS) {
        let fetches = s.uid_fetch(uid.to_string(), "(INTERNALDATE BODY.PEEK[])").map_err(erro_imap)?;
        for f in fetches.iter() {
            let Some(m) = f.body().and_then(email::ler_mensagem) else { continue };
            let anexos: Vec<String> = m.anexos.iter().filter(|a| a.nome.to_lowercase().ends_with(".pdf")).map(|a| a.nome.clone()).collect();
            if !anexos.is_empty() {
                let data = f.internal_date().map(|d| datas::br(d.with_timezone(&Local).date_naive())).unwrap_or_default();
                lista.push(EmailExemplo { de: m.de, assunto: m.assunto, data, anexos });
            }
        }
        if lista.len() >= quantos {
            break;
        }
    }
    let _ = s.logout();
    Ok(lista)
}

// ——— Site (roteiro em JSON) ———

/// Mesma expressão de comum/febraban.rs (LINHA_TEXTO), aqui para achar TODAS as linhas de uma página.
static LINHA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d{5}[.\s]?\d{5}[.\s]*\d{5}[.\s]?\d{6}[.\s]*\d{5}[.\s]?\d{6}[.\s]*\d[.\s]*(\d{14})").unwrap());

fn campo(v: &Value, nome: &str) -> String {
    v.get(nome).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn passos(raiz: &Value) -> Vec<&Value> {
    match raiz.get("passos").and_then(Value::as_array) {
        Some(lista) => lista.iter().collect(),
        None => vec![raiz],
    }
}

fn regra(padrao: &str) -> Result<Regex, String> {
    RegexBuilder::new(padrao)
        .case_insensitive(true)
        .build()
        .map_err(|e| erro::com_detalhes("O roteiro deste item tem um erro na regra de busca (Avançado).", &e.to_string()))
}

/// Validação ao salvar (spec 6.5): JSON, pelo menos um endereço em cada passo e regras que compilam.
pub fn validar_roteiro(texto: &str) -> Result<(), String> {
    let raiz: Value = serde_json::from_str(texto).map_err(|e| format!("O roteiro tem um erro perto da linha {}.", e.line()))?;
    let lista = passos(&raiz);
    if lista.is_empty() || lista.iter().any(|p| campo(p, "url").trim().is_empty()) {
        return Err("O roteiro precisa de pelo menos um endereço de site.".into());
    }
    for nome in ["regexLinha", "regexValor", "regexVencimento"] {
        let p = campo(&raiz, nome);
        if !p.is_empty() {
            regra(&p).map_err(|e| e.split(erro::SEPARADOR).next().unwrap_or_default().to_string())?;
        }
    }
    Ok(())
}

/// Marcadores do roteiro trocados pelos dados do item.
pub fn substituir(texto: &str, item: &Item, senha: &str, hoje: NaiveDate) -> String {
    texto
        .replace("{login}", &item.login)
        .replace("{senha}", senha)
        .replace("{identificador}", &item.identificador)
        .replace("{documento}", &texto::digitos(&item.documento))
        .replace("{ano}", &hoje.format("%Y").to_string())
        .replace("{mes}", &hoje.format("%m").to_string())
}

fn erro_site(e: &reqwest::Error) -> String {
    let frase = if e.is_timeout() {
        format!("O site da empresa não respondeu em {ESPERA_SITE} segundos. Tente de novo mais tarde.")
    } else {
        "Não conseguimos falar com o site da empresa (fora do ar ou endereço mudou). Tente mais tarde ou use \"pela pasta\".".into()
    };
    erro::com_detalhes(&frase, &e.to_string())
}

/// Regra 13: passos em sequência com cookies; POST se houver 'campos', senão GET; HTTP não 2xx é
/// falha; só a última resposta é analisada.
pub async fn coletar_http(item: &Item, senha: &str, hoje: NaiveDate) -> Result<Vec<Encontrada>, String> {
    let raiz: Value =
        serde_json::from_str(&item.config_http).map_err(|e| erro::com_detalhes("O roteiro deste item tem erro.", &e.to_string()))?;
    let lista = passos(&raiz);
    if lista.is_empty() {
        return Err("O roteiro precisa de pelo menos um endereço de site.".into());
    }
    let cliente = reqwest::Client::builder()
        .user_agent(crate::comum::http::AGENTE)
        .timeout(Espera::from_secs(ESPERA_SITE))
        .cookie_store(true)
        .build()
        .map_err(|e| erro::com_detalhes("O programa não conseguiu preparar a consulta.", &e.to_string()))?;
    let cabecalhos: Vec<(String, String)> = raiz
        .get("cabecalhos")
        .and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect())
        .unwrap_or_default();
    let mut corpo = String::new();
    for passo in lista {
        let url = substituir(&campo(passo, "url"), item, senha, hoje);
        if url.trim().is_empty() {
            return Err("O roteiro precisa de pelo menos um endereço de site.".into());
        }
        let campos = passo.get("campos").and_then(Value::as_object);
        let mut metodo = campo(passo, "metodo").to_uppercase();
        if metodo.is_empty() {
            metodo = if passo.get("campos").is_some() { "POST" } else { "GET" }.into();
        }
        let metodo = reqwest::Method::from_bytes(metodo.as_bytes()).map_err(|_| "O roteiro deste item tem erro.".to_string())?;
        let mut pedido = cliente.request(metodo, url.trim());
        for (k, v) in &cabecalhos {
            pedido = pedido.header(k.as_str(), v.as_str());
        }
        if let Some(c) = campos {
            let formulario: Vec<(String, String)> = c
                .iter()
                .map(|(k, v)| (k.clone(), substituir(&v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()), item, senha, hoje)))
                .collect();
            pedido = pedido.form(&formulario);
        }
        let resposta = pedido.send().await.and_then(|r| r.error_for_status()).map_err(|e| erro_site(&e))?;
        corpo = resposta.text().await.map_err(|e| erro_site(&e))?;
    }
    extrair(&corpo, &raiz, hoje)
}

/// Decodifica as entidades HTML mais comuns (WebUtility.HtmlDecode).
/// shortcut: só numéricas e as básicas; o suficiente para números e datas, que é o que se extrai.
fn decodificar_html(t: &str) -> String {
    static ENTIDADE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(#x[0-9a-fA-F]+|#\d+|[a-zA-Z]+);").unwrap());
    ENTIDADE
        .replace_all(t, |c: &regex::Captures| {
            let e = &c[1];
            let codigo = if let Some(h) = e.strip_prefix("#x").or_else(|| e.strip_prefix("#X")) {
                u32::from_str_radix(h, 16).ok()
            } else if let Some(d) = e.strip_prefix('#') {
                d.parse().ok()
            } else {
                match e {
                    "amp" => Some(38),
                    "lt" => Some(60),
                    "gt" => Some(62),
                    "quot" => Some(34),
                    "apos" => Some(39),
                    "nbsp" => Some(160),
                    _ => None,
                }
            };
            codigo.and_then(char::from_u32).map(String::from).unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}

/// Valor no formato brasileiro ("R$ 1.234,56"); o que não for número vale 0 (decimal.TryParse pt-BR).
fn valor_br(t: &str) -> Decimal {
    let limpo: String = t.replace("R$", "").chars().filter(|c| !c.is_whitespace() && *c != '.').collect();
    limpo.replace(',', ".").parse().unwrap_or(Decimal::ZERO)
}

fn capturar(texto: &str, padrao: &str) -> Result<String, String> {
    if padrao.is_empty() {
        return Ok(String::new());
    }
    let r = regra(padrao)?;
    Ok(r.captures(texto)
        .map(|c| if r.captures_len() > 1 { c.get(1).map(|g| g.as_str()).unwrap_or_default() } else { c.get(0).unwrap().as_str() }.trim().to_string())
        .unwrap_or_default())
}

/// Regra 13: sobre o texto sem tags, primeiro as linhas digitáveis (regexLinha ou o padrão FEBRABAN)
/// sem repetir; sem nenhuma, regexValor/regexVencimento (grupo 1); sem nada, nenhuma conta.
pub fn extrair(corpo: &str, raiz: &Value, hoje: NaiveDate) -> Result<Vec<Encontrada>, String> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]+>").unwrap());
    let texto = decodificar_html(&TAG.replace_all(corpo, " "));
    let propria = campo(raiz, "regexLinha");
    let r = if propria.is_empty() { LINHA.clone() } else { regra(&propria)? };
    let mut contas: Vec<Encontrada> = Vec::new();
    for m in r.find_iter(&texto) {
        let Some(l) = febraban::ler(m.as_str()) else { continue };
        if contas.iter().any(|c| c.linha == l.linha) {
            continue;
        }
        contas.push(Encontrada {
            vencimento: l.vencimento.unwrap_or(hoje),
            valor: l.valor.unwrap_or(Decimal::ZERO),
            chave: format!("linha:{}", l.linha),
            linha: l.linha,
            caminho: String::new(),
            origem: ORIGEM_PORTAL,
        });
    }
    if !contas.is_empty() {
        return Ok(contas);
    }
    let valor = capturar(&texto, &campo(raiz, "regexValor"))?;
    let vencimento = capturar(&texto, &campo(raiz, "regexVencimento"))?;
    if valor.is_empty() && vencimento.is_empty() {
        return Ok(contas);
    }
    let data = NaiveDate::parse_from_str(&vencimento, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(&vencimento, "%Y-%m-%d"))
        .unwrap_or(hoje);
    let valor = valor_br(&valor);
    contas.push(Encontrada {
        vencimento: data,
        valor,
        linha: String::new(),
        caminho: String::new(),
        origem: ORIGEM_PORTAL,
        // Sem linha digitável, a identidade do boleto é a data + o valor.
        chave: format!("portal:{}:{}", datas::iso(data), dinheiro::para_banco(valor)),
    });
    Ok(contas)
}

// ——— Gravar ———

/// Chaves já usadas pelo item, sem diferenciar maiúsculas. Inclui as contas na Lixeira: a chave
/// continua ocupada e a busca não recria uma conta excluída (Q-D6, spec 5.18).
pub fn chaves_de(con: &Connection, despesa_id: i64) -> Result<HashSet<String>, String> {
    let mut st = con.prepare("SELECT chave_origem FROM despesas_lancamentos WHERE despesa_id = ?1").map_err(|e| e.to_string())?;
    let linhas = st.query_map([despesa_id], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?;
    linhas.map(|c| c.map(|c| c.to_lowercase()).map_err(|e| e.to_string())).collect()
}

/// Grava as novas e devolve (novas, repetidas, ids das novas sem valor). Regra 2: INSERT OR IGNORE
/// no índice único (despesa_id, chave_origem); a competência vem do vencimento (regra 3).
pub fn gravar(con: &Connection, despesa_id: i64, encontradas: &[Encontrada], agora: &str) -> Result<(i64, i64, Vec<i64>), String> {
    let mut ja = chaves_de(con, despesa_id)?;
    let (mut novas, mut repetidas, mut sem_valor) = (0, 0, Vec::new());
    for e in encontradas {
        if !e.chave.is_empty() && !ja.insert(e.chave.to_lowercase()) {
            repetidas += 1;
            continue;
        }
        let n = con
            .execute(
                "INSERT OR IGNORE INTO despesas_lancamentos
                    (despesa_id, competencia, vencimento, valor, linha_digitavel, situacao, caminho_arquivo, origem, coletado_em, chave_origem)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
                params![
                    despesa_id,
                    competencia_de(e.vencimento),
                    datas::iso(e.vencimento),
                    dinheiro::para_banco(e.valor),
                    e.linha,
                    e.caminho,
                    e.origem,
                    agora,
                    e.chave
                ],
            )
            .map_err(|e| erro::com_detalhes("Não foi possível gravar a conta encontrada.", &e.to_string()))?;
        if n == 0 {
            repetidas += 1;
        } else {
            novas += 1;
            if e.valor.is_zero() && e.linha.is_empty() {
                sem_valor.push(con.last_insert_rowid());
            }
        }
    }
    Ok((novas, repetidas, sem_valor))
}
