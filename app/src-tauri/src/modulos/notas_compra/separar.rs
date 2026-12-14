//! Guardar notas: as regras de disco do 6.6 (ServicoSeparacao.cs redesenhado).
//!
//! `<raiz>\<Fornecedor>\<aaaa>\dd-MM-aaaa.jpg` (uma página) ou `...\dd-MM-aaaa\01.jpg, 02.jpg...` (várias).
//! Segunda nota do mesmo fornecedor e data: `dd-MM-aaaa (2)` (regra 13, Q-N1).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::comum::{erro, texto};

/// Nome real da pasta de fotos novas no disco (não muda; na tela ela se chama 'Fotos novas').
pub const PASTA_FOTOS_NOVAS: &str = "---------- PARA SEPARAR";

pub fn eh_foto(p: &Path) -> bool {
    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    ext == "jpg" || ext == "jpeg"
}

/// Arquivo oculto ou de sistema (Thumbs.db, desktop.ini): não é página nem "outro formato".
pub fn oculto(p: &Path) -> bool {
    if p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.')) {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const OCULTO_OU_SISTEMA: u32 = 0x2 | 0x4;
        if let Ok(m) = std::fs::metadata(p) {
            return m.file_attributes() & OCULTO_OU_SISTEMA != 0;
        }
    }
    false
}

fn nome(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

#[derive(Serialize, Debug, Clone)]
pub struct Foto {
    pub caminho: String,
    pub nome: String,
    /// Data de modificação em milissegundos: muda quando o arquivo muda (chave do cache de miniaturas).
    pub modificado: i64,
}

/// Fotos novas (regra 2 e 3): só o primeiro nível, .jpg/.jpeg sem maiúsculas, ordem pelo nome sem
/// maiúsculas. Devolve também os outros arquivos (não JPG) para o aviso 'não aparecem aqui'.
pub fn listar_fotos(pasta: &Path) -> io::Result<(Vec<Foto>, Vec<String>)> {
    let (mut fotos, mut outros) = (Vec::new(), Vec::new());
    for e in std::fs::read_dir(pasta)?.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        if eh_foto(&p) {
            let modificado = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as i64);
            fotos.push(Foto { caminho: p.display().to_string(), nome: nome(&p), modificado });
        } else if !oculto(&p) {
            outros.push(nome(&p));
        }
    }
    // Como o OrdinalIgnoreCase do C# (compara em maiúsculas): '_' fica depois das letras.
    fotos.sort_by_key(|f| f.nome.to_uppercase());
    outros.sort_by_key(|n| n.to_uppercase());
    Ok((fotos, outros))
}

/// Fornecedores (regra 4): subpastas da raiz, exceto a de fotos novas, ordenadas sem maiúsculas.
pub fn fornecedores(raiz: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(raiz)
        .map(|it| {
            it.flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.is_empty() && n.to_lowercase() != PASTA_FOTOS_NOVAS.to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_uppercase());
    v
}

fn invalido_no_windows(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32
}

/// Regra 5: só os caracteres que o Windows não aceita viram '_'; Trim; sem ponto ou espaço no fim.
pub fn nome_de_pasta_seguro(nome: &str) -> String {
    let seguro: String = nome.chars().map(|c| if invalido_no_windows(c) { '_' } else { c }).collect();
    seguro.trim().trim_end_matches(['.', ' ']).to_string()
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Fornecedor {
    /// Grafia final da pasta (a existente, se já houver uma igual ignorando maiúsculas).
    pub nome: String,
    pub novo: bool,
    /// O nome digitado tinha caracteres trocados por '_'.
    pub trocado: bool,
}

/// Regras 4 e 5: nome digitado → pasta do fornecedor. Erro já é a frase para o campo.
pub fn resolver_fornecedor(existentes: &[String], digitado: &str) -> Result<Fornecedor, String> {
    let digitado = digitado.trim();
    if digitado.is_empty() {
        return Err("Escolha o fornecedor da nota.".into());
    }
    let igual = |n: &str| existentes.iter().find(|e| e.to_lowercase() == n.to_lowercase());
    if let Some(e) = igual(digitado) {
        return Ok(Fornecedor { nome: e.clone(), novo: false, trocado: false });
    }
    let seguro = nome_de_pasta_seguro(digitado);
    let so_invalidos = !digitado.chars().any(|c| !invalido_no_windows(c) && !c.is_whitespace() && c != '.');
    if seguro.is_empty() || so_invalidos {
        return Err("Este nome só tem caracteres que o Windows não aceita em pastas (\\ / : * ? \" < > |). Use letras ou números.".into());
    }
    if let Some(e) = igual(&seguro) {
        return Ok(Fornecedor { nome: e.clone(), novo: false, trocado: true });
    }
    Ok(Fornecedor { trocado: seguro != digitado, nome: seguro, novo: true })
}

fn distancia(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut linha: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut anterior = linha[0];
        linha[0] = i + 1;
        for j in 0..b.len() {
            let atual = linha[j + 1];
            linha[j + 1] = (anterior + usize::from(ca != b[j])).min(linha[j] + 1).min(atual + 1);
            anterior = atual;
        }
    }
    linha[b.len()]
}

/// 'Você quis dizer ACME LTDA?': fornecedores parecidos (sem acento, maiúsculas nem pontuação),
/// do mais parecido ao menos; no máximo 3.
pub fn parecidos(existentes: &[String], digitado: &str) -> Vec<String> {
    let k = texto::chave(digitado);
    if k.len() < 3 {
        return Vec::new();
    }
    let limite = (k.chars().count() / 4).max(1);
    let mut v: Vec<(usize, &String)> = existentes
        .iter()
        .filter_map(|e| {
            let ke = texto::chave(e);
            let d = distancia(&k, &ke);
            let contem = k.len() >= 4 && (ke.contains(&k) || k.contains(&ke));
            (d <= limite || contem).then_some((d, e))
        })
        .collect();
    v.sort_by_key(|(d, e)| (*d, e.to_lowercase()));
    v.into_iter().take(3).map(|(_, e)| e.clone()).collect()
}

pub fn nome_data(data: NaiveDate) -> String {
    data.format("%d-%m-%Y").to_string()
}

pub fn pasta_ano(raiz: &Path, fornecedor: &str, data: NaiveDate) -> PathBuf {
    raiz.join(fornecedor).join(format!("{:04}", data.year()))
}

/// Número da página pelo nome ("01.jpg" → 1); arquivos ocultos e nomes sem número não contam.
fn numero_da_pagina(p: &Path) -> Option<u32> {
    if !p.is_file() || oculto(p) {
        return None;
    }
    p.file_stem()?.to_str()?.parse().ok()
}

fn paginas_da_pasta(pasta: &Path) -> Vec<(u32, PathBuf)> {
    let mut v: Vec<(u32, PathBuf)> = std::fs::read_dir(pasta)
        .map(|it| it.flatten().filter_map(|e| numero_da_pagina(&e.path()).map(|n| (n, e.path()))).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// Regra 7 (melhoria aceita): próximo número = maior número existente + 1, ignorando ocultos.
pub fn proximo_numero(pasta: &Path) -> u32 {
    paginas_da_pasta(pasta).last().map_or(1, |(n, _)| n + 1)
}

#[derive(Serialize, Debug, Clone)]
pub struct NotaExistente {
    /// Nome no disco sem extensão: "05-03-2025" ou "05-03-2025 (2)".
    pub base: String,
    /// Como aparece na tela: "05/03/2025" ou "05/03/2025 (2)".
    pub rotulo: String,
    pub paginas: usize,
    /// Página 1, para a miniatura da prévia.
    pub primeira: Option<String>,
    /// Arquivo solto E pasta com o mesmo nome: a regra 7 recusa juntar.
    pub conflito: bool,
    /// Arquivo (uma página) ou pasta (várias), para 'Abrir pasta'.
    pub caminho: String,
}

/// N de "dd-MM-aaaa (N)"; None para o nome base; Err para o que não é desta data.
fn sufixo(base: &str, data: &str) -> Result<Option<u32>, ()> {
    if base == data {
        return Ok(None);
    }
    let resto = base.strip_prefix(data).and_then(|r| r.strip_prefix(" (")).and_then(|r| r.strip_suffix(')')).ok_or(())?;
    match resto.parse::<u32>() {
        Ok(n) if n >= 2 && !resto.starts_with('0') => Ok(Some(n)),
        _ => Err(()),
    }
}

/// Notas já guardadas do fornecedor na data: a original e as numeradas (2), (3)…, nessa ordem.
pub fn notas_do_dia(pasta_ano: &Path, data: NaiveDate) -> Vec<NotaExistente> {
    let nd = nome_data(data);
    // base → (arquivo solto, pasta)
    let mut achadas: BTreeMap<Option<u32>, (String, Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
    for e in std::fs::read_dir(pasta_ano).into_iter().flatten().flatten() {
        let p = e.path();
        let base = if p.is_dir() { nome(&p) } else { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() };
        let Ok(n) = sufixo(&base, &nd) else { continue };
        if !p.is_dir() && oculto(&p) {
            continue;
        }
        let item = achadas.entry(n).or_insert_with(|| (base, None, None));
        if p.is_dir() {
            item.2 = Some(p);
        } else if item.1.is_none() {
            item.1 = Some(p);
        }
    }
    let rotulo_data = data.format("%d/%m/%Y").to_string();
    achadas
        .into_iter()
        .map(|(n, (base, arquivo, pasta))| {
            let paginas = pasta.as_deref().map(paginas_da_pasta).unwrap_or_default();
            NotaExistente {
                rotulo: n.map_or(rotulo_data.clone(), |n| format!("{rotulo_data} ({n})")),
                paginas: if pasta.is_some() { paginas.len() } else { 1 },
                primeira: pasta
                    .as_ref()
                    .and_then(|_| paginas.first().map(|(_, p)| p.display().to_string()))
                    .or_else(|| arquivo.as_ref().map(|a| a.display().to_string())),
                conflito: arquivo.is_some() && pasta.is_some(),
                caminho: pasta.or(arquivo).map(|p| p.display().to_string()).unwrap_or_default(),
                base,
            }
        })
        .collect()
}

/// Regra 3: extensão do destino em minúsculas, preservando .jpeg.
fn ext(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn pagina(n: u32, origem: &Path) -> String {
    format!("{n:02}{}", ext(origem))
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "tipo", content = "base", rename_all = "lowercase")]
pub enum Modo {
    /// Não há nota nessa data (se houver, a tela precisa perguntar).
    Nova,
    /// 'Juntar à nota existente': as fotos viram as próximas páginas da nota `base`.
    Juntar(String),
    /// 'É outra nota': vai para 'dd-MM-aaaa (N)' (regra 13).
    Outra,
}

#[derive(Debug)]
pub struct Plano {
    pub movimentos: Vec<(PathBuf, PathBuf)>,
    /// O que 'Abrir pasta' mostra: o arquivo (uma página) ou a pasta da nota.
    pub destino: PathBuf,
    pub base: String,
    pub paginas: usize,
    pub juntou: bool,
}

fn nova_nota(pasta_ano: &Path, base: &str, fotos: &[PathBuf]) -> (Vec<(PathBuf, PathBuf)>, PathBuf) {
    if let [uma] = fotos {
        let destino = pasta_ano.join(format!("{base}{}", ext(uma)));
        return (vec![(uma.clone(), destino.clone())], destino);
    }
    let pasta = pasta_ano.join(base);
    let mov = fotos.iter().zip(1..).map(|(f, n)| (f.clone(), pasta.join(pagina(n, f)))).collect();
    (mov, pasta)
}

/// Decide os nomes finais sem mover nada (regras 1, 6, 7 e 13). Fotos na ordem das páginas.
pub fn planejar(raiz: &Path, fornecedor: &str, data: NaiveDate, fotos: &[PathBuf], modo: &Modo) -> Result<Plano, String> {
    if fotos.is_empty() {
        return Err("Marque pelo menos uma foto.".into());
    }
    // Regra 8: verifica antes que todas as fotos existem.
    if let Some(f) = fotos.iter().find(|f| !f.is_file()) {
        return Err(format!("A foto {} não está mais na pasta. Ela saiu da nota; confira as outras páginas e guarde de novo.", nome(f)));
    }
    let ano = pasta_ano(raiz, fornecedor, data);
    let nd = nome_data(data);
    let existentes = notas_do_dia(&ano, data);
    let br = data.format("%d/%m/%Y");

    let (movimentos, destino, base, juntou) = match modo {
        Modo::Nova if !existentes.is_empty() => {
            return Err(format!(
                "Já existe uma nota desta empresa em {br}. Escolha 'Juntar à nota existente' ou 'É outra nota' e guarde de novo."
            ));
        }
        Modo::Nova => {
            let (m, d) = nova_nota(&ano, &nd, fotos);
            (m, d, nd, false)
        }
        Modo::Outra => {
            // Menor N a partir de 2 que não existe nem como arquivo nem como pasta. Sem nota no dia, é a primeira.
            let base = if existentes.is_empty() {
                nd
            } else {
                (2..).map(|n| format!("{nd} ({n})")).find(|b| existentes.iter().all(|e| &e.base != b)).unwrap()
            };
            let (m, d) = nova_nota(&ano, &base, fotos);
            (m, d, base, false)
        }
        Modo::Juntar(base) => {
            let Some(nota) = existentes.iter().find(|e| &e.base == base) else {
                return Err(format!("A nota de {fornecedor} em {br} não está mais na pasta. Confira a prévia e guarde de novo."));
            };
            if nota.conflito {
                return Err(format!(
                    "A nota de {fornecedor} em {} está guardada duas vezes (uma foto solta e uma pasta). Abra a pasta e deixe só uma versão; depois tente de novo.",
                    nota.rotulo
                ));
            }
            let pasta = ano.join(base);
            let mut mov = Vec::new();
            let primeiro = if pasta.is_dir() {
                proximo_numero(&pasta)
            } else {
                // Nota de uma página vira pasta: a antiga vira "01" com a extensão dela.
                let antiga = PathBuf::from(&nota.caminho);
                mov.push((antiga.clone(), pasta.join(pagina(1, &antiga))));
                2
            };
            mov.extend(fotos.iter().zip(primeiro..).map(|(f, n)| (f.clone(), pasta.join(pagina(n, f)))));
            (mov, pasta, base.clone(), true)
        }
    };
    let paginas = if juntou { existentes.iter().find(|e| e.base == base).map_or(0, |e| e.paginas) + fotos.len() } else { fotos.len() };
    Ok(Plano { movimentos, destino, base, paginas, juntou })
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Feito {
    /// (origem, destino) na ordem em que foram movidos.
    pub movimentos: Vec<(PathBuf, PathBuf)>,
    /// Pastas que não existiam; 'Desfazer' tira as que ficarem vazias.
    pub pastas_criadas: Vec<PathBuf>,
}

/// Causas comuns em português (spec 5.1).
fn traduzir(e: &io::Error, pasta: &Path) -> String {
    let p = pasta.display();
    match e.raw_os_error() {
        Some(32 | 33) => "O arquivo está aberto em outro programa. Feche e tente de novo.".into(),
        Some(39 | 112) => "Não há espaço no disco para salvar.".into(),
        Some(5) => format!("Sem permissão para gravar em \"{p}\". Escolha outra pasta."),
        Some(3 | 21 | 53 | 64 | 67 | 1231) => format!("A pasta \"{p}\" não está acessível agora. Confira se o disco ou a rede está conectado."),
        _ if e.kind() == io::ErrorKind::PermissionDenied => format!("Sem permissão para gravar em \"{p}\". Escolha outra pasta."),
        _ => "Não deu para mover as fotos.".into(),
    }
}

/// Pastas que faltam entre a raiz e `destino` (da mais alta para a mais funda).
fn faltando(pasta: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = pasta.ancestors().take_while(|a| !a.as_os_str().is_empty() && !a.exists()).map(Path::to_path_buf).collect();
    v.reverse();
    v
}

/// Só tira pastas vazias (remove_dir falha se houver algo dentro): nunca apaga arquivo.
fn tirar_pastas_vazias(pastas: &[PathBuf]) {
    for p in pastas.iter().rev() {
        let _ = std::fs::remove_dir(p);
    }
}

/// Regra 8: cria as pastas e move tudo, nunca sobrescreve; falhou no meio, devolve em ordem inversa.
pub fn executar(movimentos: &[(PathBuf, PathBuf)]) -> Result<Feito, String> {
    let mut criadas: Vec<PathBuf> = Vec::new();
    let mut movidos: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut falha: Option<(String, String)> = None;

    for (_, destino) in movimentos {
        let pasta = destino.parent().unwrap_or(Path::new(""));
        let novas: Vec<PathBuf> = faltando(pasta).into_iter().filter(|p| !criadas.contains(p)).collect();
        if let Err(e) = std::fs::create_dir_all(pasta) {
            criadas.extend(novas);
            falha = Some((traduzir(&e, pasta), format!("{}: {e}", pasta.display())));
            break;
        }
        criadas.extend(novas);
    }
    if falha.is_none() {
        for (origem, destino) in movimentos {
            // shortcut: checar e depois mover tem uma janela mínima de corrida; MoveFileEx sem REPLACE fecharia isso.
            if destino.exists() {
                falha = Some(("Já existe uma página com esse número nessa nota.".into(), format!("Já existe: {}", destino.display())));
                break;
            }
            if let Err(e) = std::fs::rename(origem, destino) {
                let pasta = destino.parent().unwrap_or(Path::new(""));
                falha = Some((traduzir(&e, pasta), format!("{} → {}: {e}", origem.display(), destino.display())));
                break;
            }
            movidos.push((origem.clone(), destino.clone()));
        }
    }
    let Some((frase, detalhe)) = falha else {
        return Ok(Feito { movimentos: movidos, pastas_criadas: criadas });
    };
    let presas = devolver(&movidos);
    tirar_pastas_vazias(&criadas);
    if presas.is_empty() {
        Err(erro::com_detalhes(&format!("{frase} Nada foi movido."), &detalhe))
    } else {
        Err(erro::com_detalhes(&format!("{frase} Algumas fotos não voltaram para a pasta de fotos novas: {}.", presas.join("; ")), &detalhe))
    }
}

/// Devolve em ordem inversa, sem sobrescrever. Devolve a lista "foto ficou em pasta" do que não voltou.
fn devolver(movidos: &[(PathBuf, PathBuf)]) -> Vec<String> {
    let mut presas = Vec::new();
    for (origem, destino) in movidos.iter().rev() {
        if origem.exists() || std::fs::rename(destino, origem).is_err() {
            presas.push(format!("{} ficou em {}", nome(origem), destino.parent().unwrap_or(Path::new("")).display()));
        }
    }
    presas
}

/// 'Desfazer' de 'Guardar nota': as fotos voltam com os nomes originais e as pastas criadas vazias somem.
pub fn desfazer(feito: &Feito) -> Result<usize, String> {
    let presas = devolver(&feito.movimentos);
    tirar_pastas_vazias(&feito.pastas_criadas);
    if presas.is_empty() {
        Ok(feito.movimentos.len())
    } else {
        Err(format!("Não deu para devolver tudo: {}. Confira a pasta de fotos novas.", presas.join("; ")))
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    struct Pasta(PathBuf);
    impl Drop for Pasta {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temporaria(nome: &str) -> Pasta {
        let p = std::env::temp_dir().join(format!("ld7-notas-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join(PASTA_FOTOS_NOVAS)).unwrap();
        Pasta(p)
    }
    fn foto(raiz: &Path, nome: &str, conteudo: &str) -> PathBuf {
        let p = raiz.join(PASTA_FOTOS_NOVAS).join(nome);
        std::fs::write(&p, conteudo).unwrap();
        p
    }
    fn ler(p: &Path) -> String {
        std::fs::read_to_string(p).unwrap()
    }
    fn data() -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 3, 5).unwrap()
    }
    fn guardar(raiz: &Path, fotos: &[PathBuf], modo: Modo) -> Result<(Plano, Feito), String> {
        let plano = planejar(raiz, "ACME LTDA", data(), fotos, &modo)?;
        let feito = executar(&plano.movimentos)?;
        Ok((plano, feito))
    }

    #[test]
    fn regra_1_destino_de_uma_e_de_varias_paginas() {
        let t = temporaria("r1");
        let a = foto(&t.0, "a.jpg", "A");
        let (plano, _) = guardar(&t.0, &[a], Modo::Nova).unwrap();
        let unica = t.0.join("ACME LTDA").join("2025").join("05-03-2025.jpg");
        assert_eq!(plano.destino, unica);
        assert_eq!(ler(&unica), "A");

        let b = foto(&t.0, "b.jpg", "B");
        let c = foto(&t.0, "c.jpg", "C");
        let plano = planejar(&t.0, "ACME LTDA", NaiveDate::from_ymd_opt(2026, 1, 9).unwrap(), &[b, c], &Modo::Nova).unwrap();
        executar(&plano.movimentos).unwrap();
        let pasta = t.0.join("ACME LTDA").join("2026").join("09-01-2026");
        assert_eq!(ler(&pasta.join("01.jpg")), "B");
        assert_eq!(ler(&pasta.join("02.jpg")), "C");
    }

    #[test]
    fn regras_2_e_3_fotos_do_primeiro_nivel_ordenadas_sem_maiusculas() {
        let t = temporaria("r2");
        let novas = t.0.join(PASTA_FOTOS_NOVAS);
        std::fs::create_dir_all(novas.join("sub")).unwrap();
        for n in ["b.JPG", "_z.jpg", "A.jpeg", "c.png", "sub/d.jpg", "C.jpg"] {
            std::fs::write(novas.join(n), "x").unwrap();
        }
        let (fotos, outros) = listar_fotos(&novas).unwrap();
        // Como o OrdinalIgnoreCase do C#: '_' vem depois das letras.
        assert_eq!(fotos.iter().map(|f| f.nome.as_str()).collect::<Vec<_>>(), ["A.jpeg", "b.JPG", "C.jpg", "_z.jpg"]);
        assert_eq!(outros, ["c.png"]);
    }

    #[test]
    fn regra_3_destino_em_minusculas_preservando_jpeg() {
        let t = temporaria("r3");
        let a = foto(&t.0, "A.JPEG", "A");
        let (plano, _) = guardar(&t.0, &[a], Modo::Nova).unwrap();
        assert_eq!(nome(&plano.destino), "05-03-2025.jpeg");
        let b = foto(&t.0, "B.JPG", "B");
        let c = foto(&t.0, "C.Jpeg", "C");
        let plano = planejar(&t.0, "X", data(), &[b, c], &Modo::Nova).unwrap();
        let nomes: Vec<String> = plano.movimentos.iter().map(|(_, d)| nome(d)).collect();
        assert_eq!(nomes, ["01.jpg", "02.jpeg"]);
    }

    #[test]
    fn regra_4_fornecedores_e_grafia_existente() {
        let t = temporaria("r4");
        for n in ["beta", "Acme Ltda", "Ótica"] {
            std::fs::create_dir_all(t.0.join(n)).unwrap();
        }
        std::fs::write(t.0.join("solto.txt"), "x").unwrap();
        let f = fornecedores(&t.0);
        assert_eq!(f, ["Acme Ltda", "beta", "Ótica"]);
        assert_eq!(resolver_fornecedor(&f, "  ACME LTDA ").unwrap(), Fornecedor { nome: "Acme Ltda".into(), novo: false, trocado: false });
        assert_eq!(resolver_fornecedor(&f, "ótica").unwrap().nome, "Ótica");
        assert!(resolver_fornecedor(&f, "Gama").unwrap().novo);
    }

    #[test]
    fn regra_5_nome_de_pasta_seguro() {
        assert_eq!(nome_de_pasta_seguro("A/B Comércio"), "A_B Comércio");
        assert_eq!(nome_de_pasta_seguro("  Acme Ltda. . "), "Acme Ltda");
        assert_eq!(nome_de_pasta_seguro("x:y*z?\"<>|\\"), "x_y_z______");
        let r = resolver_fornecedor(&[], "A/B Comércio").unwrap();
        assert_eq!(r, Fornecedor { nome: "A_B Comércio".into(), novo: true, trocado: true });
        assert_eq!(resolver_fornecedor(&[], "   ").unwrap_err(), "Escolha o fornecedor da nota.");
        assert!(resolver_fornecedor(&[], " ... ").unwrap_err().contains("só tem caracteres"));
        assert!(resolver_fornecedor(&[], "//").unwrap_err().contains("só tem caracteres"));
        // Depois de trocar, igual a uma pasta existente: usa a existente.
        assert_eq!(resolver_fornecedor(&["A_B".into()], "a/b").unwrap(), Fornecedor { nome: "A_B".into(), novo: false, trocado: true });
    }

    #[test]
    fn parecidos_ignoram_acento_e_pontuacao() {
        let f: Vec<String> = ["ACME LTDA", "Beta Comércio", "Gama"].map(String::from).into();
        assert_eq!(parecidos(&f, "acme ltda."), ["ACME LTDA"]);
        assert_eq!(parecidos(&f, "Acne Ltda"), ["ACME LTDA"]);
        assert_eq!(parecidos(&f, "beta comercio"), ["Beta Comércio"]);
        assert!(parecidos(&f, "Zeta Distribuidora").is_empty());
    }

    #[test]
    fn regra_6_ordem_das_fotos_e_a_ordem_das_paginas() {
        let t = temporaria("r6");
        let z = foto(&t.0, "z.jpg", "Z");
        let a = foto(&t.0, "a.jpg", "A");
        let (plano, _) = guardar(&t.0, &[z, a], Modo::Nova).unwrap();
        assert_eq!(ler(&plano.destino.join("01.jpg")), "Z");
        assert_eq!(ler(&plano.destino.join("02.jpg")), "A");
    }

    #[test]
    fn regra_7_pagina_que_chega_depois() {
        let t = temporaria("r7");
        // Nota de uma página vira pasta: a antiga vira 01 com a extensão dela.
        let a = foto(&t.0, "a.JPEG", "A");
        guardar(&t.0, &[a], Modo::Nova).unwrap();
        let b = foto(&t.0, "b.jpg", "B");
        let sem_escolha = planejar(&t.0, "ACME LTDA", data(), std::slice::from_ref(&b), &Modo::Nova).unwrap_err();
        assert!(sem_escolha.contains("Já existe uma nota desta empresa em 05/03/2025"));
        let (plano, _) = guardar(&t.0, &[b], Modo::Juntar("05-03-2025".into())).unwrap();
        let pasta = t.0.join("ACME LTDA").join("2025").join("05-03-2025");
        assert_eq!(plano.paginas, 2);
        assert_eq!(ler(&pasta.join("01.jpeg")), "A");
        assert_eq!(ler(&pasta.join("02.jpg")), "B");
        assert!(!t.0.join("ACME LTDA").join("2025").join("05-03-2025.jpeg").exists());

        // Pasta existe: próximo = maior número + 1, ignorando ocultos e buracos.
        std::fs::rename(pasta.join("02.jpg"), pasta.join("07.jpg")).unwrap();
        std::fs::write(pasta.join(".99.jpg"), "oculto").unwrap();
        assert_eq!(proximo_numero(&pasta), 8);
        let c = foto(&t.0, "c.jpg", "C");
        let (plano, _) = guardar(&t.0, &[c], Modo::Juntar("05-03-2025".into())).unwrap();
        assert_eq!(ler(&pasta.join("08.jpg")), "C");
        assert_eq!(plano.paginas, 3);

        // Arquivo solto e pasta com o mesmo nome: recusa.
        std::fs::write(t.0.join("ACME LTDA").join("2025").join("05-03-2025.jpg"), "solta").unwrap();
        let notas = notas_do_dia(&t.0.join("ACME LTDA").join("2025"), data());
        assert!(notas[0].conflito);
        let d = foto(&t.0, "d.jpg", "D");
        let e = planejar(&t.0, "ACME LTDA", data(), &[d], &Modo::Juntar("05-03-2025".into())).unwrap_err();
        assert!(e.contains("está guardada duas vezes"));
    }

    #[test]
    fn regra_8_nunca_sobrescreve_e_tudo_ou_nada() {
        let t = temporaria("r8");
        let a = foto(&t.0, "a.jpg", "A");
        let b = foto(&t.0, "b.jpg", "B");
        let destino = t.0.join("ACME LTDA").join("2025").join("05-03-2025");
        // A segunda página já existe no destino: a primeira volta e nada é sobrescrito.
        std::fs::create_dir_all(&destino).unwrap();
        std::fs::write(destino.join("02.jpg"), "ANTIGA").unwrap();
        let mov = vec![(a.clone(), destino.join("01.jpg")), (b.clone(), destino.join("02.jpg"))];
        let e = executar(&mov).unwrap_err();
        assert!(e.starts_with("Já existe uma página com esse número nessa nota. Nada foi movido."), "{e}");
        assert_eq!(ler(&a), "A");
        assert_eq!(ler(&b), "B");
        assert_eq!(ler(&destino.join("02.jpg")), "ANTIGA");
        assert!(!destino.join("01.jpg").exists());

        // Foto que sumiu antes: nada se move.
        let sumiu = t.0.join(PASTA_FOTOS_NOVAS).join("sumiu.jpg");
        let e = planejar(&t.0, "Outra", data(), &[a.clone(), sumiu], &Modo::Nova).unwrap_err();
        assert_eq!(e, "A foto sumiu.jpg não está mais na pasta. Ela saiu da nota; confira as outras páginas e guarde de novo.");

        // Foto que some no meio: as já movidas voltam e as pastas criadas somem.
        let fantasma = t.0.join(PASTA_FOTOS_NOVAS).join("fantasma.jpg");
        let nova = t.0.join("Nova").join("2025").join("05-03-2025");
        let e = executar(&[(a.clone(), nova.join("01.jpg")), (fantasma, nova.join("02.jpg"))]).unwrap_err();
        assert!(e.contains("Nada foi movido."), "{e}");
        assert_eq!(ler(&a), "A");
        assert!(!t.0.join("Nova").exists());
    }

    #[test]
    fn regra_13_outra_nota_no_mesmo_dia() {
        let t = temporaria("r13");
        let ano = t.0.join("ACME LTDA").join("2025");
        let a = foto(&t.0, "a.jpg", "A");
        guardar(&t.0, &[a], Modo::Nova).unwrap();
        // (2) com uma página
        let b = foto(&t.0, "b.jpg", "B");
        let (plano, _) = guardar(&t.0, &[b], Modo::Outra).unwrap();
        assert_eq!(plano.destino, ano.join("05-03-2025 (2).jpg"));
        // (3) com várias; o (2) ocupado como arquivo conta
        let c = foto(&t.0, "c.jpg", "C");
        let d = foto(&t.0, "d.jpg", "D");
        let (plano, _) = guardar(&t.0, &[c, d], Modo::Outra).unwrap();
        assert_eq!(plano.destino, ano.join("05-03-2025 (3)"));
        assert_eq!(ler(&ano.join("05-03-2025 (3)").join("02.jpg")), "D");
        // Menor N livre: (4) ocupado por pasta à mão, (2) some → próxima é (2)
        std::fs::create_dir_all(ano.join("05-03-2025 (4)")).unwrap();
        std::fs::remove_file(ano.join("05-03-2025 (2).jpg")).unwrap();
        let e = foto(&t.0, "e.jpg", "E");
        let (plano, _) = guardar(&t.0, &[e], Modo::Outra).unwrap();
        assert_eq!(plano.destino, ano.join("05-03-2025 (2).jpg"));
        // A original nunca vira (1); regra 7 vale para a numerada.
        assert!(ano.join("05-03-2025.jpg").exists());
        let f = foto(&t.0, "f.jpg", "F");
        let (plano, _) = guardar(&t.0, &[f], Modo::Juntar("05-03-2025 (2)".into())).unwrap();
        assert_eq!(plano.destino, ano.join("05-03-2025 (2)"));
        assert_eq!(ler(&ano.join("05-03-2025 (2)").join("01.jpg")), "E");
        assert_eq!(ler(&ano.join("05-03-2025 (2)").join("02.jpg")), "F");
        let notas = notas_do_dia(&ano, data());
        assert_eq!(notas.iter().map(|n| n.rotulo.as_str()).collect::<Vec<_>>(), ["05/03/2025", "05/03/2025 (2)", "05/03/2025 (3)", "05/03/2025 (4)"]);
        // Nomes parecidos que não são desta nota ficam de fora.
        std::fs::write(ano.join("05-03-2025 (02).jpg"), "x").unwrap();
        std::fs::write(ano.join("05-03-20250.jpg"), "x").unwrap();
        assert_eq!(notas_do_dia(&ano, data()).len(), 4);
    }

    #[test]
    fn erros_comuns_do_windows_em_portugues() {
        let pasta = Path::new(r"Y:\Notas");
        let t = |c: i32| traduzir(&io::Error::from_raw_os_error(c), pasta);
        assert_eq!(t(32), "O arquivo está aberto em outro programa. Feche e tente de novo.");
        assert_eq!(t(112), "Não há espaço no disco para salvar.");
        assert_eq!(t(5), "Sem permissão para gravar em \"Y:\\Notas\". Escolha outra pasta.");
        assert_eq!(t(53), "A pasta \"Y:\\Notas\" não está acessível agora. Confira se o disco ou a rede está conectado.");
        assert_eq!(t(1), "Não deu para mover as fotos.");
    }

    #[test]
    fn desfazer_devolve_com_os_nomes_originais() {
        let t = temporaria("desfazer");
        let a = foto(&t.0, "IMG_1.jpg", "A");
        guardar(&t.0, std::slice::from_ref(&a), Modo::Nova).unwrap();
        let b = foto(&t.0, "IMG_2.jpg", "B");
        let (_, feito) = guardar(&t.0, std::slice::from_ref(&b), Modo::Juntar("05-03-2025".into())).unwrap();
        assert_eq!(desfazer(&feito).unwrap(), 2);
        let ano = t.0.join("ACME LTDA").join("2025");
        assert_eq!(ler(&ano.join("05-03-2025.jpg")), "A", "a nota de uma página volta a ser arquivo solto");
        assert_eq!(ler(&b), "B");
        assert!(!ano.join("05-03-2025").exists());

        let (_, feito) = guardar(&t.0, std::slice::from_ref(&b), Modo::Outra).unwrap();
        // Fornecedor novo: desfazer tira as pastas criadas que ficaram vazias.
        let c = foto(&t.0, "IMG_3.jpg", "C");
        let plano = planejar(&t.0, "Novo", data(), std::slice::from_ref(&c), &Modo::Nova).unwrap();
        let feito_novo = executar(&plano.movimentos).unwrap();
        assert_eq!(feito_novo.pastas_criadas, vec![t.0.join("Novo"), t.0.join("Novo").join("2025")]);
        desfazer(&feito_novo).unwrap();
        assert!(!t.0.join("Novo").exists());
        assert_eq!(ler(&c), "C");
        // Uma foto com o mesmo nome chegou depois: não sobrescreve, avisa.
        std::fs::write(&b, "OUTRA").unwrap();
        let e = desfazer(&feito).unwrap_err();
        assert!(e.contains("IMG_2.jpg ficou em"), "{e}");
        assert_eq!(ler(&b), "OUTRA");
    }
}
