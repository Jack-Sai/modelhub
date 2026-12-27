use crate::gpu::{self, SystemInfo};

#[tauri::command]
pub async fn get_system_info() -> SystemInfo {
    gpu::collect_system_info()
}
