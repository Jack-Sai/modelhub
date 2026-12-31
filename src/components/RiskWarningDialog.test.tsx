import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { RiskWarningDialog } from "@/components/RiskWarningDialog";
import type { RiskInfo } from "@/lib/types";

const RISK: RiskInfo = {
  requiredVramBytes: 12 * 1024 ** 3,
  freeVramBytes: 11 * 1024 ** 3,
  safetyMarginBytes: 2 * 1024 ** 3,
  totalVramBytes: 16 * 1024 ** 3,
};

describe("RiskWarningDialog", () => {
  it("展示所需/空闲/安全余量三个数字，未勾选确认时禁止继续", async () => {
    const onConfirm = vi.fn();
    const user = userEvent.setup();
    render(
      <RiskWarningDialog
        modelName="Alpha-7B"
        risk={RISK}
        busy={false}
        onConfirm={onConfirm}
        onCancel={vi.fn()}
      />,
    );

    expect(screen.getByRole("dialog")).toHaveAccessibleName(/显存不足警告.*Alpha-7B/);
    expect(screen.getByTestId("risk-required")).toHaveTextContent("12.0 GB");
    expect(screen.getByTestId("risk-free")).toHaveTextContent("11.0 GB");
    expect(screen.getByTestId("risk-margin")).toHaveTextContent("2.0 GB");

    const confirm = screen.getByRole("button", { name: "仍然启动" });
    expect(confirm).toBeDisabled();
    await user.click(confirm);
    expect(onConfirm).not.toHaveBeenCalled();

    await user.click(screen.getByRole("checkbox", { name: "我了解风险，仍要继续" }));
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("取消与 busy 状态下的禁用行为", async () => {
    const onCancel = vi.fn();
    const onConfirm = vi.fn();
    const user = userEvent.setup();
    const { rerender } = render(
      <RiskWarningDialog
        modelName="Alpha-7B"
        risk={RISK}
        busy={false}
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );
    await user.click(screen.getByRole("button", { name: "取消" }));
    expect(onCancel).toHaveBeenCalledTimes(1);

    rerender(
      <RiskWarningDialog
        modelName="Alpha-7B"
        risk={RISK}
        busy={true}
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );
    expect(screen.getByRole("button", { name: "启动中…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "取消" })).toBeDisabled();
  });
});
