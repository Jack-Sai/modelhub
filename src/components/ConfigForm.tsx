import { useState, type FormEvent } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { parseConfigDraft, type ConfigDraft } from "@/lib/config";
import type { ConfigParams, FlashAttn } from "@/lib/types";
import { cn } from "@/lib/utils";

interface ConfigFormProps {
  initialDraft: ConfigDraft;
  busy: boolean;
  onSave: (name: string, params: ConfigParams) => void;
  onCancel: () => void;
}

const FLASH_ATTN_OPTIONS: { value: FlashAttn; label: string }[] = [
  { value: "on", label: "开启" },
  { value: "off", label: "关闭" },
  { value: "auto", label: "自动" },
];

function Field({
  id,
  label,
  children,
}: {
  id: string;
  label: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className="text-xs font-medium">
        {label}
      </label>
      {children}
    </div>
  );
}

export function ConfigForm({ initialDraft, busy, onSave, onCancel }: ConfigFormProps) {
  const [draft, setDraft] = useState<ConfigDraft>(initialDraft);
  const [error, setError] = useState<string | null>(null);

  const update = <K extends keyof ConfigDraft>(key: K, value: ConfigDraft[K]) => {
    setDraft((prev) => ({ ...prev, [key]: value }));
  };

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const result = parseConfigDraft(draft);
    if (!result.ok) {
      setError(result.error);
      return;
    }
    setError(null);
    onSave(result.name, result.params);
  };

  return (
    <form
      aria-label="配置预设表单"
      noValidate
      onSubmit={handleSubmit}
      className="flex flex-col gap-4 rounded-lg border p-4"
    >
      <Field id="config-name" label="预设名称">
        <Input
          id="config-name"
          value={draft.name}
          onChange={(event) => update("name", event.target.value)}
          placeholder="例如 默认、32K 上下文"
        />
      </Field>

      <div className="grid grid-cols-2 gap-3">
        <Field id="config-ctx-size" label="上下文长度 (-c)">
          <Input
            id="config-ctx-size"
            type="number"
            min={1}
            value={draft.ctxSize}
            onChange={(event) => update("ctxSize", event.target.value)}
          />
        </Field>
        <Field id="config-ngl" label="GPU 卸载层数 (-ngl)">
          <Input
            id="config-ngl"
            type="number"
            min={0}
            value={draft.nGpuLayers}
            onChange={(event) => update("nGpuLayers", event.target.value)}
          />
        </Field>
        <Field id="config-host" label="监听地址 (--host)">
          <Input
            id="config-host"
            value={draft.host}
            onChange={(event) => update("host", event.target.value)}
          />
        </Field>
        <Field id="config-port" label="端口 (--port，留空自动分配)">
          <Input
            id="config-port"
            inputMode="numeric"
            value={draft.port}
            placeholder="留空自动分配"
            onChange={(event) => update("port", event.target.value)}
          />
        </Field>
        <Field id="config-parallel" label="并行槽位 (-np)">
          <Input
            id="config-parallel"
            type="number"
            min={1}
            value={draft.parallel}
            onChange={(event) => update("parallel", event.target.value)}
          />
        </Field>
        <Field id="config-top-p" label="Top-P (--top-p)">
          <Input
            id="config-top-p"
            type="number"
            step="0.01"
            min={0.01}
            max={1}
            value={draft.topP}
            onChange={(event) => update("topP", event.target.value)}
          />
        </Field>
        <Field id="config-cache-k" label="K 缓存量化 (--cache-type-k)">
          <Input
            id="config-cache-k"
            value={draft.cacheTypeK}
            onChange={(event) => update("cacheTypeK", event.target.value)}
          />
        </Field>
        <Field id="config-cache-v" label="V 缓存量化 (--cache-type-v)">
          <Input
            id="config-cache-v"
            value={draft.cacheTypeV}
            onChange={(event) => update("cacheTypeV", event.target.value)}
          />
        </Field>
        <Field id="config-spec-type" label="MTP --spec-type">
          <Input
            id="config-spec-type"
            value={draft.specType}
            placeholder="留空不启用"
            onChange={(event) => update("specType", event.target.value)}
          />
        </Field>
        <Field id="config-spec-draft" label="MTP --spec-draft-n-max">
          <Input
            id="config-spec-draft"
            type="number"
            min={1}
            value={draft.specDraftNMax}
            placeholder="留空不启用"
            onChange={(event) => update("specDraftNMax", event.target.value)}
          />
        </Field>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-xs font-medium">Flash Attention (-fa)</span>
        <div role="group" aria-label="Flash Attention (-fa)" className="flex items-center gap-2">
          {FLASH_ATTN_OPTIONS.map((option) => (
            <Button
              key={option.value}
              type="button"
              size="sm"
              aria-label={`Flash Attention ${option.label}`}
              aria-pressed={draft.flashAttn === option.value}
              variant={draft.flashAttn === option.value ? "default" : "outline"}
              onClick={() => update("flashAttn", option.value)}
            >
              {option.label}
            </Button>
          ))}
        </div>
      </div>

      <details className="rounded-md border px-3 py-2">
        <summary className="cursor-pointer text-xs font-medium">高级参数</summary>
        <div className="mt-2 flex flex-col gap-1.5">
          <label htmlFor="config-advanced" className="text-xs text-muted-foreground">
            每行一个参数，例如 --threads=8
          </label>
          <textarea
            id="config-advanced"
            aria-label="高级参数（每行一个）"
            rows={3}
            value={draft.advancedText}
            onChange={(event) => update("advancedText", event.target.value)}
            className={cn(
              "w-full rounded-md border border-input bg-transparent px-3 py-2 font-mono text-xs shadow-xs outline-none",
              "focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50",
            )}
          />
        </div>
      </details>

      {error ? (
        <p role="alert" className="text-xs text-error">
          {error}
        </p>
      ) : null}

      <div className="flex items-center gap-2">
        <Button type="submit" size="sm" disabled={busy}>
          {busy ? "保存中…" : "保存预设"}
        </Button>
        <Button type="button" size="sm" variant="outline" onClick={onCancel} disabled={busy}>
          取消
        </Button>
      </div>
    </form>
  );
}
