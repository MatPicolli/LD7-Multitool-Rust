//! Miniaturas e foto ampliada. Regra 9: a imagem é lida inteira para a memória e o arquivo é solto
//! na hora (o C# travava o arquivo com Image.FromFile e impedia guardar a nota).

use std::io::Cursor;
use std::path::Path;

use base64::Engine;
use image::{DynamicImage, ImageDecoder, ImageReader};

/// Lado máximo da miniatura em pixels (duas vezes o quadrado da tela, para telas de alta densidade).
const LADO: u32 = 240;

const COM_DEFEITO: &str = "Com defeito: esta foto não abre.";

pub fn ler(caminho: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(caminho).map_err(|e| {
        crate::comum::erro::com_detalhes("Não conseguimos mostrar esta foto. Ela pode estar danificada ou ter sido movida.", &e.to_string())
    })
}

fn data_url(bytes: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// A foto com a orientação do celular aplicada (EXIF), como o WebView a mostra, cabendo em `lado` × `lado`.
pub fn decodificar(bytes: &[u8], lado: u32) -> image::ImageResult<DynamicImage> {
    let mut dec = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let orientacao = dec.orientation()?;
    let mut img = DynamicImage::from_decoder(dec)?;
    if img.width() > lado || img.height() > lado {
        img = img.thumbnail(lado, lado);
    }
    img.apply_orientation(orientacao);
    Ok(img)
}

/// Miniatura JPEG com a orientação do celular aplicada (EXIF), como data URL.
pub fn miniatura(caminho: &Path) -> Result<String, String> {
    let img = decodificar(&ler(caminho)?, LADO).map_err(|e| format!("{COM_DEFEITO}\n---\n{e}"))?;
    let mut saida = Vec::new();
    img.to_rgb8().write_to(&mut Cursor::new(&mut saida), image::ImageFormat::Jpeg).map_err(|e| format!("{COM_DEFEITO}\n---\n{e}"))?;
    Ok(data_url(&saida))
}

/// A foto inteira como data URL. O WebView aplica a orientação EXIF sozinho na exibição.
pub fn inteira(caminho: &Path) -> Result<String, String> {
    Ok(data_url(&ler(caminho)?))
}

/// Só o cabeçalho: barato o bastante para o Início contar fotos que não abrem.
pub fn abre(caminho: &Path) -> bool {
    ImageReader::open(caminho).and_then(|r| r.with_guessed_format()).is_ok_and(|r| r.into_dimensions().is_ok())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn regra_9_miniatura_solta_o_arquivo_e_foto_ruim_e_defeito() {
        let pasta = std::env::temp_dir().join(format!("ld7-notas-img-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let boa = pasta.join("boa.jpg");
        image::RgbImage::from_pixel(600, 300, image::Rgb([200, 30, 30])).save(&boa).unwrap();
        let ruim = pasta.join("ruim.jpg");
        std::fs::write(&ruim, b"isto nao e jpeg").unwrap();

        let m = miniatura(&boa).unwrap();
        assert!(m.starts_with("data:image/jpeg;base64,"));
        let bytes = base64::engine::general_purpose::STANDARD.decode(&m[23..]).unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (240, 120));
        assert!(inteira(&boa).unwrap().len() > 30);
        // O arquivo não ficou preso: dá para mover logo depois.
        std::fs::rename(&boa, pasta.join("movida.jpg")).unwrap();

        assert!(miniatura(&ruim).unwrap_err().starts_with(COM_DEFEITO));
        assert!(!abre(&ruim));
        assert!(abre(&pasta.join("movida.jpg")));
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
