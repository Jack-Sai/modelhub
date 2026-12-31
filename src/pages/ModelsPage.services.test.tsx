import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type {
  ModelItem,
  RiskInfo,
  ServiceSnapshot,
  ServiceStatePayload,
  Settings,
  StartServiceOutcome,
} from "@/lib/types";
import { ModelsPage } from "@/pages/ModelsPage";

const invokeMock = vi.mocked(invoke);

const CONFIGURED: Settings = {
  llamaServerDir: "C:\\llama.cpp\\build\\bin\\Release",
  modelRootDir: "D:\\Models",
  portRangeStart: 9931,
  portRangeEnd: 9999,
  theme: "light",
  autoScan: false,
};

const ALPHA: ModelItem = {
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

const RISK: RiskInfo = {
  requiredVramBytes: 12 * 1024 ** 3,
  freeVramBytes: 11 * 1024 ** 3,
  safetyMarginBytes: 2 * 1024 ** 3,
  totalVramBytes: 16 * 1024 ** 3,
};

const CONFIG_SUMMARY = {
  configName: null,
  host: "127.0.0.1",
  ctxSize: 32768,
  nGpuLayers: 32,
  flashAttn: "on",
  cacheTypeK: "f16",
  cacheTypeV: "f16",
};

const STARTED_SERVICE: ServiceSnapshot = {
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
  config: CONFIG_SUMMARY,
};

const RUNNING_SERVICE: ServiceSnapshot = {
  ...STARTED_SERVICE,
  state: "running",
};

function pageElement(
  serviceStates: Record<number, ServiceStatePayload> = {},
  logLines: Record<number, string[]> = {},
) {
  return (
    <ModelsPage
      settings={CONFIGURED}
      settingsError={null}
      modelsRevision={0}
      serviceStates={serviceStates}
      logLines={logLines}
      onOpenSettings={vi.fn()}
    />
  );
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("ModelsPage 启动拦截与服务详情", () => {
  it("风险拦截需勾选确认后启动，面板展示详情并接入日志增量与停止/重启", async () => {
    const startCalls: { modelId: number; configId: number | null; acceptRisk: boolean }[] = [];
    const restartCalls: { serviceId: number; acceptRisk: boolean }[] = [];
    const stopCalls: number[] = [];

    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "list_models":
          return [ALPHA] as never;
        case "get_service":
          return null as never;
        case "get_models":
          return [] as never;
        case "start_service": {
          const input = args as {
            modelId: number;
            configId: number | null;
            acceptRisk: boolean;
          };
          startCalls.push(input);
          const outcome: StartServiceOutcome = input.acceptRisk
            ? { status: "started", service: STARTED_SERVICE }
            : { status: "riskBlocked", risk: RISK };
          return outcome as never;
        }
        case "restart_service": {
          const input = args as { serviceId: number; acceptRisk: boolean };
          restartCalls.push(input);
          return { status: "started", service: { ...STARTED_SERVICE, state: "starting" } } as never;
        }
        case "stop_service": {
          stopCalls.push((args as { serviceId: number }).serviceId);
          return undefined as never;
        }
        case "read_log_tail": {
          const input = args as { serviceId: number; lines: number };
          expect(input).toEqual({ serviceId: 7, lines: 200 });
          return ["[1] old line"] as never;
        }
        case "list_configs":
          return [] as never;
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    const { rerender } = render(pageElement());
    await screen.findByText("Alpha-7B");

    // 1. 初次启动被显存拦截。
    await user.click(screen.getByRole("button", { name: "启动 Alpha-7B" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveAccessibleName(/显存不足警告.*Alpha-7B/);
    expect(startCalls[0]).toEqual({ modelId: 1, configId: null, acceptRisk: false });
    expect(screen.getByTestId("risk-required")).toHaveTextContent("12.0 GB");
    expect(screen.getByTestId("risk-free")).toHaveTextContent("11.0 GB");
    expect(screen.getByTestId("risk-margin")).toHaveTextContent("2.0 GB");

    const confirmButton = screen.getByRole("button", { name: "仍然启动" });
    expect(confirmButton).toBeDisabled();
    await user.click(screen.getByRole("checkbox", { name: "我了解风险，仍要继续" }));
    expect(confirmButton).toBeEnabled();
    await user.click(confirmButton);

    // 2. 服务面板打开，行内出现“服务”按钮且启动禁用。
    await waitFor(() => expect(startCalls).toHaveLength(2));
    expect(startCalls[1]).toEqual({ modelId: 1, configId: null, acceptRisk: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(await screen.findByRole("complementary", { name: "服务详情" })).toBeInTheDocument();
    expect(screen.getByTestId("service-port")).toHaveTextContent("9931");
    expect(screen.getByTestId("service-pid")).toHaveTextContent("4321");
    expect(screen.getByTestId("service-config-summary")).toHaveTextContent(
      "-c 32768 · -ngl 32 · -fa on · KV f16/f16",
    );
    expect(screen.getByRole("button", { name: "查看 Alpha-7B 服务" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "启动 Alpha-7B" })).toBeDisabled();
    expect(within(screen.getByRole("table")).getByText("启动中")).toBeInTheDocument();

    // 3. 事件驱动的状态更新：行内状态点与面板同步为运行中。
    rerender(
      pageElement(
        { 7: { service_id: 7, state: "running", port: 9931, pid: 4321 } },
        { 7: ["[1] old line"] },
      ),
    );
    await waitFor(() =>
      expect(within(screen.getByRole("table")).getByText("运行中")).toBeInTheDocument(),
    );
    expect(within(screen.getByRole("complementary")).getByText("运行中")).toBeInTheDocument();

    // 4. 展开日志读取文件尾部，随后仅追加事件增量行（不重复旧行）。
    await user.click(screen.getByRole("button", { name: "查看日志" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("read_log_tail", {
        serviceId: 7,
        lines: 200,
      }),
    );
    expect(await screen.findByTestId("service-log-lines")).toHaveTextContent("[1] old line");

    rerender(
      pageElement(
        { 7: { service_id: 7, state: "running", port: 9931, pid: 4321 } },
        { 7: ["[1] old line", "[2] new line"] },
      ),
    );
    await waitFor(() =>
      expect(screen.getByTestId("service-log-lines").textContent).toBe(
        "[1] old line\n[2] new line",
      ),
    );

    // 5. 重启与停止动作调用对应 IPC。
    await user.click(screen.getByRole("button", { name: "重启" }));
    await waitFor(() =>
      expect(restartCalls).toEqual([{ serviceId: 7, acceptRisk: false }]),
    );
    await user.click(screen.getByRole("button", { name: "停止" }));
    await waitFor(() => expect(stopCalls).toEqual([7]));

    // 6. stopped 事件后行内恢复可启动，面板停止按钮禁用。
    rerender(
      pageElement(
        { 7: { service_id: 7, state: "stopped", port: 9931, pid: 4321 } },
        { 7: ["[1] old line", "[2] new line"] },
      ),
    );
    await waitFor(() =>
      expect(within(screen.getByRole("table")).getByText("已停止")).toBeInTheDocument(),
    );
    expect(screen.getByRole("button", { name: "启动 Alpha-7B" })).toBeEnabled();
    expect(within(screen.getByRole("complementary")).getByRole("button", { name: "停止" })).toBeDisabled();
  });

  it("启动后恢复最近服务：点击“服务”打开面板，重启被拦截时走同一风险确认流", async () => {
    const restartCalls: { serviceId: number; acceptRisk: boolean }[] = [];
    invokeMock.mockImplementation(async (command, args) => {
      switch (command) {
        case "list_models":
          return [{ ...ALPHA, status: "running" }] as never;
        case "get_service":
          return RUNNING_SERVICE as never;
        case "restart_service": {
          const input = args as { serviceId: number; acceptRisk: boolean };
          restartCalls.push(input);
          return (
            input.acceptRisk
              ? { status: "started", service: { ...STARTED_SERVICE, state: "starting" } }
              : { status: "riskBlocked", risk: RISK }
          ) as never;
        }
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    render(pageElement());

    await screen.findByText("Alpha-7B");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "查看 Alpha-7B 服务" })).toBeInTheDocument(),
    );
    await user.click(screen.getByRole("button", { name: "查看 Alpha-7B 服务" }));
    expect(await screen.findByRole("complementary", { name: "服务详情" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "重启" }));
    await screen.findByRole("dialog");
    expect(restartCalls).toEqual([{ serviceId: 7, acceptRisk: false }]);

    await user.click(screen.getByRole("checkbox", { name: "我了解风险，仍要继续" }));
    await user.click(screen.getByRole("button", { name: "仍然启动" }));

    await waitFor(() =>
      expect(restartCalls).toEqual([
        { serviceId: 7, acceptRisk: false },
        { serviceId: 7, acceptRisk: true },
      ]),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(within(screen.getByRole("complementary")).getByText("启动中")).toBeInTheDocument();
  });

  it("启动失败（如未找到 llama-server.exe）展示错误且不打开面板", async () => {
    invokeMock.mockImplementation(async (command) => {
      switch (command) {
        case "list_models":
          return [ALPHA] as never;
        case "get_service":
          return null as never;
        case "start_service":
          throw "未在 PATH 中找到 llama-server.exe，请在设置页指定其所在目录";
        default:
          throw new Error(`未预期的命令: ${command}`);
      }
    });

    const user = userEvent.setup();
    render(pageElement());
    await screen.findByText("Alpha-7B");

    await user.click(screen.getByRole("button", { name: "启动 Alpha-7B" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "启动失败：未在 PATH 中找到 llama-server.exe",
    );
    expect(screen.queryByRole("complementary", { name: "服务详情" })).not.toBeInTheDocument();
  });
});
