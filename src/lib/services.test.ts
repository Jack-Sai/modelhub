import { describe, expect, it } from "vitest";

import {
  buildVisibleLogLines,
  effectiveModelStatus,
  formatServiceConfigSummary,
  isActiveServiceState,
  mergeServiceWithEvent,
  webuiUrl,
} from "@/lib/services";
import type { ServiceSnapshot } from "@/lib/types";

const BASE: ServiceSnapshot = {
  id: 7,
  modelId: 1,
  configId: 2,
  port: 9931,
  pid: 4321,
  state: "starting",
  logPath: "C:\\logs\\7.log",
  startedAt: 1000,
  stoppedAt: null,
  error: null,
  modelName: "Alpha-7B",
  config: {
    configName: "默认",
    host: "127.0.0.1",
    ctxSize: 32768,
    nGpuLayers: 40,
    flashAttn: "on",
    cacheTypeK: "f16",
    cacheTypeV: "q8_0",
  },
};

describe("服务状态与展示派生逻辑", () => {
  it("事件覆盖快照的 state/port/pid/error 且保留配置摘要", () => {
    const merged = mergeServiceWithEvent(BASE, {
      service_id: 7,
      state: "error",
      port: 9932,
      pid: 555,
      error: "进程退出",
    });
    expect(merged.state).toBe("error");
    expect(merged.port).toBe(9932);
    expect(merged.pid).toBe(555);
    expect(merged.error).toBe("进程退出");
    expect(merged.config).toEqual(BASE.config);
    expect(merged.modelName).toBe("Alpha-7B");
  });

  it("没有事件时保持快照原字段", () => {
    expect(mergeServiceWithEvent(BASE, null)).toEqual(BASE);
  });

  it("行内状态优先取事件，未知服务沿用列表状态", () => {
    expect(effectiveModelStatus("idle", undefined, undefined)).toBe("idle");
    expect(effectiveModelStatus("idle", BASE, undefined)).toBe("starting");
    expect(
      effectiveModelStatus("idle", BASE, {
        service_id: 7,
        state: "running",
        port: 9931,
        pid: 4321,
      }),
    ).toBe("running");
  });

  it("活动状态判断覆盖 starting/running/stopping", () => {
    expect(isActiveServiceState("starting")).toBe(true);
    expect(isActiveServiceState("running")).toBe(true);
    expect(isActiveServiceState("stopping")).toBe(true);
    expect(isActiveServiceState("error")).toBe(false);
    expect(isActiveServiceState("stopped")).toBe(false);
  });

  it("WebUI URL 使用配置 host 与端口，无端口返回 null", () => {
    expect(webuiUrl(BASE)).toBe("http://127.0.0.1:9931");
    expect(webuiUrl({ ...BASE, port: null })).toBeNull();
    expect(
      webuiUrl({
        ...BASE,
        config: { ...BASE.config!, host: "127.0.0.2" },
      }),
    ).toBe("http://127.0.0.2:9931");
  });

  it("配置摘要与日志尾部+增量拼接", () => {
    expect(formatServiceConfigSummary(BASE)).toBe(
      "-c 32768 · -ngl 40 · -fa on · KV f16/q8_0",
    );
    expect(formatServiceConfigSummary({ ...BASE, config: null })).toBe("—");

    expect(buildVisibleLogLines(["old-1", "old-2"], ["old-1", "old-2", "new-1"], 2)).toEqual([
      "old-1",
      "old-2",
      "new-1",
    ]);
    expect(buildVisibleLogLines(null, ["a"], null)).toEqual([]);
  });
});
