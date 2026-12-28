use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row};

use super::{now_unix_ms, DbPool, DbResult};
use crate::gguf::DiscoveredModel;

/// `models` 表记录，只含 GGUF 固有元数据。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: i64,
    pub name: String,
    pub file_path: String,
    pub file_size_bytes: i64,
    pub quant_type: Option<String>,
    pub param_size_b: Option<f64>,
    pub param_size_estimated: bool,
    pub context_length: Option<i64>,
    pub architecture: Option<String>,
    pub block_count: Option<i64>,
    pub embedding_length: Option<i64>,
    pub estimated_vram_bytes: Option<i64>,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelStatus {
    Idle,
    Starting,
    Running,
    Stopping,
    Error,
    Stopped,
}

impl ModelStatus {
    pub fn from_service_state(state: Option<&str>) -> Self {
        match state {
            Some("starting") => ModelStatus::Starting,
            Some("running") => ModelStatus::Running,
            Some("stopping") => ModelStatus::Stopping,
            Some("error") => ModelStatus::Error,
            Some("stopped") => ModelStatus::Stopped,
            _ => ModelStatus::Idle,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelListItem {
    #[serde(flatten)]
    pub model: Model,
    pub status: ModelStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ModelSort {
    #[default]
    Name,
    Size,
    LastUsed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    #[default]
    Asc,
    Desc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ListModelsOptions {
    pub query: String,
    pub sort: ModelSort,
    pub order: SortOrder,
}

/// 写入或刷新模型记录；同路径保留原 id / created_at / last_used_at，只更新元数据。
pub async fn upsert_model(pool: &DbPool, discovered: &DiscoveredModel) -> DbResult<Model> {
    let row = sqlx::query(
        "INSERT INTO models (\
            name, file_path, file_size_bytes, quant_type, param_size_b, param_size_estimated, \
            context_length, architecture, block_count, embedding_length, estimated_vram_bytes, created_at\
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(file_path) DO UPDATE SET \
            name = excluded.name, \
            file_size_bytes = excluded.file_size_bytes, \
            quant_type = excluded.quant_type, \
            param_size_b = excluded.param_size_b, \
            param_size_estimated = excluded.param_size_estimated, \
            context_length = excluded.context_length, \
            architecture = excluded.architecture, \
            block_count = excluded.block_count, \
            embedding_length = excluded.embedding_length, \
            estimated_vram_bytes = excluded.estimated_vram_bytes \
         RETURNING *",
    )
    .bind(&discovered.name)
    .bind(&discovered.file_path)
    .bind(discovered.file_size_bytes)
    .bind(&discovered.quant_type)
    .bind(discovered.param_size_b)
    .bind(discovered.param_size_estimated)
    .bind(discovered.context_length)
    .bind(&discovered.architecture)
    .bind(discovered.block_count)
    .bind(discovered.embedding_length)
    .bind(discovered.estimated_vram_bytes)
    .bind(now_unix_ms())
    .fetch_one(pool)
    .await
    .map_err(|e| format!("保存模型记录失败：{e}"))?;

    Model::from_row(&row).map_err(|e| format!("解析模型记录失败：{e}"))
}

pub async fn get_model(pool: &DbPool, id: i64) -> DbResult<Model> {
    sqlx::query_as::<_, Model>("SELECT * FROM models WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
        .map_err(|e| format!("读取模型失败：{e}"))?
        .ok_or_else(|| format!("模型不存在：{id}"))
}

pub async fn get_model_list_item(pool: &DbPool, id: i64) -> DbResult<ModelListItem> {
    let row = sqlx::query(
        "SELECT m.*, \
            (SELECT s.state FROM services s WHERE s.model_id = m.id ORDER BY s.id DESC LIMIT 1) AS service_state \
         FROM models m WHERE m.id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("读取模型失败：{e}"))?
    .ok_or_else(|| format!("模型不存在：{id}"))?;

    let model = Model::from_row(&row).map_err(|e| format!("解析模型记录失败：{e}"))?;
    let service_state: Option<String> = row
        .try_get("service_state")
        .map_err(|e| format!("解析模型状态失败：{e}"))?;
    Ok(ModelListItem {
        model,
        status: ModelStatus::from_service_state(service_state.as_deref()),
    })
}

macro_rules! list_models_sql {
    ($order_by:literal) => {
        concat!(
            "SELECT m.*, ",
            "(SELECT s.state FROM services s WHERE s.model_id = m.id ORDER BY s.id DESC LIMIT 1) AS service_state ",
            "FROM models m ",
            "WHERE (? = '' OR instr(lower(m.name), lower(?)) > 0) ",
            "ORDER BY ",
            $order_by
        )
    };
}

/// 搜索（名称子串，不区分 ASCII 大小写）与排序；未使用的模型在按上次使用时间排序时始终排最后。
pub async fn list_models(
    pool: &DbPool,
    options: &ListModelsOptions,
) -> DbResult<Vec<ModelListItem>> {
    let sql = match (options.sort, options.order) {
        (ModelSort::Name, SortOrder::Asc) => list_models_sql!("m.name COLLATE NOCASE ASC, m.id ASC"),
        (ModelSort::Name, SortOrder::Desc) => {
            list_models_sql!("m.name COLLATE NOCASE DESC, m.id DESC")
        }
        (ModelSort::Size, SortOrder::Asc) => list_models_sql!("m.file_size_bytes ASC, m.id ASC"),
        (ModelSort::Size, SortOrder::Desc) => list_models_sql!("m.file_size_bytes DESC, m.id DESC"),
        (ModelSort::LastUsed, SortOrder::Asc) => {
            list_models_sql!("(m.last_used_at IS NULL) ASC, m.last_used_at ASC, m.id ASC")
        }
        (ModelSort::LastUsed, SortOrder::Desc) => {
            list_models_sql!("(m.last_used_at IS NULL) ASC, m.last_used_at DESC, m.id DESC")
        }
    };

    let query = options.query.trim().to_string();
    let rows = sqlx::query(sql)
        .bind(&query)
        .bind(&query)
        .fetch_all(pool)
        .await
        .map_err(|e| format!("查询模型列表失败：{e}"))?;

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let model = Model::from_row(&row).map_err(|e| format!("解析模型记录失败：{e}"))?;
        let service_state: Option<String> = row
            .try_get("service_state")
            .map_err(|e| format!("解析模型状态失败：{e}"))?;
        items.push(ModelListItem {
            model,
            status: ModelStatus::from_service_state(service_state.as_deref()),
        });
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::memory_pool;

    fn discovered(path: &str, name: &str, size: i64) -> DiscoveredModel {
        DiscoveredModel {
            name: name.to_string(),
            file_path: path.to_string(),
            file_size_bytes: size,
            quant_type: Some("Q4_K_M".to_string()),
            param_size_b: Some(7.24),
            param_size_estimated: false,
            context_length: Some(32768),
            architecture: Some("llama".to_string()),
            block_count: Some(32),
            embedding_length: Some(4096),
            estimated_vram_bytes: size + 512 * 1024 * 1024,
        }
    }

    #[tokio::test]
    async fn upsert_same_path_is_idempotent_and_preserves_timestamps() {
        let pool = memory_pool().await;
        let first = upsert_model(&pool, &discovered(r"C:\models\a.gguf", "a", 1000))
            .await
            .unwrap();
        sqlx::query("UPDATE models SET last_used_at = 123456 WHERE id = ?")
            .bind(first.id)
            .execute(&pool)
            .await
            .unwrap();

        let mut changed = discovered(r"C:\models\a.gguf", "a-renamed", 2048);
        changed.param_size_estimated = true;
        let second = upsert_model(&pool, &changed).await.unwrap();

        assert_eq!(second.id, first.id, "同路径必须复用同一条记录");
        assert_eq!(second.name, "a-renamed");
        assert_eq!(second.file_size_bytes, 2048);
        assert!(second.param_size_estimated);
        assert_eq!(second.created_at, first.created_at);
        assert_eq!(second.last_used_at, Some(123456));
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM models")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn list_models_searches_name_substring_and_sorts_all_modes() {
        let pool = memory_pool().await;
        let alpha = upsert_model(&pool, &discovered(r"C:\m\alpha.gguf", "Alpha", 300))
            .await
            .unwrap();
        upsert_model(&pool, &discovered(r"C:\m\Beta.gguf", "Beta", 100))
            .await
            .unwrap();
        upsert_model(&pool, &discovered(r"C:\m\gamma.gguf", "gamma", 200))
            .await
            .unwrap();
        sqlx::query("UPDATE models SET last_used_at = 100 WHERE id = ?")
            .bind(alpha.id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("UPDATE models SET last_used_at = 300 WHERE name = 'Beta'")
            .execute(&pool)
            .await
            .unwrap();

        let filter = ListModelsOptions {
            query: "ET".into(),
            ..Default::default()
        };
        let found = list_models(&pool, &filter).await.unwrap();
        assert_eq!(
            found.iter().map(|m| m.model.name.as_str()).collect::<Vec<_>>(),
            vec!["Beta"],
            "名称搜索应不区分 ASCII 大小写"
        );

        let names = |items: &[ModelListItem]| {
            items
                .iter()
                .map(|m| m.model.name.clone())
                .collect::<Vec<_>>()
        };
        let by_name_asc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::Name,
                order: SortOrder::Asc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(names(&by_name_asc), vec!["Alpha", "Beta", "gamma"]);

        let by_name_desc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::Name,
                order: SortOrder::Desc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(names(&by_name_desc), vec!["gamma", "Beta", "Alpha"]);

        let by_size_asc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::Size,
                order: SortOrder::Asc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(names(&by_size_asc), vec!["Beta", "gamma", "Alpha"]);

        let by_size_desc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::Size,
                order: SortOrder::Desc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(names(&by_size_desc), vec!["Alpha", "gamma", "Beta"]);

        let by_last_used_desc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::LastUsed,
                order: SortOrder::Desc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(
            names(&by_last_used_desc),
            vec!["Beta", "Alpha", "gamma"],
            "未使用过的模型应排在最后"
        );

        let by_last_used_asc = list_models(
            &pool,
            &ListModelsOptions {
                sort: ModelSort::LastUsed,
                order: SortOrder::Asc,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(names(&by_last_used_asc), vec!["Alpha", "Beta", "gamma"]);
    }

    #[tokio::test]
    async fn list_models_status_uses_latest_service_record() {
        let pool = memory_pool().await;
        let running = upsert_model(&pool, &discovered(r"C:\m\one.gguf", "one", 10))
            .await
            .unwrap();
        let errored = upsert_model(&pool, &discovered(r"C:\m\two.gguf", "two", 10))
            .await
            .unwrap();
        upsert_model(&pool, &discovered(r"C:\m\idle.gguf", "idle", 10))
            .await
            .unwrap();

        sqlx::query("INSERT INTO services (model_id, state, port, started_at) VALUES (?, 'running', 9931, 1)")
            .bind(running.id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO services (model_id, state, started_at) VALUES (?, 'starting', 1)")
            .bind(errored.id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO services (model_id, state, started_at) VALUES (?, 'error', 2)")
            .bind(errored.id)
            .execute(&pool)
            .await
            .unwrap();

        let items = list_models(&pool, &ListModelsOptions::default()).await.unwrap();
        let statuses: Vec<(String, ModelStatus)> = items
            .into_iter()
            .map(|item| (item.model.name, item.status))
            .collect();
        assert_eq!(
            statuses,
            vec![
                ("idle".to_string(), ModelStatus::Idle),
                ("one".to_string(), ModelStatus::Running),
                ("two".to_string(), ModelStatus::Error),
            ]
        );

        let one = get_model_list_item(&pool, running.id).await.unwrap();
        assert_eq!(one.status, ModelStatus::Running);
    }

    #[tokio::test]
    async fn missing_model_id_reports_clear_error() {
        let pool = memory_pool().await;
        let err = get_model(&pool, 42).await.unwrap_err();
        assert!(err.contains("模型不存在"), "实际错误：{err}");
    }
}
