use tauri::State;

use crate::db::configs::{self, ConfigRecord, SaveConfigInput};
use crate::state::AppState;

#[tauri::command]
pub async fn list_configs(
    state: State<'_, AppState>,
    model_id: i64,
) -> Result<Vec<ConfigRecord>, String> {
    configs::list_configs(&state.pool, model_id).await
}

#[tauri::command]
pub async fn save_config(
    state: State<'_, AppState>,
    config: SaveConfigInput,
) -> Result<i64, String> {
    configs::save_config(&state.pool, &config).await
}

#[tauri::command]
pub async fn delete_config(state: State<'_, AppState>, config_id: i64) -> Result<(), String> {
    configs::delete_config(&state.pool, config_id).await
}

#[tauri::command]
pub async fn clone_config(
    state: State<'_, AppState>,
    config_id: i64,
    new_name: String,
) -> Result<i64, String> {
    configs::clone_config(&state.pool, config_id, &new_name).await
}
