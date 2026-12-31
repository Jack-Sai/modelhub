use super::parser::GgufMetadata;

/// 估算显存的固定安全余量下限（512 MiB）。
pub const MIN_VRAM_OVERHEAD_BYTES: u64 = 512 * 1024 * 1024;
/// 额外按文件大小 10% 预留运行时缓冲。
pub const VRAM_OVERHEAD_RATIO_DIVISOR: u64 = 10;
/// 未知量化时使用的保守每参数字节数。
pub const UNKNOWN_BYTES_PER_PARAM: f64 = 0.6;

/// 把 llama.cpp 的 `general.file_type` 映射为可读量化标签。
///
/// 依据：llama.cpp `include/llama.h` 的 `enum llama_ftype`（2026-12 master）：
/// 39=NVFP4、40=Q1_0、41=Q2_0、42=F8_E4M3、143=PTQ1_0；
/// 4–6、33–35 已被移除，不再映射，未知值走 `quant_type_label` 兜底。
pub fn quant_label(file_type: u32) -> Option<&'static str> {
    match file_type {
        0 => Some("F32"),
        1 => Some("F16"),
        2 => Some("Q4_0"),
        3 => Some("Q4_1"),
        7 => Some("Q8_0"),
        8 => Some("Q5_0"),
        9 => Some("Q5_1"),
        10 => Some("Q2_K"),
        11 => Some("Q3_K_S"),
        12 => Some("Q3_K_M"),
        13 => Some("Q3_K_L"),
        14 => Some("Q4_K_S"),
        15 => Some("Q4_K_M"),
        16 => Some("Q5_K_S"),
        17 => Some("Q5_K_M"),
        18 => Some("Q6_K"),
        19 => Some("IQ2_XXS"),
        20 => Some("IQ2_XS"),
        21 => Some("Q2_K_S"),
        22 => Some("IQ3_XS"),
        23 => Some("IQ3_XXS"),
        24 => Some("IQ1_S"),
        25 => Some("IQ4_NL"),
        26 => Some("IQ3_S"),
        27 => Some("IQ3_M"),
        28 => Some("IQ2_S"),
        29 => Some("IQ2_M"),
        30 => Some("IQ4_XS"),
        31 => Some("IQ1_M"),
        32 => Some("BF16"),
        36 => Some("TQ1_0"),
        37 => Some("TQ2_0"),
        38 => Some("MXFP4_MOE"),
        39 => Some("NVFP4"),
        40 => Some("Q1_0"),
        41 => Some("Q2_0"),
        42 => Some("F8_E4M3"),
        143 => Some("PTQ1_0"),
        _ => None,
    }
}

/// 量化显示标签：已知值映射为短标签，未知值保留原始编号，避免误标或只显示空白。
pub fn quant_type_label(file_type: u32) -> String {
    match quant_label(file_type) {
        Some(label) => label.to_string(),
        None => format!("未知（FTYPE {file_type}）"),
    }
}

/// 保守估算显存：文件大小 + max(512 MiB, 文件大小 / 10)。
pub fn estimate_vram_bytes(file_size_bytes: u64) -> u64 {
    let ratio_overhead = file_size_bytes / VRAM_OVERHEAD_RATIO_DIVISOR;
    file_size_bytes.saturating_add(ratio_overhead.max(MIN_VRAM_OVERHEAD_BYTES))
}

/// 每参数字节数取偏低值：宁可高估参数规模，也不让资源评估偏乐观。
pub fn bytes_per_param(quant_label: Option<&str>) -> f64 {
    let Some(label) = quant_label else {
        return UNKNOWN_BYTES_PER_PARAM;
    };
    match label {
        "F32" => 4.0,
        "F16" | "BF16" => 2.0,
        "Q8_0" => 1.0,
        "Q6_K" => 0.80,
        "Q5_0" | "Q5_1" | "Q5_K_S" | "Q5_K_M" => 0.68,
        "Q4_0" | "Q4_1" | "Q4_K_S" | "Q4_K_M" | "IQ4_NL" | "IQ4_XS" | "MXFP4_MOE"
        | "NVFP4" => 0.55,
        "Q3_K_S" | "Q3_K_M" | "Q3_K_L" | "IQ3_XXS" | "IQ3_XS" | "IQ3_S" | "IQ3_M" => 0.42,
        "Q2_K" | "Q2_K_S" | "IQ2_XXS" | "IQ2_XS" | "IQ2_S" | "IQ2_M" | "Q2_0" | "TQ2_0" => 0.32,
        "IQ1_S" | "IQ1_M" | "Q1_0" | "TQ1_0" | "PTQ1_0" => 0.25,
        "F8_E4M3" => 1.0,
        _ => UNKNOWN_BYTES_PER_PARAM,
    }
}

/// 参数规模（十亿）：优先按 block_count × embedding_length 推断；
/// 缺元数据时用 文件大小 / 每参数字节数 保守估算并标记 `estimated = true`。
pub fn estimate_param_size_b(
    metadata: &GgufMetadata,
    file_size_bytes: u64,
    quant: Option<&str>,
) -> Option<(f64, bool)> {
    if let (Some(blocks), Some(embedding)) = (metadata.block_count, metadata.embedding_length) {
        if blocks > 0 && embedding > 0 {
            let params = 12.0 * blocks as f64 * (embedding as f64).powi(2);
            if params.is_finite() && params > 0.0 {
                return Some((params / 1e9, false));
            }
        }
    }

    let bpp = bytes_per_param(quant);
    let params = file_size_bytes as f64 / bpp;
    if params.is_finite() && params > 0.0 {
        Some((params / 1e9, true))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quant_labels_follow_llama_cpp_file_type_enum() {
        assert_eq!(quant_label(0), Some("F32"));
        assert_eq!(quant_label(1), Some("F16"));
        assert_eq!(quant_label(2), Some("Q4_0"));
        // llama.cpp 枚举：7 = Q8_0，8 = Q5_0（需求示例里的 8 → Q8_0 是笔误，按实际枚举映射）
        assert_eq!(quant_label(7), Some("Q8_0"));
        assert_eq!(quant_label(8), Some("Q5_0"));
        assert_eq!(quant_label(15), Some("Q4_K_M"));
        assert_eq!(quant_label(32), Some("BF16"));
        assert_eq!(quant_label(38), Some("MXFP4_MOE"));
        assert_eq!(quant_label(39), Some("NVFP4"));
        assert_eq!(quant_label(40), Some("Q1_0"));
        assert_eq!(quant_label(41), Some("Q2_0"));
        assert_eq!(quant_label(42), Some("F8_E4M3"));
        assert_eq!(quant_label(143), Some("PTQ1_0"));
        // 当前 llama.h 已注释/移除的旧编号不得误映射。
        for removed in [4, 5, 6, 33, 34, 35] {
            assert_eq!(quant_label(removed), None, "FTYPE {removed} 已移除，不应映射");
        }
        assert_eq!(quant_label(999), None);
        assert_eq!(quant_type_label(7), "Q8_0");
        assert_eq!(quant_type_label(999), "未知（FTYPE 999）");
    }

    #[test]
    fn vram_estimate_adds_at_least_512mib_and_otherwise_ten_percent() {
        let one_gib = 1024u64.pow(3);
        assert_eq!(
            estimate_vram_bytes(one_gib),
            one_gib + MIN_VRAM_OVERHEAD_BYTES
        );

        let twenty_gib = 20 * one_gib;
        assert_eq!(
            estimate_vram_bytes(twenty_gib),
            twenty_gib + twenty_gib / 10
        );
    }

    #[test]
    fn metadata_derived_param_size_is_not_marked_estimated() {
        let meta = GgufMetadata {
            block_count: Some(32),
            embedding_length: Some(4096),
            ..Default::default()
        };
        let (size_b, estimated) = estimate_param_size_b(&meta, 4_000_000_000, Some("Q4_K_M")).unwrap();
        assert!((size_b - 6.442_450_944).abs() < 1e-9);
        assert!(!estimated);
    }

    #[test]
    fn fallback_param_size_uses_file_size_over_bytes_per_param_and_is_marked_estimated() {
        let meta = GgufMetadata::default();
        let file_size = 4_000_000_000u64;
        let (size_b, estimated) = estimate_param_size_b(&meta, file_size, Some("Q4_K_M")).unwrap();
        assert!((size_b - (file_size as f64 / 0.55 / 1e9)).abs() < 1e-9);
        assert!(estimated, "缺元数据时必须标记为估算");

        let (unknown_b, unknown_estimated) = estimate_param_size_b(&meta, file_size, None).unwrap();
        assert!((unknown_b - (file_size as f64 / UNKNOWN_BYTES_PER_PARAM / 1e9)).abs() < 1e-9);
        assert!(unknown_estimated);
    }
}
