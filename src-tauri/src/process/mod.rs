//! llama-server 子进程管理（参数数组、端口、日志、健康检查、重启与事件）。

pub mod args;
pub mod gate;
pub mod health;
pub mod logs;
pub mod manager;
pub mod ports;

pub use args::{build_llama_server_args, validate_advanced_arg};
pub use gate::{assess_launch, required_vram_bytes, safety_margin_bytes, LaunchRisk};
pub use manager::{ProcessManager, StartOutcome, SupervisorTiming};
pub use ports::{allocate_port, is_port_bindable, pick_port};
