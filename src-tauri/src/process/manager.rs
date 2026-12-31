//! 服务进程管理器：启动、停止、重启、健康检查、自动重启与事件广播。

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncRead;
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::time::sleep;

use crate::db::configs;
use crate::db::models::{self, Model};
use crate::db::services::{self, ServiceRow, ServiceSnapshot, ServiceState};
use crate::db::{self, ConfigParams, DbPool, Settings};
use crate::events::{self, ServiceLogPayload, ServiceStatePayload};
use crate::gpu::{self, GpuInfo};
use crate::process::gate::{self, LaunchRisk};
use crate::process::health::{HealthProbe, HttpHealthProbe};
use crate::process::ports;
use crate::process::{args, logs};

pub const DEFAULT_HEALTH_INTERVAL: Duration = Duration::from_secs(1);
pub const DEFAULT_STARTUP_TIMEOUT: Duration = Duration::from_secs(60);
pub const DEFAULT_RESTART_WINDOW: Duration = Duration::from_secs(300);
pub const DEFAULT_MAX_RESTARTS: usize = 3;
pub const DEFAULT_HEALTH_FAILURE_THRESHOLD: u32 = 3;
pub const GPU_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy)]
pub struct SupervisorTiming {
    pub health_interval: Duration,
    pub startup_timeout: Duration,
    pub restart_window: Duration,
    pub max_restarts: usize,
    pub health_failure_threshold: u32,
}

impl Default for SupervisorTiming {
    fn default() -> Self {
        Self {
            health_interval: DEFAULT_HEALTH_INTERVAL,
            startup_timeout: DEFAULT_STARTUP_TIMEOUT,
            restart_window: DEFAULT_RESTART_WINDOW,
            max_restarts: DEFAULT_MAX_RESTARTS,
            health_failure_threshold: DEFAULT_HEALTH_FAILURE_THRESHOLD,
        }
    }
}

pub trait EventSink: Send + Sync {
    fn emit_state(&self, payload: ServiceStatePayload);
    fn emit_log(&self, payload: ServiceLogPayload);
}

pub struct TauriEventSink {
    app: AppHandle,
}

impl TauriEventSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl EventSink for TauriEventSink {
    fn emit_state(&self, payload: ServiceStatePayload) {
        let _ = self.app.emit(events::SERVICE_STATE, payload);
    }

    fn emit_log(&self, payload: ServiceLogPayload) {
        let _ = self.app.emit(events::SERVICE_LOG, payload);
    }
}

pub type ProcessSpawner =
    Arc<dyn Fn(&Path, &[String]) -> Result<Child, std::io::Error> + Send + Sync>;
pub type GpuQuery = Arc<dyn Fn() -> Result<(GpuInfo, u32), String> + Send + Sync>;

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum StartOutcome {
    Started { service: ServiceSnapshot },
    RiskBlocked { risk: LaunchRisk },
}

struct ActiveRuntime {
    pid: u32,
    port: u16,
    manual_stop: Arc<AtomicBool>,
    done: watch::Receiver<bool>,
}

struct SupervisorSpec {
    service_id: i64,
    model_id: i64,
    host: String,
    port: u16,
    program: PathBuf,
    args: Vec<String>,
    log_file: Arc<Mutex<File>>,
}

/// 在 Windows 上隐藏子进程控制台窗口。
pub fn apply_no_window(command: &mut Command) {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

/// 生产用 spawn：stdin 置空、stdout/stderr 走管道（调用方必须立即抽干）。
pub fn spawn_llama_process(program: &Path, args: &[String]) -> Result<Child, std::io::Error> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    apply_no_window(&mut command);
    command.spawn()
}

/// 查找 `llama-server.exe`：优先设置里的目录，否则沿 PATH 查找。
pub fn resolve_llama_server_binary(
    settings_dir: &str,
    path_env: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, String> {
    let trimmed = settings_dir.trim();
    if !trimmed.is_empty() {
        let candidate = Path::new(trimmed).join("llama-server.exe");
        if candidate.is_file() {
            return Ok(candidate);
        }
        return Err(format!(
            "在 llama_server_dir 指定的目录中未找到 llama-server.exe：{}",
            candidate.display()
        ));
    }
    if let Some(path_env) = path_env {
        for dir in std::env::split_paths(path_env) {
            let raw = dir.to_string_lossy();
            let cleaned = raw.trim().trim_matches('"');
            if cleaned.is_empty() {
                continue;
            }
            let candidate = PathBuf::from(cleaned).join("llama-server.exe");
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err("未在 PATH 中找到 llama-server.exe，请在设置页指定其所在目录".to_string())
}

/// 终止进程及其子进程树（Windows 用 taskkill /T /F）。
pub async fn terminate_process_tree(pid: u32) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        apply_no_window(&mut command);
        let _ = command.status().await;
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
    Ok(())
}

fn terminate_process_tree_blocking(pid: u32) {
    #[cfg(windows)]
    {
        use std::process::{Command as StdCommand, Stdio as StdStdio};
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = StdCommand::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(StdStdio::null())
            .stdout(StdStdio::null())
            .stderr(StdStdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
    }
}

/// 5 分钟窗口内最多 `max_restarts` 次重启：过期记录先清理，满额返回 false。
pub fn can_restart_now(
    restarts: &mut VecDeque<Instant>,
    now: Instant,
    window: Duration,
    max_restarts: usize,
) -> bool {
    while let Some(&oldest) = restarts.front() {
        if now.saturating_duration_since(oldest) > window {
            restarts.pop_front();
        } else {
            break;
        }
    }
    if restarts.len() >= max_restarts {
        return false;
    }
    restarts.push_back(now);
    true
}

fn spawn_drain<R>(
    reader: R,
    service_id: i64,
    log_file: Arc<Mutex<File>>,
    sink: Arc<dyn EventSink>,
) where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let result = logs::drain_lines(reader, logs::MAX_LOG_LINE_BYTES, |line| {
            let formatted = logs::format_log_line(&line, db::now_unix_ms());
            if let Ok(mut file) = log_file.lock() {
                if let Err(error) = logs::write_formatted_line(&mut file, &formatted) {
                    eprintln!("[ModelHub] 写入服务 {service_id} 日志失败：{error}");
                }
            }
            sink.emit_log(ServiceLogPayload {
                service_id,
                lines: vec![formatted],
            });
        })
        .await;
        if let Err(error) = result {
            eprintln!("[ModelHub] 读取服务 {service_id} 输出失败：{error}");
        }
    });
}

fn attach_drains(
    child: &mut Child,
    service_id: i64,
    log_file: Arc<Mutex<File>>,
    sink: Arc<dyn EventSink>,
) {
    if let Some(stdout) = child.stdout.take() {
        spawn_drain(stdout, service_id, log_file.clone(), sink.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_drain(stderr, service_id, log_file, sink);
    }
}

enum ReadyOutcome {
    Ready,
    ChildExited(ExitStatus),
    Timeout,
    ManualStop,
    WaitError(String),
}

enum MonitorOutcome {
    ManualStop,
    Exited(ExitStatus),
    HealthFailed,
    WaitError(String),
}

async fn wait_for_ready(
    child: &mut Child,
    probe: &dyn HealthProbe,
    host: &str,
    port: u16,
    timing: SupervisorTiming,
    manual_stop: &AtomicBool,
) -> ReadyOutcome {
    let deadline = Instant::now() + timing.startup_timeout;
    loop {
        if manual_stop.load(Ordering::SeqCst) {
            if let Some(pid) = child.id() {
                let _ = terminate_process_tree(pid).await;
            }
            let _ = child.wait().await;
            return ReadyOutcome::ManualStop;
        }
        match child.try_wait() {
            Ok(Some(status)) => return ReadyOutcome::ChildExited(status),
            Ok(None) => {}
            Err(error) => return ReadyOutcome::WaitError(format!("读取进程状态失败：{error}")),
        }
        if Instant::now() >= deadline {
            if let Some(pid) = child.id() {
                let _ = terminate_process_tree(pid).await;
            }
            let _ = child.wait().await;
            return ReadyOutcome::Timeout;
        }
        if probe.check(host, port).await {
            return ReadyOutcome::Ready;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            continue;
        }
        sleep(timing.health_interval.min(remaining)).await;
    }
}

async fn monitor_running(
    child: &mut Child,
    probe: &dyn HealthProbe,
    host: &str,
    port: u16,
    timing: SupervisorTiming,
    manual_stop: &AtomicBool,
) -> MonitorOutcome {
    let mut next_health = Instant::now() + timing.health_interval;
    let mut consecutive_failures = 0u32;

    loop {
        if manual_stop.load(Ordering::SeqCst) {
            if let Some(pid) = child.id() {
                let _ = terminate_process_tree(pid).await;
            }
            let _ = child.wait().await;
            return MonitorOutcome::ManualStop;
        }
        match child.try_wait() {
            Ok(Some(status)) => return MonitorOutcome::Exited(status),
            Ok(None) => {}
            Err(error) => return MonitorOutcome::WaitError(format!("读取进程状态失败：{error}")),
        }

        let now = Instant::now();
        if now >= next_health {
            if probe.check(host, port).await {
                consecutive_failures = 0;
            } else {
                consecutive_failures += 1;
                if consecutive_failures >= timing.health_failure_threshold {
                    if let Some(pid) = child.id() {
                        let _ = terminate_process_tree(pid).await;
                    }
                    let _ = child.wait().await;
                    return MonitorOutcome::HealthFailed;
                }
            }
            next_health = Instant::now() + timing.health_interval;
        } else {
            let wait = (next_health - now).min(Duration::from_millis(50));
            sleep(wait).await;
        }
    }
}

fn record_error(last_errors: &Arc<Mutex<HashMap<i64, String>>>, service_id: i64, message: String) {
    last_errors.lock().unwrap().insert(service_id, message);
}

async fn finalize_stopped(
    pool: &DbPool,
    sink: &Arc<dyn EventSink>,
    last_errors: &Arc<Mutex<HashMap<i64, String>>>,
    service_id: i64,
    port: u16,
    pid: u32,
) {
    let now = db::now_unix_ms();
    if let Err(error) = services::mark_stopped(pool, service_id, now).await {
        eprintln!("[ModelHub] 更新服务 {service_id} 停止状态失败：{error}");
    }
    last_errors.lock().unwrap().remove(&service_id);
    sink.emit_state(ServiceStatePayload {
        service_id,
        state: ServiceState::Stopped,
        port: Some(port),
        pid: Some(pid),
        error: None,
    });
}

async fn finalize_error(
    pool: &DbPool,
    sink: &Arc<dyn EventSink>,
    last_errors: &Arc<Mutex<HashMap<i64, String>>>,
    service_id: i64,
    port: u16,
    pid: u32,
    message: String,
) {
    let now = db::now_unix_ms();
    if let Err(error) = services::mark_error(pool, service_id, now).await {
        eprintln!("[ModelHub] 更新服务 {service_id} 错误状态失败：{error}");
    }
    record_error(last_errors, service_id, message.clone());
    eprintln!("[ModelHub] 服务 {service_id} 错误：{message}");
    sink.emit_state(ServiceStatePayload {
        service_id,
        state: ServiceState::Error,
        port: Some(port),
        pid: Some(pid),
        error: Some(message),
    });
}

#[allow(clippy::too_many_arguments)]
async fn run_supervisor(
    spec: SupervisorSpec,
    mut child: Child,
    mut current_pid: u32,
    pool: DbPool,
    sink: Arc<dyn EventSink>,
    probe: Arc<dyn HealthProbe>,
    timing: SupervisorTiming,
    spawner: ProcessSpawner,
    manual_stop: Arc<AtomicBool>,
    last_errors: Arc<Mutex<HashMap<i64, String>>>,
) {
    let mut restarts: VecDeque<Instant> = VecDeque::new();

    loop {
        // 启动轮询/健康检查前先抽干 stdout/stderr，避免管道写满导致子进程阻塞。
        attach_drains(&mut child, spec.service_id, spec.log_file.clone(), sink.clone());

        // 监管任务刚启动前就被手动停止：不要再发布 starting 或进入健康检查。
        if manual_stop.load(Ordering::SeqCst) {
            if let Some(pid) = child.id() {
                let _ = terminate_process_tree(pid).await;
            }
            let _ = child.wait().await;
            finalize_stopped(
                &pool,
                &sink,
                &last_errors,
                spec.service_id,
                spec.port,
                current_pid,
            )
            .await;
            return;
        }

        if let Err(error) = services::mark_starting(&pool, spec.service_id, spec.port, current_pid).await {
            eprintln!("[ModelHub] 更新服务 {} 启动状态失败：{error}", spec.service_id);
        }
        last_errors.lock().unwrap().remove(&spec.service_id);
        sink.emit_state(ServiceStatePayload {
            service_id: spec.service_id,
            state: ServiceState::Starting,
            port: Some(spec.port),
            pid: Some(current_pid),
            error: None,
        });

        let crash = match wait_for_ready(
            &mut child,
            probe.as_ref(),
            &spec.host,
            spec.port,
            timing,
            manual_stop.as_ref(),
        )
        .await
        {
            ReadyOutcome::Ready => {
                if let Err(error) = services::mark_running(&pool, spec.service_id, current_pid).await {
                    eprintln!("[ModelHub] 更新服务 {} 运行状态失败：{error}", spec.service_id);
                }
                let _ = services::update_model_last_used(&pool, spec.model_id, db::now_unix_ms()).await;
                sink.emit_state(ServiceStatePayload {
                    service_id: spec.service_id,
                    state: ServiceState::Running,
                    port: Some(spec.port),
                    pid: Some(current_pid),
                    error: None,
                });

                match monitor_running(
                    &mut child,
                    probe.as_ref(),
                    &spec.host,
                    spec.port,
                    timing,
                    manual_stop.as_ref(),
                )
                .await
                {
                    MonitorOutcome::ManualStop => {
                        finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
                        return;
                    }
                    MonitorOutcome::Exited(status) => {
                        if manual_stop.load(Ordering::SeqCst) || status.code() == Some(0) {
                            finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
                            return;
                        }
                        true
                    }
                    MonitorOutcome::HealthFailed => {
                        if manual_stop.load(Ordering::SeqCst) {
                            finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
                            return;
                        }
                        true
                    }
                    MonitorOutcome::WaitError(error) => {
                        finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, error).await;
                        return;
                    }
                }
            }
            ReadyOutcome::ChildExited(status) => {
                if manual_stop.load(Ordering::SeqCst) || status.code() == Some(0) {
                    finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
                    return;
                }
                true
            }
            ReadyOutcome::ManualStop => {
                finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
                return;
            }
            ReadyOutcome::Timeout => {
                let message = format!(
                    "llama-server 启动超时（{} 秒内健康检查未通过），已终止进程",
                    timing.startup_timeout.as_secs().max(1)
                );
                finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, message).await;
                return;
            }
            ReadyOutcome::WaitError(error) => {
                finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, error).await;
                return;
            }
        };

        if !crash {
            continue;
        }

        if manual_stop.load(Ordering::SeqCst) {
            finalize_stopped(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid).await;
            return;
        }

        if !can_restart_now(
            &mut restarts,
            Instant::now(),
            timing.restart_window,
            timing.max_restarts,
        ) {
            let message = format!(
                "llama-server 在 {} 分钟内异常退出次数达到上限（{} 次），已停止自动重启",
                (timing.restart_window.as_secs() / 60).max(1),
                timing.max_restarts
            );
            finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, message).await;
            return;
        }

        match (spawner)(&spec.program, &spec.args) {
            Ok(new_child) => match new_child.id() {
                Some(new_pid) => {
                    child = new_child;
                    current_pid = new_pid;
                }
                None => {
                    let message = "重启 llama-server 失败：无法获取进程 PID".to_string();
                    finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, message).await;
                    return;
                }
            },
            Err(error) => {
                let message = format!("重启 llama-server 失败：{error}");
                finalize_error(&pool, &sink, &last_errors, spec.service_id, spec.port, current_pid, message).await;
                return;
            }
        }
    }
}

async fn resolve_launch_config(
    pool: &DbPool,
    model: &Model,
    config_id: Option<i64>,
) -> Result<(Option<i64>, ConfigParams), String> {
    match config_id {
        Some(id) => {
            let record = configs::get_config_record(pool, id)
                .await?
                .ok_or_else(|| format!("配置不存在：{id}"))?;
            if record.model_id != model.id {
                return Err("配置不属于该模型".to_string());
            }
            Ok((Some(id), record.params))
        }
        None => match configs::get_default_config(pool, model.id).await? {
            Some(record) => Ok((Some(record.id), record.params)),
            None => Ok((None, ConfigParams::default_for_model(model))),
        },
    }
}

pub struct ProcessManager {
    pool: DbPool,
    log_dir: PathBuf,
    sink: Arc<dyn EventSink>,
    probe: Arc<dyn HealthProbe>,
    gpu_query: GpuQuery,
    timing: SupervisorTiming,
    spawner: ProcessSpawner,
    registry: Arc<Mutex<HashMap<i64, ActiveRuntime>>>,
    last_errors: Arc<Mutex<HashMap<i64, String>>>,
}

impl ProcessManager {
    pub fn new_tauri(pool: DbPool, app: AppHandle) -> Self {
        Self::new(
            pool,
            db::logs_dir(),
            Arc::new(TauriEventSink::new(app)),
            Arc::new(HttpHealthProbe),
            Arc::new(|| gpu::query_gpu()),
            SupervisorTiming::default(),
            Arc::new(spawn_llama_process),
        )
    }

    pub fn new(
        pool: DbPool,
        log_dir: PathBuf,
        sink: Arc<dyn EventSink>,
        probe: Arc<dyn HealthProbe>,
        gpu_query: GpuQuery,
        timing: SupervisorTiming,
        spawner: ProcessSpawner,
    ) -> Self {
        Self {
            pool,
            log_dir,
            sink,
            probe,
            gpu_query,
            timing,
            spawner,
            registry: Arc::new(Mutex::new(HashMap::new())),
            last_errors: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn reserved_ports(&self) -> HashSet<u16> {
        self.registry
            .lock()
            .unwrap()
            .values()
            .map(|runtime| runtime.port)
            .collect()
    }

    fn check_risk(&self, model: &Model, accept_risk: bool) -> Result<Option<LaunchRisk>, String> {
        let (gpu, _) = (self.gpu_query)()
            .map_err(|e| format!("无法读取 NVIDIA 显存信息，拒绝启动：{e}"))?;
        let file_size = u64::try_from(model.file_size_bytes).unwrap_or(0);
        let (blocked, risk) =
            gate::assess_launch(file_size, gpu.total_vram_bytes, gpu.free_vram_bytes);
        if blocked && !accept_risk {
            Ok(Some(risk))
        } else {
            Ok(None)
        }
    }

    async fn resolve_port(&self, params: &ConfigParams, settings: &Settings) -> Result<u16, String> {
        let reserved = self.reserved_ports();
        match params.port {
            Some(port) => {
                if reserved.contains(&port) || !ports::is_port_bindable(port) {
                    Err(format!("端口 {port} 已被占用或已被本应用其他服务使用"))
                } else {
                    Ok(port)
                }
            }
            None => {
                ports::allocate_port(
                    settings.port_range_start,
                    settings.port_range_end,
                    &reserved,
                )
                .await
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn launch_process(
        &self,
        service_id: i64,
        model_id: i64,
        host: String,
        port: u16,
        program: PathBuf,
        args: Vec<String>,
        log_file: Arc<Mutex<File>>,
        reset_started_at: bool,
    ) -> Result<ServiceSnapshot, String> {
        let child = match (self.spawner)(&program, &args) {
            Ok(child) => child,
            Err(error) => {
                let message = format!("启动 llama-server 失败：{error}");
                let now = db::now_unix_ms();
                let _ = services::mark_error(&self.pool, service_id, now).await;
                record_error(&self.last_errors, service_id, message.clone());
                self.sink.emit_state(ServiceStatePayload {
                    service_id,
                    state: ServiceState::Error,
                    port: Some(port),
                    pid: None,
                    error: Some(message.clone()),
                });
                return Err(message);
            }
        };
        let Some(pid) = child.id() else {
            let message = "启动 llama-server 失败：无法获取进程 PID".to_string();
            let now = db::now_unix_ms();
            let _ = services::mark_error(&self.pool, service_id, now).await;
            record_error(&self.last_errors, service_id, message.clone());
            self.sink.emit_state(ServiceStatePayload {
                service_id,
                state: ServiceState::Error,
                port: Some(port),
                pid: None,
                error: Some(message.clone()),
            });
            return Err(message);
        };

        if reset_started_at {
            services::mark_restarted(&self.pool, service_id, port, pid, db::now_unix_ms())
                .await?;
        } else {
            services::mark_starting(&self.pool, service_id, port, pid).await?;
        }
        self.last_errors.lock().unwrap().remove(&service_id);

        // 在启动监管任务前构造快照，保证本次返回一定是 starting 状态。
        let row = services::get_service_row(&self.pool, service_id)
            .await?
            .ok_or_else(|| format!("服务不存在：{service_id}"))?;
        let snapshot = services::build_snapshot(&self.pool, row, None).await?;

        let (done_tx, done_rx) = watch::channel(false);
        let manual_stop = Arc::new(AtomicBool::new(false));
        self.registry.lock().unwrap().insert(
            service_id,
            ActiveRuntime {
                pid,
                port,
                manual_stop: manual_stop.clone(),
                done: done_rx,
            },
        );

        let spec = SupervisorSpec {
            service_id,
            model_id,
            host,
            port,
            program,
            args,
            log_file,
        };
        let pool = self.pool.clone();
        let sink = self.sink.clone();
        let probe = self.probe.clone();
        let timing = self.timing;
        let spawner = self.spawner.clone();
        let registry = self.registry.clone();
        let last_errors = self.last_errors.clone();
        tokio::spawn(async move {
            run_supervisor(
                spec,
                child,
                pid,
                pool,
                sink,
                probe,
                timing,
                spawner,
                manual_stop,
                last_errors,
            )
            .await;
            registry.lock().unwrap().remove(&service_id);
            let _ = done_tx.send(true);
        });

        Ok(snapshot)
    }

    pub async fn start_service(
        &self,
        model_id: i64,
        config_id: Option<i64>,
        accept_risk: bool,
    ) -> Result<StartOutcome, String> {
        let model = models::get_model(&self.pool, model_id).await?;
        let (resolved_config_id, params) =
            resolve_launch_config(&self.pool, &model, config_id).await?;
        let settings = db::get_settings(&self.pool).await?;
        let program = resolve_llama_server_binary(
            &settings.llama_server_dir,
            std::env::var_os("PATH").as_deref(),
        )?;

        if let Some(risk) = self.check_risk(&model, accept_risk)? {
            return Ok(StartOutcome::RiskBlocked { risk });
        }

        let port = self.resolve_port(&params, &settings).await?;
        let args = args::build_llama_server_args(&model.file_path, &params, port)?;

        let service_id = services::insert_starting(
            &self.pool,
            model_id,
            resolved_config_id,
            db::now_unix_ms(),
        )
        .await?;
        let log_path = self.log_dir.join(format!("{service_id}.log"));
        services::set_log_path(&self.pool, service_id, &log_path.to_string_lossy()).await?;
        let log_file = match logs::open_log_file_sync(&log_path) {
            Ok(file) => Arc::new(Mutex::new(file)),
            Err(error) => {
                let now = db::now_unix_ms();
                let _ = services::mark_error(&self.pool, service_id, now).await;
                record_error(&self.last_errors, service_id, error.clone());
                self.sink.emit_state(ServiceStatePayload {
                    service_id,
                    state: ServiceState::Error,
                    port: Some(port),
                    pid: None,
                    error: Some(error.clone()),
                });
                return Err(error);
            }
        };

        let snapshot = self
            .launch_process(
                service_id,
                model_id,
                params.host.clone(),
                port,
                program,
                args,
                log_file,
                false,
            )
            .await?;
        Ok(StartOutcome::Started { service: snapshot })
    }

    pub async fn restart_service(
        &self,
        service_id: i64,
        accept_risk: Option<bool>,
    ) -> Result<StartOutcome, String> {
        let row = services::get_service_row(&self.pool, service_id)
            .await?
            .ok_or_else(|| format!("服务不存在：{service_id}"))?;
        let model = models::get_model(&self.pool, row.model_id).await?;
        let settings = db::get_settings(&self.pool).await?;
        let program = resolve_llama_server_binary(
            &settings.llama_server_dir,
            std::env::var_os("PATH").as_deref(),
        )?;

        // 先做拦截判定：被拦下时不打断正在运行的旧实例。
        if let Some(risk) = self.check_risk(&model, accept_risk.unwrap_or(false))? {
            return Ok(StartOutcome::RiskBlocked { risk });
        }

        let (_resolved_config_id, params) =
            resolve_launch_config(&self.pool, &model, row.config_id).await?;

        // 先停旧实例，释放端口与进程。
        self.stop_service(service_id).await?;

        let port = self.resolve_port(&params, &settings).await?;
        let args = args::build_llama_server_args(&model.file_path, &params, port)?;
        let log_path = row
            .log_path
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.log_dir.join(format!("{service_id}.log")));
        if row.log_path.as_deref() != Some(log_path.to_string_lossy().as_ref()) {
            services::set_log_path(&self.pool, service_id, &log_path.to_string_lossy()).await?;
        }
        let log_file = Arc::new(Mutex::new(logs::open_log_file_sync(&log_path)?));

        let snapshot = self
            .launch_process(
                service_id,
                model.id,
                params.host.clone(),
                port,
                program,
                args,
                log_file,
                true,
            )
            .await?;
        Ok(StartOutcome::Started { service: snapshot })
    }

    pub async fn stop_service(&self, service_id: i64) -> Result<(), String> {
        let row: ServiceRow = services::get_service_row(&self.pool, service_id)
            .await?
            .ok_or_else(|| format!("服务不存在：{service_id}"))?;

        let active = self
            .registry
            .lock()
            .unwrap()
            .get(&service_id)
            .map(|runtime| (runtime.pid, runtime.manual_stop.clone(), runtime.done.clone()));

        if let Some((pid, manual_stop, mut done)) = active {
            // 先置手动停止标记，避免监管任务把退出当成崩溃自动重启。
            manual_stop.store(true, Ordering::SeqCst);
            services::mark_stopping(&self.pool, service_id).await?;
            let port = row.port.and_then(|value| u16::try_from(value).ok());
            self.sink.emit_state(ServiceStatePayload {
                service_id,
                state: ServiceState::Stopping,
                port,
                pid: Some(pid),
                error: None,
            });
            let _ = terminate_process_tree(pid).await;

            let wait_done = async {
                loop {
                    if *done.borrow() {
                        break;
                    }
                    if done.changed().await.is_err() {
                        break;
                    }
                }
            };
            let _ = tokio::time::timeout(Duration::from_secs(5), wait_done).await;
            return Ok(());
        }

        // 没有活跃进程：若记录仍是非终态（例如上次异常退出遗留），补记为 stopped。
        match ServiceState::parse(&row.state) {
            Some(ServiceState::Starting | ServiceState::Running | ServiceState::Stopping) => {
                let now = db::now_unix_ms();
                services::mark_stopped(&self.pool, service_id, now).await?;
                self.last_errors.lock().unwrap().remove(&service_id);
                self.sink.emit_state(ServiceStatePayload {
                    service_id,
                    state: ServiceState::Stopped,
                    port: row.port.and_then(|value| u16::try_from(value).ok()),
                    pid: row.pid.and_then(|value| u32::try_from(value).ok()),
                    error: None,
                });
            }
            _ => {}
        }
        Ok(())
    }

    pub async fn get_service(
        &self,
        service_id: Option<i64>,
    ) -> Result<Option<ServiceSnapshot>, String> {
        let row = match service_id {
            Some(id) => services::get_service_row(&self.pool, id).await?,
            None => services::get_latest_service_row(&self.pool).await?,
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let error = self.last_errors.lock().unwrap().get(&row.id).cloned();
        Ok(Some(services::build_snapshot(&self.pool, row, error).await?))
    }

    pub async fn read_log_tail(&self, service_id: i64, lines: u32) -> Result<Vec<String>, String> {
        let row = services::get_service_row(&self.pool, service_id)
            .await?
            .ok_or_else(|| format!("服务不存在：{service_id}"))?;
        let log_path = row
            .log_path
            .filter(|path| !path.is_empty())
            .ok_or_else(|| "该服务没有日志文件".to_string())?;
        logs::read_log_tail(Path::new(&log_path), lines).await
    }

    /// 应用退出时同步终止所有由本应用启动的 llama-server 进程树。
    pub fn terminate_all_blocking(&self) {
        let targets: Vec<(u32, Arc<AtomicBool>)> = self
            .registry
            .lock()
            .unwrap()
            .values()
            .map(|runtime| (runtime.pid, runtime.manual_stop.clone()))
            .collect();
        for (pid, flag) in targets {
            flag.store(true, Ordering::SeqCst);
            terminate_process_tree_blocking(pid);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::tests::memory_pool;
    use crate::db::services::insert_starting;
    use crate::gguf::DiscoveredModel;
    use std::process::Stdio;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    pub(crate) struct RecordingSink {
        pub states: Mutex<Vec<ServiceStatePayload>>,
        pub logs: Mutex<Vec<ServiceLogPayload>>,
    }

    impl EventSink for RecordingSink {
        fn emit_state(&self, payload: ServiceStatePayload) {
            self.states.lock().unwrap().push(payload);
        }

        fn emit_log(&self, payload: ServiceLogPayload) {
            self.logs.lock().unwrap().push(payload);
        }
    }

    pub(crate) struct FixedProbe {
        pub ready: bool,
    }

    impl HealthProbe for FixedProbe {
        fn check<'a>(
            &'a self,
            _host: &'a str,
            _port: u16,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + 'a>> {
            let ready = self.ready;
            Box::pin(async move { ready })
        }
    }

    /// 第 1 次检查返回 true，之后永远 false：用于验证“运行中连续健康失败→重启”。
    pub(crate) struct ReadyOnceProbe {
        pub calls: AtomicUsize,
    }

    impl HealthProbe for ReadyOnceProbe {
        fn check<'a>(
            &'a self,
            _host: &'a str,
            _port: u16,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send + 'a>> {
            let first = self.calls.fetch_add(1, Ordering::SeqCst) == 0;
            Box::pin(async move { first })
        }
    }

    fn fresh_closed_port() -> u16 {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        port
    }

    async fn seed_model(pool: &DbPool, file_size: i64) -> i64 {
        models::upsert_model(
            pool,
            &DiscoveredModel {
                name: "Alpha-7B".into(),
                file_path: r"C:\models\alpha.gguf".into(),
                file_size_bytes: file_size,
                quant_type: Some("Q4_K_M".into()),
                param_size_b: Some(7.0),
                param_size_estimated: false,
                context_length: Some(32768),
                architecture: Some("llama".into()),
                block_count: Some(32),
                embedding_length: Some(4096),
                estimated_vram_bytes: file_size + 1024,
            },
        )
        .await
        .unwrap()
        .id
    }

    fn gpu_with(total: u64, free: u64) -> Result<(GpuInfo, u32), String> {
        Ok((
            GpuInfo {
                name: "Test GPU".into(),
                driver_version: "1.0".into(),
                cuda_version: Some("12.4".into()),
                total_vram_bytes: total,
                free_vram_bytes: free,
            },
            1,
        ))
    }

    fn spawn_cmd_ping() -> Result<Child, std::io::Error> {
        let mut command = Command::new("cmd.exe");
        command
            .args(["/C", "ping -n 30 127.0.0.1 > NUL"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_no_window(&mut command);
        command.spawn()
    }

    fn spawn_cmd_exit_fail() -> Result<Child, std::io::Error> {
        let mut command = Command::new("cmd.exe");
        command
            .args(["/C", "exit 1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        apply_no_window(&mut command);
        command.spawn()
    }

    #[tokio::test]
    async fn resolve_binary_prefers_settings_dir_then_path() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("llama-server.exe");
        std::fs::write(&exe, b"").unwrap();

        assert_eq!(
            resolve_llama_server_binary(&dir.path().to_string_lossy(), None).unwrap(),
            exe
        );

        let path_env = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            resolve_llama_server_binary("", Some(path_env.as_os_str())).unwrap(),
            exe
        );

        let missing_dir = dir.path().join("missing");
        let err = resolve_llama_server_binary(&missing_dir.to_string_lossy(), None).unwrap_err();
        assert!(err.contains("llama-server.exe"), "实际错误：{err}");

        let err = resolve_llama_server_binary("", Some(std::ffi::OsStr::new(""))).unwrap_err();
        assert!(err.contains("PATH"), "实际错误：{err}");
    }

    #[tokio::test]
    async fn terminate_process_tree_ends_spawned_process() {
        let mut child = spawn_cmd_ping().unwrap();
        let pid = child.id().unwrap();
        terminate_process_tree(pid).await.unwrap();
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
            .await
            .expect("terminate_process_tree 后进程应在 5 秒内退出")
            .unwrap();
        assert!(status.code().is_some(), "进程应已被强制终止");
    }

    #[test]
    fn restart_cap_prunes_entries_outside_five_minute_window() {
        let now = Instant::now();
        let window = Duration::from_secs(300);
        let mut restarts = VecDeque::from([
            now - Duration::from_secs(301),
            now - Duration::from_secs(200),
            now - Duration::from_secs(100),
        ]);
        // 301 秒前的记录过期被清理，剩 2 次 → 允许第 3 次。
        assert!(can_restart_now(&mut restarts, now, window, 3));
        assert_eq!(restarts.len(), 3);
        // 窗口内已满 3 次 → 拒绝。
        assert!(!can_restart_now(&mut restarts, now, window, 3));
        // 时间推进到所有记录过期后重新允许。
        assert!(can_restart_now(
            &mut restarts,
            now + Duration::from_secs(301),
            window,
            3
        ));
    }

    #[tokio::test]
    async fn supervisor_restarts_crash_at_most_three_times_then_errors() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, 1024).await;
        let service_id = insert_starting(&pool, model_id, None, 1).await.unwrap();
        let log_dir = tempfile::tempdir().unwrap();
        let log_path = log_dir.path().join(format!("{service_id}.log"));
        let log_file = Arc::new(Mutex::new(logs::open_log_file_sync(&log_path).unwrap()));

        let program = PathBuf::from("cmd.exe");
        let args = vec!["/C".to_string(), "exit".to_string(), "1".to_string()];
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let spawner: ProcessSpawner = {
            let spawn_count = spawn_count.clone();
            Arc::new(move |_program, _args| {
                spawn_count.fetch_add(1, Ordering::SeqCst);
                spawn_cmd_exit_fail()
            })
        };
        let initial_child = spawn_cmd_exit_fail().unwrap();
        let initial_pid = initial_child.id().unwrap();

        let sink = Arc::new(RecordingSink::default());
        let last_errors = Arc::new(Mutex::new(HashMap::new()));
        let timing = SupervisorTiming {
            health_interval: Duration::from_millis(10),
            startup_timeout: Duration::from_millis(150),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            health_failure_threshold: 3,
        };

        run_supervisor(
            SupervisorSpec {
                service_id,
                model_id,
                host: "127.0.0.1".into(),
                port: 9931,
                program,
                args,
                log_file,
            },
            initial_child,
            initial_pid,
            pool.clone(),
            sink.clone(),
            Arc::new(FixedProbe { ready: false }),
            timing,
            spawner,
            Arc::new(AtomicBool::new(false)),
            last_errors,
        )
        .await;

        assert_eq!(
            spawn_count.load(Ordering::SeqCst),
            3,
            "首次启动之外最多自动重启 3 次"
        );
        let row = services::get_service_row(&pool, service_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.state, "error");
        assert!(row.stopped_at.is_some());
        let states: Vec<ServiceState> = sink
            .states
            .lock()
            .unwrap()
            .iter()
            .map(|payload| payload.state)
            .collect();
        assert_eq!(states.iter().filter(|s| **s == ServiceState::Starting).count(), 4);
        let last = sink.states.lock().unwrap().last().unwrap().clone();
        assert_eq!(last.state, ServiceState::Error);
        assert!(last.error.as_deref().unwrap_or("").contains("上限"));
    }

    #[tokio::test]
    async fn health_check_timeout_kills_process_and_sets_error_without_restart() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, 1024).await;
        let service_id = insert_starting(&pool, model_id, None, 1).await.unwrap();
        let log_dir = tempfile::tempdir().unwrap();
        let log_path = log_dir.path().join(format!("{service_id}.log"));
        let log_file = Arc::new(Mutex::new(logs::open_log_file_sync(&log_path).unwrap()));

        let spawn_count = Arc::new(AtomicUsize::new(0));
        let spawner: ProcessSpawner = {
            let spawn_count = spawn_count.clone();
            Arc::new(move |_program, _args| {
                spawn_count.fetch_add(1, Ordering::SeqCst);
                spawn_cmd_ping()
            })
        };
        let initial_child = spawn_cmd_ping().unwrap();
        let initial_pid = initial_child.id().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let last_errors = Arc::new(Mutex::new(HashMap::new()));
        let timing = SupervisorTiming {
            health_interval: Duration::from_millis(15),
            startup_timeout: Duration::from_millis(120),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            health_failure_threshold: 3,
        };

        tokio::time::timeout(
            Duration::from_secs(5),
            run_supervisor(
                SupervisorSpec {
                    service_id,
                    model_id,
                    host: "127.0.0.1".into(),
                    port: 9931,
                    program: PathBuf::from("cmd.exe"),
                    args: vec!["/C".into(), "ping -n 30 127.0.0.1 > NUL".into()],
                    log_file,
                },
                initial_child,
                initial_pid,
                pool.clone(),
                sink.clone(),
                Arc::new(FixedProbe { ready: false }),
                timing,
                spawner,
                Arc::new(AtomicBool::new(false)),
                last_errors.clone(),
            ),
        )
        .await
        .expect("健康检查超时后监管任务应结束");

        assert_eq!(spawn_count.load(Ordering::SeqCst), 0, "启动超时不得自动重启");
        let row = services::get_service_row(&pool, service_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.state, "error");
        let last = sink.states.lock().unwrap().last().unwrap().clone();
        assert_eq!(last.state, ServiceState::Error);
        assert!(last.error.unwrap_or_default().contains("启动超时"));
        assert!(last_errors.lock().unwrap().contains_key(&service_id));
    }

    #[tokio::test]
    async fn running_health_failures_trigger_restart_once_then_startup_timeout_errors() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, 1024).await;
        let service_id = insert_starting(&pool, model_id, None, 1).await.unwrap();
        let log_dir = tempfile::tempdir().unwrap();
        let log_path = log_dir.path().join(format!("{service_id}.log"));
        let log_file = Arc::new(Mutex::new(logs::open_log_file_sync(&log_path).unwrap()));

        let spawn_count = Arc::new(AtomicUsize::new(0));
        let spawner: ProcessSpawner = {
            let spawn_count = spawn_count.clone();
            Arc::new(move |_program, _args| {
                spawn_count.fetch_add(1, Ordering::SeqCst);
                spawn_cmd_ping()
            })
        };
        let initial_child = spawn_cmd_ping().unwrap();
        let initial_pid = initial_child.id().unwrap();
        let sink = Arc::new(RecordingSink::default());
        let timing = SupervisorTiming {
            health_interval: Duration::from_millis(15),
            startup_timeout: Duration::from_millis(100),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            health_failure_threshold: 3,
        };

        tokio::time::timeout(
            Duration::from_secs(5),
            run_supervisor(
                SupervisorSpec {
                    service_id,
                    model_id,
                    host: "127.0.0.1".into(),
                    port: 9931,
                    program: PathBuf::from("cmd.exe"),
                    args: vec!["/C".into(), "ping -n 30 127.0.0.1 > NUL".into()],
                    log_file,
                },
                initial_child,
                initial_pid,
                pool.clone(),
                sink.clone(),
                Arc::new(ReadyOnceProbe {
                    calls: AtomicUsize::new(0),
                }),
                timing,
                spawner,
                Arc::new(AtomicBool::new(false)),
                Arc::new(Mutex::new(HashMap::new())),
            ),
        )
        .await
        .expect("监管任务应结束");

        assert_eq!(spawn_count.load(Ordering::SeqCst), 1, "健康失败后应重启一次");
        let states: Vec<ServiceState> = sink
            .states
            .lock()
            .unwrap()
            .iter()
            .map(|payload| payload.state)
            .collect();
        assert_eq!(states.first(), Some(&ServiceState::Starting));
        assert!(states.contains(&ServiceState::Running));
        assert_eq!(states.last(), Some(&ServiceState::Error));
        let row = services::get_service_row(&pool, service_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.state, "error");
    }

    struct ManagerHarness {
        manager: ProcessManager,
        sink: Arc<RecordingSink>,
        spawn_count: Arc<AtomicUsize>,
        _log_dir: tempfile::TempDir,
        _bin_dir: tempfile::TempDir,
    }

    async fn build_manager(
        pool: DbPool,
        gpu_total: u64,
        gpu_free: u64,
        probe: Arc<dyn HealthProbe>,
        spawn_ping: bool,
    ) -> ManagerHarness {
        let log_dir = tempfile::tempdir().unwrap();
        // 指向存在的伪造 exe：二进制存在性检查通过，实际 spawn 走注入的 spawner。
        let bin_dir = tempfile::tempdir().unwrap();
        std::fs::write(bin_dir.path().join("llama-server.exe"), b"").unwrap();
        let mut settings = db::get_settings(&pool).await.unwrap();
        let port = fresh_closed_port();
        settings.llama_server_dir = bin_dir.path().to_string_lossy().to_string();
        settings.port_range_start = port;
        settings.port_range_end = port;
        db::update_settings(&pool, &settings).await.unwrap();

        let sink = Arc::new(RecordingSink::default());
        let spawn_count = Arc::new(AtomicUsize::new(0));
        let spawner: ProcessSpawner = {
            let spawn_count = spawn_count.clone();
            Arc::new(move |_program, _args| {
                spawn_count.fetch_add(1, Ordering::SeqCst);
                if spawn_ping {
                    spawn_cmd_ping()
                } else {
                    spawn_cmd_exit_fail()
                }
            })
        };
        let timing = SupervisorTiming {
            health_interval: Duration::from_millis(15),
            startup_timeout: Duration::from_secs(2),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            health_failure_threshold: 3,
        };
        let manager = ProcessManager::new(
            pool,
            log_dir.path().to_path_buf(),
            sink.clone(),
            probe,
            Arc::new(move || gpu_with(gpu_total, gpu_free)),
            timing,
            spawner,
        );
        ManagerHarness {
            manager,
            sink,
            spawn_count,
            _log_dir: log_dir,
            _bin_dir: bin_dir,
        }
    }

    async fn wait_for_state(pool: &DbPool, service_id: i64, expected: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(Some(row)) = services::get_service_row(pool, service_id).await {
                if row.state == expected {
                    return true;
                }
            }
            if Instant::now() >= deadline {
                return false;
            }
            sleep(Duration::from_millis(15)).await;
        }
    }

    #[tokio::test]
    async fn risk_block_prevents_spawn_and_accept_risk_is_single_use() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let pool = memory_pool().await;
        // 10 GiB 文件，16 GiB 卡（余量 2 GiB）→ 所需 12 GiB，空闲 11 GiB → 应拦截。
        let model_id = seed_model(&pool, (10 * GIB) as i64).await;

        let harness = build_manager(
            pool.clone(),
            (16 * GIB) as u64,
            (11 * GIB) as u64,
            Arc::new(FixedProbe { ready: true }),
            true,
        )
        .await;
        let settings_before = db::get_settings(&pool).await.unwrap();

        // 未勾选风险确认：拦截且不启动进程、不写服务记录、不改设置/配置。
        let outcome = harness
            .manager
            .start_service(model_id, None, false)
            .await
            .unwrap();
        match outcome {
            StartOutcome::RiskBlocked { risk } => {
                assert_eq!(risk.required_vram_bytes, 12 * GIB);
                assert_eq!(risk.free_vram_bytes, 11 * GIB);
                assert_eq!(risk.safety_margin_bytes, 2 * GIB);
                assert_eq!(risk.total_vram_bytes, 16 * GIB);
            }
            StartOutcome::Started { .. } => panic!("显存不足且未确认风险时必须拦截"),
        }
        assert_eq!(harness.spawn_count.load(Ordering::SeqCst), 0);
        let service_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM services")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(service_count, 0);
        assert_eq!(db::get_settings(&pool).await.unwrap(), settings_before);

        // 显式勾选风险：仅本次放行并真实启动。
        let outcome = harness
            .manager
            .start_service(model_id, None, true)
            .await
            .unwrap();
        let service = match outcome {
            StartOutcome::Started { service } => service,
            StartOutcome::RiskBlocked { .. } => panic!("勾选风险后应放行"),
        };
        assert_eq!(service.state, ServiceState::Starting);
        assert_eq!(service.port, Some(settings_before.port_range_start));
        assert!(service.pid.is_some());
        assert_eq!(harness.spawn_count.load(Ordering::SeqCst), 1);
        assert!(wait_for_state(&pool, service.id, "running").await);

        // 手动停止不触发自动重启。
        harness.manager.stop_service(service.id).await.unwrap();
        assert!(wait_for_state(&pool, service.id, "stopped").await);
        sleep(Duration::from_millis(80)).await;
        assert_eq!(
            harness.spawn_count.load(Ordering::SeqCst),
            1,
            "手动停止后不得自动重启"
        );
        let states: Vec<ServiceState> = harness
            .sink
            .states
            .lock()
            .unwrap()
            .iter()
            .map(|payload| payload.state)
            .collect();
        assert!(states.contains(&ServiceState::Running));
        assert!(states.contains(&ServiceState::Stopping));
        assert_eq!(states.last(), Some(&ServiceState::Stopped));

        // 放行不写配置：再次不带 accept_risk 启动仍被拦截，设置未被修改。
        let again = harness
            .manager
            .start_service(model_id, None, false)
            .await
            .unwrap();
        assert!(matches!(again, StartOutcome::RiskBlocked { .. }));
        assert_eq!(db::get_settings(&pool).await.unwrap(), settings_before);
    }

    #[tokio::test]
    async fn read_log_tail_reads_service_log_and_rejects_missing_service() {
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, 1024).await;
        let service_id = insert_starting(&pool, model_id, None, 1).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let log_path = dir.path().join("1.log");
        let mut file = logs::open_log_file_sync(&log_path).unwrap();
        for index in 1..=5 {
            logs::append_line(&mut file, &format!("line-{index}"), 1000 + index as i64).unwrap();
        }
        drop(file);
        services::set_log_path(&pool, service_id, &log_path.to_string_lossy())
            .await
            .unwrap();

        let harness = build_manager(
            pool.clone(),
            1,
            1,
            Arc::new(FixedProbe { ready: true }),
            false,
        )
        .await;
        let tail = harness.manager.read_log_tail(service_id, 2).await.unwrap();
        assert_eq!(tail, vec!["[1004] line-4", "[1005] line-5"]);

        let err = harness.manager.read_log_tail(9999, 200).await.unwrap_err();
        assert!(err.contains("服务不存在"), "实际错误：{err}");
    }

    #[tokio::test]
    async fn stopped_service_keeps_log_file_with_timestamped_stdout_and_stderr() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, GIB as i64).await;

        let log_dir = tempfile::tempdir().unwrap();
        let bin_dir = tempfile::tempdir().unwrap();
        std::fs::write(bin_dir.path().join("llama-server.exe"), b"").unwrap();
        let mut settings = db::get_settings(&pool).await.unwrap();
        let port = fresh_closed_port();
        settings.llama_server_dir = bin_dir.path().to_string_lossy().to_string();
        settings.port_range_start = port;
        settings.port_range_end = port;
        db::update_settings(&pool, &settings).await.unwrap();

        let sink = Arc::new(RecordingSink::default());
        let spawner: ProcessSpawner = Arc::new(|_program, _args| {
            let mut command = Command::new("cmd.exe");
            command
                .args([
                    "/C",
                    "echo stdout-line & echo stderr-line 1>&2 & ping -n 30 127.0.0.1 > NUL",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            apply_no_window(&mut command);
            command.spawn()
        });
        let timing = SupervisorTiming {
            health_interval: Duration::from_millis(15),
            startup_timeout: Duration::from_secs(2),
            restart_window: Duration::from_secs(300),
            max_restarts: 3,
            health_failure_threshold: 3,
        };
        let manager = ProcessManager::new(
            pool.clone(),
            log_dir.path().to_path_buf(),
            sink,
            Arc::new(FixedProbe { ready: true }),
            Arc::new(move || gpu_with(16 * GIB, 16 * GIB)),
            timing,
            spawner,
        );

        let StartOutcome::Started { service } = manager
            .start_service(model_id, None, false)
            .await
            .unwrap()
        else {
            panic!("显存充足应启动成功");
        };
        let expected_log_path = log_dir.path().join(format!("{}.log", service.id));
        assert_eq!(
            service.log_path.as_deref(),
            Some(expected_log_path.to_string_lossy().as_ref()),
            "日志文件应按 service_id 命名"
        );
        assert!(wait_for_state(&pool, service.id, "running").await);

        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Ok(lines) = manager.read_log_tail(service.id, 50).await {
                let has_stdout = lines.iter().any(|line| line.contains("stdout-line"));
                let has_stderr = lines.iter().any(|line| line.contains("stderr-line"));
                if has_stdout && has_stderr {
                    assert!(
                        lines.iter().all(|line| line.starts_with('[')),
                        "每行应带时间戳前缀：{lines:?}"
                    );
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "stdout/stderr 行未在超时内写入日志文件"
            );
            sleep(Duration::from_millis(20)).await;
        }

        manager.stop_service(service.id).await.unwrap();
        assert!(wait_for_state(&pool, service.id, "stopped").await);

        // 服务停止后日志文件保留且内容仍可读取（SQLite 只记录 log_path）。
        assert!(
            expected_log_path.is_file(),
            "服务停止后日志文件必须保留：{}",
            expected_log_path.display()
        );
        let lines = manager.read_log_tail(service.id, 50).await.unwrap();
        assert!(lines.iter().any(|line| line.contains("stdout-line")));
        assert!(lines.iter().any(|line| line.contains("stderr-line")));
        let row = services::get_service_row(&pool, service.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            row.log_path.as_deref(),
            Some(expected_log_path.to_string_lossy().as_ref())
        );
    }

    #[tokio::test]
    async fn restart_service_reuses_service_id_and_respawns() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let pool = memory_pool().await;
        let model_id = seed_model(&pool, (10 * GIB) as i64).await;
        let harness = build_manager(
            pool.clone(),
            (16 * GIB) as u64,
            (16 * GIB) as u64,
            Arc::new(FixedProbe { ready: true }),
            true,
        )
        .await;

        let StartOutcome::Started { service } = harness
            .manager
            .start_service(model_id, None, false)
            .await
            .unwrap()
        else {
            panic!("显存充足应启动成功");
        };
        assert!(wait_for_state(&pool, service.id, "running").await);

        let StartOutcome::Started { service: restarted } = harness
            .manager
            .restart_service(service.id, None)
            .await
            .unwrap()
        else {
            panic!("重启应放行");
        };
        assert_eq!(restarted.id, service.id, "重启复用同一服务记录");
        assert_eq!(restarted.state, ServiceState::Starting);
        assert_eq!(harness.spawn_count.load(Ordering::SeqCst), 2);
        assert!(wait_for_state(&pool, service.id, "running").await);

        harness.manager.stop_service(service.id).await.unwrap();
        assert!(wait_for_state(&pool, service.id, "stopped").await);
    }
}
