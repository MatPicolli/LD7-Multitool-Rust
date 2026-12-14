//! Comandos do programa que todas as telas usam: ajustes (tabela `configuracoes`), abrir
//! arquivo/pasta/site, registro de erros e área de transferência temporária.

use std::{collections::HashMap, path::Path, time::Duration};

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::{
    comum::{config, erro::com_detalhes},
    db,
};

/// Lê várias chaves de uma vez (ausente = "").
#[tauri::command]
pub async fn config_ler(chaves: Vec<String>) -> Result<HashMap<String, String>, String> {
    db::no_banco(move |con| Ok(chaves.into_iter().map(|c| { let v = config::obter(con, &c); (c, v) }).collect())).await
}

/// Grava um ajuste (gravação automática por campo, spec 3.4). Senhas não passam por aqui:
/// elas vão cifradas pelo despachante do módulo (comum::segredo).
#[tauri::command]
pub async fn config_salvar(chave: String, valor: String) -> Result<(), String> {
    if chave.contains("senha") {
        return Err("Senha não se grava por aqui: use o despachante do módulo, que guarda cifrada.".into());
    }
    db::no_banco(move |con| config::definir(con, &chave, &valor)).await
}

#[tauri::command]
pub fn pasta_existe(caminho: String) -> bool {
    Path::new(&caminho).is_dir()
}

fn nome(caminho: &str) -> String {
    Path::new(caminho).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| caminho.to_string())
}

/// Abre arquivo ou pasta com o programa padrão do Windows.
#[tauri::command]
pub fn abrir_caminho(caminho: String) -> Result<(), String> {
    if !Path::new(&caminho).exists() {
        return Err(format!("\"{}\" não foi encontrado. Ele pode ter sido movido ou apagado.", nome(&caminho)));
    }
    tauri_plugin_opener::open_path(&caminho, None::<&str>).map_err(|e| {
        com_detalhes(&format!("\"{}\" não pôde ser aberto: não há programa para abri-lo neste computador.", nome(&caminho)), &e.to_string())
    })
}

/// Abre o Explorer na pasta, com o arquivo selecionado ('Abrir pasta').
#[tauri::command]
pub fn mostrar_na_pasta(caminho: String) -> Result<(), String> {
    if !Path::new(&caminho).exists() {
        return Err(format!("A pasta de \"{}\" não está acessível agora. Confira se o disco ou a rede está conectado.", nome(&caminho)));
    }
    tauri_plugin_opener::reveal_item_in_dir(&caminho).map_err(|e| com_detalhes("A pasta não pôde ser aberta.", &e.to_string()))
}

#[tauri::command]
pub fn abrir_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://") || url.starts_with("mailto:")) {
        return Err(format!("\"{url}\" não é um endereço de site."));
    }
    tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| com_detalhes("O site não pôde ser aberto.", &e.to_string()))
}

/// A tela registra aqui o erro que mostrou (ErrorBoundary, falhas inesperadas).
#[tauri::command]
pub fn registrar_erro(texto: String) {
    crate::comum::erro::registrar(&texto);
}

/// Caminho do registro de erros (para 'Abrir registro' em Ajustes), se ele existir.
#[tauri::command]
pub fn caminho_registro() -> Option<String> {
    let c = db::pasta_dados().join("registro-erros.txt");
    c.exists().then(|| c.display().to_string())
}

/// Copia para a área de transferência e apaga depois de `segundos`, se ninguém copiou outra
/// coisa nesse meio-tempo (senha copiada, spec 5.17 e Q-D5: 30 s). Use do despachante do
/// módulo: a senha decifrada não precisa ir até a tela.
#[allow(dead_code)] // para os despachantes dos módulos (Copiar senha)
pub fn copiar_por_um_tempo(app: &AppHandle, texto: String, segundos: u64) -> Result<(), String> {
    app.clipboard()
        .write_text(texto.as_str())
        .map_err(|e| com_detalhes("Não deu para copiar agora. Tente de novo em alguns segundos.", &e.to_string()))?;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(segundos));
        if app.clipboard().read_text().is_ok_and(|t| t == texto) {
            let _ = app.clipboard().clear();
        }
    });
    Ok(())
}
