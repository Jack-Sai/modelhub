import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ServicePanel } from "@/components/ServicePanel";
import type { ServiceSnapshot } from "@/lib/types";

const openUrlMock = vi.mocked(openUrl);

const RUNNING: ServiceSnapshot = {
  id: 7,
  modelId: 1,
  configId: 2,
  port: 9931,
  pid: 4321,
  state: "running",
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
    cacheTypeV: "f16",
  },
};

const writeText = vi.fn(async () => {});

beforeEach(() => {
  vi.clearAllMocks();
  openUrlMock.mockResolvedValue(undefined);
  Object.defineProperty(navigator, "clipboard", {
    value: { writeText },
    configurable: true,
  });
});

function renderPanel(overrides: Partial<ServiceSnapshot> = {}, logsOpen = false) {
  const onStop = vi.fn();
  const onRestart = vi.fn();
  const onToggleLogs = vi.fn();
  const onClose = vi.fn();
  const result = render(
    <ServicePanel
      service={{ ...RUNNING, ...overrides }}
      logsOpen={logsOpen}
      logLines={logsOpen ? ["[1] old line", "[2] new line"] : []}
      logError={null}
      logsLoading={false}
      busy={false}
      actionError={null}
      onStop={onStop}
      onRestart={onRestart}
      onToggleLogs={onToggleLogs}
      onClose={onClose}
    />,
  );
  return { ...result, onStop, onRestart, onToggleLogs, onClose };
}

describe("ServicePanel 服务详情面板", () => {
  it("展示端口、PID、状态与配置摘要，并支持复制端口与打开 WebUI", async () => {
    const user = userEvent.setup();
    // userEvent.setup() 会接管 navigator.clipboard，这里换成可断言的写入桩。
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const { onStop, onRestart, onToggleLogs, onClose } = renderPanel();

    expect(screen.getByRole("complementary", { name: "服务详情" })).toBeInTheDocument();
    expect(screen.getByTestId("service-port")).toHaveTextContent("9931");
    expect(screen.getByTestId("service-pid")).toHaveTextContent("4321");
    expect(screen.getByText("运行中")).toBeInTheDocument();
    expect(screen.getByTestId("service-config-summary")).toHaveTextContent(
      "-c 32768 · -ngl 40 · -fa on · KV f16/f16",
    );

    await user.click(screen.getByRole("button", { name: "复制端口" }));
    expect(writeText).toHaveBeenCalledWith("9931");
    expect(await screen.findByRole("status")).toHaveTextContent("已复制");

    await user.click(screen.getByRole("button", { name: "打开 WebUI" }));
    expect(openUrlMock).toHaveBeenCalledWith("http://127.0.0.1:9931");

    await user.click(screen.getByRole("button", { name: "停止" }));
    expect(onStop).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "重启" }));
    expect(onRestart).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "查看日志" }));
    expect(onToggleLogs).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "关闭服务详情" }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("日志展开时显示尾部行；展开状态按钮变为收起日志", async () => {
    renderPanel({}, true);
    expect(screen.getByRole("region", { name: "服务日志" })).toBeInTheDocument();
    expect(screen.getByTestId("service-log-lines").textContent).toBe(
      "[1] old line\n[2] new line",
    );
    expect(screen.getByRole("button", { name: "收起日志" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  it("错误实例展示错误信息，停止按钮禁用、重启可用", () => {
    renderPanel({ state: "error", error: "进程异常退出", pid: null });
    expect(screen.getByRole("alert")).toHaveTextContent("进程异常退出");
    expect(screen.getByText("错误")).toBeInTheDocument();
    expect(screen.getByTestId("service-pid")).toHaveTextContent("—");
    expect(screen.getByRole("button", { name: "停止" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "重启" })).toBeEnabled();
  });

  it("无端口时禁用打开 WebUI，停止中禁用停止与重启", () => {
    renderPanel({ port: null, state: "stopping" });
    expect(screen.getByRole("button", { name: "打开 WebUI" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: "复制端口" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "停止" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "重启" })).toBeDisabled();
  });

  it("日志读取失败时展示错误提示", () => {
    render(
      <ServicePanel
        service={RUNNING}
        logsOpen={true}
        logLines={[]}
        logError="文件不存在"
        logsLoading={false}
        busy={false}
        actionError={null}
        onStop={vi.fn()}
        onRestart={vi.fn()}
        onToggleLogs={vi.fn()}
        onClose={vi.fn()}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("读取日志失败：文件不存在");
  });
});
