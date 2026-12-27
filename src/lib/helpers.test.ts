import { describe, expect, it } from "vitest";

import { formatBytes } from "@/lib/format";
import { summarizeServiceStates } from "@/lib/service-status";
import type { ServiceStatePayload } from "@/lib/types";

describe("formatBytes", () => {
  it("按 1024 进制格式化显存与内存容量", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(16 * 1024 ** 3)).toBe("16.0 GB");
    expect(formatBytes(512 * 1024 ** 2)).toBe("512 MB");
    expect(formatBytes(Number.NaN)).toBe("—");
  });
});

describe("summarizeServiceStates", () => {
  it("只统计运行中与错误状态的实例", () => {
    const states: Record<number, ServiceStatePayload> = {
      1: { service_id: 1, state: "running", port: 9931 },
      2: { service_id: 2, state: "error", error: "health timeout" },
      3: { service_id: 3, state: "stopped" },
      4: { service_id: 4, state: "starting" },
    };
    expect(summarizeServiceStates(states)).toEqual({ running: 1, errors: 1 });
    expect(summarizeServiceStates({})).toEqual({ running: 0, errors: 0 });
  });
});
