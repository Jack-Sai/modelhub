import { ArrowDown, ArrowUp, ArrowUpDown } from "lucide-react";

import { Button } from "@/components/ui/button";
import { formatBytes } from "@/lib/format";
import { formatLastUsed, formatParamSize, modelStatusMeta } from "@/lib/models";
import { isActiveServiceState } from "@/lib/services";
import type { ModelItem, ModelSort, SortOrder } from "@/lib/types";
import { cn } from "@/lib/utils";

interface ModelTableProps {
  models: ModelItem[];
  sort: ModelSort;
  order: SortOrder;
  selectedModelId: number | null;
  serviceIds: Record<number, number>;
  busyModelId: number | null;
  onSort: (column: ModelSort) => void;
  onOpenConfig: (model: ModelItem) => void;
  onOpenService: (model: ModelItem) => void;
  onStart: (model: ModelItem) => void;
}

interface SortableHeaderProps {
  label: string;
  column: ModelSort;
  sort: ModelSort;
  order: SortOrder;
  onSort: (column: ModelSort) => void;
}

function SortableHeader({ label, column, sort, order, onSort }: SortableHeaderProps) {
  const active = sort === column;
  const Icon = active ? (order === "asc" ? ArrowUp : ArrowDown) : ArrowUpDown;
  return (
    <button
      type="button"
      aria-label={`按${label}排序`}
      onClick={() => onSort(column)}
      className={cn(
        "inline-flex items-center gap-1 font-medium transition-colors hover:text-foreground",
        active && "text-foreground",
      )}
    >
      {label}
      <Icon className="size-3.5" aria-hidden="true" />
    </button>
  );
}

function ariaSort(active: boolean, order: SortOrder): "ascending" | "descending" | "none" {
  if (!active) {
    return "none";
  }
  return order === "asc" ? "ascending" : "descending";
}

export function ModelTable({
  models,
  sort,
  order,
  selectedModelId,
  serviceIds,
  busyModelId,
  onSort,
  onOpenConfig,
  onOpenService,
  onStart,
}: ModelTableProps) {
  return (
    <div className="overflow-x-auto rounded-lg border">
      <table className="w-full text-left text-sm">
        <thead className="border-b bg-muted/40 text-xs text-muted-foreground">
          <tr>
            <th className="px-3 py-2" aria-sort={ariaSort(sort === "name", order)}>
              <SortableHeader label="名称" column="name" sort={sort} order={order} onSort={onSort} />
            </th>
            <th className="px-3 py-2 font-medium">量化</th>
            <th className="px-3 py-2 font-medium">参数规模</th>
            <th className="px-3 py-2" aria-sort={ariaSort(sort === "size", order)}>
              <SortableHeader label="大小" column="size" sort={sort} order={order} onSort={onSort} />
            </th>
            <th
              className="px-3 py-2 font-medium"
              title="列表展示估算：文件大小 + max(512 MiB, 10%)；启动拦截另按 文件大小 + 总显存/8 计算"
            >
              估算显存
            </th>
            <th className="px-3 py-2" aria-sort={ariaSort(sort === "lastUsed", order)}>
              <SortableHeader
                label="上次使用"
                column="lastUsed"
                sort={sort}
                order={order}
                onSort={onSort}
              />
            </th>
            <th className="px-3 py-2 font-medium">状态</th>
            <th className="px-3 py-2 text-right font-medium">操作</th>
          </tr>
        </thead>
        <tbody>
          {models.map((model) => {
            const status = modelStatusMeta(model.status);
            const active = isActiveServiceState(model.status);
            const hasService = serviceIds[model.id] !== undefined;
            return (
              <tr
                key={model.id}
                data-selected={selectedModelId === model.id || undefined}
                className={cn(
                  "border-b last:border-0 hover:bg-muted/30",
                  selectedModelId === model.id && "bg-muted/50",
                )}
              >
                <td className="max-w-[16rem] truncate px-3 py-2 font-medium" title={model.filePath}>
                  {model.name}
                </td>
                <td className="px-3 py-2">{model.quantType ?? "—"}</td>
                <td className="px-3 py-2">
                  {formatParamSize(model.paramSizeB, model.paramSizeEstimated)}
                </td>
                <td className="px-3 py-2">{formatBytes(model.fileSizeBytes)}</td>
                <td className="px-3 py-2">
                  {model.estimatedVramBytes === null
                    ? "—"
                    : formatBytes(model.estimatedVramBytes)}
                </td>
                <td className="px-3 py-2">{formatLastUsed(model.lastUsedAt)}</td>
                <td className="px-3 py-2">
                  <span className="inline-flex items-center gap-1.5">
                    <span
                      className={cn("size-2 rounded-full", status.dotClass)}
                      aria-hidden="true"
                    />
                    <span>{status.label}</span>
                  </span>
                </td>
                <td className="px-3 py-2">
                  <div className="flex items-center justify-end gap-2">
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      aria-label={`配置 ${model.name}`}
                      onClick={() => onOpenConfig(model)}
                    >
                      配置
                    </Button>
                    {hasService ? (
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        aria-label={`查看 ${model.name} 服务`}
                        onClick={() => onOpenService(model)}
                      >
                        服务
                      </Button>
                    ) : null}
                    <Button
                      type="button"
                      size="sm"
                      aria-label={`启动 ${model.name}`}
                      disabled={active || busyModelId === model.id}
                      title={active ? "服务正在启动或运行中" : undefined}
                      onClick={() => onStart(model)}
                    >
                      {busyModelId === model.id ? "启动中…" : "启动"}
                    </Button>
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
