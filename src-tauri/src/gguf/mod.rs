//! GGUF 元数据解析、量化标签映射与模型文件发现（含分片模型合并）。

mod discover;
mod estimate;
mod parser;
#[cfg(test)]
pub(crate) mod test_util;

pub use discover::{
    discover_models, inspect_model_file, parse_shard_name, DiscoveredModel, ShardPattern,
};
pub use estimate::{
    bytes_per_param, estimate_param_size_b, estimate_vram_bytes, quant_label, quant_type_label,
    MIN_VRAM_OVERHEAD_BYTES, UNKNOWN_BYTES_PER_PARAM, VRAM_OVERHEAD_RATIO_DIVISOR,
};
pub use parser::{parse_gguf_file, GgufMetadata};
