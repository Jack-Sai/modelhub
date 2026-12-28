import { render, screen, waitFor, within } from "@testing-library/react";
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
      case "list_models":
        return [] as never;
      case "scan_models":
        return [] as never;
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
    expect(await screen.findByRole("status")).toHaveTextContent("设置已保存");
    expect(document.documentElement).toHaveClass("dark");

    await user.click(screen.getByRole("button", { name: "返回模型列表" }));
    expect(screen.getByRole("heading", { name: "模型列表" })).toBeInTheDocument();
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
