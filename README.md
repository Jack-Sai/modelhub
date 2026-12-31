# ModelHub

![version](https://img.shields.io/badge/version-0.1.0-blue.svg)
![license](https://img.shields.io/badge/license-MIT-green.svg)
![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey.svg)

Local model management hub for NVIDIA GPU users — launch and manage llama.cpp instances without command-line friction.

面向 NVIDIA 显卡用户的本地模型管理中枢，无需命令行即可启动和管理 llama.cpp 实例。

---

## 中文

### 项目定位

ModelHub 是一个仅面向 Windows 的桌面应用，把本地 GGUF 模型的发现、启动参数配置、显存检测与 `llama-server.exe` 进程生命周期收拢到一个界面里。模型文件留在用户自己的磁盘上，应用只负责索引与启动。

当前已完成本地模型发现、配置预设与 llama-server 实例管理：目录扫描/手动添加 GGUF、固有元数据展示、配置预设、启动前显存拦截确认、端口自动分配、健康检查与崩溃自动重启、日志查看与进程清理。

### 功能规划

- 模型管理：目录扫描与手动添加 `.gguf`，分片模型自动合并；只读取 GGUF 固有元数据（量化、参数规模、上下文长度、估算显存）。
- 配置预设：一个模型多套参数预设，支持克隆；常用参数表单化，高级参数折叠；KV 缓存默认全精度 `f16`。
- 资源检测与拦截：启动前通过 NVML 读取第一张 NVIDIA 显卡的空闲显存，不足时弹出风险确认，放行仅对本次启动有效。
- 进程管理：自动分配端口、健康检查、崩溃自动重启（5 分钟内最多 3 次）、退出时清理全部子进程、日志文件保留。
- 界面：打开即模型列表页；覆盖式标题栏只含应用名和窗口控制按钮；浅色为主主题，支持深色与跟随系统。

### 明确不支持

以下能力不在本项目范围内：

- 模型下载或后端下载
- 模型对话界面
- 云端调用
- 模型转换 / 量化
- Prompt 管理
- 多用户 / 远程访问
- Tauri 自动更新

### 环境要求（Windows）

- Windows 10 / 11（64 位，WebView2 Runtime）
- Rust stable（MSVC 工具链，1.88 或更高）与 Visual Studio C++ 生成工具
- Node.js 22.12 或更高
- pnpm 12

### 构建与运行

在仓库根目录执行：

```powershell
pnpm install

# 开发运行
pnpm tauri dev

# 前端类型检查与构建
pnpm build

# 前端测试
pnpm test

# Rust 测试
cargo test --lib --manifest-path src-tauri/Cargo.toml

# 打包 Windows 安装包（NSIS / MSI）
pnpm tauri build
```

### 数据位置

- 数据库：`%APPDATA%\ModelHub\modelhub.db`
- 服务日志：`%APPDATA%\ModelHub\logs\{service_id}.log`

### 截图

<!-- 截图占位：界面稳定后补充主界面截图 -->

_截图待补充。_

---

## English

### Overview

ModelHub is a Windows-only desktop app for NVIDIA GPU users. It brings local GGUF model discovery, launch configuration, VRAM checks, and `llama-server.exe` process lifecycle management into a single UI. Model files stay on your own disk — the app only indexes and launches them.

Local model discovery, config presets, and llama-server instance management are now in place: directory scanning and manual GGUF adding, native metadata display, config presets, pre-launch VRAM risk confirmation, automatic port allocation, health checks with crash restarts, log viewing, and process cleanup on exit.

### Planned Features

- Model management: directory scanning and manual `.gguf` adding, with sharded models merged into one entry; only GGUF-native metadata is shown (quantization, parameter count, context length, estimated VRAM).
- Config presets: multiple presets per model with cloning; common flags exposed as a form, advanced flags collapsed; KV cache defaults to full-precision `f16`.
- Resource checks: before each launch, free VRAM is read from the first NVIDIA GPU via NVML; insufficient VRAM triggers a risk confirmation that applies to that launch only.
- Process management: automatic port allocation, health checks, automatic restart (up to 3 times per 5 minutes), cleanup of all child processes on exit, retained log files.
- UI: opens straight to the model list; the overlay titlebar only carries the app name and window controls; light theme first, with dark and system options.

### Explicitly Not Supported

- Model or backend downloads
- Chat UI
- Cloud inference calls
- Model conversion / quantization
- Prompt management
- Multi-user / remote access
- Tauri auto-updater

### Requirements (Windows)

- Windows 10 / 11 (64-bit, WebView2 Runtime)
- Rust stable (MSVC toolchain, 1.88 or newer) with Visual Studio C++ build tools
- Node.js 22.12 or newer
- pnpm 12

### Build and Run

Run from the repository root:

```powershell
pnpm install

# Development
pnpm tauri dev

# Type-check and build the frontend
pnpm build

# Frontend tests
pnpm test

# Rust tests
cargo test --lib --manifest-path src-tauri/Cargo.toml

# Package Windows installers (NSIS / MSI)
pnpm tauri build
```

### Data Locations

- Database: `%APPDATA%\ModelHub\modelhub.db`
- Service logs: `%APPDATA%\ModelHub\logs\{service_id}.log`

### Screenshots

<!-- Screenshot placeholder: add the main window capture once the UI stabilizes -->

_Screenshots coming soon._

---

## License

MIT © Jack-Sai
