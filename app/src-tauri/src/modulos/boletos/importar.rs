//! Importar PDFs (ImportarBoletosForm.cs + LeitorBoletoPdf.cs). Regras 11, 15 e 19 de 6.2.
//! A tela pede a lista de arquivos e lê um por vez (`ler_pdf`), para mostrar o progresso e parar.

use std::{collections::HashSet, path::Path};

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::{Boleto, duplicata, nfe, validar};
use crate::comum::{datas, dinheiro, febraban, pdf_texto};

#[derive(Serialize, Debug, PartialEq)]
pub struct Arquivos {
    pub pasta: String,
    pub arquivos: Vec<String>,
    /// PDFs da pasta que já viraram boleto.
    pub ja_importados: usize,
}

/// Caminhos já usados por algum boleto, sem maiúsculas. Os da Lixeira também: a chave continua ocupada.
fn usados(con: &Connection) -> Result<HashSet<String>, String> {
    let mut st = con.prepare("SELECT caminho_arquivo FROM boletos WHERE caminho_arquivo <> ''").map_err(|e| e.to_string())?;
    st.query_map([], |l| l.get::<_, String>(0)).and_then(|l| l.map(|c| c.map(|c| c.to_lowercase())).collect()).map_err(|e| e.to_string())
}

/// Regra 15: só *.pdf da pasta principal, pelo nome, pulando os caminhos já usados.
/// `reimportar`: devolve os já importados, para procurar as páginas que ficaram de fora.
pub fn arquivos(con: &Connection, pasta: &str, reimportar: bool) -> Result<Arquivos, String> {
    let usados = usados(con)?;
    let mut todos: Vec<String> = nfe::pdfs_da_pasta(Path::new(pasta)).iter().map(|p| p.display().to_string()).collect();
    todos.sort_by_key(|c| Path::new(c).file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let (importados, novos): (Vec<String>, Vec<String>) = todos.into_iter().partition(|c| usados.contains(&c.to_lowercase()));
    Ok(Arquivos { pasta: pasta.to_string(), ja_importados: importados.len(), arquivos: if reimportar { importados } else { novos } })
}

#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Candidato {
    pub nome: String,
    /// Invariante, ou "" quando não foi lido.
    pub valor: String,
    /// ISO, ou "" quando não foi lido.
    pub validade: String,
    pub nosso_numero: String,
    pub nfe_referente: String,
    pub caminho_arquivo: String,
    pub pagina: Option<i64>,
    /// '1 de 3' quando o PDF tem vários boletos.
    pub parcela: String,
    /// "nome,valor,vencimento": o que a leitura não achou.
    pub nao_lidos: String,
    /// Possível duplicata ('Já cadastrado: vence 10/12/2026'); vem desmarcada.
    pub duplicata: String,
}

/// Regra 11: cada página com linha digitável vira um boleto (parcela); PDF ilegível vira um só,
/// com o nome do arquivo. A leitura nunca falha: o que não foi lido fica vazio e marcado.
pub fn candidatos(paginas: &[String], caminho: &str) -> Vec<Candidato> {
    let nome_arquivo = Path::new(caminho).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut lidos: Vec<(Option<i64>, febraban::BoletoLido)> = paginas
        .iter()
        .enumerate()
        .flat_map(|(i, p)| febraban::ler_boleto(std::slice::from_ref(p), &nome_arquivo).into_iter().filter(|b| !b.linha.is_empty()).map(move |b| (Some(i as i64 + 1), b)))
        .collect();
    if lidos.is_empty() {
        lidos = febraban::ler_boleto(&[], &nome_arquivo).into_iter().map(|b| (None, b)).collect();
    }
    let n = lidos.len();
    lidos
        .into_iter()
        .enumerate()
        .map(|(i, (pagina, b))| {
            let nao_lidos: Vec<&str> =
                [(!b.nome_lido, "nome"), (b.valor.is_none(), "valor"), (b.vencimento.is_none(), "vencimento")].into_iter().filter(|x| x.0).map(|x| x.1).collect();
            Candidato {
                valor: b.valor.map(dinheiro::para_banco).unwrap_or_default(),
                validade: b.vencimento.map(datas::iso).unwrap_or_default(),
                nome: b.nome,
                nosso_numero: b.nosso_numero,
                nfe_referente: b.nfe_referente,
                caminho_arquivo: caminho.to_string(),
                pagina,
                parcela: if n > 1 { format!("{} de {n}", i + 1) } else { String::new() },
                nao_lidos: nao_lidos.join(","),
                duplicata: String::new(),
            }
        })
        .collect()
}

pub fn ler_pdf(con: &Connection, caminho: &str, so_faltando: bool) -> Result<Vec<Candidato>, String> {
    // PDF que não abre é tratado como ilegível (regra 11), não como erro.
    let paginas = pdf_texto::paginas(Path::new(caminho)).unwrap_or_default();
    let mut lista = candidatos(&paginas, caminho);
    if so_faltando {
        lista = faltando(con, caminho, lista)?;
    }
    marcar_duplicatas(con, &mut lista)?;
    Ok(lista)
}

/// 'Reimportar páginas que faltam': fica só a página que não saiu deste arquivo, comparando a página
/// e valor + vencimento com os boletos dele (os da Lixeira também: não recria o que foi excluído).
fn faltando(con: &Connection, caminho: &str, lista: Vec<Candidato>) -> Result<Vec<Candidato>, String> {
    let mut st = con.prepare("SELECT pagina, valor, validade FROM boletos WHERE lower(caminho_arquivo) = lower(?1)").map_err(|e| e.to_string())?;
    let feitos: Vec<(Option<i64>, String, String)> =
        st.query_map([caminho], |l| Ok((l.get(0)?, l.get(1)?, l.get(2)?))).and_then(Iterator::collect).map_err(|e| e.to_string())?;
    Ok(lista
        .into_iter()
        .filter(|c| {
            c.pagina.is_some()
                && !feitos.iter().any(|(p, v, d)| *p == c.pagina || (dinheiro::ler_banco(v) == dinheiro::ler_banco(&c.valor) && *d == c.validade))
        })
        .collect())
}

fn marcar_duplicatas(con: &Connection, lista: &mut [Candidato]) -> Result<(), String> {
    for c in lista.iter_mut() {
        let b = Boleto { nome: c.nome.clone(), valor: c.valor.clone(), validade: c.validade.clone(), nosso_numero: c.nosso_numero.clone(), ..Default::default() };
        if let Some(d) = duplicata(con, &b)? {
            c.duplicata = format!("Já cadastrado: {} vence {}", d.nome, datas::iso_para_br(&d.validade));
        }
    }
    Ok(())
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Resultado {
    pub ids: Vec<i64>,
    pub com_nota: usize,
    pub conferir: usize,
}

/// Grava tudo numa transação: tudo ou nada. A nota de cada um vem de um único índice da pasta (regra 19).
/// O que não foi lido entra como no programa antigo (valor 0, vencimento hoje) e fica marcado para conferir.
pub fn importar(con: &Connection, candidatos: Vec<Candidato>, pasta_nfe: &str, hoje: NaiveDate) -> Result<Resultado, String> {
    let indice = if candidatos.iter().any(|c| !nfe::normalizar(&c.nfe_referente).is_empty()) { nfe::indexar(pasta_nfe) } else { Default::default() };
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut r = Resultado { ids: Vec::new(), com_nota: 0, conferir: 0 };
    for c in candidatos {
        let arquivo = Path::new(&c.caminho_arquivo).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut b = Boleto {
            caminho_nfe: nfe::achar(&indice, &c.nfe_referente).unwrap_or_default(),
            nome: c.nome,
            valor: if c.valor.trim().is_empty() { "0".into() } else { c.valor },
            validade: if c.validade.trim().is_empty() { datas::iso(hoje) } else { c.validade },
            nosso_numero: c.nosso_numero,
            nfe_referente: c.nfe_referente,
            caminho_arquivo: c.caminho_arquivo,
            pagina: c.pagina,
            nao_lidos: c.nao_lidos,
            ..Default::default()
        };
        validar(&mut b).map_err(|e| format!("{arquivo}: {e} Nada foi importado."))?;
        tx.execute(
            "INSERT INTO boletos (nome, valor, validade, nosso_numero, nfe_referente, estado, caminho_arquivo, caminho_nfe, pagina, nao_lidos)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
            rusqlite::params![b.nome, b.valor, b.validade, b.nosso_numero, b.nfe_referente, b.caminho_arquivo, b.caminho_nfe, b.pagina, b.nao_lidos],
        )
        .map_err(|e| crate::comum::erro::com_detalhes("Não consegui gravar os boletos. Nada foi importado.", &e.to_string()))?;
        r.ids.push(tx.last_insert_rowid());
        r.com_nota += usize::from(!b.caminho_nfe.is_empty());
        r.conferir += usize::from(super::precisa_conferir(&b));
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(r)
}

/// 'Desfazer' da importação: tira o lote que acabou de entrar. Não é Excluir (que vai para a Lixeira):
/// estes boletos não existiam antes, e na Lixeira eles ocupariam os caminhos e impediriam importar
/// os mesmos PDFs de novo. Só apaga boletos sem nenhuma mudança de situação ou envio desde então.
pub fn desfazer(con: &Connection, ids: &[i64]) -> Result<usize, String> {
    let tx = con.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut n = 0;
    for id in ids {
        n += tx.execute("DELETE FROM boletos WHERE id = ?1 AND estado = 0 AND enviado_em = '' AND excluido_em = ''", [id]).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(n)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{comum::config, db, modulos::boletos::{consultar, testes::dia}};

    fn gravados(con: &Connection) -> Vec<Boleto> {
        consultar(con, "1 = 1 ORDER BY id", []).unwrap()
    }

    const PAGINA: &str = "Pagador\nCLIENTE TESTE ME 98.765.432/0001-10\n123 DM N 01/12/2026 1334-0\n75691.12345 01234.567890 12345.678901 2 16600000132541\n";
    const PAGINA2: &str = "Pagador\nCLIENTE TESTE ME 98.765.432/0001-10\n123 DM N 01/12/2026 1334-1\n75691.12345 01234.567890 12345.678901 2 16610000132541\n";

    #[test]
    fn regra_11_uma_parcela_por_pagina_e_ilegivel_vira_um_boleto() {
        let c = candidatos(&[PAGINA.into(), "capa sem boleto".into(), PAGINA2.into()], "C:\\B\\BOLETO Cliente-5551.pdf");
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].pagina, c[0].parcela.as_str(), c[0].nome.as_str()), (Some(1), "1 de 2", "CLIENTE TESTE ME"));
        assert_eq!((c[0].valor.as_str(), c[0].validade.as_str(), c[0].nosso_numero.as_str(), c[0].nfe_referente.as_str()), ("1325.41", "2026-12-14", "1334-0", "123"));
        assert_eq!((c[1].pagina, c[1].parcela.as_str(), c[1].validade.as_str()), (Some(3), "2 de 2", "2026-12-15"));
        assert_eq!(c[0].nao_lidos, "");

        let i = candidatos(&["escaneado".into()], "C:\\B\\BOLETO Cliente-5551.pdf");
        assert_eq!(i, vec![Candidato {
            nome: "BOLETO Cliente-5551".into(),
            caminho_arquivo: "C:\\B\\BOLETO Cliente-5551.pdf".into(),
            nao_lidos: "nome,valor,vencimento".into(),
            ..Default::default()
        }]);
        assert_eq!(candidatos(&[], "x.pdf").len(), 1);
    }

    #[test]
    fn regra_15_so_pdfs_novos_da_pasta_principal_pelo_nome() {
        let pasta = std::env::temp_dir().join(format!("ld7-boletos-imp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(pasta.join("sub")).unwrap();
        for n in ["b.pdf", "A.PDF", "c.pdf", "x.txt", "sub/d.pdf"] {
            std::fs::write(pasta.join(n), b"x").unwrap();
        }
        let con = db::banco_de_teste();
        // Usado por um boleto da Lixeira e com maiúsculas diferentes: continua contando como importado.
        con.execute(
            "INSERT INTO boletos (nome, valor, validade, caminho_arquivo, excluido_em) VALUES ('X', '1', '2026-01-01', ?1, 'x')",
            [pasta.join("C.PDF").display().to_string()],
        )
        .unwrap();
        let p = pasta.display().to_string();
        let a = arquivos(&con, &p, false).unwrap();
        let nomes: Vec<String> = a.arquivos.iter().map(|c| Path::new(c).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!((nomes, a.ja_importados), (vec!["A.PDF".to_string(), "b.pdf".to_string()], 1));
        assert_eq!(arquivos(&con, &p, true).unwrap().arquivos, vec![pasta.join("c.pdf").display().to_string()]);
        assert!(arquivos(&con, "Z:\\nao\\existe", false).unwrap().arquivos.is_empty());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn importa_em_transacao_liga_notas_e_desfaz() {
        let pasta = std::env::temp_dir().join(format!("ld7-boletos-imp-nfe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let pdf = crate::comum::pdf::Pdf::novo("DANFE", crate::comum::pdf::Orientacao::Retrato).unwrap();
        pdf.texto("DANFE Nº 000.000.123", 40.0, 40.0, 12.0, crate::comum::pdf::Estilo::Normal);
        pdf.salvar(&pasta.join("nota.pdf")).unwrap();

        let con = db::banco_de_teste();
        config::definir(&con, "autoemail_pasta_nfe", &pasta.display().to_string()).unwrap();
        let mut c = candidatos(&[PAGINA.into(), PAGINA2.into()], "C:\\B\\b.pdf");
        c.extend(candidatos(&["ilegível".into()], "C:\\B\\ruim.pdf"));
        let r = importar(&con, c.clone(), &pasta.display().to_string(), dia(2026, 12, 9)).unwrap();
        assert_eq!((r.ids.len(), r.com_nota, r.conferir), (3, 2, 1));
        let g = gravados(&con);
        assert_eq!(g[0].caminho_nfe, pasta.join("nota.pdf").display().to_string());
        assert_eq!((g[2].valor.as_str(), g[2].validade.as_str(), g[2].nao_lidos.as_str()), ("0", "2026-12-09", "nome,valor,vencimento"));

        // Tudo ou nada: um inválido não deixa nada gravado.
        let mut ruim = c.clone();
        ruim[1].nome = "  ".into();
        assert!(importar(&con, ruim, "", dia(2026, 12, 9)).unwrap_err().contains("Nada foi importado"));
        assert_eq!(gravados(&con).len(), 3);

        // Possível duplicata: o mesmo PDF lido de novo aponta o boleto já cadastrado.
        let mut de_novo = candidatos(&[PAGINA.into()], "C:\\B\\outro.pdf");
        marcar_duplicatas(&con, &mut de_novo).unwrap();
        assert_eq!(de_novo[0].duplicata, "Já cadastrado: CLIENTE TESTE ME vence 14/12/2026");

        // Reimportar páginas que faltam: a página 2 foi para a Lixeira (não volta); a 3ª página nova volta.
        crate::lixeira::excluir(&con, "boletos", &[r.ids[1]]).unwrap();
        let nova = PAGINA2.replace("16610000132541", "16620000099900");
        let falta = faltando(&con, "c:\\b\\B.PDF", candidatos(&[PAGINA.into(), PAGINA2.into(), nova], "C:\\B\\b.pdf")).unwrap();
        assert_eq!(falta.iter().map(|c| c.pagina).collect::<Vec<_>>(), vec![Some(3)]);

        // Desfazer tira o lote, menos o que já mudou de situação ou foi para a Lixeira.
        con.execute("UPDATE boletos SET estado = 1 WHERE id = ?1", [r.ids[0]]).unwrap();
        assert_eq!(desfazer(&con, &r.ids).unwrap(), 1);
        assert_eq!(gravados(&con).len(), 2);
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
