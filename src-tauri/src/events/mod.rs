//! Tauri 事件名与载荷定义；命令名、事件名与 REQUIREMENTS §7 保持一致，不得随意改名。

use serde::Serialize;

use crate::db::ServiceState;

pub const SERVICE_STATE: &str = "service://state";
pub const SERVICE_LOG: &str = "service://log";
pub const GPU_UPDATED: &str = "gpu://updated";
pub const MODELS_CHANGED: &str = "models://changed";

#[derive(Debug, Clone, Serialize)]
pub struct ServiceStatePayload {
    pub service_id: i64,
    pub state: ServiceState,
    pub port: Option<u16>,
    pub pid: Option<u32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceLogPayload {
    pub service_id: i64,
    pub lines: Vec<String>,
}
