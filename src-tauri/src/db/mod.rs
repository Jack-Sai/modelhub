pub mod configs;
pub mod models;
pub mod services;
pub mod settings;

use std::path::{Path, PathBuf};

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Pool, Sqlite};

pub use configs::{ConfigParams, ConfigRecord, FlashAttn, SaveConfigInput};
pub use models::{ListModelsOptions, Model, ModelListItem, ModelSort, ModelStatus, SortOrder};
pub use services::{ServiceConfigSummary, ServiceRow, ServiceSnapshot, ServiceState};
pub use settings::{get_settings, update_settings, Settings, Theme};

pub type DbPool = Pool<Sqlite>;
pub type DbResult<T> = Result<T, String>;

/// 当前 Unix 毫秒时间戳。
pub fn now_unix_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// 应用数据目录：`%APPDATA%\ModelHub`。
pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("ModelHub")
}

pub fn database_path() -> PathBuf {
    app_data_dir().join("modelhub.db")
}

/// 服务日志目录：`%APPDATA%\ModelHub\logs`。
pub fn logs_dir() -> PathBuf {
    app_data_dir().join("logs")
}

/// 打开数据库文件并执行迁移；目录不存在时自动创建。
pub async fn connect(db_path: &Path) -> DbResult<DbPool> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建数据目录失败: {e}"))?;
    }

    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .map_err(|e| format!("打开数据库失败: {e}"))?;

    migrate(&pool).await?;
    Ok(pool)
}

/// 启动时打开默认位置的数据库。
pub async fn open_app_database() -> DbResult<DbPool> {
    connect(&database_path()).await
}

/// 执行内嵌迁移。sqlx 记录已应用版本，重复调用是 no-op。
pub async fn migrate(pool: &DbPool) -> DbResult<()> {
    sqlx::migrate!("./migrations")
        .run(pool)
        .await
        .map_err(|e| format!("执行数据库迁移失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sqlx::Row;

    pub(crate) async fn memory_pool() -> DbPool {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        migrate(&pool).await.unwrap();
        pool
    }

    async fn table_columns(pool: &DbPool, table: &str) -> Vec<String> {
        // sqlx 0.9 要求静态 SQL 字符串，不能把表名拼进 PRAGMA。
        let sql = match table {
            "models" => "PRAGMA table_info(models)",
            "configs" => "PRAGMA table_info(configs)",
            "services" => "PRAGMA table_info(services)",
            "settings" => "PRAGMA table_info(settings)",
            other => panic!("未预期的表名: {other}"),
        };
        let rows = sqlx::query(sql).fetch_all(pool).await.unwrap();
        rows.into_iter()
            .map(|row| row.get::<String, _>("name"))
            .collect()
    }

    #[tokio::test]
    async fn migration_creates_spec_tables_and_is_idempotent_on_file_db() {
        let dir = tempfile::tempdir().unwrap();
        let pool = connect(&dir.path().join("modelhub.db")).await.unwrap();

        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master \
             WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_sqlx_%' \
             ORDER BY name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(tables, vec!["configs", "models", "services", "settings"]);

        // 第二次打开/迁移必须是 no-op，且不能重复插入默认设置。
        migrate(&pool).await.unwrap();
        connect(&dir.path().join("modelhub.db")).await.unwrap();
        let settings_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM settings")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(settings_count, 6);
    }

    #[tokio::test]
    async fn table_columns_match_requirements() {
        let pool = memory_pool().await;

        assert_eq!(
            table_columns(&pool, "models").await,
            vec![
                "id",
                "name",
                "file_path",
                "file_size_bytes",
                "quant_type",
                "param_size_b",
                "context_length",
                "architecture",
                "estimated_vram_bytes",
                "last_used_at",
                "created_at",
                "block_count",
                "embedding_length",
                "param_size_estimated",
            ]
        );
        assert_eq!(
            table_columns(&pool, "configs").await,
            vec![
                "id",
                "model_id",
                "name",
                "is_default",
                "params_json",
                "created_at",
            ]
        );
        assert_eq!(
            table_columns(&pool, "services").await,
            vec![
                "id",
                "model_id",
                "config_id",
                "port",
                "pid",
                "state",
                "log_path",
                "started_at",
                "stopped_at",
            ]
        );
        assert_eq!(table_columns(&pool, "settings").await, vec!["key", "value"]);
    }

    #[tokio::test]
    async fn deleting_model_cascades_to_configs_and_services() {
        let pool = memory_pool().await;

        let model_id: i64 = sqlx::query_scalar(
            "INSERT INTO models (name, file_path, file_size_bytes, created_at) \
             VALUES ('demo', 'C:\\models\\demo.gguf', 1024, 1) RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let config_id: i64 = sqlx::query_scalar(
            "INSERT INTO configs (model_id, name, params_json, created_at) \
             VALUES (?, '默认', '{}', 1) RETURNING id",
        )
        .bind(model_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO services (model_id, config_id, port, pid, state, log_path, started_at) \
             VALUES (?, ?, 9931, 4321, 'running', 'C:\\logs\\1.log', 1)",
        )
        .bind(model_id)
        .bind(config_id)
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query("DELETE FROM models WHERE id = ?")
            .bind(model_id)
            .execute(&pool)
            .await
            .unwrap();

        let configs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM configs")
            .fetch_one(&pool)
            .await
            .unwrap();
        let services: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM services")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!((configs, services), (0, 0));
    }

    #[test]
    fn logs_dir_is_under_appdata_modelhub_and_named_by_service_id() {
        let logs = logs_dir();
        assert_eq!(logs.file_name().unwrap(), "logs");
        assert_eq!(
            logs.parent().unwrap().file_name().unwrap(),
            "ModelHub",
            "日志目录应为 %APPDATA%\\ModelHub\\logs"
        );
        assert_eq!(
            logs,
            database_path().parent().unwrap().join("logs"),
            "日志目录与数据库目录同级"
        );
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|value| !value.is_empty()) {
            assert_eq!(
                logs,
                PathBuf::from(appdata).join("ModelHub").join("logs")
            );
        }
        assert_eq!(logs.join("42.log").file_name().unwrap(), "42.log");
    }
}
