//! Texto de um PDF, página por página (crate pdf-extract), para ler boletos e notas.

use std::path::Path;

/// Uma String por página, na ordem do arquivo.
pub fn paginas(caminho: &Path) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(caminho).map_err(|e| {
        super::erro::com_detalhes(&format!("Não consegui abrir o arquivo \"{}\".", nome(caminho)), &e.to_string())
    })?;
    paginas_de(&bytes).map_err(|d| super::erro::com_detalhes(&format!("O PDF \"{}\" não pôde ser lido.", nome(caminho)), &d))
}

/// Como `paginas`, a partir dos bytes (anexo de e-mail, por exemplo). Erro = texto técnico.
pub fn paginas_de(bytes: &[u8]) -> Result<Vec<String>, String> {
    // pdf-extract entra em pânico com alguns PDFs malformados; um PDF ruim não pode derrubar o programa.
    std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .map_err(|_| "o leitor de PDF parou ao ler este arquivo".to_string())?
        .map_err(|e| e.to_string())
}

fn nome(caminho: &Path) -> String {
    caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::comum::pdf::{Alinhar, Estilo, Orientacao, Pdf};

    #[test]
    fn le_o_texto_de_cada_pagina_de_um_pdf_gerado() {
        let pasta = std::env::temp_dir().join(format!("ld7-teste-pdf-texto-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let caminho = pasta.join("duas paginas.pdf");
        let mut pdf = Pdf::novo("Teste", Orientacao::Retrato).unwrap();
        pdf.texto("Primeira página: São José", 40.0, 40.0, 12.0, Estilo::Normal);
        pdf.nova_pagina();
        pdf.texto_em("75691.12345 01234.567890 12345.678901 2 16600000132541", 40.0, 40.0, 500.0, 10.0, Estilo::Negrito, Alinhar::Esquerda);
        pdf.salvar(&caminho).unwrap();

        let p = paginas(&caminho).unwrap();
        assert_eq!(p.len(), 2);
        assert!(p[0].contains("Primeira página: São José"), "{:?}", p[0]);
        let lida = crate::comum::febraban::ler(&p[1]).expect("linha digitável");
        assert_eq!(lida.linha.len(), 47);

        assert!(paginas_de(b"isto nao e um pdf").is_err());
        assert!(paginas(&pasta.join("não existe.pdf")).unwrap_err().starts_with("Não consegui abrir"));
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
