import { useState } from "react";
import { TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/button";
import { formatBytes } from "@/lib/format";
import type { RiskInfo } from "@/lib/types";

interface RiskWarningDialogProps {
  modelName: string;
  risk: RiskInfo;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

/** 启动拦截警告框：展示所需/空闲/安全余量，必须显式勾选后才允许本次放行。 */
export function RiskWarningDialog({
  modelName,
  risk,
  busy,
  onConfirm,
  onCancel,
}: RiskWarningDialogProps) {
  const [acknowledged, setAcknowledged] = useState(false);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="risk-dialog-title"
        className="flex w-full max-w-md flex-col gap-4 rounded-lg border bg-background p-5 shadow-lg"
      >
        <div className="flex items-center gap-2">
          <TriangleAlert className="size-5 text-warning" aria-hidden="true" />
          <h2 id="risk-dialog-title" className="text-base font-semibold">
            显存不足警告 — {modelName}
          </h2>
        </div>

        <p className="text-sm text-muted-foreground">
          所需显存（模型文件大小 + 总显存/8）超过当前空闲显存，继续启动可能导致加载失败或系统卡顿。
        </p>

        <dl className="grid grid-cols-[9.5rem_1fr] gap-x-3 gap-y-1.5 text-sm">
          <dt className="text-muted-foreground">所需显存</dt>
          <dd data-testid="risk-required" className="font-medium">
            {formatBytes(risk.requiredVramBytes)}
          </dd>
          <dt className="text-muted-foreground">当前空闲显存</dt>
          <dd data-testid="risk-free" className="font-medium">
            {formatBytes(risk.freeVramBytes)}
          </dd>
          <dt className="text-muted-foreground">安全余量（总显存/8）</dt>
          <dd data-testid="risk-margin" className="font-medium">
            {formatBytes(risk.safetyMarginBytes)}
          </dd>
          <dt className="text-muted-foreground">总显存</dt>
          <dd>{formatBytes(risk.totalVramBytes)}</dd>
        </dl>

        <p className="text-xs text-muted-foreground">
          模型列表中的“估算显存”仅用于展示参考，启动拦截按上面的公式计算。确认放行仅对本次启动有效，不会写入配置。
        </p>

        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={acknowledged}
            onChange={(event) => setAcknowledged(event.target.checked)}
            className="size-4 accent-primary"
          />
          我了解风险，仍要继续
        </label>

        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={onCancel} disabled={busy}>
            取消
          </Button>
          <Button
            type="button"
            variant="destructive"
            onClick={onConfirm}
            disabled={!acknowledged || busy}
          >
            {busy ? "启动中…" : "仍然启动"}
          </Button>
        </div>
      </div>
    </div>
  );
}
