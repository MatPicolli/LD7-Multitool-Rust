//! Datas na foto da nota: o OCR do próprio Windows (sem internet) lê a foto e a tela mostra cada data
//! como uma caixa clicável. O programa só sugere: clicar põe a data no campo e a pessoa confere.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;
use serde::Serialize;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;

use super::{cnpj, imagem};
use crate::comum::{datas, erro, texto};

/// Palavra lida, com o retângulo em pixels da foto já na orientação do celular.
pub struct Palavra {
    pub texto: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Serialize, Clone, Debug)]
pub struct DataNaFoto {
    /// Como está escrita na foto.
    pub texto: String,
    pub iso: String,
    /// Retângulo de 0 a 1 da foto como a tela a mostra (antes do 'Girar').
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Parece ser a data de emissão (rótulo 'EMISSÃO' logo acima ou à esquerda). No máximo uma.
    pub emissao: bool,
}

static DATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,2}) ?[./-] ?(\d{1,2}) ?[./-] ?(\d{4}|\d{2})").unwrap());
/// Barra lida como '1' numa das duas posições: '27/0712026'.
static BARRA_1: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{2}[./-]\d{2})1(\d{4})|(\d{2})1(\d{2}[./-]\d{4})").unwrap());

/// Confusões comuns do OCR em dígitos. Troca um caractere por um: as posições valem para o texto original.
pub fn numeros(texto: &str) -> String {
    texto.chars().map(|c| match c { 'O' | 'o' => '0', 'l' | 'I' | '|' => '1', c => c }).collect()
}

/// As datas válidas nas linhas lidas, a de emissão primeiro e as outras de cima para baixo.
pub fn achar(linhas: &[Vec<Palavra>], largura: f32, altura: f32) -> Vec<DataNaFoto> {
    let mut achadas: Vec<(DataNaFoto, f32)> = Vec::new();
    // Todos antes: o OCR pode pôr o rótulo numa linha que vem depois da data (colunas, rótulo à esquerda).
    let rotulos: Vec<&Palavra> = linhas.iter().flatten().filter(|p| texto::chave(&p.texto).contains("emissao")).collect();
    for linha in linhas {
        let mut frase = String::new();
        let mut trechos = Vec::new();
        for p in linha {
            if !frase.is_empty() {
                frase.push(' ');
            }
            trechos.push((frase.len(), frase.len() + p.texto.len(), p));
            frase.push_str(&p.texto);
        }
        let numeros = numeros(&frase);
        let numeros = BARRA_1.replace_all(&numeros, |c: &regex::Captures| match c.get(1) {
            Some(a) => format!("{}/{}", a.as_str(), &c[2]),
            None => format!("{}/{}", &c[3], &c[4]),
        });
        for c in DATA.captures_iter(&numeros) {
            let m = c.get(0).unwrap();
            // Pedaço de número maior (chave de acesso, CNPJ, 12.345.678) não é data.
            let antes = numeros[..m.start()].chars().next_back();
            let mut depois = numeros[m.end()..].chars();
            let (d1, d2) = (depois.next(), depois.next());
            let digito = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            let separador = |c: Option<char>| matches!(c, Some('.' | '/' | '-'));
            if digito(antes) || separador(antes) || digito(d1) || (separador(d1) && digito(d2)) {
                continue;
            }
            let Some(data) = datas::ler_br(&format!("{}/{}/{}", &c[1], &c[2], &c[3])) else { continue };
            if !(2000..2100).contains(&chrono::Datelike::year(&data)) {
                continue;
            }
            let usadas: Vec<&Palavra> = trechos.iter().filter(|(i, f, _)| *i < m.end() && *f > m.start()).map(|t| t.2).collect();
            let x = usadas.iter().map(|p| p.x).fold(f32::MAX, f32::min);
            let y = usadas.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            let w = usadas.iter().map(|p| p.x + p.w).fold(f32::MIN, f32::max) - x;
            let h = usadas.iter().map(|p| p.y + p.h).fold(f32::MIN, f32::max) - y;
            let distancia = rotulos_perto(&rotulos, x, y, w, h);
            achadas.push((DataNaFoto { texto: frase[m.range()].to_string(), iso: datas::iso(data), x, y, w, h, emissao: false }, distancia));
        }
    }
    if let Some(i) = (0..achadas.len()).filter(|&i| achadas[i].1 < f32::MAX).min_by(|&a, &b| achadas[a].1.total_cmp(&achadas[b].1)) {
        achadas[i].0.emissao = true;
    }
    let mut r: Vec<DataNaFoto> = achadas.into_iter().map(|(d, _)| d).collect();
    r.sort_by(|a, b| b.emissao.cmp(&a.emissao).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
    for d in &mut r {
        (d.x, d.y, d.w, d.h) = (d.x / largura, d.y / altura, d.w / largura, d.h / altura);
    }
    r
}

/// Menor distância de um rótulo 'EMISSÃO' logo acima ou à esquerda da data; `f32::MAX` se nenhum está perto.
fn rotulos_perto(rotulos: &[&Palavra], x: f32, y: f32, w: f32, h: f32) -> f32 {
    let h = h.max(1.0);
    rotulos
        .iter()
        .filter_map(|r| {
            let mesma_linha = ((r.y + r.h / 2.0) - (y + h / 2.0)).abs() < h;
            let vao = x - (r.x + r.w);
            if mesma_linha && vao > -h && vao < 8.0 * h {
                return Some(vao.max(0.0));
            }
            let acima = y - (r.y + r.h);
            let lado = (r.x - (x + w)).max(x - (r.x + r.w)).max(0.0);
            (acima > -h / 2.0 && acima < 3.0 * h && lado < 2.0 * h).then_some(acima.max(0.0) + lado)
        })
        .fold(f32::MAX, f32::min)
}

/// O que a leitura de uma foto deu: as datas (caixas clicáveis) e a chave/CNPJs (fornecedor sugerido).
#[derive(Clone, Default)]
pub struct Lido {
    pub datas: Vec<DataNaFoto>,
    pub nota: cnpj::NotaLida,
}

fn reconhecer(caminho: &Path) -> Result<Lido, String> {
    let w = |e: windows::core::Error| e.to_string();
    let motor = OcrEngine::TryCreateFromUserProfileLanguages().or_else(|_| {
        // Sem pacote de OCR no idioma do Windows: qualquer idioma instalado lê dígitos.
        let idiomas = OcrEngine::AvailableRecognizerLanguages()?;
        OcrEngine::TryCreateFromLanguage(&idiomas.GetAt(0)?)
    });
    let motor = motor.map_err(|e| format!("OCR do Windows indisponível: {e}"))?;
    let img = imagem::decodificar(&imagem::ler(caminho)?, OcrEngine::MaxImageDimension().map_err(w)?).map_err(|e| e.to_string())?;
    let maximo = OcrEngine::MaxImageDimension().map_err(w)?;
    let cinza = img.to_luma8();
    let (largura, altura) = cinza.dimensions();
    let linhas = palavras(&motor, &cinza)?;
    let mut nota = cnpj::ler(&linhas);
    if nota.chave.is_none() {
        // Nas fotos reais a chave falha por dois motivos: dígitos pequenos demais (digitalização em pé)
        // e DANFE em paisagem (foto de lado). Tenta o topo ampliado e a foto girada; só para a chave e os
        // CNPJs: as caixas das datas seguem a foto como ela aparece na tela.
        use image::imageops::{self, FilterType};
        let topo = imageops::crop_imm(&cinza, 0, 0, largura, altura * 2 / 5).to_image();
        let fator = (maximo as f32 / largura.max(1) as f32).min(2.0);
        let topo = imageops::resize(&topo, (topo.width() as f32 * fator) as u32, (topo.height() as f32 * fator) as u32, FilterType::CatmullRom);
        let tentativas: [&dyn Fn() -> image::GrayImage; 3] = [&|| topo.clone(), &|| imageops::rotate90(&cinza), &|| imageops::rotate270(&cinza)];
        for tentar in tentativas {
            let outra = cnpj::ler(&palavras(&motor, &tentar())?);
            if outra.chave.is_some() || (nota.cnpjs.is_empty() && !outra.cnpjs.is_empty()) {
                let achou = outra.chave.is_some();
                nota = outra;
                if achou {
                    break;
                }
            }
        }
    }
    Ok(Lido { datas: achar(&linhas, largura as f32, altura as f32), nota })
}

/// Palavras reconhecidas pelo OCR do Windows, por linha, com a posição em pixels da imagem dada.
fn palavras(motor: &OcrEngine, cinza: &image::GrayImage) -> Result<Vec<Vec<Palavra>>, String> {
    let w = |e: windows::core::Error| e.to_string();
    let (largura, altura) = cinza.dimensions();
    let escritor = DataWriter::new().map_err(w)?;
    escritor.WriteBytes(cinza.as_raw()).map_err(w)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&escritor.DetachBuffer().map_err(w)?, BitmapPixelFormat::Gray8, largura as i32, altura as i32).map_err(w)?;
    let resultado = motor.RecognizeAsync(&bitmap).map_err(w)?.join().map_err(w)?;
    let mut linhas = Vec::new();
    for linha in resultado.Lines().map_err(w)? {
        let mut palavras = Vec::new();
        for p in linha.Words().map_err(w)? {
            let r = p.BoundingRect().map_err(w)?;
            palavras.push(Palavra { texto: p.Text().map_err(w)?.to_string(), x: r.X, y: r.Y, w: r.Width, h: r.Height });
        }
        linhas.push(palavras);
    }
    Ok(linhas)
}

type Feitas = HashMap<(PathBuf, SystemTime), Lido>;
static FEITAS: LazyLock<Mutex<Feitas>> = LazyLock::new(Mutex::default);

fn chave_cache(caminho: &Path) -> Option<(PathBuf, SystemTime)> {
    Some((caminho.to_path_buf(), std::fs::metadata(caminho).and_then(|m| m.modified()).ok()?))
}

/// Só o que já está no cache (não lê a foto).
pub fn ja_lido(caminho: &Path) -> Option<Lido> {
    FEITAS.lock().unwrap_or_else(|e| e.into_inner()).get(&chave_cache(caminho)?).cloned()
}

/// Bloqueante. Guarda o resultado por foto e data de modificação: voltar à mesma foto não lê de novo.
/// Sem OCR ou com falha, nada achado (a tela só não mostra caixas nem sugestão) e o motivo vai para o registro de erros.
pub fn ler(caminho: &Path) -> Lido {
    let Some(chave) = chave_cache(caminho) else { return Lido::default() };
    if let Some(l) = FEITAS.lock().unwrap_or_else(|e| e.into_inner()).get(&chave) {
        return l.clone();
    }
    // shortcut: a tela pede datas e fornecedor da mesma foto quase juntas e o OCR pode rodar duas vezes; trave por foto se pesar.
    match reconhecer(caminho) {
        Ok(l) => {
            FEITAS.lock().unwrap_or_else(|e| e.into_inner()).insert(chave, l.clone());
            l
        }
        Err(e) => {
            erro::registrar(&format!("Leitura da foto {}: {e}", caminho.display()));
            Lido::default()
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn p(texto: &str, x: f32, y: f32) -> Palavra {
        Palavra { texto: texto.into(), x, y, w: 10.0 * texto.chars().count() as f32, h: 10.0 }
    }

    #[test]
    fn acha_datas_validas_e_marca_a_emissao() {
        let linhas = vec![
            vec![p("DATA", 500.0, 100.0), p("DA", 545.0, 100.0), p("EMISSÃO", 570.0, 100.0)],
            vec![p("29/05/2026", 500.0, 115.0)],
            vec![p("DATA", 500.0, 140.0), p("DA", 545.0, 140.0), p("SAIDA", 570.0, 140.0)],
            vec![p("29/05/2026", 500.0, 155.0)],
            // Partida em palavras, com '.', ano curto e confusões do OCR.
            vec![p("Venc.", 0.0, 300.0), p("13", 60.0, 300.0), p("/07/", 90.0, 300.0), p("2O26", 140.0, 300.0)],
            vec![p("2l-07-26", 0.0, 320.0), p("27.07.2026", 100.0, 320.0), p("28/0712026", 220.0, 320.0)],
            // Não são datas: 31/02, chave de acesso, CNPJ, hora, ano fora.
            vec![p("31/02/2026", 0.0, 400.0), p("35.26.05.54.81.639", 120.0, 400.0), p("54.816.392/0001-90", 320.0, 400.0)],
            vec![p("19:26:00", 0.0, 420.0), p("01/01/1954", 100.0, 420.0), p("129/05/2026", 220.0, 420.0)],
        ];
        let r = achar(&linhas, 1000.0, 500.0);
        let resumo: Vec<(&str, &str, bool)> = r.iter().map(|d| (d.texto.as_str(), d.iso.as_str(), d.emissao)).collect();
        assert_eq!(
            resumo,
            [
                ("29/05/2026", "2026-05-29", true),
                ("29/05/2026", "2026-05-29", false),
                ("13 /07/ 2O26", "2026-07-13", false),
                ("2l-07-26", "2026-07-21", false),
                ("27.07.2026", "2026-07-27", false),
                ("28/0712026", "2026-07-28", false),
            ]
        );
        // Retângulo normalizado, juntando as palavras da data partida.
        let v = &r[2];
        assert_eq!((v.x, v.y, v.w, v.h), (0.06, 0.6, 0.12, 0.02));
    }

    #[test]
    fn emissao_a_esquerda_na_mesma_linha() {
        let r = achar(&[vec![p("Emissão:", 0.0, 0.0), p("02/05/26", 90.0, 0.0), p("Vencimento", 200.0, 0.0), p("02/06/26", 310.0, 0.0)]], 400.0, 10.0);
        assert_eq!(r.iter().map(|d| (d.iso.as_str(), d.emissao)).collect::<Vec<_>>(), [("2026-05-02", true), ("2026-06-02", false)]);
        // O OCR pode entregar o rótulo numa linha depois da data.
        let r = achar(&[vec![p("02/05/26", 90.0, 0.0)], vec![p("Emissão:", 0.0, 0.0)]], 400.0, 10.0);
        assert!(r[0].emissao);
        assert!(achar(&[vec![p("sem", 0.0, 0.0), p("datas", 50.0, 0.0)]], 100.0, 10.0).is_empty());
    }

    /// OCR de verdade numa foto de nota: `LD7_TESTE_FOTO_NOTA=C:/temp/nota.jpg cargo test -- --ignored ocr_na_foto --nocapture`.
    #[test]
    #[ignore]
    fn ocr_na_foto() {
        let foto = std::env::var("LD7_TESTE_FOTO_NOTA").expect("informe LD7_TESTE_FOTO_NOTA");
        let inicio = std::time::Instant::now();
        let r = reconhecer(Path::new(&foto)).unwrap().datas;
        println!("{} ms", inicio.elapsed().as_millis());
        for d in &r {
            println!("{:<14} {} emissao={} ({:.3}, {:.3}, {:.3}, {:.3})", d.texto, d.iso, d.emissao, d.x, d.y, d.w, d.h);
        }
        assert_eq!(r[0].iso, "2026-05-29");
        assert!(r[0].emissao);
        for v in ["2026-07-13", "2026-07-20", "2026-07-27"] {
            assert!(r.iter().any(|d| d.iso == v), "faltou {v}");
        }
    }

    /// Chave de acesso na foto de verdade. Os valores esperados vêm de fora (CNPJ não fica no código):
    /// `LD7_TESTE_FOTO_NOTA=... LD7_TESTE_EMITENTE=<14 dígitos> LD7_TESTE_NUMERO=<nº da nota> cargo test -- --ignored chave_na_foto --nocapture`.
    #[test]
    #[ignore]
    fn chave_na_foto() {
        let foto = std::env::var("LD7_TESTE_FOTO_NOTA").expect("informe LD7_TESTE_FOTO_NOTA");
        let n = reconhecer(Path::new(&foto)).unwrap().nota;
        println!("{n:?}");
        let c = n.chave.expect("chave de acesso válida");
        assert_eq!(c.emitente, std::env::var("LD7_TESTE_EMITENTE").expect("informe LD7_TESTE_EMITENTE"));
        assert_eq!(c.numero.to_string(), std::env::var("LD7_TESTE_NUMERO").expect("informe LD7_TESTE_NUMERO"));
    }

    /// Mede a leitura numa pasta de fotos reais e grava um relatório (uma linha por foto) fora do repositório:
    /// `LD7_TESTE_PASTA_NOTAS=<pasta> LD7_TESTE_SAIDA=<arquivo.tsv> cargo test --release -- --ignored pasta_de_fotos --nocapture`.
    #[test]
    #[ignore]
    fn pasta_de_fotos() {
        use std::io::Write;
        let pasta = std::env::var("LD7_TESTE_PASTA_NOTAS").expect("informe LD7_TESTE_PASTA_NOTAS");
        let mut saida = std::fs::File::create(std::env::var("LD7_TESTE_SAIDA").expect("informe LD7_TESTE_SAIDA")).unwrap();
        writeln!(saida, "foto\tms\tchave\temitente\tnumero\tcnpjs\tdatas\temissao\terro").unwrap();
        let mut fotos: Vec<_> = std::fs::read_dir(&pasta).unwrap().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jpg") || x.eq_ignore_ascii_case("jpeg"))).collect();
        fotos.sort();
        let (mut com_chave, mut com_emissao) = (0, 0);
        for f in &fotos {
            let inicio = std::time::Instant::now();
            let r = reconhecer(f);
            let ms = inicio.elapsed().as_millis();
            let nome = f.file_name().unwrap().to_string_lossy();
            match r {
                Ok(l) => {
                    let c = l.nota.chave.as_ref();
                    com_chave += c.is_some() as usize;
                    let emissao = l.datas.iter().find(|d| d.emissao).map(|d| d.iso.clone()).unwrap_or_default();
                    com_emissao += !emissao.is_empty() as usize;
                    writeln!(saida, "{nome}\t{ms}\t{}\t{}\t{}\t{}\t{}\t{emissao}\t", c.is_some() as u8,
                        c.map(|c| c.emitente.as_str()).unwrap_or(""), c.map(|c| c.numero.to_string()).unwrap_or_default(),
                        l.nota.cnpjs.join(","), l.datas.len()).unwrap();
                }
                Err(e) => writeln!(saida, "{nome}\t{ms}\t0\t\t\t\t0\t\t{e}").unwrap(),
            }
        }
        println!("{} fotos · chave em {com_chave} · data de emissão em {com_emissao}", fotos.len());
    }
}
