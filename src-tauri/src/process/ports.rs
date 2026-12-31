//! 端口池分配：从设置范围里取第一个未被占用且未被本应用其他服务占用的端口。

use std::collections::HashSet;
use std::net::TcpListener;

/// 纯函数选择端口：`is_taken` 判定端口是否不可用，便于单测注入冲突集合。
pub fn pick_port(
    start: u16,
    end: u16,
    is_taken: impl Fn(u16) -> bool,
) -> Result<u16, String> {
    if start == 0 || end == 0 {
        return Err("端口范围必须在 1–65535 之间".to_string());
    }
    if start > end {
        return Err("端口范围起始值不能大于结束值".to_string());
    }
    for port in start..=end {
        if !is_taken(port) {
            return Ok(port);
        }
    }
    Err(format!("端口范围 {start}–{end} 内没有可用端口"))
}

/// TCP 探测：能绑定 127.0.0.1:port 视为端口空闲。
pub fn is_port_bindable(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

/// 在端口范围内分配端口，跳过本应用已占用的端口并用 TCP 探测校验。
pub async fn allocate_port(
    start: u16,
    end: u16,
    reserved: &HashSet<u16>,
) -> Result<u16, String> {
    let reserved = reserved.clone();
    tokio::task::spawn_blocking(move || {
        pick_port(start, end, |port| {
            reserved.contains(&port) || !is_port_bindable(port)
        })
    })
    .await
    .map_err(|e| format!("端口探测任务失败：{e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_closed_loopback_port() -> u16 {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    }

    #[test]
    fn pick_port_skips_ports_taken_by_other_apps_or_reserved_by_us() {
        // 模拟 9931 被外部占用、9932 被本应用其它服务占用，应选 9933。
        let port = pick_port(9931, 9935, |candidate| candidate == 9931 || candidate == 9932)
            .unwrap();
        assert_eq!(port, 9933);

        // 起始端口空闲时直接选它（保证低端优先）。
        assert_eq!(pick_port(9931, 9935, |_| false).unwrap(), 9931);
    }

    #[test]
    fn pick_port_reports_exhaustion_and_invalid_ranges() {
        let err = pick_port(9931, 9932, |_| true).unwrap_err();
        assert!(err.contains("没有可用端口"), "实际错误：{err}");
        assert!(pick_port(9940, 9931, |_| false).unwrap_err().contains("起始值"));
        assert!(pick_port(0, 9931, |_| false).unwrap_err().contains("1–65535"));
    }

    #[test]
    fn tcp_probe_detects_conflict_and_release() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(
            !is_port_bindable(port),
            "已被监听器占用的端口应探测为不可用"
        );
        drop(listener);
        assert!(is_port_bindable(port), "释放后的端口应可用");
    }

    #[tokio::test]
    async fn allocate_port_skips_reserved_and_occupied_ports() {
        let busy_listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy_port = busy_listener.local_addr().unwrap().port();

        let err = allocate_port(busy_port, busy_port, &HashSet::new())
            .await
            .unwrap_err();
        assert!(err.contains("没有可用端口"), "实际错误：{err}");

        let free_port = fresh_closed_loopback_port();
        let reserved = HashSet::from([free_port]);
        let err = allocate_port(free_port, free_port, &reserved)
            .await
            .unwrap_err();
        assert!(err.contains("没有可用端口"), "被本应用预留的端口应跳过");

        drop(busy_listener);
        let allocated = allocate_port(free_port, free_port, &HashSet::new())
            .await
            .unwrap();
        assert_eq!(allocated, free_port);
    }
}
