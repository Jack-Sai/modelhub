import type { ServiceStatePayload } from "@/lib/types";

export interface ServiceSummary {
  running: number;
  errors: number;
}

export function summarizeServiceStates(
  states: Record<number, ServiceStatePayload>,
): ServiceSummary {
  let running = 0;
  let errors = 0;
  for (const service of Object.values(states)) {
    if (service.state === "running") {
      running += 1;
    } else if (service.state === "error") {
      errors += 1;
    }
  }
  return { running, errors };
}
