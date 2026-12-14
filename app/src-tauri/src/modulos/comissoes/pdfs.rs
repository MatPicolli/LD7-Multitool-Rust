//! Os PDFs de Comissões, com os títulos da planilha (Q-C1): a tabela para imprimir e preencher
//! à mão (regra 23, TabelaComissoesPdf.cs) e o fechamento do vendedor (regra 24,
//! FechamentoComissaoPdf.cs). E a cópia do fechamento em texto (regra 25).

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use rust_decimal::Decimal;

use super::Parcela;
use crate::comum::{
    datas, dinheiro,
    pdf::{self, Alinhar, Estilo, Orientacao, Pdf},
    texto::plural,
};

pub const PASTA_IMPRESSAO: &str = "Comissoes_Impressao";
pub const PASTA_FECHAMENTOS: &str = "Fechamentos_Comissao";

#[derive(Clone, Copy)]
enum Forma {
    Centro,
    Esquerda,
    /// 'R$' à esquerda e o número à direita, como o formato contábil do Excel.
    Moeda,
}

/// 'Pago' / 'Não pago' (só nos PDFs; a tela usa 'A receber', 'Recebida', 'Paga ao vendedor').
fn status(p: &Parcela) -> &'static str {
    if p.paga { "Pago" } else { "Não pago" }
}

/// '10195140' → '10.195.140' (só dígitos, mais de 3, sem zero à esquerda); texto fica igual.
pub fn milhar(texto: &str) -> String {
    if texto.len() > 3
        && !texto.starts_with('0')
        && texto.chars().all(|c| c.is_ascii_digit())
        && let Ok(n) = texto.parse::<Decimal>()
    {
        return dinheiro::numero(n).trim_end_matches(",00").to_string();
    }
    texto.to_string()
}

const IMP_MARGEM: f32 = 24.0;
const IMP_LINHA: f32 = 14.0;
const IMP_CABECALHO: f32 = 16.0;
/// Larguras da planilha; somam 794 pt (A4 deitado menos as margens).
const IMP_COLUNAS: [(&str, f32, Forma); 12] = [
    ("Nº", 22.0, Forma::Centro),
    ("Nota fiscal", 62.0, Forma::Centro),
    ("Nº b", 38.0, Forma::Centro),
    ("Cliente", 138.0, Forma::Esquerda),
    ("REF. Pedido", 58.0, Forma::Esquerda),
    ("Valor NF", 70.0, Forma::Moeda),
    ("Vencimento", 68.0, Forma::Centro),
    ("Nº de parcelas", 64.0, Forma::Centro),
    ("Valor da parcela", 70.0, Forma::Moeda),
    ("Comissão", 64.0, Forma::Moeda),
    ("Status da comissão", 74.0, Forma::Centro),
    ("pag. comissão", 66.0, Forma::Centro),
];

fn celulas_impressao(numero: usize, p: Option<&Parcela>) -> [String; 12] {
    let mut c: [String; 12] = Default::default();
    c[0] = numero.to_string();
    if let Some(p) = p {
        c[1] = milhar(&p.nota_fiscal);
        c[2] = p.numero_boleto.clone();
        c[3] = p.cliente.clone();
        c[4] = milhar(&p.ref_pedido);
        c[5] = dinheiro::numero(dinheiro::ler_banco(&p.valor_nf));
        c[6] = datas::iso_para_br(&p.vencimento);
        c[7] = p.parcela.clone();
        c[8] = dinheiro::numero(dinheiro::ler_banco(&p.valor_parcela));
        c[9] = dinheiro::numero(dinheiro::ler_banco(&p.comissao));
        c[10] = status(p).into();
        c[11] = datas::iso_para_br(&p.data_pagamento);
    }
    c
}

struct Folha {
    pdf: Pdf,
    titulo: String,
    y: f32,
    topo: f32,
    largura: f32,
}

impl Folha {
    fn fundo(&self) -> f32 {
        self.pdf.altura - IMP_MARGEM
    }

    /// Linhas verticais pontilhadas abaixo do cabeçalho e contorno contínuo da tabela.
    fn fechar_pagina(&self) {
        let mut x = IMP_MARGEM;
        for (_, largura, _) in &IMP_COLUNAS[..IMP_COLUNAS.len() - 1] {
            x += largura;
            self.pdf.linha(x, self.topo + IMP_CABECALHO, x, self.y, 0.4, true);
        }
        let (x0, x1, y0, y1) = (IMP_MARGEM, IMP_MARGEM + self.largura, self.topo, self.y);
        for (a, b, c, d) in [(x0, y0, x1, y0), (x1, y0, x1, y1), (x1, y1, x0, y1), (x0, y1, x0, y0)] {
            self.pdf.linha(a, b, c, d, 0.8, false);
        }
    }

    fn abrir_pagina(&mut self) {
        if self.pdf.pagina() > 1 || self.y > 0.0 {
            self.fechar_pagina();
            self.pdf.nova_pagina();
        }
        self.y = IMP_MARGEM;
        // Título só na 1ª página.
        if self.pdf.pagina() == 1 {
            self.pdf.texto(&self.titulo, IMP_MARGEM, self.y, 9.0, Estilo::Negrito);
            self.y += 16.0;
        }
        self.topo = self.y;
        self.pdf.retangulo(IMP_MARGEM, self.y, self.largura, IMP_CABECALHO, 0.85);
        let mut x = IMP_MARGEM;
        for (titulo, largura, _) in IMP_COLUNAS {
            self.pdf.texto_em(titulo, x + 2.0, self.y + 4.0, largura - 4.0, 7.0, Estilo::Negrito, Alinhar::Centro);
            x += largura;
        }
        self.y += IMP_CABECALHO;
        let rodape = format!("Página {}", self.pdf.pagina());
        self.pdf.texto_em(&rodape, IMP_MARGEM, self.fundo() + 6.0, self.largura, 6.5, Estilo::Italico, Alinhar::Direita);
    }

    fn linha(&mut self, numero: usize, p: Option<&Parcela>) {
        if self.y + IMP_LINHA > self.fundo() {
            self.abrir_pagina();
        }
        let mut x = IMP_MARGEM;
        for ((_, largura, forma), texto) in IMP_COLUNAS.iter().zip(celulas_impressao(numero, p)) {
            let (cx, cl, cy) = (x + 3.0, largura - 6.0, self.y + 3.0);
            if !texto.is_empty() {
                match forma {
                    Forma::Moeda => {
                        self.pdf.texto("R$", cx, cy, 7.5, Estilo::Normal);
                        self.pdf.texto_em(&texto, cx, cy, cl, 7.5, Estilo::Normal, Alinhar::Direita);
                    }
                    Forma::Centro => self.pdf.texto_em(&texto, cx, cy, cl, 7.5, Estilo::Normal, Alinhar::Centro),
                    Forma::Esquerda => self.pdf.texto_em(&texto, cx, cy, cl, 7.5, Estilo::Normal, Alinhar::Esquerda),
                }
            }
            x += largura;
        }
        self.y += IMP_LINHA;
        self.pdf.linha(IMP_MARGEM, self.y, IMP_MARGEM + self.largura, self.y, 0.4, true);
    }
}

/// Regra 23. As parcelas saem na ordem recebida, numeradas 1..n; as linhas em branco continuam
/// a numeração e, havendo alguma, a última página é completada até o fim.
pub fn tabela(parcelas: &[Parcela], linhas_em_branco: usize, titulo: &str, pasta: &Path) -> Result<PathBuf, String> {
    let caminho = pdf::caminho_livre(&pasta.join(PASTA_IMPRESSAO), "Tabela de comissões")?;
    let mut f = Folha {
        pdf: Pdf::novo(titulo, Orientacao::Paisagem)?,
        titulo: titulo.into(),
        y: 0.0,
        topo: 0.0,
        largura: IMP_COLUNAS.iter().map(|c| c.1).sum(),
    };
    f.abrir_pagina();
    let mut n = 0;
    for p in parcelas {
        n += 1;
        f.linha(n, Some(p));
    }
    for _ in 0..linhas_em_branco {
        n += 1;
        f.linha(n, None);
    }
    while linhas_em_branco > 0 && f.y + IMP_LINHA <= f.fundo() {
        n += 1;
        f.linha(n, None);
    }
    f.fechar_pagina();
    f.pdf.salvar(&caminho)?;
    Ok(caminho)
}

/// 9 colunas do fechamento (sem Nº, Status e data); somam 770 pt.
const FEC_COLUNAS: [(&str, f32, Alinhar); 9] = [
    ("Nota fiscal", 66.0, Alinhar::Esquerda),
    ("Nº b", 56.0, Alinhar::Esquerda),
    ("Cliente", 206.0, Alinhar::Esquerda),
    ("REF. Pedido", 72.0, Alinhar::Esquerda),
    ("Valor NF", 80.0, Alinhar::Direita),
    ("Vencimento", 68.0, Alinhar::Esquerda),
    ("Nº de parcelas", 70.0, Alinhar::Esquerda),
    ("Valor da parcela", 76.0, Alinhar::Direita),
    ("Comissão", 76.0, Alinhar::Direita),
];
const FEC_MARGEM: f32 = 36.0;
const FEC_LINHA: f32 = 18.0;
const FEC_CABECALHO: f32 = 22.0;

fn celulas_fechamento(p: &Parcela) -> [String; 9] {
    let r = |v: &str| dinheiro::formatar(dinheiro::ler_banco(v));
    [
        p.nota_fiscal.clone(),
        p.numero_boleto.clone(),
        p.cliente.clone(),
        p.ref_pedido.clone(),
        r(&p.valor_nf),
        datas::iso_para_br(&p.vencimento),
        p.parcela.clone(),
        r(&p.valor_parcela),
        r(&p.comissao),
    ]
}

pub fn total(parcelas: &[Parcela]) -> Decimal {
    parcelas.iter().map(|p| dinheiro::ler_banco(&p.comissao)).sum()
}

/// Regra 24: 'Comissão yyyy-MM-dd a yyyy-MM-dd.pdf' em Fechamentos_Comissao; se o anterior estiver
/// aberto, grava ao lado com a hora.
pub fn fechamento(parcelas: &[Parcela], de: NaiveDate, ate: NaiveDate, pasta: &Path) -> Result<PathBuf, String> {
    let nome = format!("Comissão {} a {}", datas::iso(de), datas::iso(ate));
    let caminho = pdf::caminho_livre(&pasta.join(PASTA_FECHAMENTOS), &nome)?;
    let mut pdf = Pdf::novo(&format!("Comissão MILITARI — {} a {}", datas::br(de), datas::br(ate)), Orientacao::Paisagem)?;
    let largura: f32 = FEC_COLUNAS.iter().map(|c| c.1).sum();
    let fundo = pdf.altura - FEC_MARGEM;
    let subtitulo = format!(
        "Vencimentos de {} a {}   •   {}   •   gerado em {}",
        datas::br(de),
        datas::br(ate),
        plural(parcelas.len() as i64, "parcela", "parcelas"),
        chrono::Local::now().format("%d/%m/%Y %H:%M")
    );
    let cabecalho = |pdf: &mut Pdf, primeira: bool| -> f32 {
        if !primeira {
            pdf.nova_pagina();
        }
        let mut y = FEC_MARGEM;
        if primeira {
            pdf.texto("Comissão MILITARI — fechamento", FEC_MARGEM, y, 15.0, Estilo::Negrito);
            y += 24.0;
            pdf.texto(&subtitulo, FEC_MARGEM, y, 9.5, Estilo::Normal);
            y += 24.0;
        }
        pdf.retangulo(FEC_MARGEM, y, largura, FEC_CABECALHO, 0.8);
        let mut x = FEC_MARGEM;
        for (t, l, a) in FEC_COLUNAS {
            pdf.texto_em(t, x + 4.0, y + 6.0, l - 8.0, 8.5, Estilo::Negrito, a);
            x += l;
        }
        let rodape = format!("Página {}", pdf.pagina());
        pdf.texto_em(&rodape, FEC_MARGEM, fundo + 8.0, pdf.largura - 2.0 * FEC_MARGEM, 7.5, Estilo::Italico, Alinhar::Direita);
        y + FEC_CABECALHO
    };
    let mut y = cabecalho(&mut pdf, true);
    for (i, p) in parcelas.iter().enumerate() {
        if y + FEC_LINHA > fundo {
            y = cabecalho(&mut pdf, false);
        }
        if i % 2 == 1 {
            pdf.retangulo(FEC_MARGEM, y, largura, FEC_LINHA, 0.96);
        }
        let mut x = FEC_MARGEM;
        for ((_, l, a), texto) in FEC_COLUNAS.iter().zip(celulas_fechamento(p)) {
            pdf.texto_em(&texto, x + 4.0, y + 4.5, l - 8.0, 8.5, Estilo::Normal, *a);
            x += l;
        }
        y += FEC_LINHA;
    }
    // SOMA, como no rodapé da tabela da planilha.
    if y + 34.0 > fundo {
        y = cabecalho(&mut pdf, false);
    }
    y += 8.0;
    let larg_soma = FEC_COLUNAS[7].1 + FEC_COLUNAS[8].1;
    let xs = FEC_MARGEM + largura - larg_soma;
    for (a, b, c, d) in [(xs, y, xs + larg_soma, y), (xs + larg_soma, y, xs + larg_soma, y + 24.0), (xs + larg_soma, y + 24.0, xs, y + 24.0), (xs, y + 24.0, xs, y)] {
        pdf.linha(a, b, c, d, 1.2, false);
    }
    pdf.texto("SOMA:", xs + 6.0, y + 6.0, 10.5, Estilo::Negrito);
    pdf.texto_em(&dinheiro::formatar(total(parcelas)), xs, y + 6.0, larg_soma - 6.0, 10.5, Estilo::Negrito, Alinhar::Direita);
    pdf.salvar(&caminho)?;
    Ok(caminho)
}

/// Regra 25: separado por tabulação, para colar no Excel ou no WhatsApp, com a SOMA no fim.
pub fn texto_fechamento(parcelas: &[Parcela]) -> String {
    let mut linhas = vec!["Nota fiscal\tNº b\tCliente\tREF. Pedido\tValor NF\tVencimento\tNº de parcelas\tValor da parcela\tComissão".to_string()];
    linhas.extend(parcelas.iter().map(|p| celulas_fechamento(p).join("\t")));
    linhas.push(format!("\t\t\t\t\t\t\tSOMA:\t{}", dinheiro::formatar(total(parcelas))));
    linhas.join("\r\n") + "\r\n"
}

/// 'Imprimir': manda o PDF para a impressora padrão pelo programa de PDF do Windows.
#[cfg(windows)]
pub fn mandar_imprimir(caminho: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const SEM_JANELA: u32 = 0x0800_0000;
    let comando = format!("Start-Process -FilePath '{}' -Verb Print", caminho.display().to_string().replace('\'', "''"));
    let saida = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &comando])
        .creation_flags(SEM_JANELA)
        .output()
        .map_err(|e| e.to_string());
    match saida {
        Ok(s) if s.status.success() => Ok(()),
        Ok(s) => Err(String::from_utf8_lossy(&s.stderr).into_owned()),
        Err(e) => Err(e),
    }
    .map_err(|e| crate::comum::erro::com_detalhes("O PDF foi salvo, mas não há programa para imprimi-lo neste computador. Abra o PDF e imprima por ele.", &e))
}

#[cfg(not(windows))]
pub fn mandar_imprimir(_caminho: &Path) -> Result<(), String> {
    Err("Imprimir direto só funciona no Windows. Abra o PDF e imprima por ele.".into())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::comum::pdf_texto;

    fn parcela(i: i64, paga: bool, data: &str) -> Parcela {
        Parcela {
            id: i,
            numero: i as usize,
            nota_fiscal: "10195140".into(),
            numero_boleto: "364-6".into(),
            cliente: "CLIENTE TESTE".into(),
            ref_pedido: "SEM PEDIDO".into(),
            valor_nf: "17230.40".into(),
            vencimento: "2026-09-07".into(),
            parcela: "01/13".into(),
            valor_parcela: "1325.41".into(),
            percentual: "10".into(),
            paga,
            data_pagamento: data.into(),
            venda_id: None,
            comissao: "132.541".into(),
        }
    }

    fn pasta() -> PathBuf {
        std::env::temp_dir().join(format!("ld7-comissoes-pdf-{}-{:?}", std::process::id(), std::thread::current().id()))
    }

    #[test]
    fn regra_23_impressao_com_linhas_em_branco_e_titulos_da_planilha() {
        assert_eq!(milhar("10195140"), "10.195.140");
        assert_eq!(milhar("0123"), "0123");
        assert_eq!(milhar("123"), "123");
        assert_eq!(milhar("SEM PEDIDO"), "SEM PEDIDO");
        let pasta = pasta();
        let ps: Vec<Parcela> = (1..=3).map(|i| parcela(i, i == 1, if i == 1 { "2026-09-07" } else { "" })).collect();
        let caminho = tabela(&ps, 50, "NOVA MILITARI (2026)", &pasta).unwrap();
        assert!(caminho.ends_with("Comissoes_Impressao/Tabela de comissões.pdf"));
        let paginas = pdf_texto::paginas(&caminho).unwrap();
        // 3 parcelas + 50 em branco não cabem numa folha deitada: a segunda é completada até o fim.
        assert_eq!(paginas.len(), 2);
        let p1 = &paginas[0];
        for t in ["NOVA MILITARI (2026)", "Status da comissão", "pag. comissão", "Nº de parcelas", "10.195.140", "1.325,41", "132,54", "Não pago", "07/09/2026", "Página 1"] {
            assert!(p1.contains(t), "falta {t:?}");
        }
        assert!(!paginas[1].contains("NOVA MILITARI"), "título só na 1ª página");
        assert!(paginas[1].contains("53") && paginas[1].contains("Página 2"));
        // Sem linhas em branco, só as parcelas (e nenhuma página a mais).
        let c2 = tabela(&ps[..1], 0, "NOVA MILITARI", &pasta).unwrap();
        assert_eq!(pdf_texto::paginas(&c2).unwrap().len(), 1);
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn regra_24_pdf_do_fechamento_e_regra_25_copia() {
        let pasta = pasta();
        let ps: Vec<Parcela> = (1..=2).map(|i| parcela(i, true, "")).collect();
        let de = NaiveDate::from_ymd_opt(2026, 8, 8).unwrap();
        let ate = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
        let caminho = fechamento(&ps, de, ate, &pasta).unwrap();
        assert!(caminho.ends_with("Fechamentos_Comissao/Comissão 2026-08-08 a 2026-09-07.pdf"));
        let texto = pdf_texto::paginas(&caminho).unwrap().concat();
        for t in ["Comissão MILITARI — fechamento", "08/08/2026 a 07/09/2026", "2 parcelas", "SOMA:", "R$ 265,08", "REF. Pedido"] {
            assert!(texto.contains(t), "falta {t:?}");
        }
        assert!(!texto.contains("Status"));
        let copia = texto_fechamento(&ps);
        let linhas: Vec<&str> = copia.trim_end().split("\r\n").collect();
        assert_eq!(linhas[0], "Nota fiscal\tNº b\tCliente\tREF. Pedido\tValor NF\tVencimento\tNº de parcelas\tValor da parcela\tComissão");
        assert_eq!(linhas[1], "10195140\t364-6\tCLIENTE TESTE\tSEM PEDIDO\tR$ 17.230,40\t07/09/2026\t01/13\tR$ 1.325,41\tR$ 132,54");
        assert_eq!(linhas[3], "\t\t\t\t\t\t\tSOMA:\tR$ 265,08");
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
