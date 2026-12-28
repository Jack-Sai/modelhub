use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub const GGUF_MAGIC: &[u8; 4] = b"GGUF";
const SUPPORTED_VERSIONS: std::ops::RangeInclusive<u32> = 1..=3;
const MAX_STRING_LEN: u64 = 16 * 1024 * 1024;
const MAX_ARRAY_ELEMENTS: u64 = 32_000_000;

// GGUF 值类型编号（见 ggml/gguf 规范）。
const TYPE_UINT8: u32 = 0;
const TYPE_INT8: u32 = 1;
const TYPE_UINT16: u32 = 2;
const TYPE_INT16: u32 = 3;
const TYPE_UINT32: u32 = 4;
const TYPE_INT32: u32 = 5;
const TYPE_FLOAT32: u32 = 6;
const TYPE_BOOL: u32 = 7;
const TYPE_STRING: u32 = 8;
const TYPE_ARRAY: u32 = 9;
const TYPE_UINT64: u32 = 10;
const TYPE_INT64: u32 = 11;
const TYPE_FLOAT64: u32 = 12;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GgufMetadata {
    pub architecture: Option<String>,
    pub file_type: Option<u32>,
    pub context_length: Option<u64>,
    pub block_count: Option<u64>,
    pub embedding_length: Option<u64>,
    pub tokenizer_model: Option<String>,
}

/// 读取 GGUF 头部元数据；只读文件，不修改内容。
pub fn parse_gguf_file(path: &Path) -> Result<GgufMetadata, String> {
    let file = File::open(path)
        .map_err(|e| format!("无法打开 GGUF 文件 {}：{e}", path.display()))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("无法读取 GGUF 文件大小 {}：{e}", path.display()))?
        .len();
    let mut reader = BufReader::new(file);
    parse_gguf_reader(&mut reader, file_len)
}

fn read_exact_ctx<R: Read>(reader: &mut R, buf: &mut [u8], what: &str) -> Result<(), String> {
    reader
        .read_exact(buf)
        .map_err(|e| format!("GGUF 文件损坏或被截断（{what}）：{e}"))
}

fn read_u32<R: Read>(reader: &mut R, what: &str) -> Result<u32, String> {
    let mut buf = [0u8; 4];
    read_exact_ctx(reader, &mut buf, what)?;
    Ok(u32::from_le_bytes(buf))
}

fn read_u64<R: Read>(reader: &mut R, what: &str) -> Result<u64, String> {
    let mut buf = [0u8; 8];
    read_exact_ctx(reader, &mut buf, what)?;
    Ok(u64::from_le_bytes(buf))
}

fn read_count<R: Read>(reader: &mut R, version: u32, what: &str) -> Result<u64, String> {
    // GGUF v1 的计数与字符串长度是 u32，v2 起改为 u64。
    if version == 1 {
        Ok(read_u32(reader, what)? as u64)
    } else {
        read_u64(reader, what)
    }
}

fn read_string<R: Read>(reader: &mut R, version: u32, what: &str) -> Result<String, String> {
    let len = read_count(reader, version, what)?;
    if len > MAX_STRING_LEN {
        return Err(format!(
            "GGUF 元数据字符串长度异常（{len} 字节，{what}）"
        ));
    }
    let mut buf = vec![0u8; len as usize];
    read_exact_ctx(reader, &mut buf, what)?;
    String::from_utf8(buf).map_err(|_| format!("GGUF 元数据字符串不是合法 UTF-8（{what}）"))
}

fn fixed_type_size(value_type: u32) -> Option<u64> {
    match value_type {
        TYPE_UINT8 | TYPE_INT8 | TYPE_BOOL => Some(1),
        TYPE_UINT16 | TYPE_INT16 => Some(2),
        TYPE_UINT32 | TYPE_INT32 | TYPE_FLOAT32 => Some(4),
        TYPE_UINT64 | TYPE_INT64 | TYPE_FLOAT64 => Some(8),
        _ => None,
    }
}

fn skip_bytes<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    offset: u64,
    what: &str,
) -> Result<(), String> {
    let position = reader
        .stream_position()
        .map_err(|e| format!("GGUF 文件损坏或被截断（{what}）：{e}"))?;
    if position.saturating_add(offset) > file_len {
        return Err(format!("GGUF 文件损坏或被截断（{what}）"));
    }
    reader
        .seek(SeekFrom::Current(offset as i64))
        .map_err(|e| format!("GGUF 文件损坏或被截断（{what}）：{e}"))?;
    Ok(())
}

fn skip_string<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    version: u32,
    what: &str,
) -> Result<(), String> {
    let len = read_count(reader, version, what)?;
    if len > MAX_STRING_LEN {
        return Err(format!(
            "GGUF 元数据字符串长度异常（{len} 字节，{what}）"
        ));
    }
    skip_bytes(reader, file_len, len, what)
}

fn skip_value<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
    version: u32,
    value_type: u32,
    key: &str,
) -> Result<(), String> {
    if let Some(size) = fixed_type_size(value_type) {
        return skip_bytes(reader, file_len, size, key);
    }
    match value_type {
        TYPE_STRING => skip_string(reader, file_len, version, key),
        TYPE_ARRAY => {
            let element_type = read_u32(reader, key)?;
            let count = read_count(reader, version, key)?;
            if count > MAX_ARRAY_ELEMENTS {
                return Err(format!(
                    "GGUF 元数据数组元素数量异常（{count}，键 {key}）"
                ));
            }
            if let Some(size) = fixed_type_size(element_type) {
                let total = count
                    .checked_mul(size)
                    .ok_or_else(|| format!("GGUF 元数据数组长度溢出（键 {key}）"))?;
                skip_bytes(reader, file_len, total, key)
            } else if element_type == TYPE_STRING {
                for _ in 0..count {
                    skip_string(reader, file_len, version, key)?;
                }
                Ok(())
            } else if element_type == TYPE_ARRAY {
                Err(format!("GGUF 元数据包含不支持的嵌套数组（键 {key}）"))
            } else {
                Err(format!(
                    "GGUF 元数据包含未知值类型：{element_type}（键 {key}）"
                ))
            }
        }
        other => Err(format!("GGUF 元数据包含未知值类型：{other}（键 {key}）")),
    }
}

fn read_integer<R: Read>(
    reader: &mut R,
    value_type: u32,
    key: &str,
) -> Result<u64, String> {
    let value: i128 = match value_type {
        TYPE_UINT8 => read_u8(reader, key)? as i128,
        TYPE_INT8 => read_u8(reader, key)? as i8 as i128,
        TYPE_UINT16 => read_u16(reader, key)? as i128,
        TYPE_INT16 => read_u16(reader, key)? as i16 as i128,
        TYPE_UINT32 => read_u32(reader, key)? as i128,
        TYPE_INT32 => read_u32(reader, key)? as i32 as i128,
        TYPE_UINT64 => read_u64(reader, key)? as i128,
        TYPE_INT64 => read_u64(reader, key)? as i64 as i128,
        other => {
            return Err(format!(
                "GGUF 元数据键 {key} 的值类型不是整数（类型 {other}）"
            ));
        }
    };
    u64::try_from(value).map_err(|_| format!("GGUF 元数据键 {key} 的值为负数"))
}

fn read_u8<R: Read>(reader: &mut R, what: &str) -> Result<u8, String> {
    let mut buf = [0u8; 1];
    read_exact_ctx(reader, &mut buf, what)?;
    Ok(buf[0])
}

fn read_u16<R: Read>(reader: &mut R, what: &str) -> Result<u16, String> {
    let mut buf = [0u8; 2];
    read_exact_ctx(reader, &mut buf, what)?;
    Ok(u16::from_le_bytes(buf))
}

fn is_needed_key(key: &str) -> bool {
    matches!(
        key,
        "general.architecture"
            | "general.file_type"
            | "tokenizer.ggml.model"
    ) || key.ends_with(".context_length")
        || key.ends_with(".block_count")
        || key.ends_with(".embedding_length")
}

fn parse_gguf_reader<R: Read + Seek>(
    reader: &mut R,
    file_len: u64,
) -> Result<GgufMetadata, String> {
    let mut magic = [0u8; 4];
    read_exact_ctx(reader, &mut magic, "文件头")?;
    if &magic != GGUF_MAGIC {
        return Err("不是有效的 GGUF 文件：magic 不匹配（应为 GGUF）".to_string());
    }

    let version = read_u32(reader, "版本号")?;
    if !SUPPORTED_VERSIONS.contains(&version) {
        return Err(format!("不支持的 GGUF 版本：{version}（仅支持 1–3）"));
    }

    // tensor_count 对元数据解析无用，但必须读掉以保证后续偏移正确。
    let _tensor_count = read_count(reader, version, "张量数量")?;
    let kv_count = read_count(reader, version, "元数据数量")?;
    if kv_count > 1_000_000 {
        return Err(format!("GGUF 元数据条目数量异常（{kv_count}）"));
    }

    let mut metadata = GgufMetadata::default();
    // 键顺序不保证，先收集候选，最后按 architecture 前缀择优。
    let mut context_candidates: Vec<(String, u64)> = Vec::new();
    let mut block_candidates: Vec<(String, u64)> = Vec::new();
    let mut embedding_candidates: Vec<(String, u64)> = Vec::new();

    for index in 0..kv_count {
        let key = read_string(reader, version, "元数据键")?;
        let value_type = read_u32(reader, "元数据值类型")?;

        if !is_needed_key(&key) {
            skip_value(reader, file_len, version, value_type, &key)?;
            continue;
        }

        match key.as_str() {
            "general.architecture" => {
                if value_type != TYPE_STRING {
                    return Err(format!(
                        "GGUF 元数据键 {key} 的值类型不是字符串（类型 {value_type}）"
                    ));
                }
                metadata.architecture = Some(read_string(reader, version, &key)?);
            }
            "general.file_type" => {
                let raw = read_integer(reader, value_type, &key)?;
                metadata.file_type = Some(u32::try_from(raw).map_err(|_| {
                    format!("GGUF 元数据键 {key} 超出 u32 范围：{raw}")
                })?);
            }
            "tokenizer.ggml.model" => {
                if value_type != TYPE_STRING {
                    return Err(format!(
                        "GGUF 元数据键 {key} 的值类型不是字符串（类型 {value_type}）"
                    ));
                }
                metadata.tokenizer_model = Some(read_string(reader, version, &key)?);
            }
            _ => {
                let value = read_integer(reader, value_type, &key)?;
                if key.ends_with(".context_length") {
                    context_candidates.push((key, value));
                } else if key.ends_with(".block_count") {
                    block_candidates.push((key, value));
                } else {
                    embedding_candidates.push((key, value));
                }
            }
        }

        if index + 1 == kv_count {
            break;
        }
    }

    let pick = |candidates: Vec<(String, u64)>| -> Option<u64> {
        if let Some(arch) = metadata.architecture.as_deref() {
            let prefix = format!("{arch}.");
            if let Some((_, value)) = candidates.iter().find(|(key, _)| key.starts_with(&prefix)) {
                return Some(*value);
            }
        }
        candidates.first().map(|(_, value)| *value)
    };

    metadata.context_length = pick(context_candidates);
    metadata.block_count = pick(block_candidates);
    metadata.embedding_length = pick(embedding_candidates);
    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::test_util::{build_gguf_bytes, write_gguf_file, TestGguf};

    #[test]
    fn parses_required_metadata_and_skips_arrays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.gguf");
        let meta = TestGguf {
            architecture: Some("llama".into()),
            file_type: Some(15),
            context_length: Some(8192),
            block_count: Some(32),
            embedding_length: Some(4096),
            tokenizer_model: Some("gpt2".into()),
        };
        write_gguf_file(&path, &meta);

        let parsed = parse_gguf_file(&path).unwrap();
        assert_eq!(parsed.architecture.as_deref(), Some("llama"));
        assert_eq!(parsed.file_type, Some(15));
        assert_eq!(parsed.context_length, Some(8192));
        assert_eq!(parsed.block_count, Some(32));
        assert_eq!(parsed.embedding_length, Some(4096));
        assert_eq!(parsed.tokenizer_model.as_deref(), Some("gpt2"));
    }

    #[test]
    fn parses_gguf_v1_with_32bit_lengths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v1.gguf");
        let bytes = build_gguf_bytes(
            1,
            &TestGguf {
                architecture: Some("qwen2".into()),
                file_type: Some(8),
                context_length: Some(32768),
                block_count: Some(28),
                embedding_length: Some(3584),
                tokenizer_model: None,
            },
        );
        std::fs::write(&path, bytes).unwrap();

        let parsed = parse_gguf_file(&path).unwrap();
        assert_eq!(parsed.architecture.as_deref(), Some("qwen2"));
        assert_eq!(parsed.file_type, Some(8));
        assert_eq!(parsed.context_length, Some(32768));
    }

    #[test]
    fn rejects_non_gguf_magic_with_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fake.gguf");
        std::fs::write(&path, b"NOTGGF\x03\x00\x00\x00").unwrap();
        let err = parse_gguf_file(&path).unwrap_err();
        assert!(err.contains("不是有效的 GGUF 文件"), "实际错误：{err}");
    }

    #[test]
    fn rejects_unsupported_version_with_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.gguf");
        let bytes = build_gguf_bytes(9, &TestGguf::default());
        std::fs::write(&path, bytes).unwrap();
        let err = parse_gguf_file(&path).unwrap_err();
        assert!(err.contains("不支持的 GGUF 版本：9"), "实际错误：{err}");
    }

    #[test]
    fn rejects_truncated_header_and_metadata_with_clear_error() {
        let dir = tempfile::tempdir().unwrap();
        let short = dir.path().join("short.gguf");
        std::fs::write(&short, b"GG").unwrap();
        let err = parse_gguf_file(&short).unwrap_err();
        assert!(err.contains("损坏或被截断"), "实际错误：{err}");

        let truncated = dir.path().join("truncated.gguf");
        let mut bytes = build_gguf_bytes(
            3,
            &TestGguf {
                architecture: Some("llama".into()),
                file_type: Some(1),
                context_length: Some(4096),
                block_count: None,
                embedding_length: None,
                tokenizer_model: None,
            },
        );
        bytes.truncate(24);
        std::fs::write(&truncated, bytes).unwrap();
        let err = parse_gguf_file(&truncated).unwrap_err();
        assert!(err.contains("损坏或被截断"), "实际错误：{err}");
    }

    #[test]
    fn missing_file_reports_open_failure() {
        let dir = tempfile::tempdir().unwrap();
        let err = parse_gguf_file(&dir.path().join("missing.gguf")).unwrap_err();
        assert!(err.contains("无法打开 GGUF 文件"), "实际错误：{err}");
    }
}
