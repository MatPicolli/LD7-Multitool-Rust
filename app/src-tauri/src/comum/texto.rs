//! Texto: pesquisa sem acentos, maiúsculas nem pontuação (spec 5.7) e plural de verdade (5.16).

use unicode_normalization::UnicodeNormalization;

/// Minúsculas, sem acentos e só letras e dígitos: "12.345.678/0001-90" → "12345678000190",
/// "São José" → "saojose". É a chave que a pesquisa compara.
pub fn chave(texto: &str) -> String {
    texto
        .nfd()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Cada palavra da consulta precisa aparecer em algum dos campos (ordem não importa).
/// A mesma regra está em `casa` de app/src/comum/formato.ts — mudou uma, mude a outra.
pub fn casa(campos: &[&str], consulta: &str) -> bool {
    let alvo: String = campos.iter().map(|c| chave(c)).collect::<Vec<_>>().join(" ");
    consulta.split_whitespace().map(chave).filter(|t| !t.is_empty()).all(|t| alvo.contains(&t))
}

/// Só os dígitos (CPF/CNPJ, CEP, telefone, linha digitável).
pub fn digitos(texto: &str) -> String {
    texto.chars().filter(char::is_ascii_digit).collect()
}

/// "1 boleto", "3 boletos".
pub fn plural(n: i64, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pesquisa() {
        assert_eq!(chave("São José"), "saojose");
        assert!(casa(&["ACME LTDA", "12.345.678/0001-90"], "acme 12345678000190"));
        assert!(casa(&["Joaçaba"], "JOACABA"));
        assert!(casa(&["R$ 1.234,50"], "1234,50"));
        assert!(casa(&["R$ 1.234,50"], "1234.50"));
        assert!(casa(&["qualquer"], "  "));
        assert!(!casa(&["ACME"], "acme beta"));
        assert_eq!(digitos("123.456.789-09"), "12345678909");
        assert_eq!(plural(1, "boleto", "boletos"), "1 boleto");
        assert_eq!(plural(0, "boleto", "boletos"), "0 boletos");
    }
}
