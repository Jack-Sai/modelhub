use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::estimate::{estimate_param_size_b, estimate_vram_bytes, quant_type_label};
use super::parser::{parse_gguf_file, GgufMetadata};
use crate::paths::{canonicalize_existing_dir, canonicalize_existing_file};

const SHARD_SUFFIX_LEN: usize = 15; // "-00001-of-00004"

/// 从文件名解析出的分片信息（`Model-00001-of-00004.gguf`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShardPattern {
    pub prefix: String,
    pub index: u32,
    pub total: u32,
}

/// 从模型文件提取出的完整元数据，直接对应 `models` 表字段。
#[derive(Debug, Clone, PartialEq)]
pub struct DiscoveredModel {
    pub name: String,
    pub file_path: String,
    pub file_size_bytes: i64,
    pub quant_type: Option<String>,
    pub param_size_b: Option<f64>,
    pub param_size_estimated: bool,
    pub context_length: Option<i64>,
    pub architecture: Option<String>,
    pub block_count: Option<i64>,
    pub embedding_length: Option<i64>,
    pub estimated_vram_bytes: i64,
}

fn has_gguf_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
}

fn parse_five_digits(bytes: &[u8]) -> Option<u32> {
    if bytes.len() != 5 || !bytes.iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

/// 解析 `{prefix}-00001-of-00004.gguf` 形式的分片文件名。
pub fn parse_shard_name(file_name: &str) -> Option<ShardPattern> {
    let lower = file_name.to_ascii_lowercase();
    if !lower.ends_with(".gguf") {
        return None;
    }
    let stem = &file_name[..file_name.len() - 5];
    if stem.len() <= SHARD_SUFFIX_LEN {
        return None;
    }
    let split_at = stem.len() - SHARD_SUFFIX_LEN;
    if !stem.is_char_boundary(split_at) {
        return None;
    }
    let (prefix, suffix) = stem.split_at(split_at);
    let bytes = suffix.as_bytes();
    if bytes[0] != b'-' || &bytes[6..10] != b"-of-" {
        return None;
    }
    let index = parse_five_digits(&bytes[1..6])?;
    let total = parse_five_digits(&bytes[10..15])?;
    if index == 0 || total == 0 || index > total {
        return None;
    }
    Some(ShardPattern {
        prefix: prefix.to_string(),
        index,
        total,
    })
}

fn shard_file_name(prefix: &str, index: u32, total: u32) -> String {
    format!("{prefix}-{index:05}-of-{total:05}.gguf")
}

fn to_i64(value: u64) -> Option<i64> {
    i64::try_from(value).ok()
}

fn build_discovered(
    name: String,
    file_path: String,
    file_size_bytes: u64,
    metadata: &GgufMetadata,
) -> DiscoveredModel {
    let quant_type = metadata.file_type.map(quant_type_label);
    let (param_size_b, param_size_estimated) =
        match estimate_param_size_b(metadata, file_size_bytes, quant_type.as_deref()) {
            Some((value, estimated)) => (Some(value), estimated),
            None => (None, false),
        };
    DiscoveredModel {
        name,
        file_path,
        file_size_bytes: to_i64(file_size_bytes).unwrap_or(i64::MAX),
        quant_type,
        param_size_b,
        param_size_estimated,
        context_length: metadata.context_length.and_then(to_i64),
        architecture: metadata.architecture.clone(),
        block_count: metadata.block_count.and_then(to_i64),
        embedding_length: metadata.embedding_length.and_then(to_i64),
        estimated_vram_bytes: to_i64(estimate_vram_bytes(file_size_bytes)).unwrap_or(i64::MAX),
    }
}

/// 检查单个模型文件（或分片模型的首个分片），返回合并后的模型元数据。
pub fn inspect_model_file(path: impl AsRef<Path>) -> Result<DiscoveredModel, String> {
    let normalized = canonicalize_existing_file(path)?;
    let file_name = normalized
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or_else(|| "模型路径缺少文件名".to_string())?;
    if !has_gguf_extension(&normalized) {
        return Err(format!("不是 GGUF 文件（扩展名必须为 .gguf）：{file_name}"));
    }

    if let Some(shard) = parse_shard_name(&file_name) {
        if shard.index != 1 {
            let first = shard_file_name(&shard.prefix, 1, shard.total);
            return Err(format!(
                "请选择分片模型的首个分片（{first}），而不是第 {} 个分片",
                shard.index
            ));
        }
        let parent = normalized
            .parent()
            .ok_or_else(|| format!("无法定位分片所在目录：{}", normalized.display()))?;
        let mut total_size = 0u64;
        for index in 1..=shard.total {
            let shard_path = parent.join(shard_file_name(&shard.prefix, index, shard.total));
            let metadata = std::fs::metadata(&shard_path).map_err(|_| {
                format!(
                    "分片模型不完整，缺少分片：{}",
                    shard_file_name(&shard.prefix, index, shard.total)
                )
            })?;
            if !metadata.is_file() {
                return Err(format!(
                    "分片模型不完整，缺少分片：{}",
                    shard_file_name(&shard.prefix, index, shard.total)
                ));
            }
            total_size = total_size.saturating_add(metadata.len());
        }

        let gguf_metadata = parse_gguf_file(&normalized)?;
        return Ok(build_discovered(
            shard.prefix,
            normalized.to_string_lossy().to_string(),
            total_size,
            &gguf_metadata,
        ));
    }

    let file_size = std::fs::metadata(&normalized)
        .map_err(|e| format!("无法读取模型文件大小：{e}"))?
        .len();
    let name = file_name[..file_name.len() - 5].to_string();
    let gguf_metadata = parse_gguf_file(&normalized)?;
    Ok(build_discovered(
        name,
        normalized.to_string_lossy().to_string(),
        file_size,
        &gguf_metadata,
    ))
}

fn collect_gguf_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!(
                "[ModelHub] 跳过无法读取的目录 {}：{error}",
                dir.display()
            );
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            // 不跟随目录符号链接，避免循环。
            collect_gguf_files(&path, out);
            continue;
        }
        let is_file = if file_type.is_symlink() {
            std::fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false)
        } else {
            file_type.is_file()
        };
        if is_file && has_gguf_extension(&path) {
            out.push(path);
        }
    }
}

/// 递归扫描根目录，合并分片模型并解析 GGUF 元数据；坏文件跳过并写日志，不修改任何文件。
pub fn discover_models(root_dir: impl AsRef<Path>) -> Result<Vec<DiscoveredModel>, String> {
    let root = canonicalize_existing_dir(root_dir)?;
    let mut files = Vec::new();
    collect_gguf_files(&root, &mut files);
    files.sort();

    let mut found: BTreeMap<String, DiscoveredModel> = BTreeMap::new();
    for file in files {
        let Some(file_name) = file.file_name().map(|name| name.to_string_lossy().to_string())
        else {
            continue;
        };
        // 非首个分片由首分片统一合并，这里直接跳过。
        if let Some(shard) = parse_shard_name(&file_name) {
            if shard.index != 1 {
                continue;
            }
        }
        match inspect_model_file(&file) {
            Ok(model) => {
                found.entry(model.file_path.clone()).or_insert(model);
            }
            Err(error) => {
                eprintln!(
                    "[ModelHub] 跳过无法解析的模型文件 {}：{error}",
                    file.display()
                );
            }
        }
    }

    let mut models: Vec<DiscoveredModel> = found.into_values().collect();
    models.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.file_path.cmp(&b.file_path))
    });
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::estimate::MIN_VRAM_OVERHEAD_BYTES;
    use crate::gguf::test_util::{build_gguf_bytes, write_gguf_file, TestGguf};

    fn sample_meta() -> TestGguf {
        TestGguf {
            architecture: Some("llama".into()),
            file_type: Some(15),
            context_length: Some(131072),
            block_count: Some(32),
            embedding_length: Some(4096),
            tokenizer_model: Some("gpt2".into()),
        }
    }

    #[test]
    fn parses_shard_names_and_rejects_non_shard_or_invalid_ranges() {
        let parsed = parse_shard_name("Qwen3-8B-00001-of-00004.gguf").unwrap();
        assert_eq!(
            parsed,
            ShardPattern {
                prefix: "Qwen3-8B".into(),
                index: 1,
                total: 4,
            }
        );
        assert_eq!(parse_shard_name("model.gguf"), None);
        assert_eq!(parse_shard_name("model-00002-of-00004.gguf").unwrap().index, 2);
        assert_eq!(parse_shard_name("model-00005-of-00004.gguf"), None);
        assert_eq!(parse_shard_name("model-00000-of-00004.gguf"), None);
        assert_eq!(parse_shard_name("model-00001-of-00004.bin"), None);
    }

    #[test]
    fn single_file_extracts_metadata_and_conservative_vram() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Llama-3.1-8B-Q4_K_M.gguf");
        write_gguf_file(&path, &sample_meta());

        let discovered = inspect_model_file(&path).unwrap();
        let size = std::fs::metadata(&path).unwrap().len();
        assert_eq!(discovered.name, "Llama-3.1-8B-Q4_K_M");
        assert_eq!(discovered.quant_type.as_deref(), Some("Q4_K_M"));
        assert_eq!(discovered.context_length, Some(131072));
        assert_eq!(discovered.architecture.as_deref(), Some("llama"));
        assert_eq!(discovered.block_count, Some(32));
        assert_eq!(discovered.embedding_length, Some(4096));
        assert_eq!(discovered.file_size_bytes, size as i64);
        assert!(!discovered.param_size_estimated);
        assert!((discovered.param_size_b.unwrap() - 6.442_450_944).abs() < 1e-9);
        assert_eq!(
            discovered.estimated_vram_bytes as u64,
            size + MIN_VRAM_OVERHEAD_BYTES
        );
        assert_eq!(
            discovered.file_path,
            canonicalize_existing_file(&path)
                .unwrap()
                .to_string_lossy()
        );
        assert!(!discovered.file_path.starts_with(r"\\?\"));
    }

    #[test]
    fn sharded_model_merges_into_one_entry_summing_all_shard_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Big-00001-of-00003.gguf");
        std::fs::write(&first, build_gguf_bytes(3, &sample_meta())).unwrap();
        std::fs::write(dir.path().join("Big-00002-of-00003.gguf"), vec![0u8; 2048]).unwrap();
        std::fs::write(dir.path().join("Big-00003-of-00003.gguf"), vec![0u8; 4096]).unwrap();

        let discovered = inspect_model_file(&first).unwrap();
        assert_eq!(discovered.name, "Big");
        let total = std::fs::metadata(&first).unwrap().len() + 2048 + 4096;
        assert_eq!(discovered.file_size_bytes, total as i64);

        let scanned = discover_models(dir.path()).unwrap();
        assert_eq!(scanned.len(), 1, "分片应合并为一条");
        assert_eq!(scanned[0].file_path, discovered.file_path);

        let err = inspect_model_file(dir.path().join("Big-00002-of-00003.gguf")).unwrap_err();
        assert!(err.contains("首个分片"), "实际错误：{err}");
    }

    #[test]
    fn missing_shard_is_reported_as_incomplete() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("Broken-00001-of-00002.gguf");
        write_gguf_file(&first, &sample_meta());
        let err = inspect_model_file(&first).unwrap_err();
        assert!(err.contains("分片模型不完整"), "实际错误：{err}");
    }

    #[test]
    fn scan_is_recursive_skips_corrupt_files_and_does_not_touch_files() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested").join("deeper");
        std::fs::create_dir_all(&nested).unwrap();

        let good = dir.path().join("alpha.gguf");
        write_gguf_file(&good, &sample_meta());
        let nested_good = nested.join("beta.gguf");
        write_gguf_file(
            &nested_good,
            &TestGguf {
                architecture: Some("qwen2".into()),
                file_type: Some(8),
                context_length: Some(32768),
                block_count: Some(28),
                embedding_length: Some(3584),
                tokenizer_model: None,
            },
        );
        let corrupt = dir.path().join("zzz-corrupt.gguf");
        std::fs::write(&corrupt, b"not a gguf file").unwrap();
        std::fs::write(dir.path().join("ignored.txt"), b"ignored").unwrap();

        let before_good = std::fs::read(&good).unwrap();
        let before_nested = std::fs::read(&nested_good).unwrap();

        let models = discover_models(dir.path()).unwrap();
        let names: Vec<&str> = models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "beta"]);
        assert_eq!(std::fs::read(&good).unwrap(), before_good);
        assert_eq!(std::fs::read(&nested_good).unwrap(), before_nested);
    }

    #[test]
    fn missing_metadata_falls_back_to_size_based_estimate_flag() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plain.gguf");
        let meta = TestGguf {
            architecture: Some("llama".into()),
            file_type: Some(2), // Q4_0
            context_length: Some(4096),
            block_count: None,
            embedding_length: None,
            tokenizer_model: None,
        };
        let mut bytes = build_gguf_bytes(3, &meta);
        let base_len = bytes.len() as u64;
        bytes.resize(bytes.len() + 100_000, 0);
        std::fs::write(&path, bytes).unwrap();

        let discovered = inspect_model_file(&path).unwrap();
        let expected_size = base_len + 100_000;
        assert_eq!(discovered.file_size_bytes, expected_size as i64);
        assert!(discovered.param_size_estimated);
        let expected_param = expected_size as f64 / 0.55 / 1e9;
        assert!((discovered.param_size_b.unwrap() - expected_param).abs() < 1e-9);
    }

    #[test]
    fn unknown_file_type_keeps_raw_number_label_instead_of_guessing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mystery.gguf");
        let meta = TestGguf {
            file_type: Some(99),
            ..sample_meta()
        };
        write_gguf_file(&path, &meta);

        let discovered = inspect_model_file(&path).unwrap();
        assert_eq!(discovered.quant_type.as_deref(), Some("未知（FTYPE 99）"));
        // 未知量化不得被标成任何已知格式。
        for known in ["F16", "Q4_0", "Q8_0", "Q5_0", "Q4_K_M", "BF16"] {
            assert_ne!(discovered.quant_type.as_deref(), Some(known));
        }
    }

    #[test]
    fn rejects_non_gguf_extension_and_missing_root_dir() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("model.bin");
        std::fs::write(&txt, b"x").unwrap();
        let err = inspect_model_file(&txt).unwrap_err();
        assert!(err.contains("不是 GGUF 文件"), "实际错误：{err}");

        let err = discover_models(dir.path().join("missing")).unwrap_err();
        assert!(err.contains("目录不存在"), "实际错误：{err}");
    }
}
