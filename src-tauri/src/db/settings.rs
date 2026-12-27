use serde::{Deserialize, Serialize};
use sqlx::Row;

use super::{DbPool, DbResult};

pub const DEFAULT_PORT_RANGE_START: u16 = 9931;
pub const DEFAULT_PORT_RANGE_END: u16 = 9999;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
    System,
}

impl Theme {
    pub fn as_str(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::System => "system",
        }
    }

    fn parse(raw: &str) -> Option<Self> {
        match raw {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            "system" => Some(Theme::System),
            _ => None,
        }
    }
}

/// 应用设置。数据库与 IPC 使用 camelCase 的 JSON 字段名（serde rename）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub llama_server_dir: String,
    pub model_root_dir: String,
    pub port_range_start: u16,
    pub port_range_end: u16,
    pub theme: Theme,
    pub auto_scan: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            llama_server_dir: String::new(),
            model_root_dir: String::new(),
            port_range_start: DEFAULT_PORT_RANGE_START,
            port_range_end: DEFAULT_PORT_RANGE_END,
            theme: Theme::System,
            auto_scan: true,
        }
    }
}

impl Settings {
    /// 只校验真正非法的输入；Windows 反斜杠路径、空目录均原样接受。
    pub fn validate(&self) -> Result<(), String> {
        if self.port_range_start == 0 || self.port_range_end == 0 {
            return Err("端口范围必须在 1–65535 之间".to_string());
        }
        if self.port_range_start > self.port_range_end {
            return Err("端口范围起始值不能大于结束值".to_string());
        }
        Ok(())
    }
}

pub async fn get_settings(pool: &DbPool) -> DbResult<Settings> {
    let rows = sqlx::query("SELECT key, value FROM settings")
        .fetch_all(pool)
        .await
        .map_err(|e| format!("读取设置失败: {e}"))?;

    let mut settings = Settings::default();
    for row in rows {
        let key: String = row
            .try_get("key")
            .map_err(|e| format!("解析设置键失败: {e}"))?;
        let value: String = row
            .try_get("value")
            .map_err(|e| format!("解析设置值失败: {e}"))?;
        match key.as_str() {
            "llama_server_dir" => settings.llama_server_dir = value,
            "model_root_dir" => settings.model_root_dir = value,
            "port_range_start" => {
                if let Ok(port) = value.parse::<u16>() {
                    settings.port_range_start = port;
                }
            }
            "port_range_end" => {
                if let Ok(port) = value.parse::<u16>() {
                    settings.port_range_end = port;
                }
            }
            "theme" => {
                if let Some(theme) = Theme::parse(&value) {
                    settings.theme = theme;
                }
            }
            "auto_scan" => settings.auto_scan = matches!(value.as_str(), "true" | "1"),
            _ => {}
        }
    }
    Ok(settings)
}

pub async fn update_settings(pool: &DbPool, settings: &Settings) -> DbResult<()> {
    settings.validate()?;

    let entries = [
        ("llama_server_dir", settings.llama_server_dir.clone()),
        ("model_root_dir", settings.model_root_dir.clone()),
        ("port_range_start", settings.port_range_start.to_string()),
        ("port_range_end", settings.port_range_end.to_string()),
        ("theme", settings.theme.as_str().to_string()),
        (
            "auto_scan",
            if settings.auto_scan { "true" } else { "false" }.to_string(),
        ),
    ];

    // 全部键要么一起写入要么都不写，避免校验失败或中途出错留下半套设置。
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| format!("开启事务失败: {e}"))?;
    for (key, value) in entries {
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(value)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("保存设置失败: {e}"))?;
    }
    tx.commit()
        .await
        .map_err(|e| format!("提交设置失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::tests::memory_pool;

    #[tokio::test]
    async fn seeded_defaults_match_spec() {
        let pool = memory_pool().await;
        let settings = get_settings(&pool).await.unwrap();
        assert_eq!(settings.port_range_start, 9931);
        assert_eq!(settings.port_range_end, 9999);
        assert_eq!(settings.theme, Theme::System);
        assert!(settings.auto_scan);
        assert!(settings.llama_server_dir.is_empty());
        assert!(settings.model_root_dir.is_empty());
    }

    #[tokio::test]
    async fn update_settings_roundtrip_keeps_windows_backslash_paths() {
        let pool = memory_pool().await;
        let updated = Settings {
            llama_server_dir: r"C:\llama.cpp\build\bin".to_string(),
            model_root_dir: r"D:\Models\GGUF".to_string(),
            port_range_start: 10000,
            port_range_end: 10100,
            theme: Theme::Dark,
            auto_scan: false,
        };
        update_settings(&pool, &updated).await.unwrap();
        assert_eq!(get_settings(&pool).await.unwrap(), updated);

        let stored_theme: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'theme'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let stored_auto_scan: String =
            sqlx::query_scalar("SELECT value FROM settings WHERE key = 'auto_scan'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(stored_theme, "dark");
        assert_eq!(stored_auto_scan, "false");
    }

    #[tokio::test]
    async fn invalid_port_range_is_rejected_without_overwriting_saved_settings() {
        let pool = memory_pool().await;
        let before = get_settings(&pool).await.unwrap();

        let inverted = Settings {
            port_range_start: 9999,
            port_range_end: 9931,
            ..before.clone()
        };
        assert!(update_settings(&pool, &inverted).await.is_err());

        let zero_start = Settings {
            port_range_start: 0,
            ..before.clone()
        };
        assert!(update_settings(&pool, &zero_start).await.is_err());

        assert_eq!(get_settings(&pool).await.unwrap(), before);
    }

    #[test]
    fn ipc_payload_uses_camel_case_keys() {
        let json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(json["portRangeStart"], 9931);
        assert_eq!(json["portRangeEnd"], 9999);
        assert_eq!(json["theme"], "system");
        assert_eq!(json["autoScan"], true);
        assert!(json.get("port_range_start").is_none());
    }
}
