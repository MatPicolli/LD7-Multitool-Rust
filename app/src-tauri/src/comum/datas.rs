//! Datas: no banco sempre 'yyyy-MM-dd'; na tela sempre 'dd/MM/aaaa'.

use chrono::{Datelike, Local, NaiveDate};

pub fn hoje() -> NaiveDate {
    Local::now().date_naive()
}

/// 'yyyy-MM-dd', o formato do banco.
pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn ler_iso(texto: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texto.trim(), "%Y-%m-%d").ok()
}

/// 'dd/MM/aaaa', o formato da tela.
pub fn br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Data do banco para a tela; vazio se não for uma data.
pub fn iso_para_br(texto: &str) -> String {
    ler_iso(texto).map(br).unwrap_or_default()
}

/// Lê o que se digita ou vem de planilha (LeitorXlsx.cs): dd/MM/yyyy, d/M/yyyy, dd/MM/yy, d/M/yy e yyyy-MM-dd.
/// Ano com 2 dígitos segue o pt-BR do .NET: até 49 é 20xx, de 50 em diante é 19xx.
pub fn ler_br(texto: &str) -> Option<NaiveDate> {
    let t = texto.trim();
    if let Some(d) = ler_iso(t) {
        return Some(d);
    }
    let partes: Vec<&str> = t.split('/').collect();
    let [d, m, a] = partes.as_slice() else { return None };
    if d.is_empty() || m.is_empty() || d.len() > 2 || m.len() > 2 || !(a.len() == 2 || a.len() == 4) {
        return None;
    }
    let mut ano: i32 = a.parse().ok()?;
    if a.len() == 2 {
        ano += if ano <= 49 { 2000 } else { 1900 };
    }
    NaiveDate::from_ymd_opt(ano, m.parse().ok()?, d.parse().ok()?)
}

/// Data digitada para o banco.
pub fn br_para_iso(texto: &str) -> Option<String> {
    ler_br(texto).map(iso)
}

/// Mês de referência 'MM/aaaa' (competência das contas).
pub fn mes_ano(d: NaiveDate) -> String {
    format!("{:02}/{}", d.month(), d.year())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let d = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
        assert_eq!(iso(d), "2026-02-03");
        assert_eq!(br(d), "03/02/2026");
        assert_eq!(iso_para_br("2026-02-03"), "03/02/2026");
        assert_eq!(iso_para_br(""), "");
        for t in ["03/02/2026", "3/2/2026", "03/02/26", "3/2/26", "2026-02-03", " 03/02/2026 "] {
            assert_eq!(ler_br(t), Some(d), "{t}");
        }
        assert_eq!(ler_br("01/01/50"), NaiveDate::from_ymd_opt(1950, 1, 1));
        for t in ["31/02/2026", "", "3/2", "03-02-2026", "003/02/2026", "1/1/202"] {
            assert_eq!(ler_br(t), None, "{t}");
        }
        assert_eq!(br_para_iso("9/12/2026").as_deref(), Some("2026-12-09"));
        assert_eq!(mes_ano(d), "02/2026");
    }
}
