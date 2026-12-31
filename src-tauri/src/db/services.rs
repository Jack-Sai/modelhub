use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use super::configs::{self, ConfigParams};
use super::models;
use super::DbPool;
use super::DbResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceState {
    Starting,
    Running,
    Stopping,
    Error,
    Stopped,
}

impl ServiceState {
    pub fn as_str(self) -> &'static str {
        match self {
            ServiceState::Starting => "starting",
            ServiceState::Running => "running",
            ServiceState::Stopping => "stopping",
            ServiceState::Error => "error",
            ServiceState::Stopped => "stopped",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "starting" => Some(ServiceState::Starting),
            "running" => Some(ServiceState::Running),
            "stopping" => Some(ServiceState::Stopping),
            "error" => Some(ServiceState::Error),
            "stopped" => Some(ServiceState::Stopped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct ServiceRow {
    pub id: i64,
    pub model_id: i64,
    pub config_id: Option<i64>,
    pub port: Option<i64>,
    pub pid: Option<i64>,
    pub state: String,
    pub log_path: Option<String>,
    pub started_at: Option<i64>,
    pub stopped_at: Option<i64>,
}

/// 服务面板需要的配置摘要（启动时的 host 与常用参数）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigSummary {
    pub config_name: Option<String>,
    pub host: String,
    pub ctx_size: u32,
    pub n_gpu_layers: u32,
    pub flash_attn: String,
    pub cache_type_k: String,
    pub cache_type_v: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSnapshot {
    pub id: i64,
    pub model_id: i64,
    pub config_id: Option<i64>,
    pub port: Option<u16>,
    pub pid: Option<u32>,
    pub state: ServiceState,
    pub log_path: Option<String>,
    pub started_at: Option<i64>,
    pub stopped_at: Option<i64>,
    pub error: Option<String>,
    pub model_name: Option<String>,
    pub config: Option<ServiceConfigSummary>,
}

pub async fn insert_starting(
    pool: &DbPool,
    model_id: i64,
    config_id: Option<i64>,
    started_at: i64,
) -> DbResult<i64> {
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO services (model_id, config_id, port, pid, state, log_path, started_at) \
         VALUES (?, ?, NULL, NULL, 'starting', NULL, ?) RETURNING id",
    )
    .bind(model_id)
    .bind(config_id)
    .bind(started_at)
    .fetch_one(pool)
    .await
    .map_err(|e| format!("创建服务记录失败：{e}"))?;
    Ok(id)
}

pub async fn set_log_path(pool: &DbPool, service_id: i64, log_path: &str) -> DbResult<()> {
    sqlx::query("UPDATE services SET log_path = ? WHERE id = ?")
        .bind(log_path)
        .bind(service_id)
        .execute(pool)
        .await
        .map_err(|e| format!("写入日志路径失败：{e}"))?;
    Ok(())
}

pub async fn mark_starting(
    pool: &DbPool,
    service_id: i64,
    port: u16,
    pid: u32,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE services SET state = 'starting', port = ?, pid = ?, stopped_at = NULL WHERE id = ?",
    )
    .bind(i64::from(port))
    .bind(i64::from(pid))
    .bind(service_id)
    .execute(pool)
    .await
    .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

/// 手动重启复用同一服务记录时重置 started_at。
pub async fn mark_restarted(
    pool: &DbPool,
    service_id: i64,
    port: u16,
    pid: u32,
    started_at: i64,
) -> DbResult<()> {
    sqlx::query(
        "UPDATE services SET state = 'starting', port = ?, pid = ?, started_at = ?, stopped_at = NULL \
         WHERE id = ?",
    )
    .bind(i64::from(port))
    .bind(i64::from(pid))
    .bind(started_at)
    .bind(service_id)
    .execute(pool)
    .await
    .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

pub async fn mark_running(pool: &DbPool, service_id: i64, pid: u32) -> DbResult<()> {
    sqlx::query("UPDATE services SET state = 'running', pid = ?, stopped_at = NULL WHERE id = ?")
        .bind(i64::from(pid))
        .bind(service_id)
        .execute(pool)
        .await
        .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

pub async fn mark_stopping(pool: &DbPool, service_id: i64) -> DbResult<()> {
    sqlx::query("UPDATE services SET state = 'stopping' WHERE id = ?")
        .bind(service_id)
        .execute(pool)
        .await
        .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

pub async fn mark_error(pool: &DbPool, service_id: i64, stopped_at: i64) -> DbResult<()> {
    sqlx::query("UPDATE services SET state = 'error', stopped_at = ? WHERE id = ?")
        .bind(stopped_at)
        .bind(service_id)
        .execute(pool)
        .await
        .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

pub async fn mark_stopped(pool: &DbPool, service_id: i64, stopped_at: i64) -> DbResult<()> {
    sqlx::query("UPDATE services SET state = 'stopped', stopped_at = ? WHERE id = ?")
        .bind(stopped_at)
        .bind(service_id)
        .execute(pool)
        .await
        .map_err(|e| format!("更新服务状态失败：{e}"))?;
    Ok(())
}

pub async fn get_service_row(pool: &DbPool, service_id: i64) -> DbResult<Option<ServiceRow>> {
    sqlx::query_as::<_, ServiceRow>("SELECT * FROM services WHERE id = ?")
        .bind(service_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("读取服务记录失败：{e}"))
}

/// 当前或最近一次服务记录。
pub async fn get_latest_service_row(pool: &DbPool) -> DbResult<Option<ServiceRow>> {
    sqlx::query_as::<_, ServiceRow>("SELECT * FROM services ORDER BY id DESC LIMIT 1")
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("读取服务记录失败：{e}"))
}

/// 应用启动时清理上次异常退出遗留的非终态记录；不杀死任何进程（进程属于上次会话）。
pub async fn reconcile_stale_services(pool: &DbPool, now: i64) -> DbResult<u64> {
    let result = sqlx::query(
        "UPDATE services SET state = 'stopped', stopped_at = ? \
         WHERE state IN ('starting', 'running', 'stopping')",
    )
    .bind(now)
    .execute(pool)
    .await
    .map_err(|e| format!("清理遗留服务记录失败：{e}"))?;
    Ok(result.rows_affected())
}

pub async fn update_model_last_used(pool: &DbPool, model_id: i64, ts: i64) -> DbResult<()> {
    sqlx::query("UPDATE models SET last_used_at = ? WHERE id = ?")
        .bind(ts)
        .bind(model_id)
        .execute(pool)
        .await
        .map_err(|e| format!("更新模型使用时间失败：{e}"))?;
    Ok(())
}

/// 把服务记录补全为前端可直接展示的快照（附模型名与配置摘要）。
pub async fn build_snapshot(
    pool: &DbPool,
    row: ServiceRow,
    error: Option<String>,
) -> DbResult<ServiceSnapshot> {
    let state = ServiceState::parse(&row.state).unwrap_or(ServiceState::Error);
    let model = models::get_model(pool, row.model_id).await.ok();

    let (model_name, config_summary) = if let Some(model) = &model {
        let record = match row.config_id {
            Some(config_id) => configs::get_config_record(pool, config_id).await.ok().flatten(),
            None => None,
        };
        let (config_name, params) = match record {
            Some(record) => (Some(record.name), record.params),
            None => (None, ConfigParams::default_for_model(model)),
        };
        (
            Some(model.name.clone()),
            Some(ServiceConfigSummary {
                config_name,
                host: params.host,
                ctx_size: params.ctx_size,
                n_gpu_layers: params.n_gpu_layers,
                flash_attn: params.flash_attn.as_str().to_string(),
                cache_type_k: params.cache_type_k,
                cache_type_v: params.cache_type_v,
            }),
        )
    } else {
        (None, None)
    };

    Ok(ServiceSnapshot {
        id: row.id,
        model_id: row.model_id,
        config_id: row.config_id,
        port: row.port.and_then(|value| u16::try_from(value).ok()),
        pid: row.pid.and_then(|value| u32::try_from(value).ok()),
        state,
        log_path: row.log_path,
        started_at: row.started_at,
        stopped_at: row.stopped_at,
        error,
        model_name,
        config: config_summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::configs::{save_config, SaveConfigInput};
    use crate::db::models::upsert_model;
    use crate::db::tests::memory_pool;
    use crate::gguf::DiscoveredModel;

    async fn seed_model(pool: &DbPool) -> i64 {
        let model = upsert_model(
            pool,
            &DiscoveredModel {
                name: "Alpha-7B".into(),
                file_path: r"C:\models\alpha.gguf".into(),
                file_size_bytes: 4_000_000_000,
                quant_type: Some("Q4_K_M".into()),
                param_size_b: Some(7.0),
                param_size_estimated: false,
                context_length: Some(32768),
                architecture: Some("llama".into()),
                block_count: Some(32),
                embedding_length: Some(4096),
                estimated_vram_bytes: 5_000_000_000,
            },
        )
        .await
        .unwrap();
        model.id
    }

    #[tokio::test]
    async fn snapshot_includes_model_name_and_config_summary_or_defaults() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool).await;

        // 无配置时回退 GGUF 默认参数。
        let service_id = insert_starting(&pool, model_id, None, 1000).await.unwrap();
        set_log_path(&pool, service_id, r"C:\logs\1.log").await.unwrap();
        mark_starting(&pool, service_id, 9931, 4321).await.unwrap();
        let row = get_service_row(&pool, service_id).await.unwrap().unwrap();
        let snapshot = build_snapshot(&pool, row, None).await.unwrap();
        assert_eq!(snapshot.state, ServiceState::Starting);
        assert_eq!(snapshot.model_name.as_deref(), Some("Alpha-7B"));
        assert_eq!(snapshot.port, Some(9931));
        assert_eq!(snapshot.pid, Some(4321));
        assert_eq!(snapshot.started_at, Some(1000));
        assert_eq!(snapshot.log_path.as_deref(), Some(r"C:\logs\1.log"));
        let summary = snapshot.config.unwrap();
        assert_eq!(summary.config_name, None);
        assert_eq!(summary.host, "127.0.0.1");
        assert_eq!(summary.ctx_size, 32768);
        assert_eq!(summary.n_gpu_layers, 32);
        assert_eq!(summary.flash_attn, "on");
        assert_eq!(summary.cache_type_k, "f16");

        // 有配置时用配置摘要。
        let mut params = ConfigParams::default_for_model(&crate::db::models::get_model(&pool, model_id).await.unwrap());
        params.ctx_size = 8192;
        let config_id = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id,
                name: "低显存".into(),
                is_default: true,
                params: Some(params),
            },
        )
        .await
        .unwrap();
        let service2 = insert_starting(&pool, model_id, Some(config_id), 2000).await.unwrap();
        let row2 = get_service_row(&pool, service2).await.unwrap().unwrap();
        let snapshot2 = build_snapshot(&pool, row2, Some("boom".into())).await.unwrap();
        let summary2 = snapshot2.config.unwrap();
        assert_eq!(summary2.config_name.as_deref(), Some("低显存"));
        assert_eq!(summary2.ctx_size, 8192);
        assert_eq!(snapshot2.error.as_deref(), Some("boom"));
    }

    #[tokio::test]
    async fn state_transitions_and_latest_record_and_reconcile() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool).await;
        let id = insert_starting(&pool, model_id, None, 100).await.unwrap();
        mark_starting(&pool, id, 9931, 77).await.unwrap();
        assert_eq!(
            ServiceState::parse(&get_service_row(&pool, id).await.unwrap().unwrap().state),
            Some(ServiceState::Starting)
        );

        mark_running(&pool, id, 77).await.unwrap();
        update_model_last_used(&pool, model_id, 123456).await.unwrap();
        let model = models::get_model(&pool, model_id).await.unwrap();
        assert_eq!(model.last_used_at, Some(123456));

        mark_stopping(&pool, id).await.unwrap();
        mark_stopped(&pool, id, 200).await.unwrap();
        let row = get_service_row(&pool, id).await.unwrap().unwrap();
        assert_eq!(row.state, "stopped");
        assert_eq!(row.stopped_at, Some(200));
        assert_eq!(get_latest_service_row(&pool).await.unwrap().unwrap().id, id);

        // 遗留非终态记录在启动时统一改为 stopped。
        let stale = insert_starting(&pool, model_id, None, 300).await.unwrap();
        mark_starting(&pool, stale, 9932, 88).await.unwrap();
        let affected = reconcile_stale_services(&pool, 999).await.unwrap();
        assert_eq!(affected, 1);
        let row = get_service_row(&pool, stale).await.unwrap().unwrap();
        assert_eq!(row.state, "stopped");
        assert_eq!(row.stopped_at, Some(999));

        let missing = get_service_row(&pool, 12345).await.unwrap();
        assert!(missing.is_none());
    }
}
