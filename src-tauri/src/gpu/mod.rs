//! 资源检测：只读取 NVIDIA GPU（NVML），多卡时取第一张并如实返回卡数。

use serde::{Deserialize, Serialize};
use nvml_wrapper::Nvml;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub driver_version: String,
    pub cuda_version: Option<String>,
    pub total_vram_bytes: u64,
    /// 可用显存以 NVML 的 `free` 为准，不用 `total - used` 推算（WDDM 下 used 不可靠）。
    pub free_vram_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuSnapshot {
    pub gpu: Option<GpuInfo>,
    pub gpu_count: u32,
    pub gpu_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub gpu: Option<GpuInfo>,
    pub gpu_count: u32,
    pub gpu_error: Option<String>,
    pub total_ram_bytes: u64,
    pub cpu_logical_cores: u32,
}

/// NVML 把 CUDA 版本编码为 `1000 * major + 10 * minor`（如 12040 → 12.4）。
pub fn format_cuda_version(encoded: i32) -> Option<String> {
    if encoded < 0 {
        return None;
    }
    let major = encoded / 1000;
    let minor = (encoded % 1000) / 10;
    Some(format!("{major}.{minor}"))
}

/// 查询第一张 NVIDIA GPU；无显卡或驱动缺失时返回可展示的错误字符串，不 panic。
pub fn query_gpu() -> Result<(GpuInfo, u32), String> {
    let nvml = Nvml::init().map_err(|e| format!("NVML 初始化失败: {e}"))?;
    let count = nvml
        .device_count()
        .map_err(|e| format!("读取 GPU 数量失败: {e}"))?;
    if count == 0 {
        return Err("未检测到 NVIDIA GPU".to_string());
    }

    let device = nvml
        .device_by_index(0)
        .map_err(|e| format!("读取第一张 GPU 失败: {e}"))?;
    let name = device
        .name()
        .map_err(|e| format!("读取 GPU 型号失败: {e}"))?;
    let memory = device
        .memory_info()
        .map_err(|e| format!("读取显存信息失败: {e}"))?;
    let driver_version = nvml
        .sys_driver_version()
        .map_err(|e| format!("读取驱动版本失败: {e}"))?;
    let cuda_version = nvml
        .sys_cuda_driver_version()
        .ok()
        .and_then(format_cuda_version);

    Ok((
        GpuInfo {
            name,
            driver_version,
            cuda_version,
            total_vram_bytes: memory.total,
            free_vram_bytes: memory.free,
        },
        count,
    ))
}

pub fn gpu_snapshot() -> GpuSnapshot {
    match query_gpu() {
        Ok((gpu, gpu_count)) => GpuSnapshot {
            gpu: Some(gpu),
            gpu_count,
            gpu_error: None,
        },
        Err(error) => GpuSnapshot {
            gpu: None,
            gpu_count: 0,
            gpu_error: Some(error),
        },
    }
}

pub fn collect_system_info() -> SystemInfo {
    let snapshot = gpu_snapshot();
    SystemInfo {
        gpu: snapshot.gpu,
        gpu_count: snapshot.gpu_count,
        gpu_error: snapshot.gpu_error,
        total_ram_bytes: total_ram_bytes(),
        cpu_logical_cores: std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(1),
    }
}

#[cfg(windows)]
fn total_ram_bytes() -> u64 {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    // SAFETY: MEMORYSTATUSEX 是 POD，先清零再按文档填入 dwLength，指针有效。
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        status.ullTotalPhys
    } else {
        0
    }
}

#[cfg(not(windows))]
fn total_ram_bytes() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuda_driver_version_encoding_is_decoded() {
        assert_eq!(format_cuda_version(12040).as_deref(), Some("12.4"));
        assert_eq!(format_cuda_version(11020).as_deref(), Some("11.2"));
        assert_eq!(format_cuda_version(-1), None);
    }

    #[test]
    fn system_info_reports_cpu_and_memory_without_requiring_a_gpu() {
        let info = collect_system_info();
        assert!(info.cpu_logical_cores >= 1);
        assert!(info.total_ram_bytes > 0);

        match &info.gpu {
            Some(gpu) => {
                assert!(info.gpu_count >= 1);
                assert!(info.gpu_error.is_none());
                assert!(!gpu.name.is_empty());
                assert!(!gpu.driver_version.is_empty());
                assert!(gpu.total_vram_bytes > 0);
                assert!(
                    gpu.free_vram_bytes <= gpu.total_vram_bytes,
                    "NVML free 不应超过 total"
                );
            }
            None => {
                assert_eq!(info.gpu_count, 0);
                assert!(info.gpu_error.is_some(), "无 GPU 时需要给出可展示的原因");
            }
        }
    }

    #[test]
    fn system_info_payload_uses_camel_case_keys() {
        let info = collect_system_info();
        let json = serde_json::to_value(&info).unwrap();
        assert!(json.get("cpuLogicalCores").is_some());
        assert!(json.get("totalRamBytes").is_some());
        assert!(json.get("gpuCount").is_some());
        assert!(json.get("cpu_logical_cores").is_none());
    }
}
