//! Cliente HTTP para CEP, CNPJ e sites de contas. Sempre com User-Agent (CDNs e portais recusam
//! requisição sem ele, ServicoCnpj.cs/ColetorHttp.cs), tempo limite e cookies (login em portal).

use std::time::Duration;

pub const AGENTE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) LD7Multitool/1.0";

/// Um cliente por tarefa (os cookies ficam nele). ServicoCep usa 10 s; ServicoCnpj, 25 s.
pub fn cliente(segundos: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(AGENTE)
        .timeout(Duration::from_secs(segundos))
        .cookie_store(true)
        .build()
        .map_err(|e| super::erro::com_detalhes("O programa não conseguiu preparar a consulta.", &e.to_string()))
}

/// GET que devolve o corpo em texto; status de erro vira frase (spec 5.1).
pub async fn texto(cliente: &reqwest::Client, url: &str) -> Result<String, String> {
    let r = cliente.get(url).send().await.map_err(|e| traduzir(&e))?;
    let r = r.error_for_status().map_err(|e| traduzir(&e))?;
    r.text().await.map_err(|e| traduzir(&e))
}

/// Frases da tabela 5.1 para falhas de rede, com o texto técnico em 'Ver detalhes'.
pub fn traduzir(e: &reqwest::Error) -> String {
    let frase = if e.is_timeout() {
        "Demorou demais e foi interrompido."
    } else if e.status().is_some_and(|s| s.as_u16() == 429) {
        "O serviço está ocupado. Tente de novo em 1 minuto."
    } else if e.status().is_some_and(|s| s.as_u16() == 404) {
        "Nada foi encontrado para esta consulta."
    } else if e.status().is_some() {
        "O serviço respondeu com um problema. Tente de novo mais tarde."
    } else {
        "Sem conexão com a internet, ou o servidor não respondeu. Confira a internet e tente de novo."
    };
    super::erro::com_detalhes(frase, &e.to_string())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Servidor local que responde uma vez com `resposta` (ou não responde, se vazia).
    fn local(resposta: &'static str) -> String {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", ouvinte.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = ouvinte.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap();
            assert!(String::from_utf8_lossy(&buf[..n]).contains("LD7Multitool/1.0"), "sem User-Agent");
            if resposta.is_empty() {
                std::thread::sleep(Duration::from_secs(3));
            } else {
                s.write_all(resposta.as_bytes()).unwrap();
            }
        });
        url
    }

    #[test]
    fn respostas_viram_frases() {
        tauri::async_runtime::block_on(async {
            let c = cliente(1).unwrap();
            let ok = local("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            assert_eq!(texto(&c, &ok).await.unwrap(), "ok");
            let ocupado = local("HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            assert!(texto(&c, &ocupado).await.unwrap_err().starts_with("O serviço está ocupado"));
            let parado = local("");
            assert!(texto(&c, &parado).await.unwrap_err().starts_with("Demorou demais"));
        });
    }
}
