use std::fmt::Display;

use tauri::WebviewWindow;
use tauri_plugin_decoration::WebviewWindowExt;

/// 失败路径的日志文本与返回值。抽成纯逻辑便于单测覆盖所有组合。
struct FallbackReport {
    message: String,
    mode: Option<&'static str>,
}

impl FallbackReport {
    fn new(
        activation_error: &str,
        restore_error: Option<&str>,
        show_error: Option<&str>,
    ) -> Self {
        let message = match (restore_error, show_error) {
            (None, None) => format!(
                "自定义标题栏激活失败（{activation_error}），已恢复原生标题栏并显示窗口"
            ),
            (Some(restore), None) => format!(
                "自定义标题栏激活失败（{activation_error}）；原生标题栏恢复失败（{restore}），但窗口已显示"
            ),
            (None, Some(show)) => format!(
                "自定义标题栏激活失败（{activation_error}）；原生标题栏回退后窗口显示失败（{show}）"
            ),
            (Some(restore), Some(show)) => format!(
                "自定义标题栏激活失败（{activation_error}）；原生标题栏恢复失败（{restore}）；窗口显示失败（{show}）"
            ),
        };
        let mode = if restore_error.is_none() && show_error.is_none() {
            Some("native")
        } else {
            None
        };
        Self { message, mode }
    }

    fn into_result(self) -> Result<&'static str, String> {
        match self.mode {
            Some(mode) => Ok(mode),
            None => Err(self.message),
        }
    }
}

/// 激活失败时恢复原生边框并显示窗口，保证用户至少能看到可用的回退界面。
async fn restore_and_show(
    window: &WebviewWindow,
    activation_error: impl Display,
) -> Result<&'static str, String> {
    let activation_error = activation_error.to_string();
    let restore_error = window
        .restore_decoration()
        .await
        .err()
        .map(|error| error.to_string());
    let show_error = window.show().err().map(|error| error.to_string());

    let report = FallbackReport::new(
        &activation_error,
        restore_error.as_deref(),
        show_error.as_deref(),
    );
    // 即使回退成功也要留下日志，否则用户和开发者都看不到激活为什么没生效。
    eprintln!("[ModelHub] activate_and_show: {}", report.message);
    report.into_result()
}

/// 窗口以 visible=false 启动，前端挂载后调用本命令：先等装饰激活提交，再显示窗口。
#[tauri::command]
pub async fn activate_and_show(window: WebviewWindow) -> Result<&'static str, String> {
    if let Err(error) = window.activate_decoration().await {
        return restore_and_show(&window, error).await;
    }

    match window.show() {
        Ok(()) => Ok("custom"),
        Err(error) => restore_and_show(&window, error).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_fallback_succeeds_but_keeps_activation_reason_in_log() {
        let report = FallbackReport::new("样式表加载失败", None, None);
        assert!(report.message.contains("样式表加载失败"));
        assert!(report.message.contains("已恢复原生标题栏"));
        assert_eq!(report.into_result(), Ok("native"));
    }

    #[test]
    fn fallback_failure_reports_all_three_reasons() {
        let report = FallbackReport::new("激活超时", Some("恢复失败"), Some("显示失败"));
        assert!(report.message.contains("激活超时"));
        assert!(report.message.contains("恢复失败"));
        assert!(report.message.contains("显示失败"));
        assert!(report.into_result().is_err());
    }

    #[test]
    fn fallback_when_only_restore_fails_still_returns_error_without_native_mode() {
        let report = FallbackReport::new("激活超时", Some("恢复失败"), None);
        assert!(report.message.contains("但窗口已显示"));
        assert!(report.into_result().is_err());
    }
}
