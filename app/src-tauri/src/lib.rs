use tauri_plugin_window_state::StateFlags;

// Utilitários prontos para os módulos: nem todos têm uso enquanto os módulos são construídos.
#[allow(dead_code)]
mod comum;
mod db;
mod inicio;
mod lixeira;
mod modulos;
mod sistema;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // Lembra tamanho e posição da janela (ESPECIFICACAO-UX.md, 3.1). Só isso: guardar
        // "decorations" traria de volta a barra do Windows salva antes da barra própria.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            db::abrir_programa,
            db::caminho_dados,
            inicio::pendencias_inicio,
            inicio::pular_passo,
            inicio::retomar_para_comecar,
            inicio::dispensar_dados_trazidos,
            lixeira::lixeira_listar,
            lixeira::lixeira_excluir,
            lixeira::lixeira_restaurar,
            lixeira::lixeira_excluir_agora,
            lixeira::lixeira_esvaziar,
            lixeira::lixeira_abrir_copias,
            sistema::config_ler,
            sistema::config_salvar,
            sistema::pasta_existe,
            sistema::abrir_caminho,
            sistema::mostrar_na_pasta,
            sistema::abrir_url,
            sistema::registrar_erro,
            sistema::caminho_registro,
            modulos::enviar_notas::enviar_notas,
            modulos::boletos::boletos,
            modulos::clientes::clientes,
            modulos::despesas::despesas,
            modulos::notas_compra::notas_compra,
            modulos::comissoes::comissoes,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o LD7 Multitool");
}
