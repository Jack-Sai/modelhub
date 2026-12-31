import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Copy, X } from "lucide-react";

import { Button } from "@/components/ui/button";
import { copyText } from "@/lib/clipboard";
import { modelStatusMeta } from "@/lib/models";
import { formatServiceConfigSummary, webuiUrl } from "@/lib/services";
import type { ModelStatus, ServiceSnapshot } from "@/lib/types";
import { cn } from "@/lib/utils";

interface ServicePanelProps {
  service: ServiceSnapshot;
  logsOpen: boolean;
  logLines: string[];
  logError: string | null;
  logsLoading: boolean;
  busy: boolean;
  actionError: string | null;
  onStop: () => void;
  onRestart: () => void;
  onToggleLogs: () => void;
  onClose: () => void;
}

export function ServicePanel({
  service,
  logsOpen,
  logLines,
  logError,
  logsLoading,
  busy,
  actionError,
  onStop,
  onRestart,
  onToggleLogs,
  onClose,
}: ServicePanelProps) {
  const [copyFeedback, setCopyFeedback] = useState<string | null>(null);
  const [webuiError, setWebuiError] = useState<string | null>(null);

  useEffect(() => {
    setCopyFeedback(null);
    setWebuiError(null);
  }, [service.port, service.id]);

  const status = modelStatusMeta(service.state as ModelStatus);
  const url = webuiUrl(service);
  const canStop = service.state === "starting" || service.state === "running";
  const canRestart =
    !busy && service.state !== "starting" && service.state !== "stopping";

  const handleCopyPort = async () => {
    if (service.port === null) {
      return;
    }
    const ok = await copyText(String(service.port));
    setCopyFeedback(ok ? "已复制" : "复制失败");
  };

  const handleOpenWebui = async () => {
    if (!url) {
      return;
    }
    setWebuiError(null);
    try {
      await openUrl(url);
    } catch (error) {
      setWebuiError(`打开浏览器失败：${String(error)}`);
    }
  };

  return (
    <aside
      aria-label="服务详情"
      className="flex w-[480px] shrink-0 flex-col border-l bg-background"
    >
      <header className="flex items-center justify-between gap-3 border-b px-4 py-3">
        <div className="min-w-0">
          <h2 className="text-base font-semibold">服务详情</h2>
          <p className="truncate text-xs text-muted-foreground" title={service.logPath ?? ""}>
            {service.modelName ?? `模型 #${service.modelId}`}
            {service.config?.configName ? ` · ${service.config.configName}` : ""}
          </p>
        </div>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label="关闭服务详情"
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </header>

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4 text-sm">
        <div className="flex items-center gap-2">
          <span
            className={cn("size-2.5 rounded-full", status.dotClass)}
            aria-hidden="true"
          />
          <span className="font-medium">{status.label}</span>
        </div>

        {service.error ? (
          <p role="alert" className="rounded-md border border-error/40 bg-error/10 px-3 py-2 text-xs text-error">
            {service.error}
          </p>
        ) : null}
        {actionError ? (
          <p role="alert" className="text-xs text-error">
            {actionError}
          </p>
        ) : null}

        <dl className="grid grid-cols-[7rem_1fr] gap-x-3 gap-y-2">
          <dt className="text-muted-foreground">端口</dt>
          <dd className="flex items-center gap-2">
            <span data-testid="service-port" className="font-mono">
              {service.port ?? "—"}
            </span>
            {service.port !== null ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label="复制端口"
                onClick={() => void handleCopyPort()}
              >
                <Copy aria-hidden="true" />
                复制
              </Button>
            ) : null}
            {copyFeedback ? (
              <span role="status" className="text-xs text-success">
                {copyFeedback}
              </span>
            ) : null}
          </dd>

          <dt className="text-muted-foreground">PID</dt>
          <dd data-testid="service-pid" className="font-mono">
            {service.pid ?? "—"}
          </dd>

          <dt className="text-muted-foreground">监听地址</dt>
          <dd>{service.config?.host ?? "—"}</dd>

          <dt className="text-muted-foreground">配置摘要</dt>
          <dd data-testid="service-config-summary">
            {formatServiceConfigSummary(service)}
          </dd>
        </dl>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={onStop}
            disabled={!canStop || busy}
          >
            停止
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={onRestart}
            disabled={!canRestart}
          >
            重启
          </Button>
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => void handleOpenWebui()}
            disabled={!url}
          >
            打开 WebUI
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            aria-expanded={logsOpen}
            onClick={onToggleLogs}
          >
            {logsOpen ? "收起日志" : "查看日志"}
          </Button>
        </div>

        {webuiError ? (
          <p role="alert" className="text-xs text-error">
            {webuiError}
          </p>
        ) : null}

        {logsOpen ? (
          <section aria-label="服务日志" className="flex flex-col gap-2 border-t pt-3">
            <h3 className="text-xs font-medium text-muted-foreground">日志尾部</h3>
            {logError ? (
              <p role="alert" className="text-xs text-error">
                读取日志失败：{logError}
              </p>
            ) : logsLoading ? (
              <p className="text-xs text-muted-foreground">正在读取日志…</p>
            ) : logLines.length === 0 ? (
              <p className="text-xs text-muted-foreground">暂无日志</p>
            ) : (
              <pre
                data-testid="service-log-lines"
                className="max-h-72 overflow-auto rounded-md border bg-muted/40 p-2 font-mono text-xs whitespace-pre-wrap break-all"
              >
                {logLines.join("\n")}
              </pre>
            )}
          </section>
        ) : null}
      </div>
    </aside>
  );
}
