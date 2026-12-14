//! Ficha cadastral em PDF (FichaClientePdf.cs; spec 6.3 regra 17) e impressão pelo Windows.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::{Cliente, buscar, documento_formatado};
use crate::comum::{
    datas,
    erro,
    pdf::{Estilo, Orientacao, Pdf},
};

/// 'Fichas_Cadastrais' ao lado dos dados (no programa antigo, ao lado do executável, que é onde fica o dados.db).
pub fn pasta() -> PathBuf {
    crate::db::pasta_dados().join("Fichas_Cadastrais")
}

/// '<código> - <razão social>' com os caracteres que o Windows não aceita trocados por '_'.
pub fn nome_arquivo(c: &Cliente) -> String {
    format!("{} - {}", c.codigo, c.razao_social)
        .chars()
        .map(|ch| if ch.is_control() || r#"<>:"/\|?*"#.contains(ch) { '_' } else { ch })
        .collect()
}

pub fn gerar(con: &Connection, id: i64) -> Result<String, String> {
    gerar_em(con, id, &pasta())
}

pub fn gerar_em(con: &Connection, id: i64, pasta: &Path) -> Result<String, String> {
    let c = buscar(con, id)?;
    let rep: Option<(String, String, String, String, bool)> = match c.representante_id {
        Some(r) => con
            .query_row("SELECT nome, email, telefone1, telefone2, excluido_em <> '' FROM representantes WHERE id = ?1", [r], |l| {
                Ok((l.get(0)?, l.get(1)?, l.get(2)?, l.get(3)?, l.get(4)?))
            })
            .ok(),
        None => None,
    };
    // caminho_livre: se a ficha anterior estiver aberta no leitor de PDF, grava ao lado com a hora.
    let caminho = crate::comum::pdf::caminho_livre(pasta, &nome_arquivo(&c))?;

    let mut f = Ficha { pdf: Pdf::novo(&format!("Ficha Cadastral — {}", c.razao_social), Orientacao::Retrato)?, y: MARGEM };
    let largura = f.pdf.largura - MARGEM * 2.0;
    f.pdf.texto_em(&format!("Ficha Cadastral — {}", c.razao_social), MARGEM, f.y, largura, 16.0, Estilo::Negrito, crate::comum::pdf::Alinhar::Esquerda);
    f.y += 30.0;
    let fisica = c.tipo_cliente == 0;
    f.pdf.texto(
        &format!("Código: {}   |   {}   |   {}", c.codigo, if fisica { "Pessoa Física" } else { "Pessoa Jurídica" }, if c.ativo { "Ativo" } else { "Inativo" }),
        MARGEM,
        f.y,
        10.0,
        Estilo::Normal,
    );
    f.y += 24.0;

    f.secao("DADOS DO CLIENTE");
    f.campo("Razão Social", &c.razao_social);
    f.campo("Nome Fantasia", &c.nome_fantasia);
    if fisica {
        f.campo("CPF", &documento_formatado(&c.cpf));
        f.campo("RG", &c.rg);
    } else {
        f.campo("CNPJ", &documento_formatado(&c.cnpj));
    }
    f.campo("Inscrição Estadual", &c.ie);
    f.campo("Inscrição Municipal", &c.inscricao_municipal);
    if fisica {
        f.secao("DADOS PESSOAIS");
        f.campo("Estado civil", &c.estado_civil);
        f.campo("Sexo", &c.sexo);
        f.campo("Data de nascimento", &datas::iso_para_br(&c.data_nascimento));
        f.campo("Nacionalidade", &c.nacionalidade);
        f.campo("Naturalidade", &c.naturalidade);
    }
    f.secao("ENDEREÇO");
    f.campo("Endereço", &juntar(", ", &[&c.endereco, &c.numero]));
    f.campo("Complemento", &c.complemento);
    f.campo("CEP", &cep_formatado(&c.cep));
    f.campo("UF / Cidade / Bairro", &juntar(" / ", &[&c.uf, &c.cidade, &c.bairro]));
    f.secao("CONTATO");
    f.campo("E-mail(s)", &juntar("   |   ", &[&c.email1, &c.email2]));
    f.campo("Telefone / Celular", &juntar("   |   ", &[&c.telefone1, &c.telefone2]));
    f.campo("Site", &c.site);
    f.campo("Contato", &c.contato);
    f.campo("E-mail do contato", &c.contato_email);
    f.campo("Telefone do contato", &c.contato_telefone);
    f.secao("REPRESENTANTE");
    match rep {
        None => f.campo("Representante", "(nenhum)"),
        Some((nome, email, t1, t2, na_lixeira)) => {
            f.campo("Nome", &if na_lixeira { format!("{nome} (na Lixeira)") } else { nome });
            f.campo("E-mail", &email);
            f.campo("Telefone(s)", &juntar("   |   ", &[&t1, &t2]));
        }
    }
    f.y += 16.0;
    f.quebrar_se_faltar(16.0);
    f.pdf.texto(
        &format!("Gerado em {} pelo LD7 Multitool", chrono::Local::now().format("%d/%m/%Y %H:%M:%S")),
        MARGEM,
        f.y,
        8.0,
        Estilo::Italico,
    );
    f.pdf.salvar(&caminho)?;
    Ok(caminho.display().to_string())
}

const MARGEM: f32 = 40.0;
const ROTULO: f32 = 150.0;

struct Ficha {
    pdf: Pdf,
    y: f32,
}

impl Ficha {
    fn quebrar_se_faltar(&mut self, altura: f32) {
        if self.y + altura > self.pdf.altura - MARGEM {
            self.pdf.nova_pagina();
            self.y = MARGEM;
        }
    }

    fn secao(&mut self, titulo: &str) {
        self.quebrar_se_faltar(60.0);
        self.y += 8.0;
        self.pdf.texto(titulo, MARGEM, self.y, 12.0, Estilo::Negrito);
        self.y += 20.0;
        self.pdf.linha(MARGEM, self.y, self.pdf.largura - MARGEM, self.y, 0.5, false);
        self.y += 12.0;
    }

    /// Rótulo e valor; vazio vira '-' e texto longo quebra a linha.
    fn campo(&mut self, rotulo: &str, valor: &str) {
        let largura = self.pdf.largura - MARGEM * 2.0 - ROTULO;
        let valor = if valor.trim().is_empty() { "-" } else { valor.trim() };
        let linhas = quebrar(valor, |t| self.pdf.medir(t, 10.0, Estilo::Normal) <= largura);
        self.quebrar_se_faltar(20.0 * linhas.len() as f32);
        self.pdf.texto(&format!("{rotulo}:"), MARGEM, self.y, 10.0, Estilo::Negrito);
        for l in linhas {
            self.pdf.texto(&l, MARGEM + ROTULO, self.y, 10.0, Estilo::Normal);
            self.y += 16.0;
        }
        self.y += 4.0;
    }
}

/// Quebra por palavras; palavra que sozinha não cabe vai inteira (o texto_em cortaria).
fn quebrar(texto: &str, cabe: impl Fn(&str) -> bool) -> Vec<String> {
    let mut linhas: Vec<String> = Vec::new();
    for palavra in texto.split_whitespace() {
        match linhas.last_mut() {
            Some(l) if cabe(&format!("{l} {palavra}")) => {
                l.push(' ');
                l.push_str(palavra);
            }
            _ => linhas.push(palavra.to_string()),
        }
    }
    linhas
}

/// CEP 00000-000 na ficha, venha como vier (o programa antigo gravava com ou sem traço).
fn cep_formatado(cep: &str) -> String {
    let d = crate::comum::texto::digitos(cep);
    if d.len() == 8 { format!("{}-{}", &d[..5], &d[5..]) } else { cep.to_string() }
}

fn juntar(sep: &str, valores: &[&str]) -> String {
    valores.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(sep)
}

/// 'Imprimir': manda o PDF para a impressora padrão pelo programa associado (verbo Print do Windows).
pub fn imprimir(caminho: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // Só PDF: o caminho vem da tela e o verbo Print executaria o programa associado a qualquer arquivo.
    if !caminho.to_lowercase().ends_with(".pdf") || !Path::new(caminho).is_file() {
        return Err("A ficha não foi encontrada. Gere a ficha de novo.".into());
    }
    // O caminho vai por variável de ambiente para nunca ser interpretado como comando.
    let saida = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", "Start-Process -FilePath $env:LD7_ARQUIVO -Verb Print"])
        .env("LD7_ARQUIVO", caminho)
        .creation_flags(0x0800_0000) // sem janela de console
        .output()
        .map_err(|e| erro::com_detalhes("Não deu para mandar a ficha para a impressora.", &e.to_string()))?;
    if saida.status.success() {
        Ok(())
    } else {
        Err(erro::com_detalhes(
            "O PDF foi salvo, mas não há programa para imprimi-lo neste computador. Abra a ficha e imprima pelo leitor de PDF.",
            &String::from_utf8_lossy(&saida.stderr),
        ))
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::db;

    #[test]
    fn regra_17_nome_do_arquivo_e_quebra_de_linha() {
        let c = Cliente { codigo: "0492".into(), razao_social: "A/B: C?\"D\"*".into(), ..Default::default() };
        assert_eq!(nome_arquivo(&c), "0492 - A_B_ C__D__");
        let l = quebrar("um dois tres quatro", |t| t.len() <= 9);
        assert_eq!(l, vec!["um dois", "tres", "quatro"]);
        assert_eq!(juntar(" / ", &["SP", " ", "Centro"]), "SP / Centro");
        assert_eq!((cep_formatado("01001000").as_str(), cep_formatado("01001-000").as_str(), cep_formatado("").as_str()), ("01001-000", "01001-000", ""));
    }

    #[test]
    fn regra_17_gera_a_ficha_na_pasta() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO representantes (id, nome) VALUES (1, 'Rep Teste');
             INSERT INTO clientes (id, codigo, razao_social, tipo_cliente, cpf, representante_id)
                VALUES (1, '0007', 'Cliente Ficticio de Teste', 0, '11144477735', 1);",
        )
        .unwrap();
        let pasta = std::env::temp_dir().join(format!("ld7-ficha-{}", std::process::id()));
        let caminho = gerar_em(&con, 1, &pasta).unwrap();
        assert!(caminho.ends_with("0007 - Cliente Ficticio de Teste.pdf"));
        assert!(std::fs::metadata(&caminho).unwrap().len() > 1000);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
