//! 测试用 GGUF 文件构造器：只写文件头与元数据，不写张量数据。

use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct TestGguf {
    pub architecture: Option<String>,
    pub file_type: Option<u32>,
    pub context_length: Option<u32>,
    pub block_count: Option<u32>,
    pub embedding_length: Option<u32>,
    pub tokenizer_model: Option<String>,
}

fn push_string(out: &mut Vec<u8>, version: u32, value: &str) {
    if version == 1 {
        out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    }
    out.extend_from_slice(value.as_bytes());
}

fn push_kv_string(out: &mut Vec<u8>, version: u32, key: &str, value: &str) {
    push_string(out, version, key);
    out.extend_from_slice(&8u32.to_le_bytes());
    push_string(out, version, value);
}

fn push_kv_u32(out: &mut Vec<u8>, version: u32, key: &str, value: u32) {
    push_string(out, version, key);
    out.extend_from_slice(&4u32.to_le_bytes());
    out.extend_from_slice(&value.to_le_bytes());
}

/// 写一个字符串数组（用于验证解析器跳过非目标键与数组值）。
fn push_string_array(out: &mut Vec<u8>, version: u32, key: &str, values: &[&str]) {
    push_string(out, version, key);
    out.extend_from_slice(&9u32.to_le_bytes());
    out.extend_from_slice(&8u32.to_le_bytes());
    if version == 1 {
        out.extend_from_slice(&(values.len() as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&(values.len() as u64).to_le_bytes());
    }
    for value in values {
        push_string(out, version, value);
    }
}

pub fn build_gguf_bytes(version: u32, meta: &TestGguf) -> Vec<u8> {
    let base_count = usize::from(meta.architecture.is_some())
        + usize::from(meta.file_type.is_some())
        + usize::from(meta.tokenizer_model.is_some());
    let mut expected = 0u64;
    if meta.context_length.is_some() {
        expected += 1;
    }
    if meta.block_count.is_some() {
        expected += 1;
    }
    if meta.embedding_length.is_some() {
        expected += 1;
    }

    let arch = meta.architecture.clone().unwrap_or_else(|| "llama".to_string());
    let ctx_key = format!("{arch}.context_length");
    let blocks_key = format!("{arch}.block_count");
    let embed_key = format!("{arch}.embedding_length");

    // 总条目数 = 基础键 + 字符串数组噪声 + context/block/embed。
    let total_entries = base_count as u64 + 1 + expected;

    let mut out = Vec::new();
    out.extend_from_slice(b"GGUF");
    out.extend_from_slice(&version.to_le_bytes());
    if version == 1 {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(total_entries as u32).to_le_bytes());
    } else {
        out.extend_from_slice(&0u64.to_le_bytes());
        out.extend_from_slice(&total_entries.to_le_bytes());
    }

    if let Some(architecture) = &meta.architecture {
        push_kv_string(&mut out, version, "general.architecture", architecture);
    }
    if let Some(file_type) = meta.file_type {
        push_kv_u32(&mut out, version, "general.file_type", file_type);
    }
    if let Some(model) = &meta.tokenizer_model {
        push_kv_string(&mut out, version, "tokenizer.ggml.model", model);
    }
    push_string_array(&mut out, version, "tokenizer.ggml.tokens", &["a", "b", "c"]);
    if let Some(context_length) = meta.context_length {
        push_kv_u32(&mut out, version, &ctx_key, context_length);
    }
    if let Some(block_count) = meta.block_count {
        push_kv_u32(&mut out, version, &blocks_key, block_count);
    }
    if let Some(embedding_length) = meta.embedding_length {
        push_kv_u32(&mut out, version, &embed_key, embedding_length);
    }
    out
}

pub fn write_gguf_file(path: &Path, meta: &TestGguf) {
    std::fs::write(path, build_gguf_bytes(3, meta)).unwrap();
}
