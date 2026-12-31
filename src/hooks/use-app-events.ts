import { useState } from "react";

import { useEventSubscription } from "@/hooks/use-event-subscription";
import { EVENTS } from "@/lib/ipc";
import type { GpuSnapshot, ServiceLogPayload, ServiceStatePayload } from "@/lib/types";

export interface AppEventsState {
  serviceStates: Record<number, ServiceStatePayload>;
  logLines: Record<number, string[]>;
  gpuSnapshot: GpuSnapshot | null;
  modelsRevision: number;
}

/** App 挂载时统一监听四类后端事件，结果只保存在 App 本地状态里。 */
export function useAppEvents(): AppEventsState {
  const [serviceStates, setServiceStates] = useState<Record<number, ServiceStatePayload>>({});
  const [logLines, setLogLines] = useState<Record<number, string[]>>({});
  const [gpuSnapshot, setGpuSnapshot] = useState<GpuSnapshot | null>(null);
  const [modelsRevision, setModelsRevision] = useState(0);

  useEventSubscription<ServiceStatePayload>(EVENTS.serviceState, (payload) => {
    setServiceStates((prev) => ({ ...prev, [payload.service_id]: payload }));
  });

  useEventSubscription<ServiceLogPayload>(EVENTS.serviceLog, (payload) => {
    setLogLines((prev) => ({
      ...prev,
      [payload.service_id]: [...(prev[payload.service_id] ?? []), ...payload.lines],
    }));
  });

  useEventSubscription<GpuSnapshot>(EVENTS.gpuUpdated, (payload) => {
    setGpuSnapshot(payload);
  });

  useEventSubscription<void>(EVENTS.modelsChanged, () => {
    setModelsRevision((revision) => revision + 1);
  });

  return { serviceStates, logLines, gpuSnapshot, modelsRevision };
}
