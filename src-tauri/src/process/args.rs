//! llama-server 参数数组构造：直接传给 Command，不经过 shell 拼接。

use crate::db::ConfigParams;

/// 高级参数的基本安全检查：拒绝控制字符与未闭合引号。
pub fn validate_advanced_arg(arg: &str) -> Result<(), String> {
    if arg.chars().any(|c| c.is_control()) {
        return Err(format!("高级参数包含控制字符：{arg:?}"));
    }

    let mut quote: Option<char> = None;
    let mut chars = arg.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            None => {
                if ch == '"' || ch == '\'' {
                    quote = Some(ch);
                }
            }
            Some('"') => {
                if ch == '\\' {
                    // 双引号内的转义只跳过下一个字符，用于判断引号是否闭合。
                    let _ = chars.next();
                } else if ch == '"' {
                    quote = None;
                }
            }
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
        }
    }
    if let Some(q) = quote {
        return Err(format!("高级参数存在未闭合的引号 {q}：{arg}"));
    }
    Ok(())
}

/// 组装 `llama-server` 参数数组（每个元素是独立 argv，不做 shell 转义/拼接）。
pub fn build_llama_server_args(
    model_path: &str,
    params: &ConfigParams,
    port: u16,
) -> Result<Vec<String>, String> {
    let mut args = vec![
        "-m".to_string(),
        model_path.to_string(),
        "--host".to_string(),
        params.host.clone(),
        "--port".to_string(),
        port.to_string(),
        "-c".to_string(),
        params.ctx_size.to_string(),
        "-ngl".to_string(),
        params.n_gpu_layers.to_string(),
        "-np".to_string(),
        params.parallel.to_string(),
        "-fa".to_string(),
        params.flash_attn.as_str().to_string(),
        "--top-p".to_string(),
        params.top_p.to_string(),
        "--cache-type-k".to_string(),
        params.cache_type_k.clone(),
        "--cache-type-v".to_string(),
        params.cache_type_v.clone(),
    ];

    if let Some(spec_type) = &params.spec_type {
        let trimmed = spec_type.trim();
        if !trimmed.is_empty() {
            args.push("--spec-type".to_string());
            args.push(trimmed.to_string());
        }
    }
    if let Some(spec_draft_n_max) = params.spec_draft_n_max {
        args.push("--spec-draft-n-max".to_string());
        args.push(spec_draft_n_max.to_string());
    }
    for arg in &params.advanced_args {
        let trimmed = arg.trim();
        if trimmed.is_empty() {
            continue;
        }
        validate_advanced_arg(trimmed)?;
        args.push(trimmed.to_string());
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ConfigParams, FlashAttn};

    fn sample_params() -> ConfigParams {
        ConfigParams {
            ctx_size: 32768,
            n_gpu_layers: 40,
            host: "127.0.0.1".into(),
            port: None,
            parallel: 2,
            flash_attn: FlashAttn::On,
            top_p: 0.9,
            cache_type_k: "f16".into(),
            cache_type_v: "q8_0".into(),
            spec_type: None,
            spec_draft_n_max: None,
            advanced_args: vec![],
        }
    }

    #[test]
    fn builds_full_argument_array_without_shell_quoting() {
        let mut params = sample_params();
        params.spec_type = Some("mtp".into());
        params.spec_draft_n_max = Some(4);
        params.advanced_args = vec!["--threads=8".into(), "--verbose".into()];

        let args = build_llama_server_args(r"C:\Models\my model.gguf", &params, 9931).unwrap();
        assert_eq!(
            args,
            vec![
                "-m",
                r"C:\Models\my model.gguf",
                "--host",
                "127.0.0.1",
                "--port",
                "9931",
                "-c",
                "32768",
                "-ngl",
                "40",
                "-np",
                "2",
                "-fa",
                "on",
                "--top-p",
                "0.9",
                "--cache-type-k",
                "f16",
                "--cache-type-v",
                "q8_0",
                "--spec-type",
                "mtp",
                "--spec-draft-n-max",
                "4",
                "--threads=8",
                "--verbose",
            ]
        );
        // 路径中的空格保持为单个 argv 元素，证明没有做 shell 拼接。
        assert_eq!(args[1], r"C:\Models\my model.gguf");
    }

    #[test]
    fn omits_optional_spec_args_and_blank_advanced_args() {
        let mut params = sample_params();
        params.advanced_args = vec!["   ".into()];
        let args = build_llama_server_args("C:\\m.gguf", &params, 9931).unwrap();
        assert!(!args.iter().any(|arg| arg == "--spec-type"));
        assert!(!args.iter().any(|arg| arg == "--spec-draft-n-max"));
        assert_eq!(args.iter().filter(|arg| arg.is_empty()).count(), 0);
        assert_eq!(args.len(), 20);
    }

    #[test]
    fn rejects_control_characters_and_unclosed_quotes_in_advanced_args() {
        assert!(validate_advanced_arg("--threads=8").is_ok());
        assert!(validate_advanced_arg("--foo=\"bar baz\"").is_ok());
        assert!(validate_advanced_arg("--foo='bar'").is_ok());
        assert!(validate_advanced_arg("--foo=\"bar\\\"baz\"").is_ok());

        let err = validate_advanced_arg("--foo\nbar").unwrap_err();
        assert!(err.contains("控制字符"), "实际错误：{err}");
        let err = validate_advanced_arg("--foo\x07").unwrap_err();
        assert!(err.contains("控制字符"), "实际错误：{err}");
        let err = validate_advanced_arg("--foo=\"bar").unwrap_err();
        assert!(err.contains("未闭合的引号"), "实际错误：{err}");
        let err = validate_advanced_arg("--foo='bar").unwrap_err();
        assert!(err.contains("未闭合的引号"), "实际错误：{err}");

        let mut params = sample_params();
        params.advanced_args = vec!["--bad=\"oops".into()];
        let err = build_llama_server_args("C:\\m.gguf", &params, 9931).unwrap_err();
        assert!(err.contains("未闭合的引号"), "实际错误：{err}");
    }
}
