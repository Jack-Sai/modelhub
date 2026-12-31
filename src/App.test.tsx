import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";

import App from "@/App";
import type { Settings, SystemInfo } from "@/lib/types";

const invokeMock = vi.mocked(invoke);
const listenMock = vi.mocked(listen);
const openMock = vi.mocked(open);

const sampleSettings: Settings = {
  llamaServerDir: "C:\\llama.cpp\\build\\bin\\Release",
  modelRootDir: "D:\\Models",
  portRangeStart: 9931,
  portRangeEnd: 9999,
  theme: "light",
  autoScan: true,
};

const sampleSystemInfo: SystemInfo = {
  gpu: {
    name: "NVIDIA GeForce RTX 4080",
    driverVersion: "566.03",
    cudaVersion: "12.6",
    totalVramBytes: 16 * 1024 ** 3,
    freeVramBytes: 12 * 1024 ** 3,
  },
  gpuCount: 1,
  gpuError: null,
  totalRamBytes: 32 * 1024 ** 3,
  cpuLogicalCores: 16,
};

function mockBackend(
  overrides: { settings?: Settings; systemInfo?: SystemInfo } = {},
) {
  const settings = overrides.settings ?? sampleSettings;
  const systemInfo = overrides.systemInfo ?? sampleSystemInfo;
  invokeMock.mockImplementation(async (command, args) => {
    switch (command) {
      case "activate_and_show":
        return "custom" as never;
      case "get_settings":
        return settings as never;
      case "update_settings":
        return (args as { settings: Settings }).settings as never;
      case "get_system_info":
        return systemInfo as never;
      case "check_llama_server":
        return "C:\\llama.cpp\\build\\bin\\Release\\llama-server.exe" as never;
      case "list_models":
        return [] as never;
      case "scan_models":
        return [] as never;
      case "get_service":
        return null as never;
      default:
        throw new Error(`未预期的命令: ${command}`);
    }
  });
}

beforeEach(() => {
  vi.clearAllMocks();
  listenMock.mockResolvedValue(() => {});
  openMock.mockResolvedValue(null);
  mockBackend();
});

describe("App 骨架冒烟测试", () => {
  it("打开即模型列表页，标题栏只含应用名并完成启动 IPC 与事件订阅", async () => {
    render(<App />);

    expect(screen.getByRole("heading", { name: "模型列表" })).toBeInTheDocument();
    expect(await screen.findByText("模型根目录中没有找到 GGUF 模型")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "设置" })).toBeInTheDocument();

    const titleNode = await screen.findByText("ModelHub");
    const titlebar = titleNode.closest("header");
    expect(titlebar).not.toBeNull();
    expect(titlebar).toHaveAttribute("data-tauri-drag-region");
    expect(within(titlebar as HTMLElement).getAllByText(/./)).toHaveLength(1);
    expect(document.querySelector(".app-shell")).toHaveAttribute(
      "data-titlebar-mode",
      "custom",
    );

    expect(screen.getByTestId("running-count")).toHaveTextContent("0");
    expect(screen.getByTestId("error-count")).toHaveTextContent("0");

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("activate_and_show", undefined);
      expect(invokeMock).toHaveBeenCalledWith("get_settings", undefined);
      expect(invokeMock).toHaveBeenCalledWith("get_system_info", undefined);
      // autoScan 打开且 rootDir 非空：启动后自动扫描一次目录。
      expect(invokeMock).toHaveBeenCalledWith("scan_models", { rootDir: "D:\\Models" });
      for (const eventName of [
        "service://state",
        "service://log",
        "gpu://updated",
        "models://changed",
      ]) {
        expect(listenMock).toHaveBeenCalledWith(eventName, expect.any(Function));
      }
    });
  });

  it("设置页展示已加载设置与系统信息，支持目录选择并回传完整设置对象", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "设置" }));
    expect(screen.getByRole("heading", { name: "设置" })).toBeInTheDocument();

    const llamaDirInput = await screen.findByLabelText("llama-server.exe 所在目录");
    expect(llamaDirInput).toHaveValue(sampleSettings.llamaServerDir);
    expect(screen.getByLabelText("模型根目录")).toHaveValue(sampleSettings.modelRootDir);
    expect(screen.getByLabelText("端口范围起始")).toHaveValue(9931);
    expect(screen.getByLabelText("端口范围结束")).toHaveValue(9999);

    expect(await screen.findByText("NVIDIA GeForce RTX 4080")).toBeInTheDocument();
    expect(screen.getByText("12.0 GB / 16.0 GB")).toBeInTheDocument();
    expect(screen.getByText("566.03")).toBeInTheDocument();
    expect(screen.getByText("12.6")).toBeInTheDocument();
    expect(screen.getByText("32.0 GB")).toBeInTheDocument();

    openMock.mockResolvedValueOnce("E:\\PickedModels");
    await user.click(screen.getByRole("button", { name: "浏览模型根目录" }));
    await waitFor(() =>
      expect(screen.getByLabelText("模型根目录")).toHaveValue("E:\\PickedModels"),
    );

    const startInput = screen.getByLabelText("端口范围起始");
    await user.clear(startInput);
    await user.type(startInput, "10000");
    const endInput = screen.getByLabelText("端口范围结束");
    await user.clear(endInput);
    await user.type(endInput, "10100");

    const autoScanSwitch = screen.getByRole("switch", { name: "自动扫描" });
    expect(autoScanSwitch).toHaveAttribute("aria-checked", "true");
    await user.click(autoScanSwitch);
    expect(autoScanSwitch).toHaveAttribute("aria-checked", "false");

    await user.click(screen.getByRole("button", { name: "深色" }));
    await user.click(screen.getByRole("button", { name: "保存设置" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("update_settings", {
        settings: {
          llamaServerDir: sampleSettings.llamaServerDir,
          modelRootDir: "E:\\PickedModels",
          portRangeStart: 10000,
          portRangeEnd: 10100,
          theme: "dark",
          autoScan: false,
        },
      });
    });
    expect(await screen.findByText("设置已保存")).toBeInTheDocument();
    expect(document.documentElement).toHaveClass("dark");

    await user.click(screen.getByRole("button", { name: "返回模型列表" }));
    expect(screen.getByRole("heading", { name: "模型列表" })).toBeInTheDocument();
  });

  it("服务/GPU 事件驱动全局摘要、行内状态、日志增量与设置页显存显示", async () => {
    type Handler = (event: { payload: unknown }) => void;
    const handlers: Record<string, Handler> = {};
    listenMock.mockImplementation((async (event: string, handler: Handler) => {
      handlers[event] = handler;
      return () => {};
    }) as never);

    const alpha = {
      id: 1,
      name: "Alpha-7B",
      filePath: "C:\\models\\alpha.gguf",
      fileSizeBytes: 4 * 1024 ** 3,
      quantType: "Q4_K_M",
      paramSizeB: 7.2,
      paramSizeEstimated: false,
      contextLength: 32768,
      architecture: "llama",
      blockCount: 32,
      embeddingLength: 4096,
      estimatedVramBytes: 5 * 1024 ** 3,
      lastUsedAt: null,
      createdAt: 1,
      status: "idle",
    };
    const startedService = {
      id: 7,
      modelId: 1,
      configId: null,
      port: 9931,
      pid: 4321,
      state: "starting",
      logPath: "C:\\logs\\7.log",
      startedAt: 1000,
      stoppedAt: null,
      error: null,
      modelName: "Alpha-7B",
      config: {
        configName: null,
        host: "127.0.0.1",
        ctxSize: 32768,
        nGpuLayers: 32,
        flashAttn: "on",
        cacheTypeK: "f16",
        cacheTypeV: "f16",
      },
    };
    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "activate_and_show":
          return "custom" as never;
        case "get_settings":
          return { ...sampleSettings, autoScan: false } as never;
        case "update_settings":
          return (args as { settings: Settings }).settings as never;
        case "get_system_info":
          return sampleSystemInfo as never;
        case "check_llama_server":
          return "C:\\llama.cpp\\build\\bin\\Release\\llama-server.exe" as never;
        case "list_models":
          return [alpha] as never;
        case "get_service":
          return null as never;
        case "start_service":
          return { status: "started", service: startedService } as never;
        case "read_log_tail":
          return [] as never;
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByText("Alpha-7B")).toBeInTheDocument();
    expect(screen.getByTestId("running-count")).toHaveTextContent("0");
    expect(screen.getByTestId("error-count")).toHaveTextContent("0");

    await user.click(screen.getByRole("button", { name: "启动 Alpha-7B" }));
    expect(await screen.findByRole("complementary", { name: "服务详情" })).toBeInTheDocument();

    await waitFor(() => expect(handlers["service://state"]).toBeDefined());
    act(() => {
      handlers["service://state"]({
        payload: { service_id: 7, state: "running", port: 9931, pid: 4321 },
      });
    });
    await waitFor(() => expect(screen.getByTestId("running-count")).toHaveTextContent("1"));
    expect(within(screen.getByRole("table")).getByText("运行中")).toBeInTheDocument();
    expect(within(screen.getByRole("complementary")).getByText("运行中")).toBeInTheDocument();

    // 日志事件增量追加：先展开读取空尾部，再收到事件行。
    await user.click(screen.getByRole("button", { name: "查看日志" }));
    await screen.findByText("暂无日志");
    act(() => {
      handlers["service://log"]({
        payload: { service_id: 7, lines: ["[50] incremental line"] },
      });
    });
    expect(await screen.findByTestId("service-log-lines")).toHaveTextContent(
      "[50] incremental line",
    );

    // 另一个服务进入 error：错误数 +1，运行数不变；随后各自停止归零。
    act(() => {
      handlers["service://state"]({
        payload: { service_id: 8, state: "error", port: 9999, pid: 99, error: "崩溃" },
      });
    });
    await waitFor(() => expect(screen.getByTestId("error-count")).toHaveTextContent("1"));
    expect(screen.getByTestId("running-count")).toHaveTextContent("1");

    act(() => {
      handlers["service://state"]({
        payload: { service_id: 7, state: "stopped", port: 9931, pid: 4321 },
      });
    });
    await waitFor(() => expect(screen.getByTestId("running-count")).toHaveTextContent("0"));
    expect(screen.getByTestId("error-count")).toHaveTextContent("1");

    // GPU 事件刷新设置页显存快照。
    act(() => {
      handlers["gpu://updated"]({
        payload: {
          gpu: {
            name: "NVIDIA GeForce RTX 4080",
            driverVersion: "566.03",
            cudaVersion: "12.6",
            totalVramBytes: 16 * 1024 ** 3,
            freeVramBytes: 7 * 1024 ** 3,
          },
          gpuCount: 1,
          gpuError: null,
        },
      });
    });
    await user.click(screen.getByRole("button", { name: "设置" }));
    expect(await screen.findByText("7.0 GB / 16.0 GB")).toBeInTheDocument();
  });

  it("设置页对 PATH 缺失 llama-server.exe 给出引导，浏览目录并保存后显示已找到", async () => {
    let savedServerDir = "";
    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "activate_and_show":
          return "custom" as never;
        case "get_settings":
          return {
            ...sampleSettings,
            llamaServerDir: "",
            modelRootDir: "D:\\Models",
            autoScan: false,
          } as never;
        case "update_settings": {
          const next = (args as { settings: Settings }).settings;
          savedServerDir = next.llamaServerDir;
          return next as never;
        }
        case "check_llama_server":
          if (!savedServerDir) {
            throw "未在 PATH 中找到 llama-server.exe，请在设置页指定其所在目录";
          }
          return `${savedServerDir}\\llama-server.exe` as never;
        case "get_system_info":
          return sampleSystemInfo as never;
        case "list_models":
          return [] as never;
        case "get_service":
          return null as never;
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "设置" }));

    const guidance = await screen.findByTestId("llama-server-missing");
    expect(guidance).toHaveAttribute("role", "alert");
    expect(guidance).toHaveTextContent("未找到 llama-server.exe");
    expect(guidance).toHaveTextContent("请点击“浏览…”选择 llama-server.exe 所在目录");
    expect(screen.getByLabelText("llama-server.exe 所在目录")).toHaveValue("");

    openMock.mockResolvedValueOnce("D:\\llama\\bin");
    await user.click(screen.getByRole("button", { name: "浏览 llama-server 目录" }));
    await waitFor(() =>
      expect(screen.getByLabelText("llama-server.exe 所在目录")).toHaveValue("D:\\llama\\bin"),
    );

    await user.click(screen.getByRole("button", { name: "保存设置" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("update_settings", {
        settings: {
          llamaServerDir: "D:\\llama\\bin",
          modelRootDir: "D:\\Models",
          portRangeStart: 9931,
          portRangeEnd: 9999,
          theme: "light",
          autoScan: false,
        },
      }),
    );
    const found = await screen.findByTestId("llama-server-found");
    expect(found).toHaveTextContent("已找到 llama-server.exe：D:\\llama\\bin\\llama-server.exe");
    expect(screen.queryByTestId("llama-server-missing")).not.toBeInTheDocument();
  });

  it("加载设置失败时展示错误而不是空白表单", async () => {
    invokeMock.mockImplementation(async (command) => {
      switch (command) {
        case "activate_and_show":
          return "custom" as never;
        case "get_settings":
          throw "读取设置失败: 数据库不可用";
        case "get_system_info":
          return sampleSystemInfo as never;
        case "list_models":
          return [] as never;
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "设置" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("读取设置失败");
    expect(screen.queryByLabelText("llama-server.exe 所在目录")).not.toBeInTheDocument();
  });
});
