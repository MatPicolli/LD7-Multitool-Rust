//! Notas de compra. Regras: docs/ESPECIFICACAO-UX.md, 6.6 e capítulo 8. Guia: app/PADROES.md.
//!
//! As notas ficam no disco, debaixo de `notasentrada_pasta_raiz` (regra 12). A única tabela é a do
//! fornecedor aprendido pelo CNPJ (`notas_compra_cnpj`, cnpj.rs).
//! Filtros de abertura que a tela entende: `defeito` (só as fotos que não abrem).

mod cnpj;
mod imagem;
mod ocr;
mod separar;

use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;

use super::{Pendencia, arg, desconhecida, json};
use crate::comum::{config, datas, erro, texto::plural};
use crate::db;
pub use separar::PASTA_FOTOS_NOVAS;
use separar::{Feito, Modo};

pub const VERIFICA: bool = true;

const CHAVE_RAIZ: &str = "notasentrada_pasta_raiz";

pub fn migrar(con: &Connection) -> Result<(), String> {
    cnpj::migrar(con)
}

pub fn pendencias(con: &Connection, _hoje: NaiveDate) -> Result<Vec<Pendencia>, String> {
    let raiz = config::obter(con, CHAVE_RAIZ);
    // Sem pasta: 'Para começar' pede. Pasta fora do ar: o aviso do programa (inicio.rs) diz.
    if raiz.trim().is_empty() || !Path::new(&raiz).is_dir() {
        return Ok(Vec::new());
    }
    let novas = Path::new(&raiz).join(PASTA_FOTOS_NOVAS);
    if !novas.is_dir() {
        return Ok(vec![Pendencia {
            modulo: "notas-compra",
            frase: "Falta a pasta onde chegam as fotos novas".into(),
            valor: None,
            tom: "aviso",
            acao: "Criar pasta",
            filtro: None,
        }]);
    }
    let Ok((fotos, _)) = separar::listar_fotos(&novas) else { return Ok(Vec::new()) };
    let mut p = Vec::new();
    if !fotos.is_empty() {
        let antiga = fotos.iter().map(|f| f.modificado).min().and_then(chrono::DateTime::from_timestamp_millis);
        p.push(Pendencia {
            modulo: "notas-compra",
            frase: format!("{} para separar", plural(fotos.len() as i64, "foto", "fotos")),
            valor: antiga.map(|a| format!("a mais antiga é de {}", a.with_timezone(&Local).format("%d/%m"))),
            tom: "aviso",
            acao: "Separar fotos",
            filtro: None,
        });
    }
    // shortcut: só o cabeçalho é lido; foto cortada no meio passa aqui e só aparece como defeito na galeria.
    let defeito = fotos.iter().filter(|f| !imagem::abre(Path::new(&f.caminho))).count() as i64;
    if defeito > 0 {
        p.push(Pendencia {
            modulo: "notas-compra",
            frase: format!("{} não {}", plural(defeito, "foto", "fotos"), if defeito == 1 { "abre" } else { "abrem" }),
            valor: None,
            tom: "aviso",
            acao: "Ver",
            filtro: Some("defeito".into()),
        });
    }
    Ok(p)
}

#[derive(Serialize)]
struct Estado {
    raiz: String,
    /// "sem-pasta" | "fora-do-ar" | "sem-fotos-novas" | "pronta"
    situacao: &'static str,
    fotos: Vec<separar::Foto>,
    /// Arquivos da pasta de fotos novas que não são JPG.
    outros: Vec<String>,
    fornecedores: Vec<String>,
}

fn estado(raiz: String) -> Result<Estado, String> {
    let mut e = Estado { raiz, situacao: "sem-pasta", fotos: Vec::new(), outros: Vec::new(), fornecedores: Vec::new() };
    if e.raiz.trim().is_empty() {
        return Ok(e);
    }
    let r = PathBuf::from(&e.raiz);
    if !r.is_dir() {
        e.situacao = "fora-do-ar";
        return Ok(e);
    }
    e.fornecedores = separar::fornecedores(&r);
    let novas = r.join(PASTA_FOTOS_NOVAS);
    if !novas.is_dir() {
        e.situacao = "sem-fotos-novas";
        return Ok(e);
    }
    (e.fotos, e.outros) = separar::listar_fotos(&novas).map_err(|x| {
        erro::com_detalhes("A pasta de fotos novas não está acessível agora. Confira se o disco ou a rede está conectado.", &x.to_string())
    })?;
    e.situacao = "pronta";
    Ok(e)
}

/// Cria só a pasta de fotos novas: se a pasta das notas sumiu (rede fora), falha em vez de recriá-la vazia.
fn criar_pasta_fotos(raiz: &Path) -> Result<(), String> {
    match std::fs::create_dir(raiz.join(PASTA_FOTOS_NOVAS)) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(erro::com_detalhes(
            &format!("Não deu para criar a pasta de fotos novas em \"{}\". Confira se o disco ou a rede está conectado e se a pasta aceita gravação.", raiz.display()),
            &e.to_string(),
        )),
        _ => Ok(()),
    }
}

async fn raiz() -> Result<String, String> {
    db::no_banco(|con| Ok(config::obter(con, CHAVE_RAIZ))).await
}

#[derive(Serialize)]
struct Previa {
    fornecedor: Option<separar::Fornecedor>,
    erro_fornecedor: Option<String>,
    parecidos: Vec<String>,
    ano: String,
    notas: Vec<separar::NotaExistente>,
}

fn previa(raiz: &Path, digitado: &str, data: Option<NaiveDate>) -> Previa {
    let existentes = separar::fornecedores(raiz);
    let (fornecedor, erro_fornecedor) = match separar::resolver_fornecedor(&existentes, digitado) {
        Ok(f) => (Some(f), None),
        Err(e) => (None, (!digitado.trim().is_empty()).then_some(e)),
    };
    let novo = fornecedor.as_ref().is_some_and(|f| f.novo);
    let notas = match (&fornecedor, data) {
        (Some(f), Some(d)) if !f.novo => separar::notas_do_dia(&separar::pasta_ano(raiz, &f.nome, d), d),
        _ => Vec::new(),
    };
    Previa {
        parecidos: if novo { separar::parecidos(&existentes, digitado) } else { Vec::new() },
        ano: data.map(|d| d.format("%Y").to_string()).unwrap_or_default(),
        fornecedor,
        erro_fornecedor,
        notas,
    }
}

#[derive(Serialize, Debug)]
struct Guardado {
    texto: String,
    /// Para 'Abrir pasta': o arquivo (uma página) ou a pasta da nota.
    destino: String,
    feito: Feito,
    /// Pasta do fornecedor como ficou no disco.
    fornecedor: String,
}

fn guardar(raiz: &Path, digitado: &str, data: NaiveDate, fotos: &[PathBuf], modo: &Modo) -> Result<Guardado, String> {
    let novas = raiz.join(PASTA_FOTOS_NOVAS);
    // As fotos vêm da tela: só aceita o que está na pasta de fotos novas.
    if let Some(f) = fotos.iter().find(|f| f.parent() != Some(novas.as_path())) {
        return Err(format!("A foto {} não está na pasta de fotos novas. Nada foi movido.", f.display()));
    }
    let f = separar::resolver_fornecedor(&separar::fornecedores(raiz), digitado)?;
    let plano = separar::planejar(raiz, &f.nome, data, fotos, modo)?;
    let feito = separar::executar(&plano.movimentos)?;
    let paginas = plural(plano.paginas as i64, "página", "páginas");
    let quando = format!("{}{}", datas::br(data), plano.base.strip_prefix(&separar::nome_data(data)).unwrap_or(""));
    let texto = if plano.juntou {
        format!("A nota de {} em {quando} agora tem {paginas}.", f.nome)
    } else {
        format!("Nota guardada: {}, {quando}, {paginas}.", f.nome)
    };
    Ok(Guardado { texto, destino: plano.destino.display().to_string(), feito, fornecedor: f.nome })
}

fn data_da_nota(args: &Value) -> Result<NaiveDate, String> {
    datas::ler_iso(&arg::<String>(args, "data").unwrap_or_default()).ok_or_else(|| "Informe a data da nota.".to_string())
}

/// Depois de guardar, em segundo plano: lê a 1ª página (se a leitura de antes não terminou, lê no lugar
/// novo) e aprende o CNPJ. Falha só vai para o registro: a nota já está guardada.
fn aprender_depois(primeira: &Path, lida: Option<ocr::Lido>, g: &Guardado) {
    let Some(destino) = g.feito.movimentos.iter().find(|(o, _)| o == primeira).map(|(_, d)| d.clone()) else { return };
    let pasta = g.fornecedor.clone();
    tauri::async_runtime::spawn(async move {
        let d = destino.clone();
        let r = match em_segundo_plano(move || Ok(lida.unwrap_or_else(|| ocr::ler(&d)).nota)).await {
            Ok(nota) => {
                db::no_banco(move |con| {
                    let chave = destino.display().to_string();
                    cnpj::aprender(con, &nota, &pasta, &chave)?;
                    // 'Desfazer' clicado enquanto a foto era lida: a página já voltou, o aprendizado também sai.
                    if destino.is_file() { Ok(()) } else { cnpj::esquecer(con, &[chave]) }
                })
                .await
            }
            Err(e) => Err(e),
        };
        if let Err(e) = r {
            erro::registrar(&format!("Aprender o fornecedor pelo CNPJ: {e}"));
        }
    });
}

/// Disco e imagens fora da thread da tela.
async fn em_segundo_plano<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn notas_compra(_app: tauri::AppHandle, acao: String, args: Value) -> Result<Value, String> {
    match acao.as_str() {
        // { raiz? } → Estado. Sem `raiz`, usa a pasta salva (os Ajustes conferem antes de salvar).
        "estado" => {
            let r = match arg::<Option<String>>(&args, "raiz")? {
                Some(r) => r,
                None => raiz().await?,
            };
            json(em_segundo_plano(move || estado(r)).await?)
        }
        "criar_pasta_fotos" => {
            let r: String = arg(&args, "raiz")?;
            em_segundo_plano(move || criar_pasta_fotos(Path::new(&r))).await?;
            json(())
        }
        "miniatura" => {
            let c: String = arg(&args, "caminho")?;
            json(em_segundo_plano(move || imagem::miniatura(Path::new(&c))).await?)
        }
        "imagem" => {
            let c: String = arg(&args, "caminho")?;
            json(em_segundo_plano(move || imagem::inteira(Path::new(&c))).await?)
        }
        // { caminho } → datas que o OCR do Windows achou na foto (ocr.rs). Nunca falha: sem OCR, lista vazia.
        "datas_na_foto" => {
            let c: String = arg(&args, "caminho")?;
            json(em_segundo_plano(move || Ok(ocr::ler(Path::new(&c)).datas)).await?)
        }
        // { caminho } → Sugestao | null: a pasta em que o CNPJ desta foto já foi guardado (cnpj.rs). Só sugere.
        "sugerir" => {
            let c: String = arg(&args, "caminho")?;
            let r = raiz().await?;
            let (nota, existentes) = em_segundo_plano(move || Ok((ocr::ler(Path::new(&c)).nota, separar::fornecedores(Path::new(&r))))).await?;
            json(db::no_banco(move |con| cnpj::sugerir(con, &nota, &existentes)).await?)
        }
        // { fornecedor, data } → o que 'Guardar nota' vai fazer, consultando o disco.
        "previa" => {
            let digitado: String = arg(&args, "fornecedor")?;
            let data = data_da_nota(&args).ok();
            let r = raiz().await?;
            json(em_segundo_plano(move || Ok(previa(Path::new(&r), &digitado, data))).await?)
        }
        // { fornecedor, data, fotos (na ordem das páginas), modo: {tipo: nova|juntar|outra, base?} }
        "guardar" => {
            let digitado: String = arg(&args, "fornecedor")?;
            let data = data_da_nota(&args)?;
            let fotos: Vec<PathBuf> = arg(&args, "fotos")?;
            let modo: Modo = arg(&args, "modo")?;
            let r = raiz().await?;
            // Página que entra numa nota já guardada não é uma nota nova: não conta para o CNPJ.
            let primeira = fotos.first().filter(|_| !matches!(modo, Modo::Juntar(_))).cloned();
            let p = primeira.clone();
            let (g, lida) = em_segundo_plano(move || {
                // A leitura em cache é pela foto onde está agora: pega antes de mover.
                let lida = p.as_deref().and_then(ocr::ja_lido);
                Ok((guardar(Path::new(&r), &digitado, data, &fotos, &modo)?, lida))
            })
            .await?;
            if let Some(p) = primeira {
                aprender_depois(&p, lida, &g);
            }
            json(g)
        }
        "desfazer" => {
            let feito: Feito = arg(&args, "feito")?;
            let destinos: Vec<PathBuf> = feito.movimentos.iter().map(|(_, d)| d.clone()).collect();
            let r = em_segundo_plano(move || separar::desfazer(&feito)).await;
            // O que esta nota ensinou sai junto, só das páginas que de fato voltaram.
            let voltaram: Vec<String> = destinos.iter().filter(|d| !d.exists()).map(|d| d.display().to_string()).collect();
            if let Err(e) = db::no_banco(move |con| cnpj::esquecer(con, &voltaram)).await {
                erro::registrar(&format!("Desfazer o fornecedor aprendido pelo CNPJ: {e}"));
            }
            json(r?)
        }
        _ => Err(desconhecida("Notas de compra", &acao)),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn raiz_de_teste(nome: &str) -> PathBuf {
        let raiz = std::env::temp_dir().join(format!("ld7-teste-notas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        raiz
    }

    #[test]
    fn regra_12_pendencias_leem_a_pasta_salva() {
        let raiz = raiz_de_teste("pend");
        let fotos = raiz.join(PASTA_FOTOS_NOVAS);
        let con = db::banco_de_teste();
        config::definir(&con, CHAVE_RAIZ, &raiz.display().to_string()).unwrap();
        std::fs::create_dir_all(&raiz).unwrap();
        assert_eq!(pendencias(&con, datas::hoje()).unwrap()[0].acao, "Criar pasta");

        std::fs::create_dir_all(fotos.join("sub")).unwrap();
        for nome in ["a.jpg", "b.JPEG", "c.png", "sub/d.jpg"] {
            std::fs::write(fotos.join(nome), b"x").unwrap();
        }
        image::RgbImage::new(4, 4).save(fotos.join("boa.jpg")).unwrap();
        let p = pendencias(&con, datas::hoje()).unwrap();
        assert_eq!(p[0].frase, "3 fotos para separar");
        assert_eq!((p[1].frase.as_str(), p[1].filtro.as_deref()), ("2 fotos não abrem", Some("defeito")));
        std::fs::remove_dir_all(&raiz).unwrap();
        assert!(pendencias(&con, datas::hoje()).unwrap().is_empty(), "pasta fora do ar fica para o aviso do programa");
    }

    #[test]
    fn guardar_avisa_com_fornecedor_data_e_paginas() {
        let raiz = raiz_de_teste("guardar");
        let novas = raiz.join(PASTA_FOTOS_NOVAS);
        std::fs::create_dir_all(raiz.join("ACME LTDA")).unwrap();
        std::fs::create_dir_all(&novas).unwrap();
        let f = |n: &str| {
            std::fs::write(novas.join(n), n).unwrap();
            novas.join(n)
        };
        let d = NaiveDate::from_ymd_opt(2025, 3, 5).unwrap();
        let g = guardar(&raiz, "acme ltda", d, &[f("1.jpg"), f("2.jpg")], &Modo::Nova).unwrap();
        assert_eq!(g.texto, "Nota guardada: ACME LTDA, 05/03/2025, 2 páginas.");
        let g = guardar(&raiz, "ACME LTDA", d, &[f("3.jpg")], &Modo::Juntar("05-03-2025".into())).unwrap();
        assert_eq!(g.texto, "A nota de ACME LTDA em 05/03/2025 agora tem 3 páginas.");
        let g = guardar(&raiz, "ACME LTDA", d, &[f("4.jpg")], &Modo::Outra).unwrap();
        assert_eq!(g.texto, "Nota guardada: ACME LTDA, 05/03/2025 (2), 1 página.");

        let p = previa(&raiz, "Acme", Some(d));
        assert!(p.fornecedor.unwrap().novo);
        assert_eq!(p.parecidos, ["ACME LTDA"]);
        let p = previa(&raiz, "ACME LTDA", Some(d));
        assert_eq!(p.notas.iter().map(|n| (n.rotulo.as_str(), n.paginas)).collect::<Vec<_>>(), [("05/03/2025", 3), ("05/03/2025 (2)", 1)]);

        let fora = raiz.join("fora.jpg");
        std::fs::write(&fora, "x").unwrap();
        assert!(guardar(&raiz, "ACME LTDA", d, &[fora], &Modo::Outra).unwrap_err().contains("não está na pasta de fotos novas"));
        let e = estado(raiz.display().to_string()).unwrap();
        assert_eq!((e.situacao, e.fornecedores.len(), e.fotos.len()), ("pronta", 1, 0));
        std::fs::remove_dir_all(&raiz).unwrap();
        assert_eq!(estado(raiz.display().to_string()).unwrap().situacao, "fora-do-ar");
        assert_eq!(estado(String::new()).unwrap().situacao, "sem-pasta");
    }

    #[test]
    fn criar_pasta_fotos_nao_recria_a_pasta_das_notas() {
        let raiz = raiz_de_teste("criar");
        assert!(criar_pasta_fotos(&raiz).is_err());
        assert!(!raiz.exists());
        std::fs::create_dir_all(&raiz).unwrap();
        criar_pasta_fotos(&raiz).unwrap();
        criar_pasta_fotos(&raiz).unwrap();
        assert!(raiz.join(PASTA_FOTOS_NOVAS).is_dir());
        std::fs::remove_dir_all(&raiz).unwrap();
    }

    #[test]
    fn modo_vem_da_tela_como_objeto() {
        let m: Modo = serde_json::from_value(serde_json::json!({ "tipo": "juntar", "base": "05-03-2025 (2)" })).unwrap();
        assert_eq!(m, Modo::Juntar("05-03-2025 (2)".into()));
        let m: Modo = serde_json::from_value(serde_json::json!({ "tipo": "outra" })).unwrap();
        assert_eq!(m, Modo::Outra);
    }
}
