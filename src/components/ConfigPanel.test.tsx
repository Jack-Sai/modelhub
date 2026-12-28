import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ConfigPanel } from "@/components/ConfigPanel";
import type { ConfigParams, ConfigRecord, ModelItem, SaveConfigInput } from "@/lib/types";

const invokeMock = vi.mocked(invoke);

const MODEL: ModelItem = {
  id: 1,
  name: "Alpha-7B",
  filePath: "C:\\models\\alpha.gguf",
  fileSizeBytes: 4 * 1024 ** 3,
  quantType: "Q4_K_M",
  paramSizeB: 7.2,
  paramSizeEstimated: false,
  contextLength: 131072,
  architecture: "llama",
  blockCount: 40,
  embeddingLength: 4096,
  estimatedVramBytes: 5 * 1024 ** 3,
  lastUsedAt: null,
  createdAt: 1,
  status: "idle",
};

function baseParams(overrides: Partial<ConfigParams> = {}): ConfigParams {
  return {
    ctxSize: 131072,
    nGpuLayers: 40,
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
    ...overrides,
  };
}

function seedConfigs(initial: ConfigRecord[]) {
  let configs = [...initial];
  let nextId = 10;
  const saveCalls: SaveConfigInput[] = [];

  invokeMock.mockImplementation(async (command, args) => {
    switch (command) {
      case "list_configs":
        return [...configs] as never;
      case "save_config": {
        const input = (args as { config: SaveConfigInput }).config;
        saveCalls.push(input);
        if (input.isDefault) {
          configs = configs.map((config) =>
            config.modelId === input.modelId ? { ...config, isDefault: false } : config,
          );
        }
        if (input.id === null || input.id === undefined) {
          const record: ConfigRecord = {
            id: nextId++,
            modelId: input.modelId,
            name: input.name,
            isDefault: input.isDefault,
            params: input.params ?? baseParams(),
            createdAt: 100 + nextId,
          };
          configs = [...configs, record];
          return record.id as never;
        }
        configs = configs.map((config) =>
          config.id === input.id
            ? {
                ...config,
                name: input.name,
                isDefault: input.isDefault,
                params: input.params ?? config.params,
              }
            : config,
        );
        return input.id as never;
      }
      case "delete_config": {
        const configId = (args as { configId: number }).configId;
        configs = configs.filter((config) => config.id !== configId);
        return undefined as never;
      }
      case "clone_config": {
        const { configId, newName } = args as { configId: number; newName: string };
        const source = configs.find((config) => config.id === configId);
        if (!source) throw new Error("配置不存在");
        const record: ConfigRecord = {
          ...source,
          id: nextId++,
          name: newName,
          isDefault: false,
          createdAt: 300 + nextId,
        };
        configs = [...configs, record];
        return record.id as never;
      }
      default:
        throw new Error(`未预期的命令: ${command}`);
    }
  });
  return { saveCalls, configs: () => configs };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("ConfigPanel 配置预设面板", () => {
  it("新建首个预设：表单按 GGUF 元数据预填并默认保存为默认预设", async () => {
    const { saveCalls } = seedConfigs([]);
    const user = userEvent.setup();
    render(<ConfigPanel model={MODEL} onClose={vi.fn()} />);

    expect(
      await screen.findByText("还没有配置预设，点击“新建预设”按 GGUF 元数据创建默认配置。"),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "新建预设" }));
    expect(screen.getByLabelText("预设名称")).toHaveValue("新预设");
    expect(screen.getByLabelText("上下文长度 (-c)")).toHaveValue(131072);
    expect(screen.getByLabelText("GPU 卸载层数 (-ngl)")).toHaveValue(40);
    expect(screen.getByLabelText("监听地址 (--host)")).toHaveValue("127.0.0.1");
    expect(screen.getByLabelText("端口 (--port，留空自动分配)")).toHaveValue("");
    expect(screen.getByLabelText("并行槽位 (-np)")).toHaveValue(1);
    expect(screen.getByLabelText("Top-P (--top-p)")).toHaveValue(0.95);
    expect(screen.getByLabelText("K 缓存量化 (--cache-type-k)")).toHaveValue("f16");
    expect(screen.getByLabelText("V 缓存量化 (--cache-type-v)")).toHaveValue("f16");
    expect(screen.getByRole("button", { name: "Flash Attention 开启" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(screen.getByText("高级参数")).toBeInTheDocument();

    await user.clear(screen.getByLabelText("预设名称"));
    await user.type(screen.getByLabelText("预设名称"), "32K 上下文");
    await user.clear(screen.getByLabelText("上下文长度 (-c)"));
    await user.type(screen.getByLabelText("上下文长度 (-c)"), "32768");
    await user.type(screen.getByLabelText("端口 (--port，留空自动分配)"), "9931");
    await user.click(screen.getByRole("button", { name: "Flash Attention 自动" }));
    fireEvent.change(screen.getByLabelText("高级参数（每行一个）"), {
      target: { value: " --threads=8 \n\n--verbose " },
    });
    await user.click(screen.getByRole("button", { name: "保存预设" }));

    await waitFor(() => expect(saveCalls).toHaveLength(1));
    expect(saveCalls[0]).toEqual({
      id: null,
      modelId: 1,
      name: "32K 上下文",
      isDefault: true,
      params: baseParams({
        ctxSize: 32768,
        port: 9931,
        flashAttn: "auto",
        advancedArgs: ["--threads=8", "--verbose"],
      }),
    });
    expect(await screen.findByRole("status")).toHaveTextContent("预设已保存");
    expect(await screen.findByText("32K 上下文")).toBeInTheDocument();
    expect(screen.getByText("默认")).toBeInTheDocument();
    // 第一个预设是默认配置，不再显示“设为默认”。
    expect(
      screen.queryByRole("button", { name: "将 32K 上下文 设为默认" }),
    ).not.toBeInTheDocument();
  });

  it("编辑、克隆、设为默认、删除形成完整预设管理流程", async () => {
    const { saveCalls } = seedConfigs([
      {
        id: 1,
        modelId: 1,
        name: "默认",
        isDefault: true,
        params: baseParams(),
        createdAt: 1,
      },
      {
        id: 2,
        modelId: 1,
        name: "低显存",
        isDefault: false,
        params: baseParams({ ctxSize: 8192, nGpuLayers: 20 }),
        createdAt: 2,
      },
    ]);
    const user = userEvent.setup();
    render(<ConfigPanel model={MODEL} onClose={vi.fn()} />);
    await screen.findByRole("button", { name: "编辑 默认" });
    expect(screen.getByRole("button", { name: "编辑 低显存" })).toBeInTheDocument();
    expect(screen.getAllByText(/--port 自动/)).toHaveLength(2);

    // 编辑默认预设：isDefault 必须保持为 true。
    await user.click(screen.getByRole("button", { name: "编辑 默认" }));
    await user.clear(screen.getByLabelText("上下文长度 (-c)"));
    await user.type(screen.getByLabelText("上下文长度 (-c)"), "65536");
    await user.click(screen.getByRole("button", { name: "保存预设" }));
    await waitFor(() => expect(saveCalls).toHaveLength(1));
    expect(saveCalls[0]).toMatchObject({ id: 1, isDefault: true, name: "默认" });
    expect(saveCalls[0].params?.ctxSize).toBe(65536);
    expect(await screen.findByText(/-c 65536/)).toBeInTheDocument();

    // 克隆“低显存”：自动生成不重名的新预设且不是默认。
    await user.click(screen.getByRole("button", { name: "克隆 低显存" }));
    expect(
      await screen.findByText("已克隆为“低显存 副本”"),
    ).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("clone_config", {
      configId: 2,
      newName: "低显存 副本",
    });
    expect(await screen.findByRole("button", { name: "编辑 低显存 副本" })).toBeInTheDocument();

    // 把副本设为默认：旧默认被清掉。
    await user.click(screen.getByRole("button", { name: "将 低显存 副本 设为默认" }));
    await waitFor(() => expect(saveCalls).toHaveLength(2));
    expect(saveCalls[1]).toMatchObject({
      id: 10,
      modelId: 1,
      name: "低显存 副本",
      isDefault: true,
    });
    expect(await screen.findByText("已设为默认")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "将 默认 设为默认" })).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "将 低显存 副本 设为默认" }),
    ).not.toBeInTheDocument();

    // 删除需要二次确认。
    await user.click(screen.getByRole("button", { name: "删除 低显存 副本" }));
    await user.click(screen.getByRole("button", { name: "确认删除 低显存 副本" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("delete_config", { configId: 10 }),
    );
    expect(await screen.findByText("已删除预设")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "编辑 低显存 副本" }),
      ).not.toBeInTheDocument(),
    );
  });

  it("表单校验失败时展示错误且不调用保存接口", async () => {
    seedConfigs([]);
    const user = userEvent.setup();
    render(<ConfigPanel model={MODEL} onClose={vi.fn()} />);
    await screen.findByText(/还没有配置预设/);

    await user.click(screen.getByRole("button", { name: "新建预设" }));
    await user.clear(screen.getByLabelText("预设名称"));
    await user.type(screen.getByLabelText("预设名称"), "测试");
    await user.clear(screen.getByLabelText("上下文长度 (-c)"));
    await user.type(screen.getByLabelText("上下文长度 (-c)"), "0");
    await user.click(screen.getByRole("button", { name: "保存预设" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("上下文长度 (-c)");
    expect(invokeMock).not.toHaveBeenCalledWith("save_config", expect.anything());
  });

  it("加载预设失败时展示错误信息", async () => {
    invokeMock.mockRejectedValueOnce("读取配置失败: 数据库不可用" as never);
    render(<ConfigPanel model={MODEL} onClose={vi.fn()} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("读取配置失败");
  });
});
