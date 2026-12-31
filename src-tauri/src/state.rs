use std::sync::Arc;

use crate::db::DbPool;
use crate::process::ProcessManager;

/// 全局共享状态。只存连接池与进程管理器句柄，不缓存显存等易变数据。
#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub manager: Arc<ProcessManager>,
}
