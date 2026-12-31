use tauri::State;

use crate::db::{self, Settings};
use crate::process::manager::resolve_llama_server_binary;
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    db::get_settings(&state.pool).await
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<Settings, String> {
    db::update_settings(&state.pool, &settings).await?;
    Ok(settings)
}

/// 按已保存设置检查 llama-server.exe：指定目录优先，否则查 PATH。
#[tauri::command]
pub async fn check_llama_server(state: State<'_, AppState>) -> Result<String, String> {
    let settings = db::get_settings(&state.pool).await?;
    let path = resolve_llama_server_binary(
        &settings.llama_server_dir,
        std::env::var_os("PATH").as_deref(),
    )?;
    Ok(path.to_string_lossy().to_string())
}
