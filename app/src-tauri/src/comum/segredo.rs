//! Senhas guardadas no banco com a DPAPI do Windows, escopo do usuário atual (P13, 5.17).
//! Dois formatos convivem e NÃO se misturam (o programa antigo lê os dois):
//! - Core/Segredo.cs: "dpapi:" + base64 (senhas dos itens de despesa e do e-mail das contas);
//!   sem o prefixo é texto antigo, devolvido como está;
//! - AutoEmail/ConfigSmtp.cs: base64 sem prefixo (só `smtp_senha`).
//!
//! Mesma chamada do .NET (`ProtectedData`, CurrentUser, sem entropia): o que um grava o outro lê.
//! Senha que não abre (banco copiado de outro computador) volta vazia com `ilegivel = true`,
//! nunca como erro. Falha ao cifrar é erro: nunca se grava senha em texto puro.

use base64::{Engine, engine::general_purpose::STANDARD};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
};

const PREFIXO: &str = "dpapi:";

#[derive(Debug, PartialEq, Eq, Default)]
pub struct Senha {
    pub texto: String,
    /// Havia senha guardada, mas ela não abre neste computador/usuário: pedir de novo.
    pub ilegivel: bool,
}

/// Formato Core/Segredo.cs. Vazio continua vazio.
pub fn proteger(texto: &str) -> Result<String, String> {
    if texto.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{PREFIXO}{}", STANDARD.encode(cifrar(texto.as_bytes())?)))
}

/// Formato Core/Segredo.cs.
pub fn revelar(guardado: &str) -> Senha {
    match guardado.strip_prefix(PREFIXO) {
        _ if guardado.is_empty() => Senha::default(),
        None => Senha { texto: guardado.to_string(), ilegivel: false },
        Some(b64) => abrir_base64(b64),
    }
}

/// Formato de `smtp_senha` (AutoEmail/ConfigSmtp.cs).
pub fn proteger_smtp(texto: &str) -> Result<String, String> {
    if texto.is_empty() {
        return Ok(String::new());
    }
    Ok(STANDARD.encode(cifrar(texto.as_bytes())?))
}

/// Formato de `smtp_senha` (AutoEmail/ConfigSmtp.cs).
pub fn revelar_smtp(guardado: &str) -> Senha {
    if guardado.is_empty() { Senha::default() } else { abrir_base64(guardado) }
}

fn abrir_base64(b64: &str) -> Senha {
    STANDARD
        .decode(b64.trim())
        .ok()
        .and_then(|c| decifrar(&c).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .map(|texto| Senha { texto, ilegivel: false })
        .unwrap_or(Senha { texto: String::new(), ilegivel: true })
}

fn cifrar(dados: &[u8]) -> Result<Vec<u8>, String> {
    chamar(dados, true).map_err(|e| format!("A senha não pôde ser guardada neste computador.{}{e}", super::erro::SEPARADOR))
}

fn decifrar(dados: &[u8]) -> Result<Vec<u8>, String> {
    chamar(dados, false)
}

fn chamar(dados: &[u8], proteger: bool) -> Result<Vec<u8>, String> {
    let entrada = CRYPT_INTEGER_BLOB { cbData: dados.len() as u32, pbData: dados.as_ptr() as *mut u8 };
    // O .NET passa um blob de entropia vazio (não um ponteiro nulo); repetimos para ficar idêntico.
    let entropia = CRYPT_INTEGER_BLOB::default();
    let mut saida = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if proteger {
            CryptProtectData(&entrada, None, Some(&entropia), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut saida)
        } else {
            CryptUnprotectData(&entrada, None, Some(&entropia), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut saida)
        }
        .map_err(|e| e.to_string())?;
        let bytes = std::slice::from_raw_parts(saida.pbData, saida.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(saida.pbData as _)));
        Ok(bytes)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta_nos_dois_formatos() {
        let g = proteger("s3nh@ Ç").unwrap();
        assert!(g.starts_with("dpapi:"));
        assert_eq!(revelar(&g), Senha { texto: "s3nh@ Ç".into(), ilegivel: false });

        let s = proteger_smtp("outra").unwrap();
        assert!(!s.starts_with("dpapi:"));
        assert_eq!(revelar_smtp(&s).texto, "outra");

        assert_eq!(proteger("").unwrap(), "");
        assert_eq!(revelar(""), Senha::default());
        assert_eq!(revelar_smtp(""), Senha::default());
    }

    #[test]
    fn texto_antigo_e_ilegivel() {
        // Sem prefixo, Core/Segredo.cs devolve o texto como está (gravado antes da proteção).
        assert_eq!(revelar("antiga").texto, "antiga");
        // Cifrado por outro usuário/computador (aqui: bytes que a DPAPI não reconhece).
        let alheio = format!("dpapi:{}", STANDARD.encode([1u8, 2, 3, 4, 5, 6, 7, 8]));
        assert_eq!(revelar(&alheio), Senha { texto: String::new(), ilegivel: true });
        assert!(revelar("dpapi:%%%").ilegivel);
        assert!(revelar_smtp("não é base64").ilegivel);
    }
}
