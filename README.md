# ModelHub

![version](https://img.shields.io/badge/version-0.1.0-blue.svg)
![license](https://img.shields.io/badge/license-MIT-green.svg)
![platform](https://img.shields.io/badge/platform-Windows%2010%2F11-lightgrey.svg)

Local model management hub for NVIDIA GPU users — launch and manage llama.cpp instances without command-line friction.

面向 NVIDIA 显卡用户的本地模型管理中枢，无需命令行即可启动和管理 llama.cpp 实例。

---

## 中文

### 项目定位

ModelHub 是一个仅面向 Windows 的桌面应用，把本地 GGUF 模型的发现、启动参数配置、显存检测与 `llama-server.exe` 进程生命周期收拢到一个界面里。模型文件留在用户自己的磁盘上，应用只负责索引与启动，不移动、不复制、不修改模型文件。

### 功能

- **模型发现与列表**：递归扫描模型根目录或通过文件选择器手动添加 `.gguf`；分片模型（`-00001-of-0000N`）合并为一条并累加大小。读取 GGUF 固有元数据（架构、量化、上下文长度、层数、embedding、参数规模）；缺元数据时按文件大小保守估算并标注“估算”。列表展示名称、量化、参数规模、文件大小、估算显存、上次使用时间与状态点，支持名称搜索及名称/大小/上次使用时间排序；空态区分“未配置模型根目录”和“目录中没有模型”。
- **配置预设**：一个模型可保存多套预设，支持新建、编辑、克隆、删除、设为默认（同模型最多一个默认）。新建时按 GGUF 元数据自动填充 `-c`、`-ngl`，`--host` 默认 `127.0.0.1`、`--port` 留空自动分配；常用参数含 `-np`、`-fa`、`--top-p`、`--cache-type-k/v`（默认 `f16`）与 MTP 参数，其余参数放高级折叠区。
- **显存检测与启动拦截**：通过 NVML 读取第一张 NVIDIA 显卡的型号、驱动版本、CUDA 版本、总显存与空闲显存，并展示系统内存与 CPU 逻辑核心数；`gpu://updated` 事件每 5 秒刷新。每次启动前实时读取空闲显存，按 `所需显存 = 模型文件大小 + 总显存/8` 判断，`所需显存 > 空闲显存` 时硬性拦截；警告框展示所需显存、当前空闲、安全余量三个数字，用户勾选“我了解风险，仍要继续”后仅本次放行，不写入配置。
- **实例管理**：优先使用设置页指定的 `llama-server.exe` 所在目录，否则在 PATH 中查找；端口留空时从设置范围（默认 9931–9999）选第一个空闲且未被本应用其他服务占用的端口并做 TCP 探测；参数数组直接传给子进程，不经过 shell，拒绝未闭合引号或控制字符。日志写入 `%APPDATA%\ModelHub\logs\{service_id}.log`（带时间戳前缀），持续抽干 stdout/stderr 防止管道阻塞，超长行截断后继续读到 EOF，服务停止后日志保留。
- **健康检查与自动重启**：启动后以 1 秒间隔请求 `/health`（失败回退 `/v1/models`），最多等待 60 秒；首次就绪后置为运行中并更新模型上次使用时间。进程非正常退出或健康检查连续 3 次失败时自动重启，5 分钟内最多 3 次，超限后置为错误并等待手动重试；用户手动停止不触发重启；应用退出时终止所有由本应用启动的进程树。
- **服务详情面板**：展示端口（可复制）、PID、状态标签与当前配置摘要，支持停止、重启、打开 WebUI（系统浏览器打开 `http://{host}:{port}`），以及日志尾部展开（默认最后 200 行）并通过 `service://log` 事件增量追加新行。
- **设置与界面**：设置页包含 `llama-server.exe` 所在目录（含 PATH 缺失引导与目录选择）、模型根目录、端口范围起止、自动扫描开关与主题三态（浅色/深色/跟随系统），全部持久化到设置。打开即进入模型列表页；覆盖式标题栏只含应用名和 Windows 三按钮（支持 Windows 11 Snap Layout）；浅色为主主题，状态色满足 WCAG AA 对比度。

### 明确不支持

以下能力不在本项目范围内：

- 模型下载
- 后端下载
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
- 自行准备 `llama.cpp` 的 `llama-server.exe`（应用不附带也不下载后端）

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

首次使用：打开应用后进入“设置”，将 `llama-server.exe` 放到任意目录并填写（或点击“浏览…”选择）该目录，或把其所在目录加入 PATH；再填写模型根目录即可扫描模型。

### 数据位置

- 数据库：`%APPDATA%\ModelHub\modelhub.db`
- 服务日志：`%APPDATA%\ModelHub\logs\{service_id}.log`（服务停止后保留）

### 截图

<!-- 截图占位：界面稳定后补充主界面截图 -->

_截图待补充。_

---

## English

### Overview

ModelHub is a Windows-only desktop app for NVIDIA GPU users. It brings local GGUF model discovery, launch configuration, VRAM checks, and `llama-server.exe` process lifecycle management into a single UI. Model files stay on your own disk — the app only indexes and launches them, and never moves, copies, or modifies model files.

### Features

- **Model discovery and list**: Recursively scan the model root directory or manually add `.gguf` files via a file picker; sharded models (`-00001-of-0000N`) are merged into one entry with summed sizes. Reads native GGUF metadata (architecture, quantization, context length, block count, embedding length, parameter count); when metadata is missing, a conservative estimate from file size is shown and marked as estimated. The list shows name, quantization, parameter count, file size, estimated VRAM, last used time, and a status dot, with name search and sorting by name / size / last used. Empty states distinguish "no model root configured" from "no models in the directory".
- **Config presets**: Multiple presets per model with create, edit, clone, delete, and set-default (at most one default per model). New presets auto-fill `-c` and `-ngl` from GGUF metadata; `--host` defaults to `127.0.0.1` and `--port` stays empty for automatic allocation. Common params include `-np`, `-fa`, `--top-p`, `--cache-type-k/v` (default `f16`), and MTP params; extra flags go in a collapsible advanced section.
- **VRAM checks and launch gating**: Reads the first NVIDIA GPU's model, driver version, CUDA version, total VRAM, and free VRAM via NVML, plus system RAM and logical CPU cores; a `gpu://updated` event refreshes every 5 seconds. Before every launch, free VRAM is read live and the required VRAM is `model file size + total VRAM / 8`. If the required VRAM exceeds free VRAM, the launch is blocked and a warning dialog shows required, free, and safety-margin numbers; after checking "I understand the risk, continue anyway", the launch is allowed for that attempt only and nothing is written to config.
- **Instance management**: Uses the `llama-server.exe` directory from settings first, otherwise searches PATH. When the port is empty, the first free port in the configured range (default 9931–9999) that is not used by other app services is selected and TCP-probed. Arguments are passed as an array directly to the child process without a shell; unclosed quotes and control characters are rejected. Logs are written to `%APPDATA%\ModelHub\logs\{service_id}.log` with timestamp prefixes; stdout/stderr are drained continuously to avoid pipe blocking, overlong lines are truncated while draining continues to EOF, and log files are kept after a service stops.
- **Health checks and auto-restart**: Polls `/health` every second (falling back to `/v1/models`) for up to 60 seconds; once ready, the service becomes running and the model's last-used time is updated. Abnormal exits or 3 consecutive health-check failures trigger automatic restarts, at most 3 times within 5 minutes; after the limit the service enters error and waits for a manual retry. Manual stops never trigger restarts, and all process trees started by the app are terminated on exit.
- **Service detail panel**: Shows port (copyable), PID, status label, and current config summary; supports stop, restart, opening the WebUI (`http://{host}:{port}` in the system browser), and expanding the log tail (last 200 lines by default) with incremental lines pushed via `service://log` events.
- **Settings and UI**: The settings page includes the `llama-server.exe` directory (with explicit guidance and directory picker when missing from PATH), model root directory, port range start/end, auto-scan toggle, and tri-state theme (light / dark / system), all persisted. The app opens directly to the model list; the overlay titlebar only carries the app name and Windows window controls (with Windows 11 Snap Layout); the light theme is primary and status colors meet WCAG AA contrast.

### Explicitly Not Supported

- Model downloads
- Backend downloads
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
- Your own `llama-server.exe` from `llama.cpp` (the app neither bundles nor downloads the backend)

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

First run: open "设置" (Settings), place `llama-server.exe` in a directory and enter/select that directory (or add it to PATH), then set the model root directory to scan models.

### Data Locations

- Database: `%APPDATA%\ModelHub\modelhub.db`
- Service logs: `%APPDATA%\ModelHub\logs\{service_id}.log` (kept after a service stops)

### Screenshots

<!-- Screenshot placeholder: add the main window capture once the UI stabilizes -->

_Screenshots coming soon._

---

## License

MIT © Jack-Sai
