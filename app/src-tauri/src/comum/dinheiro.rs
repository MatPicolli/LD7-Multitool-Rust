//! Dinheiro: no banco, texto invariante ("1325.41", como o C# grava); na tela, "R$ 1.325,41".
//! Contas com Decimal; arredondar só no fim (meio para longe do zero, como o decimal do .NET).

use std::str::FromStr;

use rust_decimal::{Decimal, RoundingStrategy};

/// Valor do banco. Texto vazio ou estranho vale zero (como o programa antigo trata).
pub fn ler_banco(texto: &str) -> Decimal {
    Decimal::from_str(texto.trim()).unwrap_or(Decimal::ZERO)
}

/// Valor para gravar no banco, em texto invariante.
pub fn para_banco(v: Decimal) -> String {
    v.to_string()
}

/// "R$ 1.234,56" (negativo: "-R$ 12,50").
pub fn formatar(v: Decimal) -> String {
    format!("R$ {}", numero(v)).replacen("R$ -", "-R$ ", 1)
}

/// "1.234,56", sem o "R$" (colunas de PDF que repetem a planilha).
pub fn numero(v: Decimal) -> String {
    let v = v.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
    let texto = format!("{:.2}", v.abs());
    let (inteiro, centavos) = texto.split_once('.').unwrap_or((&texto, "00"));
    let mut agrupado = String::new();
    for (i, c) in inteiro.chars().enumerate() {
        if i > 0 && (inteiro.len() - i) % 3 == 0 {
            agrupado.push('.');
        }
        agrupado.push(c);
    }
    format!("{}{agrupado},{centavos}", if v.is_sign_negative() && !v.is_zero() { "-" } else { "" })
}

/// Lê o que a pessoa digita ou cola, em pt-BR: "R$ 1.234,56", "1234,56", "1234.56", "1.234".
/// Aceita espaço comum e não separável. `None` se não for um valor.
pub fn ler_digitado(texto: &str) -> Option<Decimal> {
    let limpo: String = texto.replace("R$", "").chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}').collect();
    let (sinal, corpo) = match limpo.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", limpo.as_str()),
    };
    if corpo.is_empty() || !corpo.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') {
        return None;
    }
    let normal = if corpo.contains(',') {
        if corpo.matches(',').count() > 1 {
            return None;
        }
        corpo.replace('.', "").replace(',', ".")
    } else if corpo.matches('.').count() > 1 || corpo.split_once('.').is_some_and(|(_, d)| d.len() == 3) {
        // "1.234" e "1.234.567" são milhar em pt-BR.
        corpo.replace('.', "")
    } else {
        corpo.to_string()
    };
    Decimal::from_str(&format!("{sinal}{normal}")).ok()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(t: &str) -> Decimal {
        Decimal::from_str(t).unwrap()
    }

    #[test]
    fn formata() {
        assert_eq!(formatar(d("0")), "R$ 0,00");
        assert_eq!(formatar(d("1325.41")), "R$ 1.325,41");
        assert_eq!(formatar(d("17230.4")), "R$ 17.230,40");
        assert_eq!(formatar(d("1234567.005")), "R$ 1.234.567,01");
        assert_eq!(formatar(d("-12.5")), "-R$ 12,50");
        assert_eq!(numero(d("999.995")), "1.000,00");
    }

    #[test]
    fn banco_ida_e_volta() {
        assert_eq!(ler_banco("1325.41"), d("1325.41"));
        assert_eq!(ler_banco(""), Decimal::ZERO);
        assert_eq!(ler_banco("abc"), Decimal::ZERO);
        assert_eq!(para_banco(d("1325.41")), "1325.41");
        assert_eq!(ler_banco(&para_banco(d("0.10"))), d("0.1"));
    }

    #[test]
    fn le_o_que_se_digita() {
        for t in ["R$ 1.234,50", "1234,50", "1234.50", "1.234,5", "R$\u{a0}1.234,50", " 1 234,50 "] {
            assert_eq!(ler_digitado(t), Some(d("1234.5")), "{t}");
        }
        assert_eq!(ler_digitado("1.234"), Some(d("1234")));
        assert_eq!(ler_digitado("1.234.567"), Some(d("1234567")));
        assert_eq!(ler_digitado("12.5"), Some(d("12.5")));
        assert_eq!(ler_digitado("-10,00"), Some(d("-10")));
        assert_eq!(ler_digitado("0"), Some(Decimal::ZERO));
        for t in ["", "R$", "abc", "1,2,3", "12a", "--1"] {
            assert_eq!(ler_digitado(t), None, "{t}");
        }
    }
}
