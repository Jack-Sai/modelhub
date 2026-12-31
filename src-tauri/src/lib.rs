pub mod commands;
pub mod db;
pub mod events;
pub mod gguf;
pub mod gpu;
pub mod paths;
pub mod process;
pub mod state;

use tauri::Manager;

use state::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_decoration::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let pool = tauri::async_runtime::block_on(db::open_app_database())
                .map_err(|e| format!("初始化数据库失败: {e}"))?;
            app.manage(AppState { pool });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::system::get_system_info,
            commands::window::activate_and_show,
            commands::models::scan_models,
            commands::models::add_model_file,
            commands::models::list_models,
            commands::configs::list_configs,
            commands::configs::save_config,
            commands::configs::delete_config,
            commands::configs::clone_config,
        ])
        .run(tauri::generate_context!())
        .expect("启动 ModelHub 失败");
}

#[cfg(test)]
mod tests {
    /// 从 `#[tauri::command]` 标注的函数签名里提取命令名。
    fn collect_command_names(source: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut lines = source.lines();
        while let Some(line) = lines.next() {
            if line.trim() != "#[tauri::command]" {
                continue;
            }
            for candidate in lines.by_ref() {
                let trimmed = candidate.trim();
                if trimmed.is_empty() || trimmed.starts_with("#[") {
                    continue;
                }
                if let Some(rest) = trimmed
                    .strip_prefix("pub async fn ")
                    .or_else(|| trimmed.strip_prefix("pub fn "))
                {
                    if let Some(name) = rest.split('(').next() {
                        names.push(name.trim().to_string());
                    }
                }
                break;
            }
        }
        names
    }

    #[test]
    fn command_scan_covers_all_model_and_config_commands() {
        let sources = [
            include_str!("commands/settings.rs"),
            include_str!("commands/system.rs"),
            include_str!("commands/window.rs"),
            include_str!("commands/models.rs"),
            include_str!("commands/configs.rs"),
        ];
        let mut names = Vec::new();
        for source in sources {
            names.extend(collect_command_names(source));
        }
        for expected in [
            "scan_models",
            "add_model_file",
            "list_models",
            "list_configs",
            "save_config",
            "delete_config",
            "clone_config",
        ] {
            assert!(
                names.iter().any(|name| name == expected),
                "命令扫描缺少 {expected}（检查 #[tauri::command] 标注或扫描源列表）"
            );
        }
    }

    #[test]
    fn every_annotated_command_is_registered_in_invoke_handler() {
        let sources = [
            include_str!("commands/settings.rs"),
            include_str!("commands/system.rs"),
            include_str!("commands/window.rs"),
            include_str!("commands/models.rs"),
            include_str!("commands/configs.rs"),
        ];
        let mut names = Vec::new();
        for source in sources {
            names.extend(collect_command_names(source));
        }
        assert!(!names.is_empty(), "命令扫描结果不应为空");

        let lib_source = include_str!("lib.rs");
        for name in names {
            let registration = format!("::{name},");
            assert!(
                lib_source.contains(&registration),
                "命令 {name} 未在 invoke_handler 注册"
            );
        }
    }
}
