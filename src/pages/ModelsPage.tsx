import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Plus, RefreshCw } from "lucide-react";

import { ConfigPanel } from "@/components/ConfigPanel";
import { ModelTable } from "@/components/ModelTable";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { addModelFile, listModels, scanModels } from "@/lib/ipc";
import { nextSortState } from "@/lib/models";
import type { ModelItem, ModelSort, Settings, SortOrder } from "@/lib/types";
import { cn } from "@/lib/utils";

interface ModelsPageProps {
  settings: Settings | null;
  settingsError: string | null;
  modelsRevision: number;
  onOpenSettings: () => void;
}

interface EmptyStateProps {
  title: string;
  description: string;
  children?: React.ReactNode;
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

  const selectedModel = models?.find((model) => model.id === selectedModelId) ?? null;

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
        ) : models === null ? (
          <p className="text-sm text-muted-foreground">正在加载模型列表…</p>
        ) : models.length > 0 ? (
          <ModelTable
            models={models}
            sort={sort}
            order={order}
            selectedModelId={selectedModelId}
            onSort={handleSort}
            onOpenConfig={(model) => setSelectedModelId(model.id)}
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
    </div>
  );
}
