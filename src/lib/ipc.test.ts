import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  activateAndShow,
  getSettings,
  getSystemInfo,
  updateSettings,
} from "@/lib/ipc";
import { subscribe } from "@/lib/tauri";
import type { Settings } from "@/lib/types";

const invokeMock = vi.mocked(invoke);
const listenMock = vi.mocked(listen);

const sampleSettings: Settings = {
  llamaServerDir: "C:\\llama.cpp\\build\\bin\\Release",
  modelRootDir: "D:\\Models",
  portRangeStart: 9931,
  portRangeEnd: 9999,
  theme: "system",
  autoScan: true,
};

beforeEach(() => {
  vi.clearAllMocks();
});

describe("IPC 薄封装", () => {
  it("按约定的命令名转发调用并原样传递设置载荷", async () => {
    invokeMock.mockImplementation(async () => undefined as never);

    await getSettings();
    expect(invokeMock).toHaveBeenLastCalledWith("get_settings", undefined);

    await updateSettings(sampleSettings);
    expect(invokeMock).toHaveBeenLastCalledWith("update_settings", {
      settings: sampleSettings,
    });

    await getSystemInfo();
    expect(invokeMock).toHaveBeenLastCalledWith("get_system_info", undefined);

    await activateAndShow();
    expect(invokeMock).toHaveBeenLastCalledWith("activate_and_show", undefined);
  });

  it("事件订阅只把 payload 交给回调并返回取消函数", async () => {
    const unlisten = vi.fn();
    listenMock.mockResolvedValue(unlisten);
    const handler = vi.fn();

    const stop = await subscribe<{ lines: string[] }>("service://log", handler);
    const listener = listenMock.mock.calls[0][1] as (event: {
      payload: { lines: string[] };
    }) => void;
    listener({ payload: { lines: ["ready"] } });

    expect(handler).toHaveBeenCalledWith({ lines: ["ready"] });
    expect(stop).toBe(unlisten);
  });
});
