use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use super::models::{get_model, Model};
use super::{now_unix_ms, DbPool, DbResult};

pub const DEFAULT_HOST: &str = "127.0.0.1";
pub const DEFAULT_PARALLEL: u32 = 1;
pub const DEFAULT_TOP_P: f64 = 0.95;
pub const DEFAULT_CACHE_TYPE: &str = "f16";
pub const FALLBACK_CTX_SIZE: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FlashAttn {
    #[default]
    On,
    Off,
    Auto,
}

impl FlashAttn {
    pub fn as_str(self) -> &'static str {
        match self {
            FlashAttn::On => "on",
            FlashAttn::Off => "off",
            FlashAttn::Auto => "auto",
        }
    }
}

/// `params_json` 的结构化载荷：常用参数显式建模，其余放 `advanced_args`。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigParams {
    /// `-c` / `--ctx-size`
    pub ctx_size: u32,
    /// `-ngl` / `--n-gpu-layers`
    pub n_gpu_layers: u32,
    /// `--host`
    pub host: String,
    /// `--port`；None 表示留空，由端口池自动分配
    pub port: Option<u16>,
    /// `-np` / `--parallel`
    pub parallel: u32,
    /// `-fa` / `--flash-attn`
    pub flash_attn: FlashAttn,
    /// `--top-p`
    pub top_p: f64,
    /// `--cache-type-k`，默认 f16（全精度）
    pub cache_type_k: String,
    /// `--cache-type-v`，默认 f16（全精度）
    pub cache_type_v: String,
    /// MTP：`--spec-type`
    #[serde(default)]
    pub spec_type: Option<String>,
    /// MTP：`--spec-draft-n-max`
    #[serde(default)]
    pub spec_draft_n_max: Option<u32>,
    /// 其余 llama-server 参数，每项一个独立 flag 或 `key=value`
    #[serde(default)]
    pub advanced_args: Vec<String>,
}

impl ConfigParams {
    /// 新建预设时按 GGUF 元数据填充：`-c` = context_length、`-ngl` = block_count。
    pub fn default_for_model(model: &Model) -> Self {
        Self {
            ctx_size: model
                .context_length
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| *value > 0)
                .unwrap_or(FALLBACK_CTX_SIZE),
            n_gpu_layers: model
                .block_count
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0),
            host: DEFAULT_HOST.to_string(),
            port: None,
            parallel: DEFAULT_PARALLEL,
            flash_attn: FlashAttn::On,
            top_p: DEFAULT_TOP_P,
            cache_type_k: DEFAULT_CACHE_TYPE.to_string(),
            cache_type_v: DEFAULT_CACHE_TYPE.to_string(),
            spec_type: None,
            spec_draft_n_max: None,
            advanced_args: Vec::new(),
        }
    }

    /// 去空白并过滤空项后校验；返回规范化后的参数。
    pub fn normalized(mut self) -> Result<Self, String> {
        self.host = self.host.trim().to_string();
        self.cache_type_k = self.cache_type_k.trim().to_string();
        self.cache_type_v = self.cache_type_v.trim().to_string();
        self.spec_type = self
            .spec_type
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.advanced_args = self
            .advanced_args
            .into_iter()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .collect();
        self.validate()?;
        Ok(self)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.ctx_size == 0 {
            return Err("上下文长度必须大于 0".to_string());
        }
        if self.parallel == 0 {
            return Err("并行槽位必须大于 0".to_string());
        }
        if self.host.is_empty()
            || self
                .host
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
        {
            return Err("监听地址不能为空，且不能包含空白或控制字符".to_string());
        }
        if self.port == Some(0) {
            return Err("端口必须在 1–65535 之间".to_string());
        }
        if !self.top_p.is_finite() || self.top_p <= 0.0 || self.top_p > 1.0 {
            return Err("top_p 必须在 (0, 1] 范围内".to_string());
        }
        for (label, value) in [
            ("--cache-type-k", &self.cache_type_k),
            ("--cache-type-v", &self.cache_type_v),
        ] {
            if value.is_empty()
                || value
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(format!("{label} 不能为空，且不能包含空白或控制字符"));
            }
        }
        if self.spec_draft_n_max == Some(0) {
            return Err("spec-draft-n-max 必须大于 0".to_string());
        }
        if let Some(spec_type) = &self.spec_type {
            if spec_type.chars().any(char::is_control) {
                return Err("spec-type 不能包含控制字符".to_string());
            }
        }
        for arg in &self.advanced_args {
            if arg.chars().any(char::is_control) {
                return Err(format!("高级参数不能包含控制字符：{arg}"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveConfigInput {
    #[serde(default)]
    pub id: Option<i64>,
    pub model_id: i64,
    pub name: String,
    #[serde(default)]
    pub is_default: bool,
    /// None 时：新建用 GGUF 元数据默认值；更新保持原有参数不变。
    #[serde(default)]
    pub params: Option<ConfigParams>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigRecord {
    pub id: i64,
    pub model_id: i64,
    pub name: String,
    pub is_default: bool,
    pub params: ConfigParams,
    pub created_at: i64,
}

#[derive(Debug, FromRow)]
struct ConfigRow {
    id: i64,
    model_id: i64,
    name: String,
    is_default: bool,
    params_json: String,
    created_at: i64,
}

fn row_to_record(row: ConfigRow) -> DbResult<ConfigRecord> {
    let params: ConfigParams = serde_json::from_str(&row.params_json)
        .map_err(|e| format!("配置参数 JSON 解析失败（配置 {}）：{e}", row.id))?;
    Ok(ConfigRecord {
        id: row.id,
        model_id: row.model_id,
        name: row.name,
        is_default: row.is_default,
        params,
        created_at: row.created_at,
    })
}

pub async fn list_configs(pool: &DbPool, model_id: i64) -> DbResult<Vec<ConfigRecord>> {
    let _ = get_model(pool, model_id).await?;
    let rows = sqlx::query_as::<_, ConfigRow>(
        "SELECT id, model_id, name, is_default, params_json, created_at \
         FROM configs WHERE model_id = ? \
         ORDER BY is_default DESC, created_at ASC, id ASC",
    )
    .bind(model_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("读取配置列表失败：{e}"))?;

    rows.into_iter().map(row_to_record).collect()
}

/// 新建或更新配置；`is_default = true` 时在同一事务里清掉同模型其它默认。
pub async fn save_config(pool: &DbPool, input: &SaveConfigInput) -> DbResult<i64> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("配置名称不能为空".to_string());
    }
    let model = get_model(pool, input.model_id).await?;

    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("开启事务失败：{e}"))?;

    match input.id {
        Some(id) => {
            let existing: Option<(i64, String)> =
                sqlx::query_as("SELECT model_id, params_json FROM configs WHERE id = ?")
                    .bind(id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| format!("读取配置失败：{e}"))?;
            let Some((existing_model_id, existing_params_json)) = existing else {
                return Err(format!("配置不存在：{id}"));
            };
            if existing_model_id != input.model_id {
                return Err("不能修改配置所属的模型".to_string());
            }

            let params = match &input.params {
                Some(params) => params.clone().normalized()?,
                None => serde_json::from_str::<ConfigParams>(&existing_params_json)
                    .map_err(|e| format!("配置参数 JSON 解析失败：{e}"))?,
            };
            let params_json = serde_json::to_string(&params)
                .map_err(|e| format!("序列化配置参数失败：{e}"))?;

            if input.is_default {
                sqlx::query("UPDATE configs SET is_default = 0 WHERE model_id = ? AND id <> ?")
                    .bind(input.model_id)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("更新默认配置失败：{e}"))?;
            }
            sqlx::query("UPDATE configs SET name = ?, is_default = ?, params_json = ? WHERE id = ?")
                .bind(&name)
                .bind(input.is_default)
                .bind(&params_json)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| format!("保存配置失败：{e}"))?;

            tx.commit()
                .await
                .map_err(|e| format!("提交配置失败：{e}"))?;
            Ok(id)
        }
        None => {
            let params = match &input.params {
                Some(params) => params.clone(),
                None => ConfigParams::default_for_model(&model),
            }
            .normalized()?;
            let params_json = serde_json::to_string(&params)
                .map_err(|e| format!("序列化配置参数失败：{e}"))?;

            if input.is_default {
                sqlx::query("UPDATE configs SET is_default = 0 WHERE model_id = ?")
                    .bind(input.model_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("更新默认配置失败：{e}"))?;
            }
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO configs (model_id, name, is_default, params_json, created_at) \
                 VALUES (?, ?, ?, ?, ?) RETURNING id",
            )
            .bind(input.model_id)
            .bind(&name)
            .bind(input.is_default)
            .bind(&params_json)
            .bind(now_unix_ms())
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| format!("创建配置失败：{e}"))?;

            tx.commit()
                .await
                .map_err(|e| format!("提交配置失败：{e}"))?;
            Ok(id)
        }
    }
}

pub async fn delete_config(pool: &DbPool, config_id: i64) -> DbResult<()> {
    let result = sqlx::query("DELETE FROM configs WHERE id = ?")
        .bind(config_id)
        .execute(pool)
        .await
        .map_err(|e| format!("删除配置失败：{e}"))?;
    if result.rows_affected() == 0 {
        return Err(format!("配置不存在：{config_id}"));
    }
    Ok(())
}

/// 克隆预设：参数原样复制，新预设不是默认。
pub async fn clone_config(pool: &DbPool, config_id: i64, new_name: &str) -> DbResult<i64> {
    let name = new_name.trim();
    if name.is_empty() {
        return Err("新配置名称不能为空".to_string());
    }
    let source = sqlx::query_as::<_, ConfigRow>(
        "SELECT id, model_id, name, is_default, params_json, created_at \
         FROM configs WHERE id = ?",
    )
    .bind(config_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("读取配置失败：{e}"))?
    .ok_or_else(|| format!("配置不存在：{config_id}"))?;

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO configs (model_id, name, is_default, params_json, created_at) \
         VALUES (?, ?, 0, ?, ?) RETURNING id",
    )
    .bind(source.model_id)
    .bind(name)
    .bind(&source.params_json)
    .bind(now_unix_ms())
    .fetch_one(pool)
    .await
    .map_err(|e| format!("克隆配置失败：{e}"))?;
    Ok(id)
}

/// 按 id 读取单个配置预设。
pub async fn get_config_record(pool: &DbPool, config_id: i64) -> DbResult<Option<ConfigRecord>> {
    let row = sqlx::query_as::<_, ConfigRow>(
        "SELECT id, model_id, name, is_default, params_json, created_at \
         FROM configs WHERE id = ?",
    )
    .bind(config_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("读取配置失败：{e}"))?;
    row.map(row_to_record).transpose()
}

/// 读取某模型的默认预设（若设置过）。
pub async fn get_default_config(pool: &DbPool, model_id: i64) -> DbResult<Option<ConfigRecord>> {
    let row = sqlx::query_as::<_, ConfigRow>(
        "SELECT id, model_id, name, is_default, params_json, created_at \
         FROM configs WHERE model_id = ? AND is_default = 1 LIMIT 1",
    )
    .bind(model_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("读取默认配置失败：{e}"))?;
    row.map(row_to_record).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::upsert_model;
    use crate::db::tests::memory_pool;
    use crate::gguf::DiscoveredModel;

    fn seeded_model(path: &str, name: &str, ctx: Option<i64>, blocks: Option<i64>) -> DiscoveredModel {
        DiscoveredModel {
            name: name.to_string(),
            file_path: path.to_string(),
            file_size_bytes: 1_000_000,
            quant_type: Some("Q4_K_M".to_string()),
            param_size_b: Some(7.0),
            param_size_estimated: false,
            context_length: ctx,
            architecture: Some("llama".to_string()),
            block_count: blocks,
            embedding_length: Some(4096),
            estimated_vram_bytes: 1_000_000 + 512 * 1024 * 1024,
        }
    }

    async fn add_model(pool: &DbPool, path: &str, ctx: Option<i64>, blocks: Option<i64>) -> Model {
        upsert_model(pool, &seeded_model(path, "demo", ctx, blocks))
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn new_config_without_params_uses_gguf_metadata_defaults() {
        let pool = memory_pool().await;
        let model = add_model(&pool, r"C:\m\a.gguf", Some(131072), Some(40)).await;

        let id = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: model.id,
                name: "  默认  ".into(),
                is_default: false,
                params: None,
            },
        )
        .await
        .unwrap();

        let configs = list_configs(&pool, model.id).await.unwrap();
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].id, id);
        assert_eq!(configs[0].name, "默认");
        let params = &configs[0].params;
        assert_eq!(params.ctx_size, 131072);
        assert_eq!(params.n_gpu_layers, 40);
        assert_eq!(params.host, "127.0.0.1");
        assert_eq!(params.port, None);
        assert_eq!(params.parallel, 1);
        assert_eq!(params.flash_attn, FlashAttn::On);
        assert!((params.top_p - 0.95).abs() < 1e-9);
        assert_eq!(params.cache_type_k, "f16");
        assert_eq!(params.cache_type_v, "f16");
        assert_eq!(params.spec_type, None);
        assert_eq!(params.spec_draft_n_max, None);
        assert!(params.advanced_args.is_empty());

        // 缺 GGUF 上下文/层数时用保守兜底。
        let plain = add_model(&pool, r"C:\m\plain.gguf", None, None).await;
        save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: plain.id,
                name: "默认".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();
        let plain_configs = list_configs(&pool, plain.id).await.unwrap();
        assert_eq!(plain_configs[0].params.ctx_size, FALLBACK_CTX_SIZE);
        assert_eq!(plain_configs[0].params.n_gpu_layers, 0);
    }

    #[tokio::test]
    async fn at_most_one_default_per_model_even_when_set_via_update() {
        let pool = memory_pool().await;
        let model = add_model(&pool, r"C:\m\a.gguf", Some(4096), Some(32)).await;
        let other = add_model(&pool, r"C:\m\b.gguf", Some(4096), Some(32)).await;

        let first = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: model.id,
                name: "预设一".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();
        let second = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: model.id,
                name: "预设二".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();
        let other_default = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: other.id,
                name: "另一模型默认".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();

        let configs = list_configs(&pool, model.id).await.unwrap();
        assert_eq!(configs.len(), 2, "同模型可以存在多个预设");
        let defaults: Vec<i64> = configs
            .iter()
            .filter(|config| config.is_default)
            .map(|config| config.id)
            .collect();
        assert_eq!(defaults, vec![second]);
        assert_eq!(
            list_configs(&pool, other.id).await.unwrap()[0].id,
            other_default
        );

        save_config(
            &pool,
            &SaveConfigInput {
                id: Some(first),
                model_id: model.id,
                name: "预设一".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();
        let configs = list_configs(&pool, model.id).await.unwrap();
        let defaults: Vec<i64> = configs
            .iter()
            .filter(|config| config.is_default)
            .map(|config| config.id)
            .collect();
        assert_eq!(defaults, vec![first], "切默认后旧默认必须被清掉");

        // 数据库层的部分唯一索引兜底：直接插入第二个默认值应失败。
        let duplicate = sqlx::query(
            "INSERT INTO configs (model_id, name, is_default, params_json, created_at) \
             VALUES (?, '绕过应用层', 1, '{}', 1)",
        )
        .bind(model.id)
        .execute(&pool)
        .await;
        assert!(duplicate.is_err(), "同模型第二个默认配置应被唯一索引拒绝");
    }

    #[tokio::test]
    async fn save_clone_delete_roundtrip_and_cross_model_update_is_rejected() {
        let pool = memory_pool().await;
        let model = add_model(&pool, r"C:\m\a.gguf", Some(8192), Some(32)).await;
        let other = add_model(&pool, r"C:\m\b.gguf", Some(8192), Some(32)).await;

        let mut params = ConfigParams::default_for_model(&model);
        params.ctx_size = 16384;
        params.cache_type_k = "q8_0".into();
        params.advanced_args = vec!["  --threads=8 ".into(), "".into(), "--verbose".into()];
        let source_id = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: model.id,
                name: "32K 上下文".into(),
                is_default: true,
                params: Some(params.clone()),
            },
        )
        .await
        .unwrap();

        let clone_id = clone_config(&pool, source_id, "克隆预设").await.unwrap();
        assert_ne!(clone_id, source_id);
        let configs = list_configs(&pool, model.id).await.unwrap();
        assert_eq!(configs.len(), 2);
        let source = configs.iter().find(|c| c.id == source_id).unwrap();
        let cloned = configs.iter().find(|c| c.id == clone_id).unwrap();
        assert!(source.is_default);
        assert!(!cloned.is_default, "克隆出的预设不能抢默认");
        assert_eq!(cloned.params.ctx_size, 16384);
        assert_eq!(cloned.params.cache_type_k, "q8_0");
        assert_eq!(cloned.params.advanced_args, vec!["--threads=8", "--verbose"]);

        // 更新时 params=None 保持原参数，仅改名/默认状态。
        save_config(
            &pool,
            &SaveConfigInput {
                id: Some(clone_id),
                model_id: model.id,
                name: "克隆预设（改）".into(),
                is_default: true,
                params: None,
            },
        )
        .await
        .unwrap();
        let configs = list_configs(&pool, model.id).await.unwrap();
        let cloned = configs.iter().find(|c| c.id == clone_id).unwrap();
        assert_eq!(cloned.name, "克隆预设（改）");
        assert!(cloned.is_default);
        assert_eq!(cloned.params.ctx_size, 16384);

        // 跨模型更新应被拒绝。
        let err = save_config(
            &pool,
            &SaveConfigInput {
                id: Some(clone_id),
                model_id: other.id,
                name: "x".into(),
                is_default: false,
                params: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("所属的模型"), "实际错误：{err}");

        delete_config(&pool, source_id).await.unwrap();
        let configs = list_configs(&pool, model.id).await.unwrap();
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].id, clone_id);

        let err = delete_config(&pool, source_id).await.unwrap_err();
        assert!(err.contains("配置不存在"), "实际错误：{err}");
    }

    #[tokio::test]
    async fn validation_rejects_invalid_values_with_clear_messages() {
        let pool = memory_pool().await;
        let model = add_model(&pool, r"C:\m\a.gguf", Some(4096), Some(32)).await;

        let try_save = |name: &str, params: ConfigParams| {
            let pool = &pool;
            let model_id = model.id;
            let name = name.to_string();
            async move {
                save_config(
                    pool,
                    &SaveConfigInput {
                        id: None,
                        model_id,
                        name,
                        is_default: false,
                        params: Some(params),
                    },
                )
                .await
            }
        };

        let base = ConfigParams::default_for_model(&model);
        assert!(try_save("   ", base.clone()).await.unwrap_err().contains("名称"));

        let mut empty_ctx = base.clone();
        empty_ctx.ctx_size = 0;
        assert!(try_save("x", empty_ctx).await.unwrap_err().contains("上下文长度"));

        let mut bad_top_p = base.clone();
        bad_top_p.top_p = 1.5;
        assert!(try_save("x", bad_top_p).await.unwrap_err().contains("top_p"));

        let mut zero_port = base.clone();
        zero_port.port = Some(0);
        assert!(try_save("x", zero_port).await.unwrap_err().contains("端口"));

        let mut empty_cache = base.clone();
        empty_cache.cache_type_k = "  ".into();
        assert!(try_save("x", empty_cache).await.unwrap_err().contains("cache-type-k"));

        let mut bad_arg = base.clone();
        bad_arg.advanced_args = vec!["--threads=8\n--evil".into()];
        assert!(try_save("x", bad_arg).await.unwrap_err().contains("控制字符"));

        let err = save_config(
            &pool,
            &SaveConfigInput {
                id: None,
                model_id: 9999,
                name: "x".into(),
                is_default: false,
                params: None,
            },
        )
        .await
        .unwrap_err();
        assert!(err.contains("模型不存在"), "实际错误：{err}");
    }

    #[test]
    fn config_payload_uses_camel_case_and_structured_params_json() {
        let params = ConfigParams {
            ctx_size: 4096,
            n_gpu_layers: 32,
            host: "127.0.0.1".into(),
            port: Some(9931),
            parallel: 1,
            flash_attn: FlashAttn::Auto,
            top_p: 0.95,
            cache_type_k: "f16".into(),
            cache_type_v: "f16".into(),
            spec_type: Some("mtp".into()),
            spec_draft_n_max: Some(4),
            advanced_args: vec!["--threads=8".into()],
        };
        let json = serde_json::to_value(&params).unwrap();
        assert_eq!(json["ctxSize"], 4096);
        assert_eq!(json["nGpuLayers"], 32);
        assert_eq!(json["cacheTypeK"], "f16");
        assert_eq!(json["flashAttn"], "auto");
        assert_eq!(json["specDraftNMax"], 4);
        assert_eq!(json["advancedArgs"], serde_json::json!(["--threads=8"]));
        assert!(json.get("ctx_size").is_none());
    }
}
