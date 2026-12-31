use tauri::State;

use crate::db::ServiceSnapshot;
use crate::process::StartOutcome;
use crate::state::AppState;

#[tauri::command]
pub async fn start_service(
    state: State<'_, AppState>,
    model_id: i64,
    config_id: Option<i64>,
    accept_risk: bool,
) -> Result<StartOutcome, String> {
    let manager = state.manager.clone();
    manager.start_service(model_id, config_id, accept_risk).await
}

#[tauri::command]
pub async fn stop_service(state: State<'_, AppState>, service_id: i64) -> Result<(), String> {
    let manager = state.manager.clone();
    manager.stop_service(service_id).await
}

#[tauri::command]
pub async fn restart_service(
    state: State<'_, AppState>,
    service_id: i64,
    accept_risk: Option<bool>,
) -> Result<StartOutcome, String> {
    let manager = state.manager.clone();
    manager.restart_service(service_id, accept_risk).await
}

#[tauri::command]
pub async fn get_service(
    state: State<'_, AppState>,
    service_id: Option<i64>,
) -> Result<Option<ServiceSnapshot>, String> {
    let manager = state.manager.clone();
    manager.get_service(service_id).await
}

#[tauri::command]
pub async fn read_log_tail(
    state: State<'_, AppState>,
    service_id: i64,
    lines: u32,
) -> Result<Vec<String>, String> {
    let manager = state.manager.clone();
    manager.read_log_tail(service_id, lines).await
}
