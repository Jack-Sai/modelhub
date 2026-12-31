import { useEffect, useState, type FormEvent } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, RefreshCw } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { formatBytes } from "@/lib/format";
import { checkLlamaServer } from "@/lib/ipc";
import type { GpuSnapshot, Settings, SystemInfo, Theme } from "@/lib/types";
import { cn } from "@/lib/utils";

interface SettingsPageProps {
  settings: Settings | null;
  settingsError: string | null;
  systemInfo: SystemInfo | null;
  systemInfoError: string | null;
  gpuSnapshot: GpuSnapshot | null;
  onSave: (settings: Settings) => Promise<void>;
  onRefreshSystemInfo: () => void;
  onBack: () => void;
}

interface SettingsDraft {
  llamaServerDir: string;
  modelRootDir: string;
  portRangeStart: string;
  portRangeEnd: string;
  theme: Theme;
  autoScan: boolean;
}

interface Feedback {
  kind: "success" | "error";
  text: string;
}

type ServerCheck =
  | { status: "checking" }
  | { status: "found"; path: string }
  | { status: "missing"; message: string };

const THEME_OPTIONS: { value: Theme; label: string }[] = [
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
  { value: "system", label: "跟随系统" },
];

function toDraft(settings: Settings): SettingsDraft {
  return {
    llamaServerDir: settings.llamaServerDir,
    modelRootDir: settings.modelRootDir,
    portRangeStart: String(settings.portRangeStart),
    portRangeEnd: String(settings.portRangeEnd),
    theme: settings.theme,
    autoScan: settings.autoScan,
  };
}

function parsePort(raw: string): number | null {
  if (!/^\d+$/.test(raw.trim())) {
    return null;
  }
  const port = Number.parseInt(raw.trim(), 10);
  return port >= 1 && port <= 65535 ? port : null;
}

export function SettingsPage({
  settings,
  settingsError,
  systemInfo,
  systemInfoError,
  gpuSnapshot,
  onSave,
  onRefreshSystemInfo,
  onBack,
}: SettingsPageProps) {
  const [draft, setDraft] = useState<SettingsDraft | null>(settings ? toDraft(settings) : null);
  const [saving, setSaving] = useState(false);
  const [feedback, setFeedback] = useState<Feedback | null>(null);
  const [serverCheck, setServerCheck] = useState<ServerCheck | null>(null);

  useEffect(() => {
    if (settings) {
      setDraft(toDraft(settings));
    }
  }, [settings]);

  // 每次已保存设置变化后重新检查 llama-server.exe；PATH 缺失时给出明确引导。
  useEffect(() => {
    if (!settings) {
      setServerCheck(null);
      return;
    }
    let cancelled = false;
    setServerCheck({ status: "checking" });
    checkLlamaServer()
      .then((path) => {
        if (!cancelled) {
          setServerCheck({ status: "found", path });
        }
      })
      .catch((error) => {
        if (!cancelled) {
          setServerCheck({ status: "missing", message: String(error) });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [settings]);

  const handleSubmit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!draft) {
      return;
    }
    const start = parsePort(draft.portRangeStart);
    const end = parsePort(draft.portRangeEnd);
    if (start === null || end === null) {
      setFeedback({ kind: "error", text: "端口必须是 1–65535 的整数" });
      return;
    }
    if (start > end) {
      setFeedback({ kind: "error", text: "端口范围起始值不能大于结束值" });
      return;
    }

    setSaving(true);
    setFeedback(null);
    try {
      await onSave({
        llamaServerDir: draft.llamaServerDir,
        modelRootDir: draft.modelRootDir,
        portRangeStart: start,
        portRangeEnd: end,
        theme: draft.theme,
        autoScan: draft.autoScan,
      });
      setFeedback({ kind: "success", text: "设置已保存" });
    } catch (error) {
      setFeedback({ kind: "error", text: `保存失败：${String(error)}` });
    } finally {
      setSaving(false);
    }
  };

  const handlePickDirectory = async (field: "llamaServerDir" | "modelRootDir") => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: field === "llamaServerDir" ? "选择 llama-server.exe 所在目录" : "选择模型根目录",
      });
      if (typeof selected === "string") {
        setDraft((prev) => (prev ? { ...prev, [field]: selected } : prev));
      }
    } catch {
      // 对话框不可用或用户取消时保留原值，不阻塞手工输入。
    }
  };

  const gpu = gpuSnapshot?.gpu ?? systemInfo?.gpu ?? null;
  const gpuError = gpuSnapshot?.gpuError ?? systemInfo?.gpuError ?? null;
  const gpuCount = gpuSnapshot?.gpuCount ?? systemInfo?.gpuCount ?? 0;

  return (
    <div className="flex flex-1 flex-col gap-6 p-6">
      <div className="flex items-center gap-3">
        <Button type="button" variant="ghost" size="sm" onClick={onBack}>
          <ArrowLeft aria-hidden="true" />
          返回模型列表
        </Button>
        <h1 className="text-lg font-semibold">设置</h1>
      </div>

      {settingsError && !settings ? (
        <p role="alert" className="text-sm text-error">
          加载设置失败：{settingsError}
        </p>
      ) : !settings || !draft ? (
        <p className="text-sm text-muted-foreground">正在加载设置…</p>
      ) : (
        <form className="flex max-w-2xl flex-col gap-5" onSubmit={handleSubmit}>
          <div className="flex flex-col gap-2">
            <label htmlFor="llama-server-dir" className="text-sm font-medium">
              llama-server.exe 所在目录
            </label>
            <div className="flex items-center gap-2">
              <Input
                id="llama-server-dir"
                className="flex-1"
                value={draft.llamaServerDir}
                onChange={(event) =>
                  setDraft({ ...draft, llamaServerDir: event.target.value })
                }
                placeholder="例如 C:\llama.cpp\build\bin\Release"
              />
              <Button
                type="button"
                variant="outline"
                onClick={() => void handlePickDirectory("llamaServerDir")}
                aria-label="浏览 llama-server 目录"
              >
                浏览…
              </Button>
            </div>
            <p className="text-xs text-muted-foreground">
              填写 llama-server.exe 所在目录（不是完整 exe 路径）；留空时自动在 PATH 中查找。
            </p>
            {serverCheck?.status === "checking" ? (
              <p className="text-xs text-muted-foreground">正在检查 llama-server.exe…</p>
            ) : null}
            {serverCheck?.status === "found" ? (
              <p
                role="status"
                data-testid="llama-server-found"
                className="text-xs text-success"
              >
                已找到 llama-server.exe：{serverCheck.path}
              </p>
            ) : null}
            {serverCheck?.status === "missing" ? (
              <p
                role="alert"
                data-testid="llama-server-missing"
                className="text-xs text-error"
              >
                未找到 llama-server.exe：{serverCheck.message}。请点击“浏览…”选择 llama-server.exe
                所在目录（不是完整 exe 路径），保存设置后生效。
              </p>
            ) : null}
          </div>

          <div className="flex flex-col gap-2">
            <label htmlFor="model-root-dir" className="text-sm font-medium">
              模型根目录
            </label>
            <div className="flex items-center gap-2">
              <Input
                id="model-root-dir"
                className="flex-1"
                value={draft.modelRootDir}
                onChange={(event) => setDraft({ ...draft, modelRootDir: event.target.value })}
                placeholder="例如 D:\Models"
              />
              <Button
                type="button"
                variant="outline"
                onClick={() => void handlePickDirectory("modelRootDir")}
                aria-label="浏览模型根目录"
              >
                浏览…
              </Button>
            </div>
          </div>

          <div className="flex flex-col gap-2">
            <span className="text-sm font-medium">端口范围</span>
            <div className="flex items-center gap-3">
              <Input
                id="port-range-start"
                aria-label="端口范围起始"
                type="number"
                min={1}
                max={65535}
                className="w-32"
                value={draft.portRangeStart}
                onChange={(event) =>
                  setDraft({ ...draft, portRangeStart: event.target.value })
                }
              />
              <span className="text-sm text-muted-foreground">至</span>
              <Input
                id="port-range-end"
                aria-label="端口范围结束"
                type="number"
                min={1}
                max={65535}
                className="w-32"
                value={draft.portRangeEnd}
                onChange={(event) => setDraft({ ...draft, portRangeEnd: event.target.value })}
              />
            </div>
          </div>

          <div className="flex items-center justify-between gap-4">
            <div>
              <p id="auto-scan-label" className="text-sm font-medium">
                自动扫描
              </p>
              <p className="text-xs text-muted-foreground">
                启动时自动扫描模型根目录中的 GGUF 文件
              </p>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={draft.autoScan}
              aria-labelledby="auto-scan-label"
              onClick={() => setDraft({ ...draft, autoScan: !draft.autoScan })}
              className={cn(
                "relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
                draft.autoScan ? "bg-primary" : "bg-muted",
              )}
            >
              <span
                aria-hidden="true"
                className={cn(
                  "absolute size-3.5 rounded-full bg-background transition-colors",
                  draft.autoScan ? "right-0.5" : "left-0.5",
                )}
              />
            </button>
          </div>

          <div className="flex flex-col gap-2">
            <span className="text-sm font-medium">主题</span>
            <div role="group" aria-label="主题" className="flex items-center gap-2">
              {THEME_OPTIONS.map((option) => (
                <Button
                  key={option.value}
                  type="button"
                  size="sm"
                  aria-pressed={draft.theme === option.value}
                  variant={draft.theme === option.value ? "default" : "outline"}
                  onClick={() => setDraft({ ...draft, theme: option.value })}
                >
                  {option.label}
                </Button>
              ))}
            </div>
          </div>

          <div className="flex items-center gap-3">
            <Button type="submit" disabled={saving}>
              {saving ? "保存中…" : "保存设置"}
            </Button>
            {feedback ? (
              <span
                role={feedback.kind === "error" ? "alert" : "status"}
                className={cn(
                  "text-sm",
                  feedback.kind === "error" ? "text-error" : "text-success",
                )}
              >
                {feedback.text}
              </span>
            ) : null}
          </div>
        </form>
      )}

      <section aria-label="系统信息" className="flex max-w-2xl flex-col gap-3 border-t pt-6">
        <div className="flex items-center justify-between">
          <h2 className="text-base font-medium">系统信息</h2>
          <Button type="button" variant="outline" size="sm" onClick={onRefreshSystemInfo}>
            <RefreshCw aria-hidden="true" />
            刷新
          </Button>
        </div>

        {systemInfoError ? (
          <p role="alert" className="text-sm text-error">
            读取系统信息失败：{systemInfoError}
          </p>
        ) : !systemInfo ? (
          <p className="text-sm text-muted-foreground">正在读取系统信息…</p>
        ) : (
          <dl className="grid grid-cols-[8rem_1fr] gap-x-4 gap-y-2 text-sm">
            <dt className="text-muted-foreground">GPU</dt>
            <dd>
              {gpu ? (
                gpu.name
              ) : (
                <span className="text-muted-foreground">
                  {gpuError ?? "未检测到 NVIDIA GPU"}
                </span>
              )}
            </dd>
            <dt className="text-muted-foreground">显存（可用 / 总计）</dt>
            <dd>
              {gpu
                ? `${formatBytes(gpu.freeVramBytes)} / ${formatBytes(gpu.totalVramBytes)}`
                : "—"}
            </dd>
            <dt className="text-muted-foreground">驱动版本</dt>
            <dd>{gpu ? gpu.driverVersion : "—"}</dd>
            <dt className="text-muted-foreground">CUDA 版本</dt>
            <dd>{gpu?.cudaVersion ?? "—"}</dd>
            <dt className="text-muted-foreground">系统内存</dt>
            <dd>{formatBytes(systemInfo.totalRamBytes)}</dd>
            <dt className="text-muted-foreground">CPU 逻辑核心</dt>
            <dd>{systemInfo.cpuLogicalCores}</dd>
            {gpuCount > 1 ? (
              <>
                <dt className="text-muted-foreground">多卡提示</dt>
                <dd>检测到 {gpuCount} 张显卡，当前仅使用第一张</dd>
              </>
            ) : null}
          </dl>
        )}
      </section>
    </div>
  );
}
