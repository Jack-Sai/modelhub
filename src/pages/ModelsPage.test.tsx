import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatBytes } from "@/lib/format";
import { formatLastUsed } from "@/lib/models";
import type { ListModelsOptions, ModelItem, Settings } from "@/lib/types";
import { ModelsPage } from "@/pages/ModelsPage";

const invokeMock = vi.mocked(invoke);
const openMock = vi.mocked(open);

const ALPHA: ModelItem = {
  id: 1,
  name: "Alpha-7B",
  filePath: "C:\\models\\alpha.gguf",
  fileSizeBytes: 4 * 1024 ** 3,
  quantType: "Q4_K_M",
  paramSizeB: 7.2,
  paramSizeEstimated: false,
  contextLength: 8192,
  architecture: "llama",
  blockCount: 32,
  embeddingLength: 4096,
  estimatedVramBytes: 5 * 1024 ** 3,
  lastUsedAt: new Date(2026, 0, 2, 3, 4).getTime(),
  createdAt: 1,
  status: "running",
};

const BETA: ModelItem = {
  id: 2,
  name: "Beta-0.5B",
  filePath: "C:\\models\\beta.gguf",
  fileSizeBytes: 512 * 1024 ** 2,
  quantType: "Q8_0",
  paramSizeB: 0.52,
  paramSizeEstimated: true,
  contextLength: 32768,
  architecture: "qwen2",
  blockCount: 24,
  embeddingLength: 896,
  estimatedVramBytes: 1024 ** 3,
  lastUsedAt: null,
  createdAt: 2,
  status: "error",
};

const CONFIGURED: Settings = {
  llamaServerDir: "C:\\llama.cpp\\build\\bin\\Release",
  modelRootDir: "D:\\Models",
  portRangeStart: 9931,
  portRangeEnd: 9999,
  theme: "light",
  autoScan: false,
};

const UNCONFIGURED: Settings = { ...CONFIGURED, modelRootDir: "   " };

function mockModelBackend(
  initial: ModelItem[],
  options: { scanAdds?: ModelItem[] } = {},
) {
  let models = [...initial];
  let scanCalls = 0;
  invokeMock.mockImplementation(async (command, args) => {
    switch (command) {
      case "list_models": {
        const queryOptions = (args as { options: ListModelsOptions }).options;
        let filtered = [...models];
        if (queryOptions.query) {
          const needle = queryOptions.query.toLowerCase();
          filtered = filtered.filter((model) => model.name.toLowerCase().includes(needle));
        }
        return filtered as never;
      }
      case "scan_models": {
        scanCalls += 1;
        if (options.scanAdds) {
          const extras = options.scanAdds.filter(
            (extra) => !models.some((model) => model.id === extra.id),
          );
          models = [...models, ...extras];
        }
        return models as never;
      }
      case "add_model_file": {
        const path = (args as { path: string }).path;
        const added: ModelItem = {
          ...ALPHA,
          id: 99,
          name: "new-model",
          filePath: path,
          lastUsedAt: null,
          status: "idle",
        };
        models = [...models, added];
        return added as never;
      }
      case "list_configs":
        return [] as never;
      case "get_service":
        return null as never;
      default:
        throw new Error(`未预期的命令: ${command}`);
    }
  });
  return { scanCalls: () => scanCalls };
}

function renderPage(
  settings: Settings,
  overrides: {
    modelsRevision?: number;
    onOpenSettings?: () => void;
    serviceStates?: Record<number, import("@/lib/types").ServiceStatePayload>;
    logLines?: Record<number, string[]>;
  } = {},
) {
  const onOpenSettings = overrides.onOpenSettings ?? vi.fn();
  const result = render(
    <ModelsPage
      settings={settings}
      settingsError={null}
      modelsRevision={overrides.modelsRevision ?? 0}
      serviceStates={overrides.serviceStates ?? {}}
      logLines={overrides.logLines ?? {}}
      onOpenSettings={onOpenSettings}
    />,
  );
  return { ...result, onOpenSettings };
}

beforeEach(() => {
  vi.clearAllMocks();
  openMock.mockResolvedValue(null);
});

describe("ModelsPage 空态与扫描", () => {
  it("未配置模型根目录时展示专门空态并可前往设置", async () => {
    const onOpenSettings = vi.fn();
    mockModelBackend([]);
    renderPage(UNCONFIGURED, { onOpenSettings });

    expect(await screen.findByText("尚未配置模型根目录")).toBeInTheDocument();
    expect(screen.queryByText("模型根目录中没有找到 GGUF 模型")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "扫描" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "手动添加模型文件" })).toBeInTheDocument();

    await userEvent.setup().click(screen.getByRole("button", { name: "前往设置" }));
    expect(onOpenSettings).toHaveBeenCalledTimes(1);
  });

  it("已配置目录但无模型时展示目录空态，点击立即扫描后加载扫描结果", async () => {
    const { scanCalls } = mockModelBackend([], { scanAdds: [ALPHA] });
    renderPage(CONFIGURED);

    expect(await screen.findByText("模型根目录中没有找到 GGUF 模型")).toBeInTheDocument();
    expect(screen.getByText(/模型根目录：D:\\Models/)).toBeInTheDocument();
    expect(scanCalls()).toBe(0);

    await userEvent.setup().click(screen.getByRole("button", { name: "立即扫描" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("scan_models", { rootDir: "D:\\Models" }),
    );
    expect(await screen.findByText("Alpha-7B")).toBeInTheDocument();
    expect(scanCalls()).toBe(1);
  });

  it("autoScan 打开时只在挂载/根目录变化时自动扫描一次", async () => {
    const { scanCalls } = mockModelBackend([BETA]);
    const settings = { ...CONFIGURED, autoScan: true };
    const { rerender } = renderPage(settings);

    await waitFor(() => expect(scanCalls()).toBe(1));
    expect(invokeMock).toHaveBeenCalledWith("scan_models", { rootDir: "D:\\Models" });
    expect(await screen.findByText("Beta-0.5B")).toBeInTheDocument();

    rerender(
      <ModelsPage
        settings={{ ...settings }}
        settingsError={null}
        modelsRevision={1}
        serviceStates={{}}
        logLines={{}}
        onOpenSettings={vi.fn()}
      />,
    );
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_models", {
        options: { query: "", sort: "name", order: "asc" },
      }),
    );
    expect(scanCalls()).toBe(1);
  });

  it("扫描失败展示错误而非把空列表当成功", async () => {
    mockModelBackend([]);
    invokeMock.mockImplementation(async (command) => {
      if (command === "list_models") return [] as never;
      if (command === "scan_models") throw "模型根目录不存在: D:\\Models";
      throw new Error(`未预期的命令: ${command}`);
    });
    const settings = { ...CONFIGURED, autoScan: true };
    renderPage(settings);

    expect(await screen.findByRole("alert")).toHaveTextContent("扫描失败：模型根目录不存在");
  });
});

describe("ModelsPage 列表展示、搜索与排序", () => {
  it("渲染完整列信息、状态点与启动占位按钮", async () => {
    mockModelBackend([ALPHA, BETA]);
    renderPage(CONFIGURED);

    expect(await screen.findByText("Alpha-7B")).toBeInTheDocument();
    expect(screen.getByText("Beta-0.5B")).toBeInTheDocument();
    const table = screen.getByRole("table");
    expect(within(table).getByText("量化")).toBeInTheDocument();
    expect(within(table).getByText("参数规模")).toBeInTheDocument();
    expect(within(table).getByText("估算显存")).toBeInTheDocument();
    expect(within(table).getByText("上次使用")).toBeInTheDocument();
    expect(within(table).getByText("状态")).toBeInTheDocument();

    expect(screen.getByText("Q4_K_M")).toBeInTheDocument();
    expect(screen.getByText("Q8_0")).toBeInTheDocument();
    expect(screen.getByText("7.2B")).toBeInTheDocument();
    expect(screen.getByText("0.5B（估算）")).toBeInTheDocument();
    expect(screen.getByText(formatBytes(ALPHA.fileSizeBytes))).toBeInTheDocument();
    expect(screen.getByText(formatBytes(ALPHA.estimatedVramBytes!))).toBeInTheDocument();
    expect(screen.getByText(formatLastUsed(ALPHA.lastUsedAt))).toBeInTheDocument();
    expect(screen.getByText("从未使用")).toBeInTheDocument();
    expect(screen.getByText("运行中")).toBeInTheDocument();
    expect(screen.getByText("错误")).toBeInTheDocument();

    const alphaStart = screen.getByRole("button", { name: "启动 Alpha-7B" });
    expect(alphaStart).toBeDisabled();
    expect(alphaStart).toHaveAttribute("title", "服务正在启动或运行中");
    // 错误/空闲状态的模型允许再次点击启动（重试）。
    expect(screen.getByRole("button", { name: "启动 Beta-0.5B" })).toBeEnabled();
    expect(screen.queryByRole("button", { name: "查看 Alpha-7B 服务" })).not.toBeInTheDocument();
  });

  it("列头切换排序会带对应 sort/order 重新查询", async () => {
    mockModelBackend([ALPHA, BETA]);
    renderPage(CONFIGURED);
    const user = userEvent.setup();
    await screen.findByText("Alpha-7B");

    await user.click(screen.getByRole("button", { name: "按大小排序" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_models", {
        options: { query: "", sort: "size", order: "desc" },
      }),
    );

    await user.click(screen.getByRole("button", { name: "按大小排序" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_models", {
        options: { query: "", sort: "size", order: "asc" },
      }),
    );

    await user.click(screen.getByRole("button", { name: "按上次使用排序" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_models", {
        options: { query: "", sort: "lastUsed", order: "desc" },
      }),
    );

    await user.click(screen.getByRole("button", { name: "按名称排序" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenLastCalledWith("list_models", {
        options: { query: "", sort: "name", order: "asc" },
      }),
    );
  });

  it("搜索按名称子串过滤；无匹配时展示搜索空态并可清空", async () => {
    mockModelBackend([ALPHA, BETA]);
    renderPage(CONFIGURED);
    const user = userEvent.setup();
    await screen.findByText("Alpha-7B");

    const search = screen.getByLabelText("搜索模型名称");
    await user.type(search, "beta");
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("list_models", {
        options: { query: "beta", sort: "name", order: "asc" },
      }),
    );
    expect(await screen.findByText("Beta-0.5B")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Alpha-7B")).not.toBeInTheDocument());

    await user.clear(search);
    await user.type(search, "zzz");
    expect(await screen.findByText("没有匹配的模型")).toBeInTheDocument();
    expect(screen.queryByText("模型根目录中没有找到 GGUF 模型")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "清空搜索" }));
    expect(search).toHaveValue("");
    expect(await screen.findByText("Alpha-7B")).toBeInTheDocument();
  });
});

describe("ModelsPage 添加模型与配置面板入口", () => {
  it("通过文件选择器添加模型并刷新列表；取消选择不调用添加", async () => {
    mockModelBackend([]);
    const user = userEvent.setup();
    renderPage(UNCONFIGURED);
    await screen.findByText("尚未配置模型根目录");

    openMock.mockResolvedValueOnce(null);
    await user.click(screen.getByRole("button", { name: "添加模型文件" }));
    await waitFor(() => expect(openMock).toHaveBeenCalledTimes(1));
    expect(invokeMock).not.toHaveBeenCalledWith("add_model_file", expect.anything());

    openMock.mockResolvedValueOnce("C:\\models\\new.gguf");
    await user.click(screen.getByRole("button", { name: "添加模型文件" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("add_model_file", {
        path: "C:\\models\\new.gguf",
      }),
    );
    expect(await screen.findByText("new-model")).toBeInTheDocument();
  });

  it("点击行内配置按钮打开配置面板并加载预设", async () => {
    mockModelBackend([ALPHA]);
    const user = userEvent.setup();
    renderPage(CONFIGURED);
    await screen.findByText("Alpha-7B");

    await user.click(screen.getByRole("button", { name: "配置 Alpha-7B" }));
    expect(await screen.findByRole("complementary", { name: "配置面板" })).toBeInTheDocument();
    expect(await screen.findByText("还没有配置预设，点击“新建预设”按 GGUF 元数据创建默认配置。")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("list_configs", { modelId: 1 });

    await user.click(screen.getByRole("button", { name: "关闭配置面板" }));
    expect(screen.queryByRole("complementary", { name: "配置面板" })).not.toBeInTheDocument();
  });
});
