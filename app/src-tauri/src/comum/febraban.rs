//! Linha digitável FEBRABAN: valor e vencimento de boleto de qualquer banco.
//! Porte fiel de Despesas/Febraban.cs (texto de página/e-mail) e Boletos/LeitorBoletoPdf.cs
//! (páginas de PDF). Mexeu em uma regra, confira a outra.
//!
//! Nos 14 dígitos finais: 4 do fator de vencimento (dias desde 07/10/1997, numeração reiniciada
//! em 1000 no dia 22/02/2025) e 10 do valor em centavos.

use std::sync::LazyLock;

use chrono::{Duration, NaiveDate};
use regex::Regex;
use rust_decimal::Decimal;

/// Despesas/Febraban.cs: aceita pontos e espaços entre os blocos.
static LINHA_TEXTO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\d{5}[.\s]?\d{5}[.\s]*\d{5}[.\s]?\d{6}[.\s]*\d{5}[.\s]?\d{6}[.\s]*\d[.\s]*(\d{14})").unwrap()
});
/// Boletos/LeitorBoletoPdf.cs: o texto do PDF vem mais limpo.
static LINHA_PDF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d{5}\.?\d{5}\s*\d{5}\.?\d{6}\s*\d{5}\.?\d{6}\s*\d\s*(\d{14})").unwrap());
/// Linha "nome do pagador + CNPJ/CPF". Como no .NET, `\s+` também atravessa quebra de linha:
/// um nome numa linha e o CNPJ sozinho na seguinte também casam.
static PAGADOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?<nome>[^\r\n]{4,70}?)\s+(\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}|\d{3}\.\d{3}\.\d{3}-\d{2})\s*$").unwrap()
});
/// Linha da ficha: nº documento, espécie, aceite, data de processamento e NOSSO NÚMERO no fim.
static FICHA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?<doc>[\w./-]{1,15})\s+[A-Z]{1,3}\s+[SN]\s+\d{2}/\d{2}/\d{4}\s+(?<nosso>[\d./-]{2,20})\s*$").unwrap()
});
/// Nosso número solto numa linha ("1334-0"); não colide com CEP nem com datas.
static NOSSO_SOLTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(\d{1,12}-\d)\s*$").unwrap());

#[derive(Debug, PartialEq)]
pub struct LinhaLida {
    /// Só os dígitos da linha digitável inteira (boa chave de origem: "linha:" + isto).
    pub linha: String,
    /// `None` quando o boleto não traz valor (centavos = 0).
    pub valor: Option<Decimal>,
    /// `None` quando o fator é menor que 1000 (boleto sem vencimento).
    pub vencimento: Option<NaiveDate>,
}

/// Vencimento a partir do fator: dias desde 07/10/1997; o que cairia antes de 22/02/2025
/// pertence ao ciclo novo, que recomeçou em 1000 nesse dia.
pub fn vencimento_do_fator(fator: u32) -> Option<NaiveDate> {
    if fator < 1000 {
        return None;
    }
    let base = NaiveDate::from_ymd_opt(1997, 10, 7).unwrap();
    let novo_ciclo = NaiveDate::from_ymd_opt(2025, 2, 22).unwrap();
    let data = base + Duration::days(fator.into());
    Some(if data < novo_ciclo { novo_ciclo + Duration::days(i64::from(fator) - 1000) } else { data })
}

fn campo_livre(c: &str) -> (Option<Decimal>, Option<NaiveDate>) {
    let fator: u32 = c[..4].parse().unwrap_or(0);
    let centavos: i64 = c[4..].parse().unwrap_or(0);
    ((centavos > 0).then(|| Decimal::new(centavos, 2)), vencimento_do_fator(fator))
}

/// Despesas/Febraban.TentarLer: procura uma linha digitável em qualquer texto.
pub fn ler(texto: &str) -> Option<LinhaLida> {
    let m = LINHA_TEXTO.captures(texto)?;
    let (valor, vencimento) = campo_livre(&m[1]);
    Some(LinhaLida { linha: super::texto::digitos(&m[0]), valor, vencimento })
}

#[derive(Debug, PartialEq, Default)]
pub struct BoletoLido {
    /// Pagador; quando não foi achado, o nome do arquivo sem extensão (aí `nome_lido` é false).
    pub nome: String,
    pub nome_lido: bool,
    pub valor: Option<Decimal>,
    pub vencimento: Option<NaiveDate>,
    pub nosso_numero: String,
    /// Nº do documento na ficha (a nota fiscal).
    pub nfe_referente: String,
    pub linha: String,
}

/// LeitorBoletoPdf.Ler sem o acesso ao arquivo: cada página com linha digitável vira um boleto.
/// Nenhuma página reconhecível (PDF escaneado, layout atípico) dá um boleto só, para completar à mão.
/// Diferença consciente do antigo (spec 6.2): o que não foi lido fica `None`, em vez de 0 e "hoje".
pub fn ler_boleto(paginas: &[String], nome_arquivo: &str) -> Vec<BoletoLido> {
    let vazio = || BoletoLido { nome: nome_arquivo.to_string(), ..Default::default() };
    let boletos: Vec<BoletoLido> = paginas
        .iter()
        .filter_map(|texto| {
            let linha = LINHA_PDF.captures(texto)?;
            let mut b = vazio();
            (b.valor, b.vencimento) = campo_livre(&linha[1]);
            b.linha = super::texto::digitos(&linha[0]);
            if let Some(p) = PAGADOR.captures(texto) {
                b.nome = p["nome"].trim().to_string();
                b.nome_lido = true;
            }
            if let Some(f) = FICHA.captures(texto) {
                b.nfe_referente = f["doc"].to_string();
                b.nosso_numero = f["nosso"].to_string();
            } else if let Some(s) = NOSSO_SOLTO.captures(texto) {
                b.nosso_numero = s[1].to_string();
            }
            Some(b)
        })
        .collect();
    if boletos.is_empty() { vec![vazio()] } else { boletos }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::str::FromStr;

    fn data(a: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(a, m, d)
    }

    #[test]
    fn fator_com_ciclo_reiniciado() {
        assert_eq!(vencimento_do_fator(999), None);
        assert_eq!(vencimento_do_fator(1000), data(2025, 2, 22)); // reinício
        assert_eq!(vencimento_do_fator(1001), data(2025, 2, 23));
        assert_eq!(vencimento_do_fator(1660), data(2026, 12, 14));
        // Como no C#: todo fator de 4 dígitos cairia antes de 22/02/2025 no ciclo antigo
        // (9999 = 21/02/2025), então sempre vale o ciclo novo.
        assert_eq!(vencimento_do_fator(9999), data(2025, 2, 22).map(|d| d + Duration::days(8999)));
    }

    #[test]
    fn linha_digitavel_em_texto() {
        let l = ler("Pague até o vencimento: 75691.12345 01234.567890 12345.678901 2 16600000132541 obrigado").unwrap();
        assert_eq!(l.linha, "75691123450123456789012345678901216600000132541");
        assert_eq!(l.valor, Some(Decimal::from_str("1325.41").unwrap()));
        assert_eq!(l.vencimento, data(2026, 12, 14));
        // Sem pontos, com quebras e espaços extras (página de portal).
        let l = ler("75691123450123456789012345678901\n2  00000000000000").unwrap();
        assert_eq!((l.valor, l.vencimento), (None, None));
        assert_eq!(ler("sem boleto aqui 123.456"), None);
    }

    #[test]
    fn paginas_de_pdf() {
        let pagina = "Beneficiário\nLOJA EXEMPLO LTDA - CNPJ 12.345.678/0001-90 - Rua A, 1\nPagador\nCLIENTE TESTE ME 98.765.432/0001-10\n\
                      123 DM N 01/12/2026 1334-0\n75691.12345 01234.567890 12345.678901 2 10000000010050\n";
        let sem_ficha = "FULANO DE TAL 123.456.789-09\n1335-1\n75691.12345 01234.567890 12345.678901 2 10010000020000\n";
        let b = ler_boleto(&[pagina.into(), "página sem boleto".into(), sem_ficha.into()], "BOLETO Cliente-5551");
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].nome, "CLIENTE TESTE ME");
        assert!(b[0].nome_lido);
        assert_eq!(b[0].valor, Some(Decimal::from_str("100.50").unwrap()));
        assert_eq!(b[0].vencimento, data(2025, 2, 22));
        assert_eq!((b[0].nfe_referente.as_str(), b[0].nosso_numero.as_str()), ("123", "1334-0"));
        assert_eq!((b[1].nome.as_str(), b[1].nosso_numero.as_str()), ("FULANO DE TAL", "1335-1"));
        assert_eq!(b[1].vencimento, data(2025, 2, 23));

        let ilegivel = ler_boleto(&["escaneado".into()], "BOLETO Cliente-5551");
        assert_eq!(ilegivel, vec![BoletoLido { nome: "BOLETO Cliente-5551".into(), ..Default::default() }]);
        assert_eq!(ler_boleto(&[], "x").len(), 1);
    }
}
