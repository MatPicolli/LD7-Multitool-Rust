//! Tela "Início" (ESPECIFICACAO-UX.md, 3.2 e 3.3): junta as pendências de cada módulo
//! (`modulos::<m>::pendencias`), os avisos do programa e a lista 'Para começar'.
//! Cada pendência só existe se tiver quantidade > 0; o módulo sem nenhuma aparece "Em dia" na tela.

use std::path::Path;

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;

use crate::{
    comum::{config, datas, email::ContaEnvio, segredo, texto::plural},
    db, lixeira,
    modulos::{self, Pendencia},
};

#[derive(Serialize)]
pub struct Passo {
    pub id: &'static str,
    pub empresa: &'static str,
    pub frase: &'static str,
    pub feito: bool,
    pub pulado: bool,
    pub acao: &'static str,
    pub modulo: &'static str,
    pub filtro: Option<&'static str>,
}

#[derive(Serialize)]
pub struct Inicio {
    pub pendencias: Vec<Pendencia>,
    /// Avisos do programa (senhas, pastas, conta de envio). `modulo`/`filtro` dizem o que o botão abre.
    pub avisos: Vec<Pendencia>,
    /// Problemas ao verificar algo. Não impedem o resto.
    pub falhas: Vec<String>,
    /// Módulos com verificações: só estes podem aparecer "Em dia".
    pub verificados: Vec<&'static str>,
    pub para_comecar: Vec<Passo>,
    /// Data (dd/mm/aaaa) em que os dados da versão anterior foram trazidos, até a pessoa dizer 'Entendi'.
    pub dados_trazidos: Option<String>,
    /// Itens na Lixeira (contagem do menu).
    pub lixeira: usize,
}

#[tauri::command]
pub async fn pendencias_inicio() -> Result<Inicio, String> {
    db::no_banco(|con| Ok(calcular(con, datas::hoje()))).await
}

type FnPendencias = fn(&Connection, NaiveDate) -> Result<Vec<Pendencia>, String>;

pub fn calcular(con: &Connection, hoje: NaiveDate) -> Inicio {
    let modulos: [(&str, &str, FnPendencias, bool); 6] = [
        ("enviar-notas", "Enviar notas", modulos::enviar_notas::pendencias, modulos::enviar_notas::VERIFICA),
        ("boletos", "Boletos", modulos::boletos::pendencias, modulos::boletos::VERIFICA),
        ("despesas", "Despesas", modulos::despesas::pendencias, modulos::despesas::VERIFICA),
        ("notas-compra", "Notas de compra", modulos::notas_compra::pendencias, modulos::notas_compra::VERIFICA),
        ("clientes", "Clientes", modulos::clientes::pendencias, modulos::clientes::VERIFICA),
        ("comissoes", "Comissões", modulos::comissoes::pendencias, modulos::comissoes::VERIFICA),
    ];
    let mut pendencias = Vec::new();
    let mut falhas = Vec::new();
    let mut verificados = Vec::new();
    for (id, nome, f, verifica) in modulos {
        match f(con, hoje) {
            Ok(p) => {
                pendencias.extend(p);
                if verifica {
                    verificados.push(id);
                }
            }
            Err(e) => falhas.push(format!("{nome}: {e}")),
        }
    }
    let lixeira = match lixeira::listar(con, chrono::Local::now().naive_local()) {
        Ok(itens) => itens.len(),
        Err(e) => {
            falhas.push(format!("Lixeira: {e}"));
            0
        }
    };
    let trazidos = config::obter(con, "ld7_dados_trazidos_em");
    Inicio {
        pendencias,
        avisos: avisos(con),
        falhas,
        verificados,
        para_comecar: para_comecar(con),
        dados_trazidos: (config::obter(con, "ld7_dados_trazidos_visto") != "1").then(|| datas::iso_para_br(&trazidos)).filter(|d| !d.is_empty()),
        lixeira,
    }
}

fn aviso(modulo: &'static str, filtro: &str, frase: String, valor: Option<String>, tom: &'static str, acao: &'static str) -> Pendencia {
    Pendencia { modulo, frase, valor, tom, acao, filtro: Some(filtro.into()) }
}

fn avisos(con: &Connection) -> Vec<Pendencia> {
    let mut a = Vec::new();
    let conta = ContaEnvio::carregar(con);
    if !conta.configurada() {
        a.push(aviso("ajustes", "enviar-notas", "O envio de e-mails ainda não foi configurado".into(), None, "aviso", "Configurar envio"));
    }
    if conta.senha_ilegivel {
        a.push(aviso("ajustes", "enviar-notas", "A senha da conta de envio foi salva em outro computador. Digite de novo".into(), None, "aviso", "Revisar"));
    }
    if segredo::revelar(&config::obter(con, "despesas_imap_senha")).ilegivel {
        a.push(aviso("ajustes", "despesas", "A senha do e-mail das contas foi salva em outro computador. Digite de novo".into(), None, "aviso", "Revisar"));
    }
    let ilegiveis = con
        .prepare("SELECT senha FROM despesas WHERE excluido_em = '' AND senha <> ''")
        .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>())
        .map(|s| s.iter().filter(|s| segredo::revelar(s).ilegivel).count() as i64)
        .unwrap_or(0);
    if ilegiveis > 0 {
        a.push(aviso(
            "despesas", "senhas",
            format!("Senhas salvas em outro computador: {}", plural(ilegiveis, "item de despesa", "itens de despesa")),
            None, "aviso", "Revisar",
        ));
    }
    // A pasta dos boletos é um ajuste só (Q-G1): a mesma que Enviar notas e Boletos usam.
    for (v, nome, modulo) in [
        (config::obter(con, "autoemail_pasta_nfe"), "das notas fiscais", "enviar-notas"),
        (crate::modulos::enviar_notas::pasta_boletos(con), "dos boletos", "boletos"),
        (config::obter(con, "notasentrada_pasta_raiz"), "das notas de compra", "notas-compra"),
        (config::obter(con, "despesas_pasta_downloads"), "das 2ª vias de despesas", "despesas"),
    ] {
        if !v.trim().is_empty() && !Path::new(&v).is_dir() {
            a.push(aviso("ajustes", modulo, format!("A pasta {nome} não está acessível"), Some(v), "perigo", "Escolher pasta"));
        }
    }
    a
}

/// 'Para começar' (spec 3.3). Some quando cada passo está feito ou foi pulado.
fn para_comecar(con: &Connection) -> Vec<Passo> {
    let tem = |chave: &str| !config::obter(con, chave).trim().is_empty();
    let conta = |tabela: &str| {
        con.query_row(&format!("SELECT COUNT(*) FROM {tabela} WHERE excluido_em = ''"), [], |r| r.get::<_, i64>(0)).unwrap_or(0) > 0
    };
    let pulados = config::obter(con, "inicio_passos_pulados");
    let pulados: Vec<&str> = pulados.split(',').collect();
    let passo = |id, empresa, frase, feito, acao, modulo, filtro| Passo { id, empresa, frase, feito, pulado: pulados.contains(&id), acao, modulo, filtro };
    let passos = vec![
        passo("conta-envio", "Lojão da 7", "Conta de envio (e-mail e senha)", ContaEnvio::carregar(con).configurada(), "Configurar envio", "ajustes", Some("enviar-notas")),
        passo("pasta-notas", "Lojão da 7", "Pasta das notas fiscais (PDFs dos clientes)", tem("autoemail_pasta_nfe"), "Escolher pasta", "ajustes", Some("enviar-notas")),
        passo("pasta-boletos", "Lojão da 7", "Pasta dos boletos", !crate::modulos::enviar_notas::pasta_boletos(con).trim().is_empty(), "Escolher pasta", "ajustes", Some("boletos")),
        passo("pasta-notas-compra", "Lojão da 7", "Pasta das notas de compra", tem("notasentrada_pasta_raiz"), "Escolher pasta", "ajustes", Some("notas-compra")),
        passo("pasta-despesas", "Lojão da 7", "Despesas: pasta onde você salva as 2ª vias", tem("despesas_pasta_downloads"), "Escolher pasta", "ajustes", Some("despesas")),
        passo("email-contas", "Lojão da 7", "Despesas: e-mail das contas (opcional)", tem("despesas_imap_servidor"), "Configurar", "ajustes", Some("despesas")),
        passo("primeiro-contato", "Lojão da 7", "Primeiro contato de e-mail", conta("cadastros_email"), "Cadastrar contato", "enviar-notas", Some("cadastrar")),
        passo("comissoes", "MILITARI", "Trazer comissões da planilha", conta("comissoes"), "Importar planilha", "comissoes", Some("importar")),
        passo("clientes", "MILITARI", "Trazer clientes do sistema antigo", conta("clientes"), "Importar clientes", "clientes", Some("importar")),
    ];
    if passos.iter().all(|p| p.feito || p.pulado) { Vec::new() } else { passos }
}

#[tauri::command]
pub async fn pular_passo(id: String) -> Result<(), String> {
    db::no_banco(move |con| {
        let atual = config::obter(con, "inicio_passos_pulados");
        config::definir(con, "inicio_passos_pulados", &format!("{atual},{id}"))
    })
    .await
}

/// Ajustes › Geral: mostrar 'Para começar' de novo.
#[tauri::command]
pub async fn retomar_para_comecar() -> Result<(), String> {
    db::no_banco(|con| config::definir(con, "inicio_passos_pulados", "")).await
}

/// 'Entendi' no aviso "Seus dados da versão anterior foram trazidos".
#[tauri::command]
pub async fn dispensar_dados_trazidos() -> Result<(), String> {
    db::no_banco(|con| config::definir(con, "ld7_dados_trazidos_visto", "1")).await
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_modulos_avisos_e_para_comecar() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO boletos (nome, valor, validade, estado) VALUES ('A', '100.00', '2026-12-08', 0);
             INSERT INTO configuracoes VALUES ('despesas_pasta_downloads', 'Z:\\nao\\existe');",
        )
        .unwrap();
        let r = calcular(&con, NaiveDate::from_ymd_opt(2026, 12, 9).unwrap());
        assert!(r.falhas.is_empty(), "{:?}", r.falhas);
        // O boleto sem PDF também é pendência de Boletos (spec 3.2, "Boletos sem PDF").
        let filtros: Vec<Option<&str>> = r.pendencias.iter().map(|p| p.filtro.as_deref()).collect();
        assert_eq!(filtros, vec![Some("vencidos"), Some("sem-pdf")]);
        // Cada módulo liga VERIFICA ao ficar pronto: confere presença, não a lista exata.
        for m in ["enviar-notas", "boletos", "despesas", "notas-compra", "clientes", "comissoes"] {
            assert!(r.verificados.contains(&m), "{m} fora de {:?}", r.verificados);
        }
        let avisos: Vec<(&str, &str)> = r.avisos.iter().map(|a| (a.frase.as_str(), a.acao)).collect();
        assert_eq!(avisos, vec![
            ("O envio de e-mails ainda não foi configurado", "Configurar envio"),
            ("A pasta das 2ª vias de despesas não está acessível", "Escolher pasta"),
        ]);
        let p: Vec<(&str, bool)> = r.para_comecar.iter().map(|p| (p.id, p.feito)).collect();
        assert_eq!(p[0], ("conta-envio", false));
        assert!(p.contains(&("pasta-despesas", true)));
        assert_eq!((r.dados_trazidos, r.lixeira), (None, 0));
    }

    #[test]
    fn para_comecar_some_quando_tudo_feito_ou_pulado() {
        let con = db::banco_de_teste();
        let ids: Vec<&str> = para_comecar(&con).iter().map(|p| p.id).collect();
        config::definir(&con, "inicio_passos_pulados", &ids.join(",")).unwrap();
        assert!(para_comecar(&con).is_empty());
    }

    #[test]
    fn senha_que_nao_abre_vira_aviso() {
        let con = db::banco_de_teste();
        con.execute_batch(
            "INSERT INTO configuracoes VALUES ('smtp_servidor', 's'), ('smtp_remetente', 'a@b.c'), ('smtp_senha', 'AQIDBA==');
             INSERT INTO despesas (nome, senha) VALUES ('Luz', 'dpapi:AQIDBA=='), ('Água', 'dpapi:AQIDBA==');",
        )
        .unwrap();
        let frases: Vec<String> = avisos(&con).into_iter().map(|a| a.frase).collect();
        assert_eq!(frases, vec![
            "A senha da conta de envio foi salva em outro computador. Digite de novo".to_string(),
            "Senhas salvas em outro computador: 2 itens de despesa".to_string(),
        ]);
    }
}
