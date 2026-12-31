//! 日志文件写入、行抽干与尾部读取。
//!
//! 子进程 stdout/stderr 必须持续抽干：超长行只保留前缀到上限，余下字节丢弃但继续
//! 读到换行/EOF，避免管道写满阻塞子进程。

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

use tokio::io::AsyncReadExt;
use tokio::io::{AsyncRead, AsyncSeekExt};

/// 单行最多保留的字节数，超过部分丢弃。
pub const MAX_LOG_LINE_BYTES: usize = 8 * 1024;
pub const DEFAULT_LOG_TAIL_LINES: u32 = 200;
pub const MAX_LOG_TAIL_LINES: u32 = 5000;

/// 日志行统一格式：`[Unix 毫秒] 原始内容`。
pub fn format_log_line(line: &str, timestamp_ms: i64) -> String {
    format!("[{timestamp_ms}] {line}")
}

/// 打开（或创建）日志文件用于追加写入。
pub fn open_log_file_sync(path: &Path) -> Result<File, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建日志目录失败 {}：{e}", parent.display()))?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("打开日志文件失败 {}：{e}", path.display()))
}

/// 逐行读取流并回调；遇到换行或 EOF 结束当前行。
pub async fn drain_lines<R, F>(
    mut reader: R,
    max_line_bytes: usize,
    mut on_line: F,
) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    F: FnMut(String),
{
    let cap = max_line_bytes.max(1);
    let mut buf = [0u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    let mut discarding = false;

    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        for &byte in &buf[..n] {
            if byte == b'\n' {
                let text = String::from_utf8_lossy(&line)
                    .trim_end_matches('\r')
                    .to_string();
                on_line(text);
                line.clear();
                discarding = false;
            } else if !discarding {
                if line.len() < cap {
                    line.push(byte);
                } else {
                    // 超出上限的部分丢弃，但继续消费直到换行，保证读取不中断。
                    discarding = true;
                }
            }
        }
    }

    if !line.is_empty() {
        let text = String::from_utf8_lossy(&line)
            .trim_end_matches('\r')
            .to_string();
        on_line(text);
    }
    Ok(())
}

/// 写入一条已格式化好的日志行并刷新。
pub fn write_formatted_line(file: &mut File, formatted: &str) -> Result<(), String> {
    writeln!(file, "{formatted}")
        .and_then(|_| file.flush())
        .map_err(|e| format!("写入日志文件失败：{e}"))
}

/// 追加一行并带上时间戳前缀。
pub fn append_line(file: &mut File, line: &str, timestamp_ms: i64) -> Result<(), String> {
    let formatted = format_log_line(line, timestamp_ms);
    write_formatted_line(file, &formatted)
}

/// 读取日志文件最后 `max_lines` 行（从文件尾部按块倒读，避免载入整个大文件）。
pub async fn read_log_tail(path: &Path, max_lines: u32) -> Result<Vec<String>, String> {
    let limit = if max_lines == 0 {
        DEFAULT_LOG_TAIL_LINES
    } else {
        max_lines.min(MAX_LOG_TAIL_LINES)
    } as usize;

    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|e| format!("无法打开日志文件 {}：{e}", path.display()))?;
    let len = file
        .metadata()
        .await
        .map_err(|e| format!("无法读取日志文件大小 {}：{e}", path.display()))?
        .len();
    if len == 0 {
        return Ok(Vec::new());
    }

    const CHUNK: u64 = 8192;
    let mut position = len;
    let mut collected: Vec<u8> = Vec::new();
    let mut newline_count = 0usize;
    while position > 0 && newline_count <= limit {
        let read_size = CHUNK.min(position);
        position -= read_size;
        file.seek(std::io::SeekFrom::Start(position))
            .await
            .map_err(|e| format!("读取日志文件失败：{e}"))?;
        let mut chunk = vec![0u8; read_size as usize];
        file.read_exact(&mut chunk)
            .await
            .map_err(|e| format!("读取日志文件失败：{e}"))?;
        newline_count += chunk.iter().filter(|&&b| b == b'\n').count();
        chunk.extend_from_slice(&collected);
        collected = chunk;
    }

    let text = String::from_utf8_lossy(&collected);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.len() > limit {
        lines = lines.split_off(lines.len() - limit);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_prefixes_unix_millis() {
        assert_eq!(format_log_line("hello", 1234567890), "[1234567890] hello");
    }

    #[tokio::test]
    async fn drain_lines_splits_crlf_and_truncates_overlong_line_but_keeps_reading() {
        let long = "x".repeat(100);
        let input = format!("first\r\n{long}\nlast\n");
        let mut lines = Vec::new();
        drain_lines(input.as_bytes(), 16, |line| lines.push(line))
            .await
            .unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "first");
        assert_eq!(lines[1], "x".repeat(16), "超长行应截断到上限");
        assert_eq!(lines[2], "last", "超长行之后的行必须继续读取");
    }

    #[tokio::test]
    async fn drain_lines_flushes_trailing_line_without_newline_and_lossy_utf8() {
        let mut data = b"no-newline".to_vec();
        data.push(0xff);
        data.push(b'\n');
        data.extend_from_slice(b"tail");
        let mut lines = Vec::new();
        drain_lines(data.as_slice(), MAX_LOG_LINE_BYTES, |line| lines.push(line))
            .await
            .unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("no-newline"));
        assert_eq!(lines[1], "tail");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn large_child_output_is_drained_so_process_exits_within_timeout() {
        use std::process::Stdio;
        use tokio::process::Command;

        // 3000 行、远超 Windows 管道 4KB 容量：若不持续抽干，子进程会阻塞在 write 直到超时。
        let mut child = Command::new("cmd.exe")
            .args([
                "/C",
                "for /L %i in (1,1,3000) do @echo line-%i-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();

        let mut out_lines = 0usize;
        let mut err_lines = 0usize;
        let drain_out = drain_lines(stdout, MAX_LOG_LINE_BYTES, |_| out_lines += 1);
        let drain_err = drain_lines(stderr, MAX_LOG_LINE_BYTES, |_| err_lines += 1);
        let wait = async {
            let (out, err, status) = tokio::join!(drain_out, drain_err, child.wait());
            out.unwrap();
            err.unwrap();
            status.unwrap()
        };
        let status = tokio::time::timeout(std::time::Duration::from_secs(10), wait)
            .await
            .expect("子进程输出未被持续抽干，导致管道阻塞超时");
        assert!(status.success());
        assert_eq!(out_lines, 3000, "所有 stdout 行都应被抽干");
        assert_eq!(err_lines, 0);
    }

    #[tokio::test]
    async fn append_line_writes_timestamp_and_read_tail_returns_last_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("1.log");
        let mut file = open_log_file_sync(&path).unwrap();
        for index in 1..=500 {
            append_line(&mut file, &format!("line-{index}"), 1000 + index as i64).unwrap();
        }
        drop(file);

        let tail = read_log_tail(&path, 200).await.unwrap();
        assert_eq!(tail.len(), 200);
        assert_eq!(tail.first().unwrap(), "[1301] line-301");
        assert_eq!(tail.last().unwrap(), "[1500] line-500");

        let all = read_log_tail(&path, 1000).await.unwrap();
        assert_eq!(all.len(), 500);
        assert_eq!(all.first().unwrap(), "[1001] line-1");

        let zero = read_log_tail(&path, 0).await.unwrap();
        assert_eq!(zero.len(), 200, "0 行时回退默认 200 行");

        let empty = dir.path().join("empty.log");
        std::fs::write(&empty, b"").unwrap();
        assert!(read_log_tail(&empty, 200).await.unwrap().is_empty());

        let err = read_log_tail(&dir.path().join("missing.log"), 200)
            .await
            .unwrap_err();
        assert!(err.contains("无法打开日志文件"), "实际错误：{err}");
    }
}
