import type { ModelSort, ModelStatus, SortOrder } from "@/lib/types";

export interface StatusMeta {
  label: string;
  dotClass: string;
}

const STATUS_META: Record<ModelStatus, StatusMeta> = {
  idle: { label: "空闲", dotClass: "bg-muted-foreground" },
  starting: { label: "启动中", dotClass: "bg-warning" },
  running: { label: "运行中", dotClass: "bg-success" },
  stopping: { label: "停止中", dotClass: "bg-warning" },
  error: { label: "错误", dotClass: "bg-error" },
  stopped: { label: "已停止", dotClass: "bg-muted-foreground" },
};

export function modelStatusMeta(status: ModelStatus): StatusMeta {
  return STATUS_META[status];
}

export function formatParamSize(paramSizeB: number | null, estimated: boolean): string {
  if (paramSizeB === null || !Number.isFinite(paramSizeB)) {
    return "—";
  }
  return `${paramSizeB.toFixed(1)}B${estimated ? "（估算）" : ""}`;
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatLastUsed(timestampMs: number | null): string {
  if (timestampMs === null) {
    return "从未使用";
  }
  const date = new Date(timestampMs);
  if (Number.isNaN(date.getTime())) {
    return "—";
  }
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(
    date.getHours(),
  )}:${pad2(date.getMinutes())}`;
}

/**
 * 点击列头时的下一组排序状态：同列再次点击切升/降；
 * 新列按语义选默认方向（名称升序，大小与最近使用降序）。
 */
export function nextSortState(
  currentSort: ModelSort,
  currentOrder: SortOrder,
  clicked: ModelSort,
): { sort: ModelSort; order: SortOrder } {
  if (currentSort === clicked) {
    return { sort: clicked, order: currentOrder === "asc" ? "desc" : "asc" };
  }
  return { sort: clicked, order: clicked === "name" ? "asc" : "desc" };
}
