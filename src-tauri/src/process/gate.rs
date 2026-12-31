//! 启动前的显存拦截判定。
//!
//! 与模型列表的 `estimated_vram_bytes`（仅用于展示）不同，启动拦截只用
//! `file_size_bytes + total_vram / 8 > free_vram` 这一条硬规则。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRisk {
    pub required_vram_bytes: u64,
    pub free_vram_bytes: u64,
    pub safety_margin_bytes: u64,
    pub total_vram_bytes: u64,
}

/// 安全余量 = 总显存 / 8。
pub fn safety_margin_bytes(total_vram_bytes: u64) -> u64 {
    total_vram_bytes / 8
}

/// 所需显存 = 模型文件大小 + 安全余量。
pub fn required_vram_bytes(file_size_bytes: u64, total_vram_bytes: u64) -> u64 {
    file_size_bytes.saturating_add(safety_margin_bytes(total_vram_bytes))
}

/// `required > free` 才拦截（相等时放行）。返回是否拦截及展示所需四个数字。
pub fn assess_launch(
    file_size_bytes: u64,
    total_vram_bytes: u64,
    free_vram_bytes: u64,
) -> (bool, LaunchRisk) {
    let margin = safety_margin_bytes(total_vram_bytes);
    let required = required_vram_bytes(file_size_bytes, total_vram_bytes);
    let blocked = required > free_vram_bytes;
    (
        blocked,
        LaunchRisk {
            required_vram_bytes: required,
            free_vram_bytes,
            safety_margin_bytes: margin,
            total_vram_bytes,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn safety_margin_is_one_eighth_of_total_vram() {
        assert_eq!(safety_margin_bytes(16 * GIB), 2 * GIB);
        assert_eq!(required_vram_bytes(10 * GIB, 16 * GIB), 12 * GIB);
    }

    #[test]
    fn boundary_equal_to_free_is_allowed_and_one_byte_over_is_blocked() {
        // 16 GiB 卡 → 安全余量 2 GiB；文件 10 GiB → 所需 12 GiB。
        let (blocked_equal, risk) = assess_launch(10 * GIB, 16 * GIB, 12 * GIB);
        assert!(!blocked_equal, "所需显存等于空闲显存时应放行");
        assert_eq!(risk.required_vram_bytes, 12 * GIB);
        assert_eq!(risk.free_vram_bytes, 12 * GIB);
        assert_eq!(risk.safety_margin_bytes, 2 * GIB);

        let (blocked_over, _) = assess_launch(10 * GIB, 16 * GIB, 12 * GIB - 1);
        assert!(blocked_over, "空闲比所需少 1 字节必须拦截");

        let (blocked_more, _) = assess_launch(10 * GIB, 16 * GIB, 8 * GIB);
        assert!(blocked_more);
    }

    #[test]
    fn launch_check_uses_file_size_not_list_estimated_vram() {
        // 列表 estimated_vram 会比文件大（文件 + 512MiB/10%），若误用它，这里会被拦。
        let file_size = 10 * GIB;
        let estimated_vram = file_size + 1024 * 1024 * 1024; // 11 GiB
        let free = 12 * GIB;
        assert!(estimated_vram > file_size);
        let (blocked, risk) = assess_launch(file_size, 16 * GIB, free);
        assert!(
            !blocked,
            "启动拦截按 文件大小 + total/8 = 12GiB，恰好等于空闲应放行"
        );
        assert_eq!(risk.required_vram_bytes, 12 * GIB);
    }

    #[test]
    fn zero_file_size_still_requires_safety_margin() {
        let (blocked, risk) = assess_launch(0, 16 * GIB, 2 * GIB - 1);
        assert!(blocked);
        assert_eq!(risk.required_vram_bytes, 2 * GIB);
    }
}
