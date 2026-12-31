import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Plus, RefreshCw } from "lucide-react";

import { ConfigPanel } from "@/components/ConfigPanel";
import { ModelTable } from "@/components/ModelTable";
import { RiskWarningDialog } from "@/components/RiskWarningDialog";
import { ServicePanel } from "@/components/ServicePanel";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  addModelFile,
  getService,
  listModels,
  readLogTail,
  restartService,
  scanModels,
  startService,
  stopService,
} from "@/lib/ipc";
import { nextSortState } from "@/lib/models";
import {
  buildVisibleLogLines,
  effectiveModelStatus,
  mergeServiceWithEvent,
} from "@/lib/services";
import type {
  ModelItem,
  ModelSort,
  RiskInfo,
  ServiceSnapshot,
  ServiceStatePayload,
  Settings,
  SortOrder,
} from "@/lib/types";
import { cn } from "@/lib/utils";

interface ModelsPageProps {
  settings: Settings | null;
  settingsError: string | null;
  modelsRevision: number;
  serviceStates: Record<number, ServiceStatePayload>;
  logLines: Record<number, string[]>;
  onOpenSettings: () => void;
}

interface EmptyStateProps {
  title: string;
  description: string;
  children?: React.ReactNode;
}

interface RiskRequest {
  model: ModelItem;
  risk: RiskInfo;
  action: "start" | "restart";
  serviceId?: number;
}

function EmptyState({ title, description, children }: EmptyStateProps) {
  return (
    <div className="flex flex-1 flex-col items-center justify-center gap-3 rounded-lg border border-dashed p-10 text-center">
      <p className="text-sm font-medium">{title}</p>
      <p className="max-w-md text-sm text-muted-foreground">{description}</p>
      {children ? <div className="flex flex-wrap items-center justify-center gap-2">{children}</div> : null}
    </div>
  );
}

export function ModelsPage({
  settings,
  settingsError,
  modelsRevision,
  serviceStates,
  logLines,
  onOpenSettings,
}: ModelsPageProps) {
  const [models, setModels] = useState<ModelItem[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  const [addError, setAddError] = useState<string | null>(null);
  const [scanning, setScanning] = useState(false);
  const [adding, setAdding] = useState(false);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<ModelSort>("name");
  const [order, setOrder] = useState<SortOrder>("asc");
  const [reloadToken, setReloadToken] = useState(0);
  const [selectedModelId, setSelectedModelId] = useState<number | null>(null);
  const autoScannedRootRef = useRef<string | null>(null);

  const [serviceSnapshots, setServiceSnapshots] = useState<Record<number, ServiceSnapshot>>({});
  const [serviceByModel, setServiceByModel] = useState<Record<number, number>>({});
  const [selectedServiceId, setSelectedServiceId] = useState<number | null>(null);
  const [activeRisk, setActiveRisk] = useState<RiskRequest | null>(null);
  const [startError, setStartError] = useState<string | null>(null);
  const [serviceActionError, setServiceActionError] = useState<string | null>(null);
  const [busyModelId, setBusyModelId] = useState<number | null>(null);
  const [serviceBusy, setServiceBusy] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);
  const [logTail, setLogTail] = useState<string[] | null>(null);
  const [logBaseline, setLogBaseline] = useState<number | null>(null);
  const [logError, setLogError] = useState<string | null>(null);
  const [logsLoading, setLogsLoading] = useState(false);

  const logLinesRef = useRef(logLines);
  useEffect(() => {
    logLinesRef.current = logLines;
  }, [logLines]);

  const rootDir = settings?.modelRootDir.trim() ?? "";

  useEffect(() => {
    let cancelled = false;
    setLoadError(null);
    listModels({ query, sort, order })
      .then((items) => {
        if (!cancelled) {
          setModels(items);
        }
      })
      .catch((error) => {
        if (!cancelled) {
          setLoadError(String(error));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [query, sort, order, modelsRevision, reloadToken]);

  // 启动后恢复最近一次服务记录，使“服务”入口在重启应用后仍可用。
  useEffect(() => {
    let cancelled = false;
    getService(null)
      .then((snapshot) => {
        if (cancelled || !snapshot) {
          return;
        }
        setServiceSnapshots((prev) =>
          prev[snapshot.id] ? prev : { ...prev, [snapshot.id]: snapshot },
        );
        setServiceByModel((prev) =>
          prev[snapshot.modelId] !== undefined ? prev : { ...prev, [snapshot.modelId]: snapshot.id },
        );
      })
      .catch(() => {
        // 没有历史服务或 IPC 失败时保持空状态即可。
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    setLogsOpen(false);
    setLogTail(null);
    setLogBaseline(null);
    setLogError(null);
    setLogsLoading(false);
    setServiceActionError(null);
  }, [selectedServiceId]);

  const runScan = useCallback(async (target: string) => {
    if (!target) {
      return;
    }
    setScanning(true);
    setScanError(null);
    try {
      await scanModels(target);
      setReloadToken((token) => token + 1);
    } catch (error) {
      setScanError(String(error));
    } finally {
      setScanning(false);
    }
  }, []);

  useEffect(() => {
    if (!settings?.autoScan) {
      autoScannedRootRef.current = null;
      return;
    }
    const root = settings.modelRootDir.trim();
    if (!root || autoScannedRootRef.current === root) {
      return;
    }
    autoScannedRootRef.current = root;
    void runScan(root);
  }, [settings, runScan]);

  const handleAddFile = async () => {
    setAddError(null);
    let selected: string | string[] | null;
    try {
      selected = await open({
        multiple: false,
        directory: false,
        title: "选择 GGUF 模型文件",
        filters: [{ name: "GGUF 模型", extensions: ["gguf"] }],
      });
    } catch (error) {
      setAddError(`打开文件选择器失败：${String(error)}`);
      return;
    }
    if (typeof selected !== "string") {
      return;
    }
    setAdding(true);
    try {
      await addModelFile(selected);
      setReloadToken((token) => token + 1);
    } catch (error) {
      setAddError(`添加模型失败：${String(error)}`);
    } finally {
      setAdding(false);
    }
  };

  const handleSort = (column: ModelSort) => {
    const next = nextSortState(sort, order, column);
    setSort(next.sort);
    setOrder(next.order);
  };

  const trackStartedService = (modelId: number, service: ServiceSnapshot) => {
    setServiceSnapshots((prev) => ({ ...prev, [service.id]: service }));
    setServiceByModel((prev) => ({ ...prev, [modelId]: service.id }));
    setSelectedModelId(null);
    setSelectedServiceId(service.id);
    setLogsOpen(false);
    setLogTail(null);
    setLogBaseline(null);
    setLogError(null);
    setActiveRisk(null);
    setReloadToken((token) => token + 1);
  };

  const handleStart = async (model: ModelItem) => {
    setStartError(null);
    setBusyModelId(model.id);
    try {
      const outcome = await startService(model.id, null, false);
      if (outcome.status === "riskBlocked") {
        setActiveRisk({ model, risk: outcome.risk, action: "start" });
        return;
      }
      trackStartedService(model.id, outcome.service);
    } catch (error) {
      setStartError(`启动失败：${String(error)}`);
    } finally {
      setBusyModelId(null);
    }
  };

  const handleConfirmRisk = async () => {
    if (!activeRisk) {
      return;
    }
    const { model, action, serviceId } = activeRisk;
    setStartError(null);
    setServiceActionError(null);
    if (action === "start") {
      setBusyModelId(model.id);
    } else {
      setServiceBusy(true);
    }
    try {
      const outcome =
        action === "start"
          ? await startService(model.id, null, true)
          : await restartService(serviceId!, true);
      if (outcome.status === "riskBlocked") {
        setActiveRisk({ model, risk: outcome.risk, action, serviceId });
        return;
      }
      trackStartedService(model.id, outcome.service);
    } catch (error) {
      setActiveRisk(null);
      if (action === "start") {
        setStartError(`启动失败：${String(error)}`);
      } else {
        setServiceActionError(`重启失败：${String(error)}`);
      }
    } finally {
      setBusyModelId(null);
      setServiceBusy(false);
    }
  };

  const handleStopService = async () => {
    if (selectedServiceId === null) {
      return;
    }
    setServiceActionError(null);
    setServiceBusy(true);
    try {
      await stopService(selectedServiceId);
    } catch (error) {
      setServiceActionError(`停止失败：${String(error)}`);
    } finally {
      setServiceBusy(false);
    }
  };

  const handleRestartService = async () => {
    if (!selectedService || selectedServiceId === null) {
      return;
    }
    const model = models?.find((item) => item.id === selectedService.modelId) ?? null;
    if (!model) {
      setServiceActionError("找不到该服务对应的模型，无法重启");
      return;
    }
    setServiceActionError(null);
    setServiceBusy(true);
    try {
      const outcome = await restartService(selectedServiceId, false);
      if (outcome.status === "riskBlocked") {
        setActiveRisk({ model, risk: outcome.risk, action: "restart", serviceId: selectedServiceId });
        return;
      }
      trackStartedService(model.id, outcome.service);
    } catch (error) {
      setServiceActionError(`重启失败：${String(error)}`);
    } finally {
      setServiceBusy(false);
    }
  };

  const handleToggleLogs = async () => {
    if (selectedServiceId === null) {
      return;
    }
    if (logsOpen) {
      setLogsOpen(false);
      return;
    }
    const serviceId = selectedServiceId;
    setLogsOpen(true);
    setLogError(null);
    setLogTail(null);
    setLogBaseline(null);
    setLogsLoading(true);
    try {
      const tail = await readLogTail(serviceId, 200);
      // 取完尾部后记录事件游标：之后的新事件行才追加在尾部之后，避免重复。
      const baseline = logLinesRef.current[serviceId]?.length ?? 0;
      setLogTail(tail);
      setLogBaseline(baseline);
    } catch (error) {
      setLogError(String(error));
    } finally {
      setLogsLoading(false);
    }
  };

  const displayModels =
    models === null
      ? null
      : models.map((model) => {
          const serviceId = serviceByModel[model.id];
          const snapshot = serviceId !== undefined ? serviceSnapshots[serviceId] : undefined;
          const live = serviceId !== undefined ? serviceStates[serviceId] : undefined;
          return {
            ...model,
            status: effectiveModelStatus(model.status, snapshot, live),
          };
        });

  const selectedModel =
    displayModels?.find((model) => model.id === selectedModelId) ?? null;
  const selectedBase =
    selectedServiceId !== null ? serviceSnapshots[selectedServiceId] ?? null : null;
  const selectedService = selectedBase
    ? mergeServiceWithEvent(selectedBase, serviceStates[selectedBase.id])
    : null;
  const visibleLogLines =
    selectedServiceId === null
      ? []
      : buildVisibleLogLines(logTail, logLines[selectedServiceId], logBaseline);

  return (
    <div className="flex min-h-0 flex-1">
      <div className="flex min-w-0 flex-1 flex-col gap-4 p-6">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h1 className="text-lg font-semibold">模型列表</h1>
          <div className="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void handleAddFile()}
              disabled={adding}
            >
              <Plus aria-hidden="true" />
              {adding ? "添加中…" : "添加模型文件"}
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => void runScan(rootDir)}
              disabled={!rootDir || scanning}
              title={!rootDir ? "请先在设置中配置模型根目录" : undefined}
            >
              <RefreshCw
                className={cn("size-4", scanning && "animate-spin")}
                aria-hidden="true"
              />
              {scanning ? "扫描中…" : "扫描"}
            </Button>
          </div>
        </div>

        {scanError ? (
          <p role="alert" className="text-sm text-error">
            扫描失败：{scanError}
          </p>
        ) : null}
        {addError ? (
          <p role="alert" className="text-sm text-error">
            {addError}
          </p>
        ) : null}
        {startError ? (
          <p role="alert" className="text-sm text-error">
            {startError}
          </p>
        ) : null}

        <div className="max-w-sm">
          <Input
            aria-label="搜索模型名称"
            placeholder="按名称搜索模型"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>

        {settingsError && !settings ? (
          <p role="alert" className="text-sm text-error">
            读取设置失败：{settingsError}
          </p>
        ) : loadError ? (
          <div role="alert" className="flex items-center gap-3 text-sm text-error">
            加载模型列表失败：{loadError}
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => setReloadToken((token) => token + 1)}
            >
              重试
            </Button>
          </div>
        ) : displayModels === null ? (
          <p className="text-sm text-muted-foreground">正在加载模型列表…</p>
        ) : displayModels.length > 0 ? (
          <ModelTable
            models={displayModels}
            sort={sort}
            order={order}
            selectedModelId={selectedModelId}
            serviceIds={serviceByModel}
            busyModelId={busyModelId}
            onSort={handleSort}
            onOpenConfig={(model) => {
              setSelectedModelId(model.id);
              setSelectedServiceId(null);
            }}
            onOpenService={(model) => {
              const serviceId = serviceByModel[model.id];
              if (serviceId !== undefined) {
                setSelectedModelId(null);
                setSelectedServiceId(serviceId);
              }
            }}
            onStart={(model) => void handleStart(model)}
          />
        ) : query.trim().length > 0 ? (
          <EmptyState
            title="没有匹配的模型"
            description={`没有名称包含“${query.trim()}”的模型。`}
          >
            <Button type="button" size="sm" variant="outline" onClick={() => setQuery("")}>
              清空搜索
            </Button>
          </EmptyState>
        ) : !settings ? (
          <p className="text-sm text-muted-foreground">正在加载设置…</p>
        ) : rootDir.length === 0 ? (
          <div data-testid="empty-unconfigured" className="contents">
            <EmptyState
              title="尚未配置模型根目录"
              description="在设置中填写模型根目录后即可扫描本地 GGUF 模型，也可以直接手动添加模型文件。"
            >
              <Button type="button" size="sm" onClick={onOpenSettings}>
                前往设置
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={() => void handleAddFile()}
                disabled={adding}
              >
                手动添加模型文件
              </Button>
            </EmptyState>
          </div>
        ) : (
          <div data-testid="empty-directory" className="contents">
            <EmptyState
              title={
                scanning ? "正在扫描模型目录…" : "模型根目录中没有找到 GGUF 模型"
              }
              description={`模型根目录：${rootDir}。确认目录中有 .gguf 文件后重新扫描，或手动添加模型文件。`}
            >
              <Button
                type="button"
                size="sm"
                onClick={() => void runScan(rootDir)}
                disabled={scanning}
              >
                {scanning ? "扫描中…" : "立即扫描"}
              </Button>
            </EmptyState>
          </div>
        )}
      </div>

      {selectedModel ? (
        <ConfigPanel model={selectedModel} onClose={() => setSelectedModelId(null)} />
      ) : null}

      {selectedService ? (
        <ServicePanel
          service={selectedService}
          logsOpen={logsOpen}
          logLines={visibleLogLines}
          logError={logError}
          logsLoading={logsLoading}
          busy={serviceBusy}
          actionError={serviceActionError}
          onStop={() => void handleStopService()}
          onRestart={() => void handleRestartService()}
          onToggleLogs={() => void handleToggleLogs()}
          onClose={() => setSelectedServiceId(null)}
        />
      ) : null}

      {activeRisk ? (
        <RiskWarningDialog
          modelName={activeRisk.model.name}
          risk={activeRisk.risk}
          busy={busyModelId !== null || serviceBusy}
          onConfirm={() => void handleConfirmRisk()}
          onCancel={() => setActiveRisk(null)}
        />
      ) : null}
    </div>
  );
}
