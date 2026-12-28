import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  activateAndShow,
  addModelFile,
  cloneConfig,
  deleteConfig,
  getSettings,
  getSystemInfo,
  listConfigs,
  listModels,
  saveConfig,
  scanModels,
  updateSettings,
} from "@/lib/ipc";
import { subscribe } from "@/lib/tauri";
import type { ConfigParams, ModelItem, SaveConfigInput, Settings } from "@/lib/types";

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

const sampleParams: ConfigParams = {
  ctxSize: 4096,
  nGpuLayers: 32,
  host: "127.0.0.1",
  port: null,
  parallel: 1,
  flashAttn: "on",
  topP: 0.95,
  cacheTypeK: "f16",
  cacheTypeV: "f16",
  specType: null,
  specDraftNMax: null,
  advancedArgs: [],
};

const sampleModel: ModelItem = {
  id: 7,
  name: "demo",
  filePath: "C:\\models\\demo.gguf",
  fileSizeBytes: 1024,
  quantType: "Q4_K_M",
  paramSizeB: 7.2,
  paramSizeEstimated: false,
  contextLength: 4096,
  architecture: "llama",
  blockCount: 32,
  embeddingLength: 4096,
  estimatedVramBytes: 2048,
  lastUsedAt: null,
  createdAt: 1,
  status: "idle",
};

beforeEach(() => {
  vi.clearAllMocks();
  invokeMock.mockImplementation(async () => undefined as never);
});

describe("IPC 薄封装", () => {
  it("按约定的命令名转发设置、系统信息与窗口激活调用", async () => {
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

  it("模型与配置命令使用 camelCase 参数键并原样转发载荷", async () => {
    invokeMock.mockResolvedValue(sampleModel as never);
    await scanModels("D:\\Models");
    expect(invokeMock).toHaveBeenLastCalledWith("scan_models", { rootDir: "D:\\Models" });

    await addModelFile("C:\\models\\demo.gguf");
    expect(invokeMock).toHaveBeenLastCalledWith("add_model_file", {
      path: "C:\\models\\demo.gguf",
    });

    await listModels({ query: "demo", sort: "lastUsed", order: "desc" });
    expect(invokeMock).toHaveBeenLastCalledWith("list_models", {
      options: { query: "demo", sort: "lastUsed", order: "desc" },
    });

    await listConfigs(7);
    expect(invokeMock).toHaveBeenLastCalledWith("list_configs", { modelId: 7 });

    const input: SaveConfigInput = {
      id: null,
      modelId: 7,
      name: "默认",
      isDefault: true,
      params: sampleParams,
    };
    await saveConfig(input);
    expect(invokeMock).toHaveBeenLastCalledWith("save_config", { config: input });

    await deleteConfig(3);
    expect(invokeMock).toHaveBeenLastCalledWith("delete_config", { configId: 3 });

    await cloneConfig(3, "默认 副本");
    expect(invokeMock).toHaveBeenLastCalledWith("clone_config", {
      configId: 3,
      newName: "默认 副本",
    });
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
