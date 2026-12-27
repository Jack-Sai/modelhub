use crate::db::DbPool;

/// 全局共享状态。只存连接池等基础设施，不用它缓存实时显存等易变数据。
#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
}
