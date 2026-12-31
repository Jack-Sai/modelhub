import type { ModelStatus, ServiceSnapshot, ServiceState, ServiceStatePayload } from "@/lib/types";

const ACTIVE_STATES: ReadonlySet<ServiceState> = new Set(["starting", "running", "stopping"]);

export function isActiveServiceState(state: ServiceState | ModelStatus): boolean {
  return ACTIVE_STATES.has(state as ServiceState);
}

/** 用事件里的最新 state/port/pid/error 覆盖快照，保留配置摘要等静态信息。 */
export function mergeServiceWithEvent(
  base: ServiceSnapshot,
  live: ServiceStatePayload | null | undefined,
): ServiceSnapshot {
  if (!live) {
    return base;
  }
  return {
    ...base,
    state: live.state,
    port: live.port ?? base.port,
    pid: live.pid ?? base.pid,
    error: live.error ?? null,
  };
}

/** 行内状态点：已知服务实例时以事件状态为准，否则用列表接口返回的状态。 */
export function effectiveModelStatus(
  baseStatus: ModelStatus,
  snapshot: ServiceSnapshot | undefined,
  live: ServiceStatePayload | null | undefined,
): ModelStatus {
  if (!snapshot) {
    return baseStatus;
  }
  return (live?.state ?? snapshot.state) as ModelStatus;
}

export function webuiUrl(service: ServiceSnapshot): string | null {
  if (service.port === null) {
    return null;
  }
  const host = service.config?.host ?? "127.0.0.1";
  return `http://${host}:${service.port}`;
}

export function formatServiceConfigSummary(service: ServiceSnapshot): string {
  const config = service.config;
  if (!config) {
    return "—";
  }
  return `-c ${config.ctxSize} · -ngl ${config.nGpuLayers} · -fa ${config.flashAttn} · KV ${config.cacheTypeK}/${config.cacheTypeV}`;
}

/** 日志显示 = 打开时读到的文件尾部 + 打开之后事件增量追加的行。 */
export function buildVisibleLogLines(
  tail: string[] | null,
  eventLines: string[] | undefined,
  baseline: number | null,
): string[] {
  const base = tail ?? [];
  if (baseline === null) {
    return base;
  }
  return [...base, ...(eventLines ?? []).slice(baseline)];
}
