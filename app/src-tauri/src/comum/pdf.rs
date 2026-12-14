//! Geração de PDF simples em A4 (printpdf), com a fonte Segoe UI do Windows (Arial se faltar).
//! Coordenadas em pontos, a partir do canto de CIMA à esquerda (como o PdfSharp do programa antigo).

use std::{
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
};

use printpdf::{
    Color, Greyscale, IndirectFontRef, Line, LineDashPattern, Mm, PdfDocument, PdfDocumentReference, PdfLayerReference, Point, Pt,
    Rect, path::PaintMode,
};

#[derive(Clone, Copy)]
pub enum Orientacao {
    Retrato,
    Paisagem,
}

#[derive(Clone, Copy)]
pub enum Estilo {
    Normal,
    Negrito,
    Italico,
}

#[derive(Clone, Copy)]
pub enum Alinhar {
    Esquerda,
    Centro,
    Direita,
}

pub struct Pdf {
    doc: PdfDocumentReference,
    camada: PdfLayerReference,
    fontes: Vec<(IndirectFontRef, Vec<u8>)>,
    /// Tamanho da página em pontos.
    pub largura: f32,
    pub altura: f32,
    paginas: usize,
}

const A4: (f32, f32) = (595.28, 841.89);

fn arquivos_de_fonte() -> Result<Vec<Vec<u8>>, String> {
    let pasta = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    let ler = |nomes: [&str; 3]| nomes.iter().map(|n| std::fs::read(pasta.join(n))).collect::<Result<Vec<_>, _>>();
    ler(["segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf"])
        .or_else(|_| ler(["arial.ttf", "arialbd.ttf", "ariali.ttf"]))
        .map_err(|e| super::erro::com_detalhes("As fontes do Windows para gerar o PDF não foram encontradas.", &e.to_string()))
}

impl Pdf {
    pub fn novo(titulo: &str, orientacao: Orientacao) -> Result<Self, String> {
        let (largura, altura) = match orientacao {
            Orientacao::Retrato => A4,
            Orientacao::Paisagem => (A4.1, A4.0),
        };
        let (doc, pagina, camada) = PdfDocument::new(titulo, Pt(largura).into(), Pt(altura).into(), "Camada 1");
        let camada = doc.get_page(pagina).get_layer(camada);
        let fontes = arquivos_de_fonte()?
            .into_iter()
            .map(|dados| doc.add_external_font(dados.as_slice()).map(|f| (f, dados)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| super::erro::com_detalhes("A fonte para gerar o PDF não pôde ser usada.", &e.to_string()))?;
        Ok(Pdf { doc, camada, fontes, largura, altura, paginas: 1 })
    }

    pub fn nova_pagina(&mut self) {
        let (p, c) = self.doc.add_page(Pt(self.largura).into(), Pt(self.altura).into(), "Camada 1");
        self.camada = self.doc.get_page(p).get_layer(c);
        self.paginas += 1;
    }

    /// Número da página atual (1, 2, ...).
    pub fn pagina(&self) -> usize {
        self.paginas
    }

    fn fonte(&self, estilo: Estilo) -> &(IndirectFontRef, Vec<u8>) {
        &self.fontes[estilo as usize]
    }

    /// Largura do texto em pontos.
    pub fn medir(&self, texto: &str, tamanho: f32, estilo: Estilo) -> f32 {
        let Ok(face) = ttf_parser::Face::parse(&self.fonte(estilo).1, 0) else { return 0.0 };
        let unidades: u32 = texto
            .chars()
            .map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(0) as u32)
            .sum();
        unidades as f32 * tamanho / face.units_per_em() as f32
    }

    /// Texto com o TOPO da linha em `y`.
    pub fn texto(&self, texto: &str, x: f32, y: f32, tamanho: f32, estilo: Estilo) {
        let (fonte, dados) = self.fonte(estilo);
        let subida = ttf_parser::Face::parse(dados, 0).map(|f| f.ascender() as f32 / f.units_per_em() as f32).unwrap_or(0.8);
        self.camada.use_text(texto, tamanho, Pt(x).into(), Pt(self.altura - y - tamanho * subida).into(), fonte);
    }

    /// Texto dentro de uma largura, alinhado; o que não couber é cortado com "…" (PdfComum.Ajustar).
    #[allow(clippy::too_many_arguments)]
    pub fn texto_em(&self, texto: &str, x: f32, y: f32, largura: f32, tamanho: f32, estilo: Estilo, alinhar: Alinhar) {
        let mut t = texto.to_string();
        if self.medir(&t, tamanho, estilo) > largura {
            while t.chars().count() > 1 && self.medir(&format!("{t}…"), tamanho, estilo) > largura {
                t.pop();
            }
            t = format!("{}…", t.trim_end());
        }
        let sobra = largura - self.medir(&t, tamanho, estilo);
        let dx = match alinhar {
            Alinhar::Esquerda => 0.0,
            Alinhar::Centro => sobra / 2.0,
            Alinhar::Direita => sobra,
        };
        self.texto(&t, x + dx.max(0.0), y, tamanho, estilo);
    }

    /// Linha reta; pontilhada como a grade da planilha (traço 2, espaço 3).
    pub fn linha(&self, x1: f32, y1: f32, x2: f32, y2: f32, espessura: f32, pontilhada: bool) {
        self.camada.set_outline_thickness(espessura);
        self.camada.set_line_dash_pattern(if pontilhada {
            LineDashPattern { dash_1: Some(2), gap_1: Some(3), ..Default::default() }
        } else {
            LineDashPattern::default()
        });
        let p = |x: f32, y: f32| (Point::new(Pt(x).into(), Pt(self.altura - y).into()), false);
        self.camada.add_line(Line { points: vec![p(x1, y1), p(x2, y2)], is_closed: false });
        self.camada.set_line_dash_pattern(LineDashPattern::default());
    }

    /// Retângulo preenchido de cinza (0 = preto, 1 = branco); a cor do texto volta a preto.
    pub fn retangulo(&self, x: f32, y: f32, largura: f32, altura: f32, cinza: f32) {
        let mm = |v: f32| -> Mm { Pt(v).into() };
        self.camada.set_fill_color(Color::Greyscale(Greyscale::new(cinza, None)));
        self.camada.add_rect(Rect::new(mm(x), mm(self.altura - y - altura), mm(x + largura), mm(self.altura - y)).with_mode(PaintMode::Fill));
        self.camada.set_fill_color(Color::Greyscale(Greyscale::new(0.0, None)));
    }

    pub fn salvar(self, caminho: &Path) -> Result<(), String> {
        let arquivo = File::create(caminho).map_err(|e| erro_gravar(caminho, &e))?;
        self.doc
            .save(&mut BufWriter::new(arquivo))
            .map_err(|e| super::erro::com_detalhes("O PDF não pôde ser gravado.", &e.to_string()))
    }
}

fn erro_gravar(caminho: &Path, e: &std::io::Error) -> String {
    let pasta = caminho.parent().map(|p| p.display().to_string()).unwrap_or_default();
    let frase = match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!("Sem permissão para gravar em \"{pasta}\". Escolha outra pasta."),
        std::io::ErrorKind::NotFound => format!("A pasta \"{pasta}\" não está acessível agora. Confira se o disco ou a rede está conectado."),
        _ if e.raw_os_error() == Some(112) => "Não há espaço no disco para salvar.".into(),
        _ if e.raw_os_error() == Some(32) => "O arquivo está aberto em outro programa. Feche e tente de novo.".into(),
        _ => "O PDF não pôde ser gravado.".into(),
    };
    super::erro::com_detalhes(&frase, &e.to_string())
}

/// `nome`.pdf em `pasta` (criada se faltar). Se o anterior estiver aberto no leitor de PDF
/// e não puder ser sobrescrito, usa um nome com a hora ao lado (PdfComum.Caminho).
pub fn caminho_livre(pasta: &Path, nome: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(pasta).map_err(|e| erro_gravar(&pasta.join(nome), &e))?;
    let caminho = pasta.join(format!("{nome}.pdf"));
    let em_uso = caminho.exists() && std::fs::OpenOptions::new().write(true).open(&caminho).is_err();
    Ok(if em_uso { pasta.join(format!("{nome} ({}).pdf", chrono::Local::now().format("%H-%M-%S"))) } else { caminho })
}

pub struct Coluna {
    pub titulo: String,
    /// Em pontos. A soma deve caber na página menos as margens.
    pub largura: f32,
    pub alinhar: Alinhar,
}

const MARGEM: f32 = 24.0;
const ALTURA_LINHA: f32 = 14.0;

/// Tabela simples: título e subtítulo no topo de cada página, cabeçalho cinza, linhas com
/// grade pontilhada e "Página N de M" no rodapé. Devolve o PDF e o `y` logo abaixo da última
/// linha, para quem quiser acrescentar um total (ex.: SOMA) antes de salvar.
pub fn tabela(
    titulo: &str,
    subtitulo: &str,
    orientacao: Orientacao,
    colunas: &[Coluna],
    linhas: &[Vec<String>],
) -> Result<(Pdf, f32), String> {
    let mut pdf = Pdf::novo(titulo, orientacao)?;
    let topo_tabela = MARGEM + 40.0;
    let por_pagina = (((pdf.altura - MARGEM - 16.0 - topo_tabela) / ALTURA_LINHA) as usize - 1).max(1);
    let total = linhas.len().div_ceil(por_pagina).max(1);
    let largura: f32 = colunas.iter().map(|c| c.largura).sum();
    let mut y = 0.0;
    for (n, bloco) in linhas.chunks(por_pagina).chain(linhas.is_empty().then_some(&[][..])).enumerate() {
        if n > 0 {
            pdf.nova_pagina();
        }
        pdf.texto(titulo, MARGEM, MARGEM, 14.0, Estilo::Negrito);
        pdf.texto(subtitulo, MARGEM, MARGEM + 20.0, 9.0, Estilo::Normal);
        pdf.retangulo(MARGEM, topo_tabela, largura, ALTURA_LINHA, 0.85);
        let mut x = MARGEM;
        for c in colunas {
            pdf.texto_em(&c.titulo, x + 2.0, topo_tabela + 3.0, c.largura - 4.0, 7.5, Estilo::Negrito, c.alinhar);
            x += c.largura;
        }
        y = topo_tabela + ALTURA_LINHA;
        for linha in bloco {
            let mut x = MARGEM;
            for (c, valor) in colunas.iter().zip(linha) {
                pdf.texto_em(valor, x + 2.0, y + 3.0, c.largura - 4.0, 7.5, Estilo::Normal, c.alinhar);
                x += c.largura;
            }
            y += ALTURA_LINHA;
            pdf.linha(MARGEM, y, MARGEM + largura, y, 0.4, true);
        }
        pdf.texto_em(&format!("Página {} de {total}", n + 1), MARGEM, pdf.altura - MARGEM - 8.0, pdf.largura - 2.0 * MARGEM, 7.0, Estilo::Italico, Alinhar::Direita);
    }
    Ok((pdf, y))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gera_tabela_em_paisagem_com_varias_paginas() {
        let pasta = std::env::temp_dir().join(format!("ld7-teste-pdf-{}", std::process::id()));
        let caminho = caminho_livre(&pasta, "Tabela de teste").unwrap();
        let colunas = vec![
            Coluna { titulo: "Nº".into(), largura: 30.0, alinhar: Alinhar::Centro },
            Coluna { titulo: "Cliente".into(), largura: 120.0, alinhar: Alinhar::Esquerda },
            Coluna { titulo: "Valor".into(), largura: 80.0, alinhar: Alinhar::Direita },
        ];
        let linhas: Vec<Vec<String>> = (1..=60)
            .map(|i| vec![i.to_string(), format!("Cliente com um nome bem comprido demais número {i}"), "1.325,41".into()])
            .collect();
        let (pdf, y) = tabela("Tabela de teste", "Ordem: vencimento", Orientacao::Paisagem, &colunas, &linhas).unwrap();
        assert!(pdf.largura > pdf.altura);
        assert!(pdf.pagina() >= 2);
        assert!(y > 0.0);
        assert!(pdf.medir("Cliente", 10.0, Estilo::Normal) > pdf.medir("Nº", 10.0, Estilo::Normal));
        pdf.salvar(&caminho).unwrap();

        let paginas = super::super::pdf_texto::paginas(&caminho).unwrap();
        assert_eq!(paginas.len(), 2);
        assert!(paginas[0].contains("Página 1 de 2"), "{}", paginas[0]);
        assert!(paginas[0].contains('…'));
        assert!(std::fs::metadata(&caminho).unwrap().len() < 400_000, "fonte inteira embutida?");
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
