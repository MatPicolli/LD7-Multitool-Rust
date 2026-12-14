//! Cálculos que reproduzem a planilha "Comissão" (spec 6.4, "Regras que não podem mudar";
//! GeradorParcelas.cs, FechamentoComissoes.cs e Comissao.cs do programa antigo).

use std::sync::LazyLock;

use chrono::{Datelike, Duration, Months, NaiveDate};
use regex::Regex;
use rust_decimal::{Decimal, RoundingStrategy};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// 'Repetir a cada': dias entre vencimentos; 0 = todo mês, no mesmo dia (regra 8).
pub const INTERVALOS: [u32; 7] = [7, 14, 15, 21, 28, 30, 0];

/// Regra 3: valor_parcela × percentual / 100, sem arredondar (só a exibição usa 2 casas).
pub fn comissao(valor_parcela: Decimal, percentual: Decimal) -> Decimal {
    (valor_parcela * percentual / Decimal::ONE_HUNDRED).normalize()
}

/// Regra 5: trunca nos centavos e a última parcela leva a diferença.
pub fn dividir(total: Decimal, quantidade: u32) -> Vec<Decimal> {
    let q = Decimal::from(quantidade.max(1));
    let parcela = (total / q * Decimal::ONE_HUNDRED).floor() / Decimal::ONE_HUNDRED;
    let mut valores = vec![parcela; quantidade.max(1) as usize];
    if let Some(ultima) = valores.last_mut() {
        *ultima = total - parcela * (q - Decimal::ONE);
    }
    valores
}

/// Regra 6: 'UNICA' com 1 parcela; senão '01/13'.
pub fn rotulo(indice: u32, quantidade: u32) -> String {
    if quantidade == 1 { "UNICA".into() } else { format!("{:02}/{:02}", indice + 1, quantidade) }
}

static FORMATO_BOLETO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)-(\d)$").unwrap());

/// Regra 7: '364-6' segue 364-7 … 364-9, 365-0; outro texto (PIX, vazio) se repete.
pub fn boleto(primeiro: &str, deslocamento: u32) -> String {
    let texto = primeiro.trim();
    let Some(c) = FORMATO_BOLETO.captures(texto) else { return texto.into() };
    if deslocamento == 0 {
        return texto.into();
    }
    let digitos = format!("{}{}", &c[1], &c[2]);
    let Some(proximo) = digitos.parse::<i64>().ok().and_then(|n| n.checked_add(deslocamento as i64)) else { return texto.into() };
    let proximo = format!("{proximo:0largura$}", largura = digitos.len());
    let (antes, ultimo) = proximo.split_at(proximo.len() - 1);
    format!("{antes}-{ultimo}")
}

/// Regra 8: AddDays(intervalo × i), ou AddMonths(i) quando o intervalo é 0 (fim do mês fica no último dia).
pub fn vencimento(primeiro: NaiveDate, intervalo: u32, indice: u32) -> NaiveDate {
    if intervalo > 0 {
        primeiro + Duration::days(intervalo as i64 * indice as i64)
    } else {
        primeiro.checked_add_months(Months::new(indice)).unwrap_or(primeiro)
    }
}

/// Uma parcela de uma venda nova, antes de gravar (a prévia de 'Lançar venda').
#[derive(serde::Serialize, Debug, PartialEq)]
pub struct Gerada {
    pub parcela: String,
    pub numero_boleto: String,
    pub vencimento: String,
    pub valor_parcela: String,
    pub comissao: String,
}

pub fn gerar(valor: Decimal, quantidade: u32, primeiro: NaiveDate, intervalo: u32, primeiro_boleto: &str, percentual: Decimal) -> Vec<Gerada> {
    let quantidade = quantidade.max(1);
    dividir(valor, quantidade)
        .into_iter()
        .zip(0..)
        .map(|(v, i)| Gerada {
            parcela: rotulo(i, quantidade),
            numero_boleto: boleto(primeiro_boleto, i),
            vencimento: crate::comum::datas::iso(vencimento(primeiro, intervalo, i)),
            valor_parcela: v.to_string(),
            comissao: comissao(v, percentual).to_string(),
        })
        .collect()
}

/// Regra 12: 'até' = hoje; 'de' = dia seguinte ao maior vencimento já acertado (com data de pagamento);
/// sem nenhum, dia 1 do mês; se 'de' passar de 'até', 'até' − 1 mês + 1 dia.
pub fn periodo_sugerido(ultimo_acertado: Option<NaiveDate>, hoje: NaiveDate) -> (NaiveDate, NaiveDate) {
    let ate = hoje;
    let mut de = match ultimo_acertado {
        Some(u) => u + Duration::days(1),
        None => ate.with_day(1).unwrap_or(ate),
    };
    if de > ate {
        de = ate.checked_sub_months(Months::new(1)).unwrap_or(ate) + Duration::days(1);
    }
    (de, ate)
}

/// Minúsculas, sem acentos e sem espaços nas pontas (Comissao.Normalizar).
pub fn normalizar(texto: &str) -> String {
    texto.trim().nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

/// Regra 21: NF | boleto | parcela normalizados + vencimento yyyy-MM-dd + valor da parcela 0.00 invariante.
pub fn chave_importacao(nota_fiscal: &str, boleto: &str, parcela: &str, vencimento: &str, valor_parcela: Decimal) -> String {
    let valor = valor_parcela.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    format!("{}|{}|{}|{vencimento}|{valor:.2}", normalizar(nota_fiscal), normalizar(boleto), normalizar(parcela))
}

#[cfg(test)]
mod testes {
    use std::str::FromStr;

    use super::*;

    fn d(t: &str) -> Decimal {
        Decimal::from_str(t).unwrap()
    }
    fn dia(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn regra_5_divisao_trunca_e_a_ultima_leva_a_diferenca() {
        let v = dividir(d("17230.40"), 13);
        assert_eq!(v.len(), 13);
        assert!(v[..12].iter().all(|p| *p == d("1325.41")));
        assert_eq!(v[12], d("1325.48"));
        assert_eq!(v.iter().sum::<Decimal>(), d("17230.40"));
        assert_eq!(dividir(d("100"), 3), vec![d("33.33"), d("33.33"), d("33.34")]);
        assert_eq!(dividir(d("90"), 3), vec![d("30"), d("30"), d("30")]);
        assert_eq!(dividir(d("500"), 1), vec![d("500")]);
    }

    #[test]
    fn regra_6_rotulo_da_parcela() {
        assert_eq!(rotulo(0, 1), "UNICA");
        assert_eq!(rotulo(0, 13), "01/13");
        assert_eq!(rotulo(12, 13), "13/13");
        assert_eq!(rotulo(99, 120), "100/120");
    }

    #[test]
    fn regra_7_boleto_em_sequencia() {
        let seq: Vec<String> = (0..5).map(|i| boleto("364-6", i)).collect();
        assert_eq!(seq, ["364-6", "364-7", "364-8", "364-9", "365-0"]);
        assert_eq!(boleto(" 009-9 ", 1), "010-0");
        assert_eq!(boleto("99-9", 1), "100-0");
        assert_eq!(boleto("PIX", 3), "PIX");
        assert_eq!(boleto("", 2), "");
        assert_eq!(boleto("364-67", 1), "364-67");
    }

    #[test]
    fn regra_8_vencimentos_por_dias_ou_todo_mes() {
        assert_eq!(vencimento(dia(2026, 1, 31), 30, 2), dia(2026, 4, 1));
        assert_eq!(vencimento(dia(2026, 1, 31), 7, 1), dia(2026, 2, 7));
        // Todo mês: AddMonths(i) a partir do primeiro (fevereiro fica no dia 28).
        assert_eq!(vencimento(dia(2026, 1, 31), 0, 1), dia(2026, 2, 28));
        assert_eq!(vencimento(dia(2026, 1, 31), 0, 2), dia(2026, 3, 31));
        assert_eq!(INTERVALOS, [7, 14, 15, 21, 28, 30, 0]);
    }

    #[test]
    fn gerar_venda_completa_com_comissao_cheia() {
        let g = gerar(d("17230.40"), 13, dia(2026, 12, 10), 30, "364-6", d("10"));
        assert_eq!(g.len(), 13);
        assert_eq!(g[0], Gerada { parcela: "01/13".into(), numero_boleto: "364-6".into(), vencimento: "2026-12-10".into(), valor_parcela: "1325.41".into(), comissao: "132.541".into() });
        assert_eq!(g[12].numero_boleto, "365-8");
        assert_eq!(g[12].valor_parcela, "1325.48");
        assert_eq!(g[12].vencimento, "2027-12-05");
        let a_vista = gerar(d("50"), 1, dia(2026, 12, 10), 30, "PIX", d("10"));
        assert_eq!(a_vista[0].parcela, "UNICA");
    }

    #[test]
    fn regra_3_comissao_sem_arredondar_por_linha() {
        assert_eq!(comissao(d("1325.41"), d("10")), d("132.541"));
        let soma: Decimal = (0..3).map(|_| comissao(d("0.05"), d("10"))).sum();
        assert_eq!(soma, d("0.015"));
    }

    #[test]
    fn regra_12_periodo_sugerido() {
        let hoje = dia(2026, 9, 7);
        assert_eq!(periodo_sugerido(Some(dia(2026, 8, 7)), hoje), (dia(2026, 8, 8), hoje));
        assert_eq!(periodo_sugerido(None, hoje), (dia(2026, 9, 1), hoje));
        // Último acertado já é hoje ou depois: um mês para trás.
        assert_eq!(periodo_sugerido(Some(dia(2026, 9, 30)), hoje), (dia(2026, 8, 8), hoje));
        assert_eq!(periodo_sugerido(Some(dia(2026, 3, 31)), dia(2026, 3, 31)), (dia(2026, 3, 1), dia(2026, 3, 31)));
    }

    #[test]
    fn regra_21_chave_de_importacao() {
        assert_eq!(chave_importacao(" 23 ", "364-6", "01/13", "2026-12-10", d("1325.4")), "23|364-6|01/13|2026-12-10|1325.40");
        assert_eq!(chave_importacao("NF", "PIX", "ÚNICA", "2026-01-02", d("10.005")), "nf|pix|unica|2026-01-02|10.01");
    }
}
