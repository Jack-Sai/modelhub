use std::fmt::Display;

use tauri::WebviewWindow;
use tauri_plugin_decoration::WebviewWindowExt;

/// 激活失败时恢复原生边框并显示窗口，保证用户至少能看到可用的回退界面。
async fn restore_and_show(
    window: &WebviewWindow,
    activation_error: impl Display,
) -> Result<&'static str, String> {
    let restore_error = window.restore_decoration().await.err();
    let show_error = window.show().err();

    match (restore_error, show_error) {
        (None, None) => Ok("native"),
        (Some(restore), None) => Err(format!(
            "自定义标题栏激活失败（{activation_error}）；原生标题栏恢复失败（{restore}），但窗口已显示"
        )),
        (None, Some(show)) => Err(format!(
            "自定义标题栏激活失败（{activation_error}）；原生标题栏回退后窗口显示失败（{show}）"
        )),
        (Some(restore), Some(show)) => Err(format!(
            "自定义标题栏激活失败（{activation_error}）；原生标题栏恢复失败（{restore}）；窗口显示失败（{show}）"
        )),
    }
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
