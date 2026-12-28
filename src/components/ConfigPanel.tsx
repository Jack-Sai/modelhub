import { useCallback, useEffect, useState } from "react";
import { Plus, X } from "lucide-react";

import { ConfigForm } from "@/components/ConfigForm";
import { Button } from "@/components/ui/button";
import {
  draftFromParams,
  findEditingConfig,
  newConfigDraft,
  nextCloneName,
  type ConfigDraft,
} from "@/lib/config";
import { cloneConfig, deleteConfig, listConfigs, saveConfig } from "@/lib/ipc";
import type { ConfigParams, ConfigRecord, ModelItem } from "@/lib/types";
import { cn } from "@/lib/utils";

interface ConfigPanelProps {
  model: ModelItem;
  onClose: () => void;
}

interface EditingState {
  id: number | null;
  draft: ConfigDraft;
}

interface Feedback {
  kind: "success" | "error";
  text: string;
}

export function ConfigPanel({ model, onClose }: ConfigPanelProps) {
  const [configs, setConfigs] = useState<ConfigRecord[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<EditingState | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);
  const [feedback, setFeedback] = useState<Feedback | null>(null);

  const reloadConfigs = useCallback(async () => {
    const list = await listConfigs(model.id);
    setConfigs(list);
    setLoadError(null);
  }, [model.id]);

  useEffect(() => {
    let cancelled = false;
    setConfigs(null);
    setLoadError(null);
    setEditing(null);
    setConfirmDeleteId(null);
    setFeedback(null);
    listConfigs(model.id)
      .then((list) => {
        if (!cancelled) {
          setConfigs(list);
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
  }, [model.id]);

  const startCreate = () => {
    setEditing({ id: null, draft: newConfigDraft(model) });
    setConfirmDeleteId(null);
    setFeedback(null);
  };

  const startEdit = (config: ConfigRecord) => {
    setEditing({ id: config.id, draft: draftFromParams(config.name, config.params) });
    setConfirmDeleteId(null);
    setFeedback(null);
  };

  const handleSave = async (name: string, params: ConfigParams) => {
    if (!editing) {
      return;
    }
    setBusy(true);
    setFeedback(null);
    try {
      const existing = findEditingConfig(configs, editing.id);
      const isDefault =
        editing.id === null ? (configs?.length ?? 0) === 0 : Boolean(existing?.isDefault);
      await saveConfig({
        id: editing.id,
        modelId: model.id,
        name,
        isDefault,
        params,
      });
      setEditing(null);
      await reloadConfigs();
      setFeedback({ kind: "success", text: "预设已保存" });
    } catch (error) {
      setFeedback({ kind: "error", text: `保存失败：${String(error)}` });
    } finally {
      setBusy(false);
    }
  };

  const handleClone = async (config: ConfigRecord) => {
    setBusy(true);
    setFeedback(null);
    try {
      const newName = nextCloneName(
        (configs ?? []).map((item) => item.name),
        config.name,
      );
      await cloneConfig(config.id, newName);
      await reloadConfigs();
      setFeedback({ kind: "success", text: `已克隆为“${newName}”` });
    } catch (error) {
      setFeedback({ kind: "error", text: `克隆失败：${String(error)}` });
    } finally {
      setBusy(false);
    }
  };

  const handleSetDefault = async (config: ConfigRecord) => {
    setBusy(true);
    setFeedback(null);
    try {
      await saveConfig({
        id: config.id,
        modelId: model.id,
        name: config.name,
        isDefault: true,
        params: config.params,
      });
      await reloadConfigs();
      setFeedback({ kind: "success", text: "已设为默认" });
    } catch (error) {
      setFeedback({ kind: "error", text: `设置默认失败：${String(error)}` });
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async (config: ConfigRecord) => {
    setBusy(true);
    setFeedback(null);
    try {
      await deleteConfig(config.id);
      if (editing?.id === config.id) {
        setEditing(null);
      }
      setConfirmDeleteId(null);
      await reloadConfigs();
      setFeedback({ kind: "success", text: "已删除预设" });
    } catch (error) {
      setFeedback({ kind: "error", text: `删除失败：${String(error)}` });
    } finally {
      setBusy(false);
    }
  };

  return (
    <aside
      aria-label="配置面板"
      className="flex w-[480px] shrink-0 flex-col border-l bg-background"
    >
      <header className="flex items-center justify-between gap-3 border-b px-4 py-3">
        <div className="min-w-0">
          <h2 className="text-base font-semibold">配置预设</h2>
          <p className="truncate text-xs text-muted-foreground" title={model.filePath}>
            {model.name}
          </p>
        </div>
        <Button type="button" variant="ghost" size="icon" aria-label="关闭配置面板" onClick={onClose}>
          <X aria-hidden="true" />
        </Button>
      </header>

      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto p-4">
        <div className="flex items-center justify-between gap-2">
          <Button
            type="button"
            size="sm"
            onClick={startCreate}
            disabled={busy || editing !== null}
          >
            <Plus aria-hidden="true" />
            新建预设
          </Button>
          {feedback ? (
            <span
              role={feedback.kind === "error" ? "alert" : "status"}
              className={cn(
                "text-xs",
                feedback.kind === "error" ? "text-error" : "text-success",
              )}
            >
              {feedback.text}
            </span>
          ) : null}
        </div>

        {editing ? (
          <ConfigForm
            key={editing.id ?? "new"}
            initialDraft={editing.draft}
            busy={busy}
            onSave={handleSave}
            onCancel={() => setEditing(null)}
          />
        ) : null}

        {loadError ? (
          <p role="alert" className="text-sm text-error">
            读取预设失败：{loadError}
          </p>
        ) : configs === null ? (
          <p className="text-sm text-muted-foreground">正在加载预设…</p>
        ) : configs.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            还没有配置预设，点击“新建预设”按 GGUF 元数据创建默认配置。
          </p>
        ) : (
          <ul className="flex flex-col gap-2" aria-label="预设列表">
            {configs.map((config) => (
              <li key={config.id} className="rounded-lg border px-3 py-2 text-sm">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate font-medium">{config.name}</span>
                      {config.isDefault ? (
                        <span className="rounded bg-success/15 px-1.5 py-0.5 text-[11px] font-medium text-success">
                          默认
                        </span>
                      ) : null}
                    </div>
                    <p className="mt-1 text-xs text-muted-foreground">
                      -c {config.params.ctxSize} · -ngl {config.params.nGpuLayers} · --port{" "}
                      {config.params.port ?? "自动"} · KV {config.params.cacheTypeK}/
                      {config.params.cacheTypeV}
                    </p>
                  </div>
                  <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                    {confirmDeleteId === config.id ? (
                      <>
                        <Button
                          type="button"
                          size="sm"
                          variant="destructive"
                          disabled={busy}
                          aria-label={`确认删除 ${config.name}`}
                          onClick={() => void handleDelete(config)}
                        >
                          确认删除
                        </Button>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={busy}
                          onClick={() => setConfirmDeleteId(null)}
                        >
                          取消
                        </Button>
                      </>
                    ) : (
                      <>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={busy}
                          aria-label={`编辑 ${config.name}`}
                          onClick={() => startEdit(config)}
                        >
                          编辑
                        </Button>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={busy}
                          aria-label={`克隆 ${config.name}`}
                          onClick={() => void handleClone(config)}
                        >
                          克隆
                        </Button>
                        {!config.isDefault ? (
                          <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            aria-label={`将 ${config.name} 设为默认`}
                            onClick={() => void handleSetDefault(config)}
                          >
                            设为默认
                          </Button>
                        ) : null}
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={busy}
                          aria-label={`删除 ${config.name}`}
                          onClick={() => setConfirmDeleteId(config.id)}
                        >
                          删除
                        </Button>
                      </>
                    )}
                  </div>
                </div>
              </li>
            ))}
          </ul>
        )}
      </div>
    </aside>
  );
}
