pub mod commands;
pub mod db;
pub mod events;
pub mod gguf;
pub mod gpu;
pub mod paths;
pub mod process;
pub mod state;

use std::sync::Arc;

use tauri::{Emitter, Manager};

use process::manager::GPU_REFRESH_INTERVAL;
use process::ProcessManager;
use state::AppState;

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_decoration::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let pool = tauri::async_runtime::block_on(db::open_app_database())
                .map_err(|e| format!("初始化数据库失败: {e}"))?;
            // 上次异常退出遗留的 starting/running/stopping 记录不再对应存活进程。
            tauri::async_runtime::block_on(db::services::reconcile_stale_services(
                &pool,
                db::now_unix_ms(),
            ))
            .map_err(|e| format!("清理遗留服务记录失败: {e}"))?;

            let manager = Arc::new(ProcessManager::new_tauri(pool.clone(), app.handle().clone()));
            app.manage(AppState { pool, manager });

            // 启动即读取一次 GPU 快照，并周期性刷新以保持显存信息接近实时。
            let gpu_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    let snapshot = tokio::task::spawn_blocking(gpu::gpu_snapshot)
                        .await
                        .unwrap_or_else(|_| gpu::GpuSnapshot {
                            gpu: None,
                            gpu_count: 0,
                            gpu_error: Some("GPU 查询任务失败".to_string()),
                        });
                    let _ = gpu_app.emit(events::GPU_UPDATED, snapshot);
                    tokio::time::sleep(GPU_REFRESH_INTERVAL).await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::check_llama_server,
            commands::system::get_system_info,
            commands::window::activate_and_show,
            commands::models::scan_models,
            commands::models::add_model_file,
            commands::models::list_models,
            commands::configs::list_configs,
            commands::configs::save_config,
            commands::configs::delete_config,
            commands::configs::clone_config,
            commands::services::start_service,
            commands::services::stop_service,
            commands::services::restart_service,
            commands::services::get_service,
            commands::services::read_log_tail,
        ])
        .build(tauri::generate_context!())
        .expect("构建 ModelHub 失败");

    app.run(|app_handle, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                // 退出时终止本应用启动的全部 llama-server 进程树。
                state.manager.terminate_all_blocking();
            }
        }
    });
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

    const COMMAND_SOURCES: [&str; 6] = [
        include_str!("commands/settings.rs"),
        include_str!("commands/system.rs"),
        include_str!("commands/window.rs"),
        include_str!("commands/models.rs"),
        include_str!("commands/configs.rs"),
        include_str!("commands/services.rs"),
    ];

    fn scanned_command_names() -> Vec<String> {
        let mut names = Vec::new();
        for source in COMMAND_SOURCES {
            names.extend(collect_command_names(source));
        }
        names
    }

    #[test]
    fn command_scan_covers_all_model_and_config_commands() {
        let names = scanned_command_names();
        for expected in [
            "get_settings",
            "update_settings",
            "check_llama_server",
            "scan_models",
            "add_model_file",
            "list_models",
            "list_configs",
            "save_config",
            "delete_config",
            "clone_config",
            "start_service",
            "stop_service",
            "restart_service",
            "get_service",
            "read_log_tail",
        ] {
            assert!(
                names.iter().any(|name| name == expected),
                "命令扫描缺少 {expected}（检查 #[tauri::command] 标注或扫描源列表）"
            );
        }
    }

    #[test]
    fn every_annotated_command_is_registered_in_invoke_handler() {
        let names = scanned_command_names();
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

    #[test]
    fn window_config_and_decoration_capability_keep_overlay_titlebar_contract() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let window = &conf["app"]["windows"][0];
        assert_eq!(window["label"], "main");
        assert_eq!(window["decorations"], true);
        assert_eq!(window["visible"], false);
        assert_eq!(window["titleBarStyle"], "Overlay");
        assert_eq!(window["hiddenTitle"], true);

        // 插件样式需经自定义协议加载；CSP 必须放行插件样式源。
        let style_src = conf["app"]["security"]["csp"]["style-src"]
            .as_str()
            .unwrap_or_default();
        assert!(style_src.contains("tauri-plugin-decoration:"));
        let style_elem = conf["app"]["security"]["csp"]["style-src-elem"]
            .as_str()
            .unwrap_or_default();
        assert!(style_elem.contains("tauri-plugin-decoration:"));

        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let permissions: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect();
        for required in [
            "decoration:default",
            "core:window:allow-start-dragging",
            "core:window:allow-internal-toggle-maximize",
        ] {
            assert!(
                permissions.contains(&required),
                "capability 缺少权限 {required}"
            );
        }

        let cargo = include_str!("../Cargo.toml");
        assert!(
            cargo.contains("tauri-plugin-decoration = \"3.0.5\""),
            "Snap Layout 依赖 tauri-plugin-decoration 3.0.5，不允许静默降级"
        );
    }
}
